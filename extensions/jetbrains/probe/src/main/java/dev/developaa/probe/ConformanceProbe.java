package dev.developaa.probe;

import dev.developaa.connector.ActivityState;
import dev.developaa.connector.ConnectionStatus;
import dev.developaa.connector.ConnectorService;
import dev.developaa.connector.DevelopaaClient;
import dev.developaa.connector.DiagnosticEntry;
import dev.developaa.connector.GitCollector;
import dev.developaa.connector.GitStatus;
import dev.developaa.connector.InitializeResult;
import dev.developaa.connector.Json;
import dev.developaa.connector.RpcException;
import dev.developaa.connector.RuntimeDiscovery;
import dev.developaa.connector.RuntimeInfo;
import dev.developaa.connector.WorkspaceContext;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.BooleanSupplier;

/**
 * Standalone conformance probe for the JetBrains connector core. It exercises
 * the same protocol and metadata paths as the reference connectors without
 * loading the IntelliJ Platform.
 *
 * <p>Scenarios:
 * <pre>
 *   collectors &lt;root&gt; &lt;outside-file&gt; &lt;expected-workspace-id&gt;
 *   engine &lt;runtime-file&gt; &lt;project-dir&gt;
 *   service &lt;runtime-file&gt; &lt;project-dir&gt; &lt;result-file&gt; &lt;expected-workspace-id&gt;
 *   fault &lt;scenario&gt; &lt;runtime-file&gt; &lt;result-file&gt;
 * </pre>
 */
public final class ConformanceProbe {
    private static final List<String> REQUIRED_METHODS = List.of(
            "workspace/register",
            "workspace/unregister",
            "diagnostics/publish",
            "git/publish",
            "activity/publish");

    private ConformanceProbe() {}

    public static void main(String[] args) {
        try {
            if (args.length == 0) {
                throw new IllegalArgumentException("missing probe scenario");
            }
            switch (args[0]) {
                case "collectors" -> runCollectors(args);
                case "engine" -> runEngine(args);
                case "service" -> runService(args);
                case "fault" -> runFault(args);
                default -> throw new IllegalArgumentException("unknown scenario: " + args[0]);
            }
        } catch (Throwable error) {
            String message = error.getMessage();
            if (message == null || message.isEmpty()) {
                message = error.getClass().getName();
            }
            System.err.println("Conformance probe failed: " + message);
            if (!(error instanceof IllegalArgumentException)) {
                error.printStackTrace(System.err);
            }
            System.exit(1);
        }
    }

    private static void runCollectors(String[] args) throws Exception {
        requireArgs(args, 4, "collectors <root> <outside-file> <expected-workspace-id>");
        String root = args[1];
        String outsideFile = args[2];
        String expectedId = args[3];

        checkJson();
        checkWorkspace(root, outsideFile, expectedId);
        checkDiagnostics();
        checkActivity();
        checkGit();
        System.out.println("jetbrains collectors conformance passed");
    }

    private static void checkJson() {
        String raw = "\uFEFF{\"text\":\"line\\n\\\"quoted\\\" \\u00e9\",\"count\":42,"
                + "\"ratio\":1.5,\"flag\":true,\"nothing\":null,\"items\":[1,\"two\",false]}";
        if (raw.startsWith("\uFEFF")) {
            raw = raw.substring(1);
        }
        Map<String, Object> parsed = Json.parseObject(raw);
        require("line\n\"quoted\" \u00e9".equals(Json.string(parsed, "text")), "JSON string decode");
        require(Json.integer(parsed, "count", 0) == 42, "JSON integer decode");
        require(Double.valueOf(1.5).equals(Json.doubleValue(parsed, "ratio")), "JSON float decode");
        require(Json.bool(parsed, "flag"), "JSON boolean decode");
        require(Json.list(parsed, "items").size() == 3, "JSON array decode");
        require(Json.number(parsed, "nothing") == null, "JSON null decode");
        Map<String, Object> roundTrip = Json.parseObject(Json.stringify(parsed));
        require("line\n\"quoted\" \u00e9".equals(Json.string(roundTrip, "text")), "JSON roundtrip");
        boolean rejected = false;
        try {
            Json.parse("{broken");
        } catch (IllegalArgumentException expected) {
            rejected = true;
        }
        require(rejected, "invalid JSON is rejected");
        Map<String, Object> object = Json.object("a", 1, "b", Json.array("x", null));
        require("{\"a\":1,\"b\":[\"x\",null]}".equals(Json.stringify(object)), "JSON writer output");
    }

