package dev.developaa.connector;

import java.io.IOException;
import java.time.LocalTime;
import java.time.format.DateTimeFormatter;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.function.Supplier;

/**
 * Editor-independent connector service: connection lifecycle, workspace
 * registration, debounced synchronization, metadata publication, status, and a
 * bounded local log. Editor integrations only supply metadata providers and
 * call the event hooks.
 */
public final class ConnectorService implements AutoCloseable {
    public static final String VERSION = "0.1.0";
    private static final int MAX_LOG_LINES = 200;

    public record Config(
            boolean enabled,
            boolean autoConnect,
            String runtimeFile,
            boolean captureDiagnostics,
            boolean captureGit,
            boolean captureActivity,
            int maxDiagnostics,
            long diagnosticsDebounceMs,
            long gitDebounceMs,
            long activityDebounceMs) {

        public Config {
            runtimeFile = runtimeFile == null ? "" : runtimeFile;
            maxDiagnostics = Math.min(5_000, Math.max(100, maxDiagnostics));
            diagnosticsDebounceMs = Math.max(0, diagnosticsDebounceMs);
            gitDebounceMs = Math.max(0, gitDebounceMs);
            activityDebounceMs = Math.max(0, activityDebounceMs);
        }

        public static Config defaults() {
            return new Config(true, true, "", true, true, true, 2_000, 700, 1_500, 350);
        }
    }

    @FunctionalInterface
    public interface WorkspaceProvider {
        WorkspaceContext currentWorkspace();
    }

    @FunctionalInterface
    public interface DiagnosticsProvider {
        List<DiagnosticEntry> collect(String root, int maxDiagnostics);
    }

    @FunctionalInterface
    public interface ActivityProvider {
        ActivityState collect(String root);
    }

    private record QueuedTask(long generation, Runnable runnable) {}

    private static final class DebounceSlot {
        ScheduledFuture<?> future;
    }

    private final Supplier<Config> configSupplier;
    private final WorkspaceProvider workspaceProvider;
    private final DiagnosticsProvider diagnosticsProvider;
    private final ActivityProvider activityProvider;
    private final DevelopaaClient.Options baseClientOptions;
    private final String ideVersion;
    private final Object lock = new Object();
    private final Deque<QueuedTask> syncQueue = new ArrayDeque<>();
    private final Deque<String> logLines = new ArrayDeque<>();
    private final DebounceSlot diagnosticsDebounce = new DebounceSlot();
    private final DebounceSlot gitDebounce = new DebounceSlot();
    private final DebounceSlot activityDebounce = new DebounceSlot();

    private final ExecutorService syncExecutor;
    private final ScheduledExecutorService debounceScheduler;

    private Config config;
    private DevelopaaClient client;
    private ConnectionStatus status =
            new ConnectionStatus(ConnectionStatus.DISABLED, "Not started", null, null, null);
    private WorkspaceContext currentWorkspace;
    private String registeredWorkspaceId;
    private boolean started;
    private boolean disposed;
    private boolean syncRunning;
    private long serviceGeneration;

    public ConnectorService(
            Supplier<Config> configSupplier,
            WorkspaceProvider workspaceProvider,
            DiagnosticsProvider diagnosticsProvider,
            ActivityProvider activityProvider,
            DevelopaaClient.Options clientOptions,
            String ideVersion) {
        this.configSupplier = configSupplier;
        this.config = configSupplier.get();
        this.workspaceProvider = workspaceProvider;
        this.diagnosticsProvider = diagnosticsProvider;
        this.activityProvider = activityProvider;
        this.baseClientOptions = clientOptions == null ? new DevelopaaClient.Options() : clientOptions;
        this.ideVersion = ideVersion == null || ideVersion.isEmpty() ? "0.1.0" : ideVersion;
        AtomicInteger counter = new AtomicInteger();
        this.syncExecutor = Executors.newSingleThreadExecutor(runnable -> {
            Thread thread = new Thread(
                    runnable, "developaa-connector-sync-" + counter.incrementAndGet());
            thread.setDaemon(true);
            return thread;
        });
        this.debounceScheduler = Executors.newSingleThreadScheduledExecutor(runnable -> {
            Thread thread = new Thread(runnable, "developaa-connector-debounce");
            thread.setDaemon(true);
            return thread;
        });
    }

    public ConnectorService(
            Supplier<Config> configSupplier,
            WorkspaceProvider workspaceProvider,
            DiagnosticsProvider diagnosticsProvider,
            ActivityProvider activityProvider,
            String ideVersion) {
        this(
                configSupplier,
                workspaceProvider,
                diagnosticsProvider,
                activityProvider,
                new DevelopaaClient.Options(),
                ideVersion);
    }