    private static void checkWorkspace(String root, String outsideFile, String expectedId) {
        WorkspaceContext context = WorkspaceContext.fromRoot(root);
        require(expectedId.equals(context.id()), "workspace id parity: " + context.id());
        require(
                WorkspaceContext.displayPath(root).equals(context.root()),
                "workspace root normalization: " + context.root());
        require(context.name() != null && !context.name().isEmpty(), "workspace name");
        require("TypeScript".equals(context.language()), "language detection: " + context.language());
        require("React".equals(context.framework()), "framework detection: " + context.framework());
        String source = root + (WorkspaceContext.isWindows() ? "\\src\\app.ts" : "/src/app.ts");
        require("src/app.ts".equals(WorkspaceContext.relativePath(root, source)), "relative path");
        require(WorkspaceContext.relativePath(root, outsideFile) == null, "outside path rejected");
        require(!WorkspaceContext.isInside(root, outsideFile), "outside file is not inside root");
        if (WorkspaceContext.isWindows()) {
            require(
                    "src/app.ts".equals(WorkspaceContext.relativePath("C:\\", "C:\\src\\app.ts")),
                    "relative path from drive root");
            require(
                    WorkspaceContext.relativePath("C:\\", "C:\\") == null,
                    "drive root is not its own relative path");
            require(
                    WorkspaceContext.relativePath("C:\\", "D:\\src\\app.ts") == null,
                    "other drive rejected");
            require(
                    WorkspaceContext.workspaceIdFor(root.toUpperCase(java.util.Locale.ROOT))
                            .equals(context.id()),
                    "workspace id is case-insensitive on Windows");
        } else {
            require(
                    "src/app.ts".equals(WorkspaceContext.relativePath("/", "/src/app.ts")),
                    "relative path from filesystem root");
            require(WorkspaceContext.relativePath("/", "/") == null, "root is not its own relative path");
        }
        Path markerRoot = Path.of(root).resolve("nested-marker-check");
        require(WorkspaceContext.normalizeRoot(markerRoot).isAbsolute(), "normalizeRoot absolute");
    }

    private static void checkDiagnostics() {
        String longMessage = "m".repeat(2_500);
        DiagnosticEntry entry = new DiagnosticEntry(
                "src/app.ts", "error", "TS2322", "typescript", longMessage, 0, 0);
        Map<String, Object> map = entry.toMap();
        require("src/app.ts".equals(map.get("file")), "diagnostic file");
        require("error".equals(map.get("severity")), "diagnostic severity");
        require(((String) map.get("message")).length() == 2_000, "diagnostic message cap");
        require(((Number) map.get("line")).intValue() == 1, "diagnostic line floor");
        require(((Number) map.get("column")).intValue() == 1, "diagnostic column floor");
        require("TS2322".equals(map.get("code")), "diagnostic code");
        require("typescript".equals(map.get("source")), "diagnostic source");

        DiagnosticEntry clamped = new DiagnosticEntry(
                "f".repeat(1_500), "unexpected", null, null, "  trimmed  ", 7, 3);
        Map<String, Object> clampedMap = clamped.toMap();
        require("hint".equals(clampedMap.get("severity")), "unknown severity becomes hint");
        require(((String) clampedMap.get("file")).length() == 1_024, "diagnostic file cap");
        require("trimmed".equals(clampedMap.get("message")), "diagnostic message trim");
        require(!clampedMap.containsKey("code"), "absent code is omitted");
        require(!clampedMap.containsKey("source"), "absent source is omitted");
    }

    private static void checkActivity() {
        ActivityState state = new ActivityState(
                "a".repeat(1_500), "l".repeat(150), "2026-01-02T03:04:05Z");
        Map<String, Object> map = state.toMap();
        require(((String) map.get("activeFile")).length() == 1_024, "active file cap");
        require(((String) map.get("languageId")).length() == 100, "language cap");
        require("2026-01-02T03:04:05Z".equals(map.get("updatedAt")), "activity timestamp");

        ActivityState empty = ActivityState.empty();
        Map<String, Object> emptyMap = empty.toMap();
        require(!emptyMap.containsKey("activeFile"), "empty activity omits active file");
        require(!emptyMap.containsKey("languageId"), "empty activity omits language");
        require(String.valueOf(emptyMap.get("updatedAt")).length() >= 20, "empty activity timestamp");
    }

    private static void checkGit() {
        String output = String.join("\n",
                "# branch.oid 0123456789abcdef",
                "# branch.head feature/demo",
                "# branch.upstream origin/feature/demo",
                "# branch.ab +3 -2",
                "1 .M N... 100644 100644 100644 abc def src/modified.ts",
                "1 M. N... 100644 100644 100644 abc def src/staged.ts",
                "1 D. N... 100644 100644 100644 abc def src/deleted-staged.ts",
                "1 .D N... 100644 100644 100644 abc def src/deleted.ts",
                "2 R. N... 100644 100644 100644 abc def R100 src/new name.ts\tsrc/old name.ts",
                "u UU N... 100644 100644 100644 100644 a b c src/conflict.ts",
                "? src/untracked.ts",
                "");
        GitStatus parsed = GitCollector.parse(output, "2026-01-02T03:04:05Z");
        require(parsed.isRepository(), "git repository flag");
        require("feature/demo".equals(parsed.branch()), "git branch");
        require("origin/feature/demo".equals(parsed.upstream()), "git upstream");
        require(parsed.ahead() == 3 && parsed.behind() == 2, "git ahead/behind");
        require(parsed.staged() == 4, "git staged count: " + parsed.staged());
        require(parsed.modified() == 2, "git modified count: " + parsed.modified());
        require(parsed.deleted() == 1, "git deleted count: " + parsed.deleted());
        require(parsed.renamed() == 1, "git renamed count: " + parsed.renamed());
        require(parsed.untracked() == 1, "git untracked count: " + parsed.untracked());
        require(parsed.changedFiles().contains("src/modified.ts"), "changed modified file");
        require(parsed.changedFiles().contains("src/new name.ts"), "renamed file path");
        require(parsed.changedFiles().contains("src/conflict.ts"), "conflict file path");
        require(parsed.changedFiles().contains("src/untracked.ts"), "untracked file path");
        require("2026-01-02T03:04:05Z".equals(parsed.collectedAt()), "git collectedAt");

        GitStatus detached = GitCollector.parse(
                "# branch.head (detached)\n# branch.upstream (gone)\n", "2026-01-02T03:04:05Z");
        require(detached.isRepository(), "detached is repository");
        require(detached.branch() == null, "detached head has no branch");
        require(detached.upstream() == null, "gone upstream omitted");

        StringBuilder many = new StringBuilder("# branch.head main\n");
        for (int index = 0; index < 250; index++) {
            many.append("? file-").append(index).append(".txt\n");
        }
        GitStatus capped = GitCollector.parse(many.toString(), "now");
        require(capped.untracked() == 250, "all untracked files counted");
        require(capped.changedFiles().size() == 200, "changed files capped at 200");

        GitStatus missing = GitCollector.parse("", "now");
        require(missing.isRepository(), "empty porcelain output still marks repository");

        GitStatus nonRepo = GitCollector.collect(System.getProperty("java.io.tmpdir"));
        require(
                nonRepo.collectedAt() != null && !nonRepo.collectedAt().isEmpty(),
                "collector timestamp");
        require(
                Json.stringify(nonRepo.toMap()).contains("\"changedFiles\":["),
                "non-repository status serializes changedFiles");
        Map<String, Object> gitMap = parsed.toMap();
        require(Boolean.TRUE.equals(gitMap.get("isRepository")), "git map repository flag");
        require(gitMap.get("changedFiles") instanceof List<?>, "git map changedFiles list");
    }