    public void start() {
        Config initial;
        synchronized (lock) {
            if (disposed) {
                return;
            }
            if (started) {
                return;
            }
            started = true;
            serviceGeneration++;
            config = configSupplier.get();
            initial = config;
        }
        log("Activating Developaa JetBrains connector " + VERSION);
        log("Runtime handshake: " + runtimeFileDisplay(initial));
        log("Privacy: source contents, terminal output, and env files are never sent.");
        if (!initial.enabled()) {
            setLocalStatus(ConnectionStatus.DISABLED, "Disabled in settings", null);
            return;
        }
        if (!initial.autoConnect()) {
            setLocalStatus(ConnectionStatus.WAITING, "Auto-connect is disabled", null);
            return;
        }
        ensureClientAndConnect();
    }

    public void stop() {
        DevelopaaClient current;
        synchronized (lock) {
            if (!started && client == null) {
                return;
            }
            started = false;
            serviceGeneration++;
            clearQueueLocked();
            clearDebounceLocked();
            current = client;
        }
        if (current != null) {
            current.stop();
        }
        setLocalStatus(ConnectionStatus.DISABLED, "Disconnected", null);
    }

    /** Refresh settings, disconnecting and reconnecting when necessary. */
    public void reconfigure() {
        DevelopaaClient old;
        boolean wasStarted;
        synchronized (lock) {
            if (disposed) {
                return;
            }
            config = configSupplier.get();
            wasStarted = started;
            serviceGeneration++;
            clearQueueLocked();
            clearDebounceLocked();
            old = client;
            client = null;
            registeredWorkspaceId = null;
            currentWorkspace = null;
        }
        if (old != null) {
            old.close();
        }
        if (!wasStarted) {
            return;
        }
        log("Configuration changed");
        Config current = configSupplier.get();
        synchronized (lock) {
            config = current;
        }
        if (!current.enabled()) {
            setLocalStatus(ConnectionStatus.DISABLED, "Disabled in settings", null);
            return;
        }
        if (!current.autoConnect()) {
            setLocalStatus(ConnectionStatus.WAITING, "Auto-connect is disabled", null);
            return;
        }
        ensureClientAndConnect();
    }

    public void reconnect() {
        Config currentConfig;
        DevelopaaClient current;
        synchronized (lock) {
            if (disposed || !started) {
                return;
            }
            config = configSupplier.get();
            currentConfig = config;
            current = client;
        }
        if (!currentConfig.enabled()) {
            setLocalStatus(ConnectionStatus.DISABLED, "Disabled in settings", null);
            log("Connector is disabled in configuration");
            return;
        }
        log("Reconnect requested");
        if (current == null) {
            ensureClientAndConnect();
        } else {
            current.reconnect();
        }
    }

    public void refreshAll() {
        enqueue(gen -> registerAndPublish(gen));
    }

    public void scheduleDiagnostics() {
        scheduleDebounced(
                diagnosticsDebounce,
                configSupplier.get().diagnosticsDebounceMs(),
                gen -> publishDiagnostics(gen));
    }

    public void scheduleGit() {
        scheduleDebounced(
                gitDebounce,
                configSupplier.get().gitDebounceMs(),
                gen -> publishGit(gen));
    }

    public void scheduleActivity() {
        scheduleDebounced(
                activityDebounce,
                configSupplier.get().activityDebounceMs(),
                gen -> publishActivity(gen));
    }

    public void refreshDiagnostics() {
        enqueue(gen -> publishDiagnostics(gen));
    }

    public void refreshGit() {
        enqueue(gen -> publishGit(gen));
    }

    public void refreshActivity() {
        enqueue(gen -> publishActivity(gen));
    }

    @Override
    public void close() {
        DevelopaaClient current;
        synchronized (lock) {
            if (disposed) {
                return;
            }
            disposed = true;
            started = false;
            serviceGeneration++;
            clearQueueLocked();
            clearDebounceLocked();
            current = client;
            client = null;
        }
        if (current != null) {
            current.close();
        }
        syncExecutor.shutdownNow();
        debounceScheduler.shutdownNow();
    }

    public List<String> logLines() {
        synchronized (lock) {
            return new ArrayList<>(logLines);
        }
    }