    private static void runEngine(String[] args) throws Exception {
        requireArgs(args, 3, "engine <runtime-file> <project-dir>");
        String runtimeFile = args[1];
        String projectDir = args[2];
        RuntimeInfo runtime = RuntimeDiscovery.read(runtimeFile);
        require(runtime != null, "runtime handshake file readable");

        List<ConnectionStatus> statuses = new java.util.concurrent.CopyOnWriteArrayList<>();
        List<String> logs = new java.util.concurrent.CopyOnWriteArrayList<>();
        DevelopaaClient.Options options = new DevelopaaClient.Options()
                .runtimeFile(runtimeFile)
                .handshakeTimeoutMs(3_000)
                .requestTimeoutMs(5_000)
                .pingIntervalMs(60_000)
                .pingTimeoutMs(2_000)
                .retryBaseMs(100)
                .retryMaxMs(400);
        DevelopaaClient client = new DevelopaaClient(logs::add, statuses::add, options);
        try {
            client.start();
            try {
                waitFor(
                        () -> statuses.stream().anyMatch(status -> "connected".equals(status.state())),
                        5_000,
                        "client connection");
            } catch (RuntimeException error) {
                throw new IllegalStateException(
                        error.getMessage()
                                + " statuses=" + Json.stringify(statusMaps(statuses))
                                + " logs=" + logs,
                        error);
            }
            require("1.0".equals(client.negotiatedProtocol()), "negotiated protocol");
            require(runtime.serverVersion().equals(client.connectedServerVersion()), "server version");
            require(client.connectionId() != null && !client.connectionId().isEmpty(), "connection id");
            InitializeResult.Capabilities capabilities = client.serverCapabilities();
            require(capabilities != null, "server capabilities");
            require(capabilities.diagnostics(), "diagnostics capability");
            require(capabilities.git(), "git capability");
            require(capabilities.activity(), "activity capability");
            for (String method : REQUIRED_METHODS) {
                require(
                        capabilities.supportedMethods().contains(method),
                        "advertised method " + method);
            }
            require(
                    capabilities.rateLimit() != null && capabilities.rateLimit().burst() >= 1,
                    "advertised rate limit");
            require(
                    logs.stream().anyMatch(
                            line -> line.startsWith("Handshake complete (protocol 1.0, server")),
                    "handshake log");

            Object pong = client.requestSync("ping", new LinkedHashMap<>());
            require(pong instanceof Map<?, ?>, "pong object");
            require(
                    runtime.serverVersion().equals(
                            Json.string(castMap(pong), "version")),
                    "pong version");

            Map<String, Object> registerParams = new LinkedHashMap<>();
            registerParams.put("workspaceId", "legacy-jetbrains-conformance");
            registerParams.put("path", WorkspaceContext.displayPath(projectDir));
            registerParams.put(
                    "ide",
                    Json.object("name", "JetBrains Conformance", "version", "0.1.0"));
            registerParams.put("language", "TypeScript");
            registerParams.put("framework", "React");
            Object projectRaw = client.requestSync("workspace/register", registerParams);
            Map<String, Object> project = castMap(projectRaw);
            String projectId = Json.string(project, "id");
            require(
                    projectId != null && projectId.matches("ws-[a-f0-9]{20}"),
                    "engine project id: " + projectId);
            require(
                    WorkspaceContext.workspaceIdFor(projectDir).equals(projectId),
                    "workspace id parity with engine");

            Map<String, Object> diagnosticsParams = new LinkedHashMap<>();
            diagnosticsParams.put("workspaceId", projectId);
            diagnosticsParams.put(
                    "diagnostics",
                    Json.array(Json.object(
                            "file", "src/index.ts",
                            "severity", "error",
                            "code", "TS1005",
                            "source", "typescript",
                            "message", "Expected ';'.",
                            "line", 1,
                            "column", 1)));
            Map<String, Object> snapshot =
                    castMap(client.requestSync("diagnostics/publish", diagnosticsParams));
            require(
                    snapshot.get("analysis") instanceof Map<?, ?>
                            && Json.integer(
                                    castMap(snapshot.get("analysis")), "errors", -1) == 1,
                    "diagnostics analysis");

            Map<String, Object> fetched = castMap(client.requestSync(
                    "project/get", Json.object("workspaceId", projectId)));
            require(
                    Json.list(fetched, "diagnostics") != null
                            && Json.list(fetched, "diagnostics").size() == 1,
                    "project diagnostics readback");

            RpcException structured = null;
            try {
                client.requestSync("project/get", Json.object("workspaceId", "ws-missing"));
            } catch (RpcException error) {
                structured = error;
            }
            require(structured != null, "not found error thrown");
            require(structured.code() == -32004, "not found code: " + structured.code());
            require("not_found".equals(structured.kind()), "not found kind");
            require(!structured.retryable(), "not found is not retryable");

            Throwable unsupported = null;
            try {
                client.requestSync("desktop/source/read", new LinkedHashMap<>());
            } catch (Throwable error) {
                unsupported = error;
            }
            require(unsupported != null, "unsupported method rejected");
            require(
                    DevelopaaClient.errorMessage(unsupported)
                            .contains("does not support method: desktop/source/read"),
                    "unsupported method message: " + DevelopaaClient.errorMessage(unsupported));

            client.requestSync("workspace/unregister", Json.object("workspaceId", projectId));
            Object listRaw = client.requestSync("project/list", new LinkedHashMap<>());
            require(
                    listRaw instanceof List<?> list && list.isEmpty(),
                    "project list empty after unregister");
            System.out.println("jetbrains engine conformance passed");
        } finally {
            client.stop();
            require(
                    statuses.stream().anyMatch(status -> "disabled".equals(status.state())),
                    "disabled status after stop");
        }
    }