    public Map<String, Object> statusMap() {
        DevelopaaClient current;
        ConnectionStatus snapshot;
        Config currentConfig;
        synchronized (lock) {
            current = client;
            snapshot = status;
            currentConfig = config;
        }
        Map<String, Object> result = new LinkedHashMap<>();
        result.put("state", snapshot.state());
        result.put("detail", snapshot.detail());
        if (snapshot.endpoint() != null) {
            result.put("endpoint", snapshot.endpoint());
        }
        result.put(
                "runtime_file",
                current != null ? current.runtimeFilePath() : runtimeFileDisplay(currentConfig));
        if (current != null && current.connectedServerVersion() != null) {
            result.put("server_version", current.connectedServerVersion());
        }
        if (current != null && current.negotiatedProtocol() != null) {
            result.put("protocol_version", current.negotiatedProtocol());
        }
        InitializeResult.Capabilities capabilities =
                current == null ? null : current.serverCapabilities();
        if (capabilities != null) {
            Map<String, Object> capMap = new LinkedHashMap<>();
            capMap.put("diagnostics", capabilities.diagnostics());
            capMap.put("git", capabilities.git());
            capMap.put("activity", capabilities.activity());
            capMap.put("analysis", capabilities.analysis());
            capMap.put("liveUpdates", capabilities.liveUpdates());
            capMap.put("supportedMethods", new ArrayList<>(capabilities.supportedMethods()));
            if (capabilities.rateLimit() != null) {
                Map<String, Object> rate = new LinkedHashMap<>();
                rate.put("burst", capabilities.rateLimit().burst());
                rate.put("requestsPerSecond", capabilities.rateLimit().requestsPerSecond());
                capMap.put("rateLimit", rate);
            }
            result.put("capabilities", capMap);
        }
        WorkspaceContext workspace = currentWorkspace;
        if (workspace != null) {
            Map<String, Object> workspaceMap = new LinkedHashMap<>();
            workspaceMap.put("id", workspace.id());
            workspaceMap.put("root", workspace.root());
            workspaceMap.put("name", workspace.name());
            if (workspace.language() != null) {
                workspaceMap.put("language", workspace.language());
            }
            if (workspace.framework() != null) {
                workspaceMap.put("framework", workspace.framework());
            }
            result.put("workspace", workspaceMap);
        }
        result.put("connected", current != null && current.isConnected());
        return result;
    }

    @SuppressWarnings("unchecked")
    public String statusText() {
        Map<String, Object> snapshot = statusMap();
        InitializeResult.Capabilities capabilities = client == null
                ? null
                : client.serverCapabilities();
        String capabilityText = capabilities == null
                ? "not negotiated"
                : DevelopaaClient.describeCapabilities(capabilities);
        String workspaceText = "none open";
        Object rawWorkspace = snapshot.get("workspace");
        if (rawWorkspace instanceof Map<?, ?> workspace) {
            Object name = workspace.get("name");
            Object language = workspace.get("language");
            workspaceText = String.valueOf(name) + " (" + (language == null ? "unknown" : language) + ")";
        }
        List<String> lines = new ArrayList<>();
        lines.add("Status: " + snapshot.get("detail"));
        lines.add("Endpoint: " + (snapshot.get("endpoint") == null
                ? "not connected"
                : snapshot.get("endpoint")));
        lines.add("Runtime file: " + snapshot.get("runtime_file"));
        lines.add("Server: " + (snapshot.get("server_version") == null
                ? "unknown"
                : snapshot.get("server_version")));
        lines.add("Protocol: " + (snapshot.get("protocol_version") == null
                        ? "not negotiated"
                        : snapshot.get("protocol_version"))
                + " (connector " + DevelopaaClient.PROTOCOL_VERSION + ")");
        lines.add("Capabilities: " + capabilityText);
        lines.add("Workspace: " + workspaceText);
        lines.add("");
        lines.add("Developaa only sends metadata, diagnostics, git state, and the active file path.");
        lines.add("Source contents, terminal output, and env files are never transmitted.");
        return String.join("\n", lines);
    }

    private void ensureClientAndConnect() {
        DevelopaaClient created = null;
        synchronized (lock) {
            if (disposed || !started) {
                return;
            }
            if (client == null) {
                DevelopaaClient.Options options = baseClientOptions.copy();
                options.runtimeFile(() -> {
                    Config latest = configSupplier.get();
                    return latest.runtimeFile() == null || latest.runtimeFile().isEmpty()
                            ? RuntimeDiscovery.defaultRuntimeFile()
                            : latest.runtimeFile();
                });
                @SuppressWarnings("unchecked")
                DevelopaaClient[] holder = new DevelopaaClient[1];
                DevelopaaClient candidate = new DevelopaaClient(
                        this::log,
                        newStatus -> onClientStatus(holder[0], newStatus),
                        options);
                holder[0] = candidate;
                client = candidate;
                created = candidate;
            } else {
                created = client;
            }
        }
        if (created != null) {
            created.start();
        }
    }

    private void onClientStatus(DevelopaaClient source, ConnectionStatus newStatus) {
        boolean shouldSync = false;
        synchronized (lock) {
            if (client != source) {
                return;
            }
            status = newStatus;
            if (started && !disposed
                    && ConnectionStatus.CONNECTED.equals(newStatus.state())) {
                shouldSync = true;
            }
        }
        if (shouldSync) {
            enqueue(this::registerAndPublish);
        }
    }

    private void registerAndPublish(long generation) {
        if (!isCurrent(generation)) {
            return;
        }
        DevelopaaClient current = client;
        if (current == null || !current.isConnected()) {
            return;
        }
        WorkspaceContext workspace = workspaceProvider.currentWorkspace();
        if (workspace == null) {
            synchronized (lock) {
                currentWorkspace = null;
            }
            log("No workspace folder is open");
            return;
        }
        synchronized (lock) {
            if (generation != serviceGeneration) {
                return;
            }
            currentWorkspace = workspace;
        }

        String previousRegistered = registeredWorkspaceId;
        if (previousRegistered != null && !previousRegistered.equals(workspace.id())) {
            try {
                current.requestSync(
                        "workspace/unregister",
                        Json.object("workspaceId", previousRegistered));
                log("Unregistered previous workspace " + previousRegistered);
            } catch (Exception error) {
                log("Could not unregister previous workspace: "
                        + DevelopaaClient.errorMessage(error));
            }
            registeredWorkspaceId = null;
        }

        try {
            Object rawResult = current.requestSync(
                    "workspace/register",
                    workspace.toRegistrationParams("JetBrains", ideVersion));
            if (!(rawResult instanceof Map<?, ?> rawMap)) {
                throw new IOException("engine returned no workspace id");
            }
            @SuppressWarnings("unchecked")
            Map<String, Object> result = (Map<String, Object>) rawMap;
            String id = Json.string(result, "id");
            if (id == null || id.isEmpty()) {
                throw new IOException("engine returned no workspace id");
            }
            if (!isCurrent(generation)) {
                return;
            }
            registeredWorkspaceId = id;
            String name = Json.string(result, "name");
            String language = Json.string(result, "language");
            log("Registered "
                    + (name == null ? workspace.name() : name)
                    + " ("
                    + (language == null ? (workspace.language() == null ? "unknown" : workspace.language()) : language)
                    + ") as "
                    + id);
        } catch (Exception error) {
            log("Registration failed: " + DevelopaaClient.errorMessage(error));
            return;
        }

        publishDiagnostics(generation);
        publishGit(generation);
        publishActivity(generation);
    }

    private void publishDiagnostics(long generation) {
        DevelopaaClient current = client;
        String workspaceId = registeredWorkspaceId;
        WorkspaceContext workspace = currentWorkspace;
        Config snapshot = configSupplier.get();
        if (!isCurrent(generation)
                || current == null
                || !current.isConnected()
                || workspaceId == null
                || workspace == null
                || !snapshot.captureDiagnostics()) {
            return;
        }
        List<DiagnosticEntry> entries =
                diagnosticsProvider.collect(workspace.root(), snapshot.maxDiagnostics());
        List<Object> payload = new ArrayList<>();
        int errors = 0;
        int warnings = 0;
        for (DiagnosticEntry entry : entries == null ? List.<DiagnosticEntry>of() : entries) {
            if (entry == null || entry.message().isEmpty() || entry.file().isEmpty()) {
                continue;
            }
            payload.add(entry.toMap());
            if ("error".equals(entry.severity())) {
                errors++;
            } else if ("warning".equals(entry.severity())) {
                warnings++;
            }
        }
        Map<String, Object> params = new LinkedHashMap<>();
        params.put("workspaceId", workspaceId);
        params.put("diagnostics", payload);
        try {
            current.requestSync("diagnostics/publish", params);
            log("Published " + payload.size() + " diagnostics (" + errors + " errors, "
                    + warnings + " warnings)");
        } catch (Exception error) {
            log("Diagnostics publish failed: " + DevelopaaClient.errorMessage(error));
        }
    }

    private void publishGit(long generation) {
        DevelopaaClient current = client;
        String workspaceId = registeredWorkspaceId;
        WorkspaceContext workspace = currentWorkspace;
        Config snapshot = configSupplier.get();
        if (!isCurrent(generation)
                || current == null
                || !current.isConnected()
                || workspaceId == null
                || workspace == null
                || !snapshot.captureGit()) {
            return;
        }
        GitStatus gitStatus = GitCollector.collect(workspace.root());
        Map<String, Object> params = new LinkedHashMap<>();
        params.put("workspaceId", workspaceId);
        params.put("status", gitStatus.toMap());
        try {
            current.requestSync("git/publish", params);
            log(gitStatus.isRepository()
                    ? "Published git status for "
                            + (gitStatus.branch() == null ? "detached HEAD" : gitStatus.branch())
                    : "Published non-repository git status");
        } catch (Exception error) {
            log("Git publish failed: " + DevelopaaClient.errorMessage(error));
        }
    }