    private static void runService(String[] args) throws Exception {
        requireArgs(
                args,
                5,
                "service <runtime-file> <project-dir> <result-file> <expected-workspace-id>");
        String runtimeFile = args[1];
        String projectDir = args[2];
        String resultFile = args[3];
        String expectedId = args[4];

        Path sourceFile = Path.of(projectDir, "src", "app.ts");
        if (!Files.isRegularFile(sourceFile)) {
            Files.createDirectories(sourceFile.getParent());
            Files.writeString(
                    sourceFile,
                    "const secretSourceContents = 'never-transmit-this';\n",
                    StandardCharsets.UTF_8);
        }
        WorkspaceContext workspace = WorkspaceContext.fromRoot(projectDir);
        require(expectedId.equals(workspace.id()), "service workspace id");
        Instant timestamp = Instant.now();

        ConnectorService.Config config = new ConnectorService.Config(
                true,
                true,
                runtimeFile,
                true,
                true,
                true,
                100,
                100,
                100,
                50);
        DevelopaaClient.Options options = new DevelopaaClient.Options()
                .runtimeFile(runtimeFile)
                .handshakeTimeoutMs(3_000)
                .requestTimeoutMs(5_000)
                .pingIntervalMs(60_000)
                .pingTimeoutMs(2_000)
                .retryBaseMs(100)
                .retryMaxMs(400);
        ConnectorService service = new ConnectorService(
                () -> config,
                () -> WorkspaceContext.fromRoot(projectDir),
                (root, maxDiagnostics) -> List.of(
                        new DiagnosticEntry(
                                "src/app.ts",
                                "error",
                                "TS2322",
                                "typescript",
                                "Type mismatch in service test",
                                1,
                                1)),
                root -> new ActivityState("src/app.ts", "typescript", timestamp.toString()),
                options,
                "0.1.0");
        Map<String, Object> outcome = new LinkedHashMap<>();
        try {
            service.start();
            waitFor(
                    () -> {
                        Map<String, Object> snapshot = service.statusMap();
                        String logs = String.join("\n", service.logLines());
                        return Boolean.TRUE.equals(snapshot.get("connected"))
                                && logs.contains("Published 1 diagnostics")
                                && logs.contains("Published non-repository git status")
                                && logs.contains("Published activity metadata");
                    },
                    6_000,
                    "service initial publication: " + service.logLines());
            Map<String, Object> connected = service.statusMap();
            String statusText = service.statusText();
            List<String> logs = service.logLines();
            waitFor(
                    () -> logs.stream().anyMatch(line -> line.contains("Published activity metadata")),
                    1_000,
                    "service activity log");
            sleep(150);

            service.stop();
            Map<String, Object> stopped = service.statusMap();
            require("disabled".equals(stopped.get("state")), "service disabled after stop");
            require(Boolean.FALSE.equals(stopped.get("connected")), "service disconnected after stop");
            sleep(250);

            RuntimeInfo runtime = RuntimeDiscovery.read(runtimeFile);
            require(runtime != null && runtime.token() != null, "service runtime token readable");
            String token = runtime.token();
            String serialized = Json.stringify(connected) + "\n"
                    + Json.stringify(stopped) + "\n"
                    + statusText + "\n"
                    + String.join("\n", logs);
            require(!serialized.contains(token), "runtime token must not appear in status or logs");

            outcome.put("ok", true);
            outcome.put("connected", connected);
            outcome.put("stopped", stopped);
            outcome.put("status_text", statusText);
            outcome.put("logs", new ArrayList<Object>(logs));
        } finally {
            service.close();
        }
        Files.writeString(Path.of(resultFile), Json.stringify(outcome), StandardCharsets.UTF_8);
    }

    private static void runFault(String[] args) throws Exception {
        requireArgs(args, 4, "fault <scenario> <runtime-file> <result-file>");
        String scenario = args[1];
        String runtimeFile = args[2];
        String resultFile = args[3];

        List<ConnectionStatus> statuses = new java.util.concurrent.CopyOnWriteArrayList<>();
        List<String> logs = new java.util.concurrent.CopyOnWriteArrayList<>();
        DevelopaaClient.Options options = new DevelopaaClient.Options()
                .runtimeFile(runtimeFile)
                .handshakeTimeoutMs(1_000)
                .requestTimeoutMs(2_000)
                .pingIntervalMs(60_000)
                .pingTimeoutMs(1_000)
                .retryBaseMs(60)
                .retryMaxMs(120);
        switch (scenario) {
            case "handshake_timeout" -> {
                options.handshakeTimeoutMs(120)
                        .retryBaseMs(50)
                        .retryMaxMs(100);
            }
            case "heartbeat_timeout" -> {
                options.pingIntervalMs(70)
                        .pingTimeoutMs(70)
                        .retryBaseMs(50)
                        .retryMaxMs(100);
            }
            case "oversized_outgoing", "oversized_inbound" -> {
                options.retryBaseMs(50)
                        .retryMaxMs(100);
            }
            default -> {
                // Use the shared fault-test timing defaults.
            }
        }

        DevelopaaClient client = new DevelopaaClient(logs::add, statuses::add, options);
        String detail = null;
        try {
            switch (scenario) {
                case "rate_limit_retry" -> {
                    client.start();
                    waitConnected(client, statuses);
                    Object pong = client.requestSync("ping", new LinkedHashMap<>());
                    require(
                            pong instanceof Map<?, ?>
                                    && "0.1.0".equals(
                                            Json.string(castMap(pong), "version")),
                            "rate-limited request eventually succeeds");
                    require(
                            logs.stream().anyMatch(line -> line.contains(
                                    "Rate limited on ping; retrying in 25 ms (retry 1/2)")),
                            "rate limit retry log: " + logs);
                }
                case "rate_limit_cap" -> {
                    client.start();
                    waitConnected(client, statuses);
                    RpcException rpc = null;
                    try {
                        client.requestSync("ping", new LinkedHashMap<>());
                    } catch (RpcException error) {
                        rpc = error;
                    }
                    require(rpc != null, "structured rate-limit error");
                    require(rpc.code() == -32006, "rate limit code: " + rpc.code());
                    require("rate_limited".equals(rpc.kind()), "rate limit kind");
                    require(rpc.retryable(), "rate limit retryable");
                    require(
                            Long.valueOf(5).equals(rpc.retryAfterMs()),
                            "rate limit retryAfterMs: " + rpc.retryAfterMs());
                    require(client.isConnected(), "connection stays open after retry cap");
                    long retryLines = logs.stream()
                            .filter(line -> line.contains("Rate limited on ping"))
                            .count();
                    require(retryLines == 2, "bounded retry count: " + retryLines);
                    require(
                            logs.stream().anyMatch(line -> line.contains("(retry 2/2)")),
                            "second retry logged");
                }
                case "version_mismatch" -> {
                    client.start();
                    ConnectionStatus status = waitStatus(
                            statuses,
                            candidate -> "error".equals(candidate.state()),
                            3_000,
                            "actionable handshake error");
                    require(
                            status.detail().contains("incompatible protocol version"),
                            "version mismatch message: " + status.detail());
                    require(
                            status.detail().contains("engine supports 2.0"),
                            "engine supported versions in error: " + status.detail());
                    require(
                            status.detail().contains("connector supports 1.0"),
                            "connector supported versions in error: " + status.detail());
                    require(!client.isConnected(), "not connected after rejection");
                    sleep(300);
                    detail = status.detail();
                }
                case "handshake_timeout" -> {
                    client.start();
                    ConnectionStatus status = waitStatus(
                            statuses,
                            candidate -> "error".equals(candidate.state())
                                    && "Handshake timed out".equals(candidate.detail()),
                            3_000,
                            "handshake timeout status");
                    require(logs.contains("Developaa handshake timed out"), "handshake timeout log");
                    sleep(300);
                    detail = status.detail();
                }
                case "capabilities_missing" -> {
                    client.start();
                    ConnectionStatus status = waitStatus(
                            statuses,
                            candidate -> "error".equals(candidate.state()),
                            3_000,
                            "capability rejection");
                    require(
                            status.detail().contains(
                                    "does not advertise required capabilities: git"),
                            "missing capability detail: " + status.detail());
                    require(!client.isConnected(), "not connected after capability rejection");
                    detail = status.detail();
                }
                case "heartbeat_timeout" -> {
                    client.start();
                    waitConnected(client, statuses);
                    ConnectionStatus status = waitStatus(
                            statuses,
                            candidate -> "waiting".equals(candidate.state())
                                    && candidate.detail().contains("Heartbeat failed"),
                            3_000,
                            "heartbeat failure status");
                    sleep(300);
                    detail = status.detail();
                }
                case "oversized_outgoing" -> {
                    client.start();
                    waitConnected(client, statuses);
                    Map<String, Object> params = new LinkedHashMap<>();
                    params.put("workspaceId", "ws-large");
                    params.put(
                            "diagnostics",
                            Json.array(Json.object(
                                    "file", "src/app.ts",
                                    "severity", "error",
                                    "message", "x".repeat(9 * 1024 * 1024),
                                    "line", 1,
                                    "column", 1)));
                    Throwable requestError = null;
                    try {
                        client.requestSync("diagnostics/publish", params);
                    } catch (Throwable error) {
                        requestError = error;
                    }
                    require(requestError != null, "oversized write rejected");
                    ConnectionStatus status = waitStatus(
                            statuses,
                            candidate -> "waiting".equals(candidate.state())
                                    && candidate.detail().contains(
                                            "Outgoing frame exceeded the frame limit"),
                            3_000,
                            "oversized outgoing status");
                    sleep(300);
                    detail = status.detail();
                }
                case "oversized_inbound" -> {
                    client.start();
                    ConnectionStatus status = waitStatus(
                            statuses,
                            candidate -> "waiting".equals(candidate.state())
                                    && candidate.detail().contains(
                                            "Server frame exceeded the frame limit"),
                            3_000,
                            "oversized inbound status");
                    sleep(300);
                    detail = status.detail();
                }
                case "deactivation" -> {
                    client.start();
                    waitConnected(client, statuses);
                    client.stop();
                    require(
                            statuses.stream().anyMatch(
                                    candidate -> "disabled".equals(candidate.state())),
                            "disabled status after stop");
                    sleep(350);
                }
                default -> throw new IllegalArgumentException("unknown scenario: " + scenario);
            }
        } catch (Throwable error) {
            String message = error.getMessage();
            if (!(error instanceof IllegalArgumentException)) {
                message = (message == null ? error.getClass().getName() : message)
                        + "\nstatuses: " + Json.stringify(statusMaps(statuses))
                        + "\nlogs:\n" + String.join("\n", logs);
            }
            throw new IllegalStateException(message, error);
        } finally {
            client.stop();
        }

        RuntimeInfo runtime = RuntimeDiscovery.read(runtimeFile);
        require(runtime != null && runtime.token() != null, "fault runtime token readable");
        String token = runtime.token();
        String serializedStatuses = Json.stringify(statusMaps(statuses));
        require(!String.join("\n", logs).contains(token), "runtime token must not appear in logs");
        require(!serializedStatuses.contains(token), "runtime token must not appear in status");

        Map<String, Object> result = new LinkedHashMap<>();
        result.put("ok", true);
        result.put("scenario", scenario);
        if (detail != null) {
            result.put("detail", detail);
        }
        result.put("statuses", statusMaps(statuses));
        result.put("logs", new ArrayList<Object>(logs));
        Files.writeString(Path.of(resultFile), Json.stringify(result), StandardCharsets.UTF_8);
    }