    private void publishActivity(long generation) {
        DevelopaaClient current = client;
        String workspaceId = registeredWorkspaceId;
        WorkspaceContext workspace = currentWorkspace;
        Config snapshot = configSupplier.get();
        if (!isCurrent(generation)
                || current == null
                || !current.isConnected()
                || workspaceId == null
                || workspace == null
                || !snapshot.captureActivity()) {
            return;
        }
        ActivityState activity = activityProvider.collect(workspace.root());
        Map<String, Object> params = new LinkedHashMap<>();
        params.put("workspaceId", workspaceId);
        params.put("activity", (activity == null ? ActivityState.empty() : activity).toMap());
        current.notify("activity/publish", params);
        log("Published activity metadata"
                + (activity != null && activity.activeFile() != null
                        ? " for " + activity.activeFile()
                        : ""));
    }

    private boolean isCurrent(long generation) {
        synchronized (lock) {
            return started && !disposed && generation == serviceGeneration;
        }
    }

    private void enqueue(java.util.function.LongConsumer task) {
        long generation;
        synchronized (lock) {
            if (!started || disposed) {
                return;
            }
            generation = serviceGeneration;
            syncQueue.add(new QueuedTask(generation, () -> task.accept(generation)));
            if (syncRunning) {
                return;
            }
            syncRunning = true;
        }
        try {
            syncExecutor.execute(this::drainQueue);
        } catch (RejectedExecutionException ignored) {
            synchronized (lock) {
                syncRunning = false;
            }
        }
    }

    private void drainQueue() {
        while (true) {
            QueuedTask task;
            synchronized (lock) {
                task = syncQueue.poll();
                if (task == null) {
                    syncRunning = false;
                    return;
                }
                if (disposed || !started || task.generation != serviceGeneration) {
                    continue;
                }
            }
            try {
                task.runnable.run();
            } catch (Throwable error) {
                log("Sync failed: " + DevelopaaClient.errorMessage(error));
            }
        }
    }

    private void scheduleDebounced(
            DebounceSlot slot, long delayMs, java.util.function.LongConsumer action) {
        long generation;
        synchronized (lock) {
            if (!started || disposed) {
                return;
            }
            generation = serviceGeneration;
            if (slot.future != null) {
                slot.future.cancel(false);
                slot.future = null;
            }
            try {
                slot.future = debounceScheduler.schedule(() -> {
                    synchronized (lock) {
                        if (generation != serviceGeneration || !started || disposed) {
                            return;
                        }
                    }
                    enqueue(action);
                }, Math.max(0, delayMs), TimeUnit.MILLISECONDS);
            } catch (RejectedExecutionException ignored) {
                slot.future = null;
            }
        }
    }

    private void clearDebounceLocked() {
        for (DebounceSlot slot : List.of(diagnosticsDebounce, gitDebounce, activityDebounce)) {
            if (slot.future != null) {
                slot.future.cancel(false);
                slot.future = null;
            }
        }
    }

    private void clearQueueLocked() {
        syncQueue.clear();
    }

    private void setLocalStatus(String state, String detail, String endpoint) {
        DevelopaaClient current;
        synchronized (lock) {
            if (client != null && ConnectionStatus.DISABLED.equals(state)) {
                current = client;
                String endpointValue = endpoint != null ? endpoint : status.endpoint();
                status = new ConnectionStatus(state, detail, endpointValue, null, null);
                return;
            }
            status = new ConnectionStatus(state, detail, endpoint, null, null);
        }
    }

    private void log(String line) {
        String entry = "[" + LocalTime.now().format(DateTimeFormatter.ofPattern("HH:mm:ss")) + "] "
                + (line == null ? "" : line);
        synchronized (lock) {
            logLines.addLast(entry);
            while (logLines.size() > MAX_LOG_LINES) {
                logLines.removeFirst();
            }
        }
    }

    private String runtimeFileDisplay(Config snapshot) {
        if (snapshot.runtimeFile() != null && !snapshot.runtimeFile().isEmpty()) {
            return WorkspaceContext.displayPath(snapshot.runtimeFile());
        }
        return WorkspaceContext.displayPath(RuntimeDiscovery.defaultRuntimeFile());
    }
}