    private static List<Object> statusMaps(List<ConnectionStatus> statuses) {
        List<ConnectionStatus> snapshot;
        snapshot = new ArrayList<>(statuses);
        List<Object> result = new ArrayList<>();
        for (ConnectionStatus status : snapshot) {
            Map<String, Object> map = new LinkedHashMap<>();
            map.put("state", status.state());
            map.put("detail", status.detail());
            if (status.endpoint() != null) {
                map.put("endpoint", status.endpoint());
            }
            if (status.serverVersion() != null) {
                map.put("serverVersion", status.serverVersion());
            }
            if (status.protocolVersion() != null) {
                map.put("protocolVersion", status.protocolVersion());
            }
            result.add(map);
        }
        return result;
    }

    private static void waitConnected(DevelopaaClient client, List<ConnectionStatus> statuses) {
        waitFor(
                () -> client.isConnected()
                        && statuses.stream().anyMatch(
                                status -> "connected".equals(status.state())),
                3_000,
                "client connection");
    }

    private static ConnectionStatus waitStatus(
            List<ConnectionStatus> statuses,
            java.util.function.Predicate<ConnectionStatus> predicate,
            long timeoutMs,
            String label) {
        long deadline = System.currentTimeMillis() + timeoutMs;
        while (System.currentTimeMillis() < deadline) {
            synchronized (statuses) {
                for (ConnectionStatus status : statuses) {
                    if (predicate.test(status)) {
                        return status;
                    }
                }
            }
            sleep(20);
        }
        throw new IllegalStateException(
                "Timed out waiting for " + label + ": "
                        + Json.stringify(statusMaps(statuses)));
    }

    private static void waitFor(BooleanSupplier condition, long timeoutMs, String label) {
        long deadline = System.currentTimeMillis() + timeoutMs;
        while (System.currentTimeMillis() < deadline) {
            if (condition.getAsBoolean()) {
                return;
            }
            sleep(20);
        }
        throw new IllegalStateException("Timed out waiting for " + label);
    }

    private static void sleep(long ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException error) {
            Thread.currentThread().interrupt();
            throw new IllegalStateException("Interrupted", error);
        }
    }

    @SuppressWarnings("unchecked")
    private static Map<String, Object> castMap(Object value) {
        if (!(value instanceof Map<?, ?> raw)) {
            throw new IllegalStateException("Expected a JSON object, got: " + value);
        }
        return (Map<String, Object>) raw;
    }

    private static void require(boolean condition, String message) {
        if (!condition) {
            throw new AssertionError(message);
        }
    }

    private static void requireArgs(String[] args, int count, String usage) {
        if (args.length < count) {
            throw new IllegalArgumentException(
                    "usage: ConformanceProbe " + usage + " (got " + Arrays.toString(args) + ")");
        }
    }
}
