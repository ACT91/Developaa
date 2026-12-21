package dev.developaa.connector;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionException;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.function.Consumer;
import java.util.function.Supplier;

/**
 * Metadata-only local IPC client for Developaa protocol 1.0. It mirrors the
 * reference VS Code connector behavior: handshake validation, capability
 * checks, structured errors, bounded rate-limit retries, frame limits,
 * heartbeat, reconnect backoff, and clean deactivation.
 */
public final class DevelopaaClient implements AutoCloseable {
    public static final String PROTOCOL_VERSION = "1.0";
    public static final List<String> SUPPORTED_PROTOCOL_VERSIONS = List.of("1.0");
    public static final int MAX_FRAME_BYTES = 8 * 1024 * 1024;
    public static final int MAX_RATE_LIMIT_RETRIES = 2;
    public static final long MIN_RETRY_AFTER_MS = 10;
    public static final long MAX_RETRY_AFTER_MS = 5_000;

    private static final List<String> REQUIRED_SERVER_METHODS = List.of(
            "workspace/register",
            "workspace/unregister",
            "diagnostics/publish",
            "git/publish",
            "activity/publish");

    public static final class Options {
        private Supplier<String> runtimeFile = RuntimeDiscovery::defaultRuntimeFile;
        private long handshakeTimeoutMs = 8_000;
        private long requestTimeoutMs = 8_000;
        private long pingIntervalMs = 30_000;
        private long pingTimeoutMs = 5_000;
        private long retryBaseMs = 2_000;
        private long retryMaxMs = 10_000;

        public Options runtimeFile(Supplier<String> value) {
            this.runtimeFile = value;
            return this;
        }

        public Options runtimeFile(String value) {
            this.runtimeFile = () -> value;
            return this;
        }

        public Options handshakeTimeoutMs(long value) {
            this.handshakeTimeoutMs = value;
            return this;
        }

        public Options requestTimeoutMs(long value) {
            this.requestTimeoutMs = value;
            return this;
        }

        public Options pingIntervalMs(long value) {
            this.pingIntervalMs = value;
            return this;
        }

        public Options pingTimeoutMs(long value) {
            this.pingTimeoutMs = value;
            return this;
        }

        public Options retryBaseMs(long value) {
            this.retryBaseMs = value;
            return this;
        }

        public Options retryMaxMs(long value) {
            this.retryMaxMs = value;
            return this;
        }

        public Options copy() {
            Options copy = new Options();
            copy.runtimeFile = this.runtimeFile;
            copy.handshakeTimeoutMs = this.handshakeTimeoutMs;
            copy.requestTimeoutMs = this.requestTimeoutMs;
            copy.pingIntervalMs = this.pingIntervalMs;
            copy.pingTimeoutMs = this.pingTimeoutMs;
            copy.retryBaseMs = this.retryBaseMs;
            copy.retryMaxMs = this.retryMaxMs;
            return copy;
        }
    }

    private static final class Pending {
        final String method;
        final CompletableFuture<Object> future;
        final boolean handshake;
        volatile ScheduledFuture<?> timeout;
        volatile boolean done;

        Pending(String method, CompletableFuture<Object> future, boolean handshake) {
            this.method = method;
            this.future = future;
            this.handshake = handshake;
        }
    }

    private final Consumer<String> log;
    private final Consumer<ConnectionStatus> onStatus;
    private final Options options;
    private final ScheduledExecutorService scheduler;
    private final ExecutorService connectExecutor;
    private final Object lock = new Object();
    private final Map<Long, Pending> pending = new HashMap<>();

    private volatile boolean stopped = true;
    private LocalTransport transport;
    private RuntimeInfo runtime;
    private InitializeResult initialized;
    private boolean connecting;
    private boolean connected;
    private long generation;
    private long nextId = 1;
    private long retryDelayMs;
    private ScheduledFuture<?> retryTimer;
    private ScheduledFuture<?> pingTimer;
    private volatile ConnectionStatus lastStatus =
            new ConnectionStatus(ConnectionStatus.DISABLED, "Not started", null, null, null);

    public DevelopaaClient(Consumer<String> log, Consumer<ConnectionStatus> onStatus, Options options) {
        this.log = log == null ? line -> {} : log;
        this.onStatus = onStatus == null ? status -> {} : onStatus;
        this.options = options == null ? new Options() : options;
        AtomicInteger schedulerCounter = new AtomicInteger();
        this.scheduler = Executors.newSingleThreadScheduledExecutor(runnable -> {
            Thread thread = new Thread(
                    runnable, "developaa-connector-scheduler-" + schedulerCounter.incrementAndGet());
            thread.setDaemon(true);
            return thread;
        });
        this.connectExecutor = Executors.newSingleThreadExecutor(runnable -> {
            Thread thread = new Thread(runnable, "developaa-connector-connect");
            thread.setDaemon(true);
            return thread;
        });
        this.retryDelayMs = this.options.retryBaseMs;
    }

    public DevelopaaClient(Consumer<String> log, Consumer<ConnectionStatus> onStatus) {
        this(log, onStatus, new Options());
    }

    public boolean isConnected() {
        synchronized (lock) {
            return isConnectedLocked();
        }
    }

    private boolean isConnectedLocked() {
        return connected && transport != null && initialized != null && !stopped;
    }

    public ConnectionStatus status() {
        return lastStatus;
    }

    public String endpoint() {
        synchronized (lock) {
            return runtime == null ? null : runtime.endpoint();
        }
    }

    public String runtimeFilePath() {
        return options.runtimeFile.get();
    }

    public String connectedServerVersion() {
        synchronized (lock) {
            if (initialized != null) {
                return initialized.serverVersion();
            }
            return runtime == null ? null : runtime.serverVersion();
        }
    }

    public String negotiatedProtocol() {
        synchronized (lock) {
            return initialized == null ? null : initialized.protocolVersion();
        }
    }

    public String connectionId() {
        synchronized (lock) {
            return initialized == null ? null : initialized.connectionId();
        }
    }

    public InitializeResult.Capabilities serverCapabilities() {
        synchronized (lock) {
            return initialized == null ? null : initialized.capabilities();
        }
    }

    public void start() {
        boolean shouldConnect;
        synchronized (lock) {
            if (!stopped) {
                return;
            }
            stopped = false;
            retryDelayMs = options.retryBaseMs;
            shouldConnect = true;
        }
        if (shouldConnect) {
            connect();
        }
    }

    public void stop() {
        LocalTransport current;
        synchronized (lock) {
            stopped = true;
            generation++;
            clearRetryLocked();
            clearPingLocked();
            current = transport;
            transport = null;
            connected = false;
            connecting = false;
            initialized = null;
        }
        closeQuietly(current);
        rejectPending(new IOException("Developaa connection stopped"));
        emitStatus(ConnectionStatus.DISABLED, "Disconnected", null, null, null);
    }

    public void reconnect() {
        LocalTransport current;
        synchronized (lock) {
            stopped = false;
            generation++;
            retryDelayMs = options.retryBaseMs;
            clearRetryLocked();
            clearPingLocked();
            current = transport;
            transport = null;
            connected = false;
            connecting = false;
            initialized = null;
        }
        closeQuietly(current);
        rejectPending(new IOException("Developaa reconnect requested"));
        connect();
    }

    @Override
    public void close() {
        stop();
        scheduler.shutdownNow();
        connectExecutor.shutdownNow();
    }

    public CompletableFuture<Object> request(String method, Object params) {
        return requestWithRetry(method, params, options.requestTimeoutMs, 0);
    }

    public Object requestSync(String method, Object params) throws Exception {
        try {
            return request(method, params).get();
        } catch (ExecutionException exception) {
            throw unwrapCauseException(exception.getCause());
        }
    }

    private static Exception unwrapCauseException(Throwable error) {
        Throwable current = unwrap(error);
        if (current instanceof Exception exception) {
            return exception;
        }
        return new IOException(errorMessage(current));
    }

    public void notify(String method, Object params) {
        LocalTransport current;
        synchronized (lock) {
            if (!isConnectedLocked()) {
                return;
            }
            try {
                assertMethodSupportedLocked(method);
            } catch (RuntimeException error) {
                log(errorMessage(error));
                return;
            }
            current = transport;
        }
        Map<String, Object> message = new LinkedHashMap<>();
        message.put("jsonrpc", "2.0");
        message.put("method", method);
        message.put("params", params == null ? new LinkedHashMap<>() : params);
        writeFrame(current, message);
    }

    private CompletableFuture<Object> requestWithRetry(
            String method, Object params, long timeoutMs, int attempt) {
        return sendRequest(method, params, timeoutMs).exceptionallyCompose(error -> {
            Throwable cause = unwrap(error);
            if (attempt < MAX_RATE_LIMIT_RETRIES
                    && cause instanceof RpcException rpc
                    && "rate_limited".equals(rpc.kind())
                    && rpc.retryable()
                    && !stopped) {
                long retryAfterMs = rpc.retryAfterMs() == null
                        ? MIN_RETRY_AFTER_MS * 10
                        : rpc.retryAfterMs();
                long delayMs = Math.min(
                        Math.max(retryAfterMs, MIN_RETRY_AFTER_MS), MAX_RETRY_AFTER_MS);
                log("Rate limited on " + method + "; retrying in " + delayMs + " ms (retry "
                        + (attempt + 1) + "/" + MAX_RATE_LIMIT_RETRIES + ")");
                CompletableFuture<Object> delayed = new CompletableFuture<>();
                try {
                    scheduler.schedule(() -> {
                        if (stopped) {
                            delayed.completeExceptionally(new IOException("Developaa connection stopped"));
                        } else if (!isConnected()) {
                            delayed.completeExceptionally(new IOException("Not connected to Developaa"));
                        } else {
                            requestWithRetry(method, params, timeoutMs, attempt + 1)
                                    .whenComplete((value, retryError) -> {
                                        if (retryError != null) {
                                            delayed.completeExceptionally(unwrap(retryError));
                                        } else {
                                            delayed.complete(value);
                                        }
                                    });
                        }
                    }, delayMs, TimeUnit.MILLISECONDS);
                } catch (RejectedExecutionException rejected) {
                    delayed.completeExceptionally(new IOException("Developaa connection stopped"));
                }
                return delayed;
            }
            return CompletableFuture.failedFuture(cause);
        });
    }

    private CompletableFuture<Object> sendRequest(String method, Object params, long timeoutMs) {
        LocalTransport current;
        long id;
        synchronized (lock) {
            if (!isConnectedLocked()) {
                return CompletableFuture.failedFuture(new IOException("Not connected to Developaa"));
            }
            try {
                assertMethodSupportedLocked(method);
            } catch (RuntimeException error) {
                return CompletableFuture.failedFuture(error);
            }
            current = transport;
            id = nextId++;
        }

        Map<String, Object> message = new LinkedHashMap<>();
        message.put("jsonrpc", "2.0");
        message.put("id", id);
        message.put("method", method);
        message.put("params", params == null ? new LinkedHashMap<>() : params);

        Pending entry = new Pending(method, new CompletableFuture<>(), false);
        synchronized (lock) {
            if (transport != current || !connected || initialized == null || stopped) {
                return CompletableFuture.failedFuture(new IOException("Not connected to Developaa"));
            }
            pending.put(id, entry);
        }

        if (!writeFrame(current, message)) {
            boolean removed;
            synchronized (lock) {
                removed = pending.remove(id) == entry;
            }
            if (removed) {
                entry.future.completeExceptionally(new IOException("Developaa connection is not writable"));
            }
            return entry.future;
        }

        try {
            entry.timeout = scheduler.schedule(
                    () -> onRequestTimeout(id, entry), timeoutMs, TimeUnit.MILLISECONDS);
            if (entry.done) {
                entry.timeout.cancel(false);
            }
        } catch (RejectedExecutionException rejected) {
            onRequestTimeout(id, entry);
        }
        return entry.future;
    }

    private void onRequestTimeout(long id, Pending entry) {
        boolean removed;
        synchronized (lock) {
            removed = pending.remove(id) == entry;
        }
        if (!removed) {
            return;
        }
        entry.done = true;
        entry.future.completeExceptionally(
                new IOException("Developaa request timed out: " + entry.method));
    }

    private void assertMethodSupportedLocked(String method) {
        if ("initialize".equals(method)) {
            return;
        }
        List<String> supported = initialized == null
                ? List.of()
                : initialized.capabilities().supportedMethods();
        if (!supported.isEmpty() && !supported.contains(method)) {
            throw new IllegalStateException("Connected engine does not support method: " + method);
        }
    }

    private void connect() {
        synchronized (lock) {
            if (stopped || connecting || transport != null) {
                return;
            }
        }

        RuntimeInfo discovered = RuntimeDiscovery.read(runtimeFilePath());
        if (discovered == null) {
            emitStatus(
                    ConnectionStatus.WAITING,
                    "Waiting for Developaa Desktop to start",
                    null,
                    null,
                    null);
            scheduleRetry(options.retryBaseMs);
            return;
        }

        long attempt;
        synchronized (lock) {
            if (stopped || connecting || transport != null) {
                return;
            }
            connecting = true;
            runtime = discovered;
            attempt = generation;
        }
        emitStatus(ConnectionStatus.CONNECTING, "Connecting...", discovered.endpoint(), null, null);

        try {
            connectExecutor.execute(() -> openConnection(discovered, attempt));
        } catch (RejectedExecutionException rejected) {
            synchronized (lock) {
                if (attempt == generation) {
                    connecting = false;
                }
            }
        }
    }

    private void openConnection(RuntimeInfo discovered, long attempt) {
        LocalTransport candidate;
        try {
            candidate = LocalTransport.open(discovered.endpoint());
        } catch (IOException | RuntimeException error) {
            boolean current;
            synchronized (lock) {
                current = !stopped && attempt == generation && connecting;
                if (current) {
                    connecting = false;
                }
            }
            if (!current) {
                return;
            }
            log("Connection error: " + errorMessage(error));
            emitStatus(
                    ConnectionStatus.WAITING,
                    "Waiting for Developaa Desktop",
                    discovered.endpoint(),
                    null,
                    null);
            scheduleRetryAndBackoff();
            return;
        }

        boolean accepted;
        synchronized (lock) {
            accepted = !stopped && attempt == generation && connecting && transport == null;
            if (accepted) {
                transport = candidate;
                connecting = false;
                connected = false;
                initialized = null;
            }
        }
        if (!accepted) {
            closeQuietly(candidate);
            return;
        }

        log("Connected to " + discovered.endpoint());
        Thread reader = new Thread(() -> readLoop(candidate), "developaa-connector-reader");
        reader.setDaemon(true);
        reader.start();
        sendInitialize(candidate, discovered);
    }

    private void sendInitialize(LocalTransport current, RuntimeInfo discovered) {
        long id;
        synchronized (lock) {
            if (transport != current || stopped) {
                return;
            }
            id = nextId++;
        }
        Map<String, Object> params = new LinkedHashMap<>();
        params.put("token", discovered.token());
        params.put("protocolVersion", PROTOCOL_VERSION);
        params.put("supportedProtocolVersions", SUPPORTED_PROTOCOL_VERSIONS);
        Map<String, Object> client = new LinkedHashMap<>();
        client.put("name", "JetBrains");
        client.put("version", "0.1.0");
        client.put("kind", "ide");
        params.put("client", client);

        Map<String, Object> message = new LinkedHashMap<>();
        message.put("jsonrpc", "2.0");
        message.put("id", id);
        message.put("method", "initialize");
        message.put("params", params);

        Pending entry = new Pending("initialize", new CompletableFuture<>(), true);
        synchronized (lock) {
            if (transport != current || stopped || initialized != null) {
                return;
            }
            pending.put(id, entry);
        }
        try {
            entry.timeout = scheduler.schedule(() -> {
                boolean removed;
                synchronized (lock) {
                    removed = pending.remove(id) == entry;
                }
                if (!removed) {
                    return;
                }
                entry.done = true;
                log("Developaa handshake timed out");
                failHandshake(current, "Handshake timed out");
            }, options.handshakeTimeoutMs, TimeUnit.MILLISECONDS);
            if (entry.done) {
                entry.timeout.cancel(false);
            }
        } catch (RejectedExecutionException rejected) {
            failHandshake(current, "Handshake timed out");
            return;
        }

        if (!writeFrame(current, message)) {
            boolean removed;
            synchronized (lock) {
                removed = pending.remove(id) == entry;
            }
            if (removed) {
                entry.done = true;
                failHandshake(current, "Handshake could not be sent");
            }
        }
    }

    private void finishHandshake(LocalTransport current, InitializeResult result) {
        String endpoint;
        synchronized (lock) {
            if (transport != current || stopped || connected) {
                return;
            }
            initialized = result;
            connected = true;
            connecting = false;
            retryDelayMs = options.retryBaseMs;
            endpoint = runtime == null ? null : runtime.endpoint();
        }
        log("Handshake complete (protocol " + result.protocolVersion()
                + ", server " + result.serverVersion()
                + ", " + describeCapabilities(result.capabilities()) + ")");
        emitStatus(
                ConnectionStatus.CONNECTED,
                "Connected",
                endpoint,
                result.serverVersion(),
                result.protocolVersion());
        startPing(current);
    }

    private void failHandshake(LocalTransport current, String detail) {
        String endpoint;
        synchronized (lock) {
            if (transport != current) {
                return;
            }
            transport = null;
            connected = false;
            connecting = false;
            initialized = null;
            clearPingLocked();
            endpoint = runtime == null ? null : runtime.endpoint();
        }
        closeQuietly(current);
        rejectPending(new IOException(detail));
        log(detail);
        if (stopped) {
            return;
        }
        emitStatus(ConnectionStatus.ERROR, detail, endpoint, null, null);
        scheduleRetryAndBackoff();
    }

    private void handleSocketClosed(LocalTransport current) {
        boolean wasConnected;
        String endpoint;
        synchronized (lock) {
            if (transport != current) {
                return;
            }
            wasConnected = connected;
            transport = null;
            connected = false;
            connecting = false;
            initialized = null;
            clearPingLocked();
            endpoint = runtime == null ? null : runtime.endpoint();
        }
        closeQuietly(current);
        rejectPending(new IOException("Developaa connection closed"));
        if (stopped) {
            return;
        }
        emitStatus(
                ConnectionStatus.WAITING,
                wasConnected
                        ? "Disconnected from Developaa Desktop"
                        : "Waiting for Developaa Desktop",
                endpoint,
                null,
                null);
        scheduleRetryAndBackoff();
    }

    private void abortConnection(LocalTransport current, String detail) {
        String endpoint;
        synchronized (lock) {
            if (transport != current) {
                return;
            }
            transport = null;
            connected = false;
            connecting = false;
            initialized = null;
            clearPingLocked();
            endpoint = runtime == null ? null : runtime.endpoint();
        }
        closeQuietly(current);
        rejectPending(new IOException(detail));
        if (stopped) {
            return;
        }
        emitStatus(ConnectionStatus.WAITING, detail, endpoint, null, null);
        scheduleRetryAndBackoff();
    }

    private void readLoop(LocalTransport current) {
        InputStream input;
        try {
            input = current.input();
        } catch (IOException | RuntimeException error) {
            handleSocketClosed(current);
            return;
        }
        byte[] chunk = new byte[8192];
        byte[] frame = new byte[8192];
        int frameLength = 0;
        try {
            while (true) {
                int read = input.read(chunk);
                if (read < 0) {
                    break;
                }
                if (read == 0) {
                    continue;
                }
                for (int index = 0; index < read; index++) {
                    byte value = chunk[index];
                    if (value == '\n') {
                        if (frameLength > 0) {
                            byte[] line = Arrays.copyOf(frame, frameLength);
                            frameLength = 0;
                            processFrame(current, line);
                            synchronized (lock) {
                                if (transport != current) {
                                    return;
                                }
                            }
                        }
                    } else {
                        if (frameLength >= MAX_FRAME_BYTES) {
                            log("Dropping connection: unterminated server frame exceeded the 8 MiB limit");
                            abortConnection(current, "Server frame exceeded the frame limit; reconnecting");
                            return;
                        }
                        if (frameLength == frame.length) {
                            int next = Math.min(Math.max(frame.length * 2, 8192), MAX_FRAME_BYTES);
                            frame = Arrays.copyOf(frame, next);
                        }
                        frame[frameLength++] = value;
                    }
                }
            }
        } catch (IOException error) {
            synchronized (lock) {
                if (transport == current) {
                    log("Connection error: " + errorMessage(error));
                }
            }
        }
        handleSocketClosed(current);
    }

    private void processFrame(LocalTransport current, byte[] line) {
        String text = new String(line, StandardCharsets.UTF_8);
        if (text.trim().isEmpty()) {
            return;
        }
        Object parsed;
        try {
            parsed = Json.parse(text);
        } catch (RuntimeException error) {
            log("Ignoring malformed server frame: " + errorMessage(error));
            return;
        }
        if (!(parsed instanceof Map<?, ?> rawMap)) {
            log("Ignoring non-object server frame");
            return;
        }
        @SuppressWarnings("unchecked")
        Map<String, Object> message = (Map<String, Object>) rawMap;
        Object rawId = message.get("id");
        if (rawId != null) {
            Long id = rawId instanceof Number number ? number.longValue() : null;
            if (id != null) {
                handleResponse(current, id, message);
            }
            return;
        }

        Object rawError = message.get("error");
        if (rawError instanceof Map<?, ?> errorMapRaw) {
            @SuppressWarnings("unchecked")
            Map<String, Object> errorMap = (Map<String, Object>) errorMapRaw;
            RpcException error = RpcException.fromPayload(errorMap);
            log("Server returned an error without a request id: " + error.rpcMessage()
                    + " (" + error.code() + ")");
            return;
        }

        String method = Json.string(message, "method");
        if ("project/updated".equals(method)) {
            log("Desktop updated project analysis");
        } else if ("projects/changed".equals(method)) {
            log("Desktop project list changed");
        } else {
            log("Ignoring unknown server notification: " + method);
        }
    }

    private void handleResponse(LocalTransport current, long id, Map<String, Object> message) {
        Pending entry;
        synchronized (lock) {
            if (transport != current) {
                return;
            }
            entry = pending.remove(id);
        }
        if (entry == null) {
            return;
        }
        entry.done = true;
        if (entry.timeout != null) {
            entry.timeout.cancel(false);
        }
        Object rawError = message.get("error");
        if (rawError instanceof Map<?, ?> errorMapRaw) {
            @SuppressWarnings("unchecked")
            Map<String, Object> errorMap = (Map<String, Object>) errorMapRaw;
            RpcException error = RpcException.fromPayload(errorMap);
            if (entry.handshake) {
                failHandshake(current, describeRpcError("Handshake rejected", error));
            } else {
                entry.future.completeExceptionally(error);
            }
            return;
        }
        if (entry.handshake) {
            try {
                InitializeResult result = parseInitializeResult(message.get("result"));
                entry.future.complete(result);
                finishHandshake(current, result);
            } catch (RuntimeException error) {
                entry.future.completeExceptionally(error);
                failHandshake(current, "Engine handshake rejected: " + errorMessage(error));
            }
            return;
        }
        entry.future.complete(message.get("result"));
    }

    private InitializeResult parseInitializeResult(Object raw) {
        if (!(raw instanceof Map<?, ?> rawMap)) {
            throw new IllegalArgumentException("initialize result was not an object");
        }
        @SuppressWarnings("unchecked")
        Map<String, Object> value = (Map<String, Object>) rawMap;
        String protocolVersion = Json.string(value, "protocolVersion");
        if (protocolVersion == null || !SUPPORTED_PROTOCOL_VERSIONS.contains(protocolVersion)) {
            throw new IllegalArgumentException(
                    "Incompatible engine protocol version " + String.valueOf(protocolVersion)
                            + "; connector supports " + String.join(", ", SUPPORTED_PROTOCOL_VERSIONS));
        }
        String serverVersion = Json.string(value, "serverVersion");
        if (serverVersion == null || serverVersion.isEmpty()) {
            throw new IllegalArgumentException("initialize result is missing serverVersion");
        }
        String connectionId = Json.string(value, "connectionId");
        if (connectionId == null || connectionId.isEmpty()) {
            throw new IllegalArgumentException("initialize result is missing connectionId");
        }
        Map<String, Object> rawCapabilities = Json.map(value, "capabilities");
        if (rawCapabilities == null) {
            throw new IllegalArgumentException("initialize result is missing capabilities");
        }
        boolean diagnostics = Json.bool(rawCapabilities, "diagnostics");
        boolean git = Json.bool(rawCapabilities, "git");
        boolean activity = Json.bool(rawCapabilities, "activity");
        boolean analysis = Json.bool(rawCapabilities, "analysis");
        boolean liveUpdates = Json.bool(rawCapabilities, "liveUpdates");
        List<String> supportedMethods = new ArrayList<>();
        List<?> rawMethods = Json.list(rawCapabilities, "supportedMethods");
        if (rawMethods != null) {
            for (Object item : rawMethods) {
                if (item instanceof String string) {
                    supportedMethods.add(string);
                }
            }
        }
        InitializeResult.RateLimit rateLimit = null;
        Map<String, Object> rawRateLimit = Json.map(rawCapabilities, "rateLimit");
        if (rawRateLimit != null) {
            Number burst = Json.number(rawRateLimit, "burst");
            Number requestsPerSecond = Json.number(rawRateLimit, "requestsPerSecond");
            if (burst != null && requestsPerSecond != null) {
                rateLimit = new InitializeResult.RateLimit(
                        burst.longValue(), requestsPerSecond.longValue());
            }
        }
        if (!supportedMethods.isEmpty()) {
            List<String> missingMethods = new ArrayList<>();
            for (String required : REQUIRED_SERVER_METHODS) {
                if (!supportedMethods.contains(required)) {
                    missingMethods.add(required);
                }
            }
            if (!missingMethods.isEmpty()) {
                throw new IllegalArgumentException(
                        "Engine does not support required connector method(s): "
                                + String.join(", ", missingMethods));
            }
        }
        List<String> missingCapabilities = new ArrayList<>();
        if (!diagnostics) {
            missingCapabilities.add("diagnostics");
        }
        if (!git) {
            missingCapabilities.add("git");
        }
        if (!activity) {
            missingCapabilities.add("activity");
        }
        if (!missingCapabilities.isEmpty()) {
            throw new IllegalArgumentException(
                    "Engine does not advertise required capabilities: "
                            + String.join(", ", missingCapabilities));
        }
        return new InitializeResult(
                protocolVersion,
                serverVersion,
                connectionId,
                new InitializeResult.Capabilities(
                        diagnostics,
                        git,
                        activity,
                        analysis,
                        liveUpdates,
                        supportedMethods,
                        rateLimit));
    }

    private void startPing(LocalTransport current) {
        synchronized (lock) {
            clearPingLocked();
            if (stopped || transport != current) {
                return;
            }
            try {
                pingTimer = scheduler.scheduleAtFixedRate(
                        () -> ping(current),
                        options.pingIntervalMs,
                        options.pingIntervalMs,
                        TimeUnit.MILLISECONDS);
            } catch (RejectedExecutionException ignored) {
                pingTimer = null;
            }
        }
    }

    private void ping(LocalTransport current) {
        synchronized (lock) {
            if (!isConnectedLocked() || transport != current) {
                return;
            }
        }
        requestWithRetry("ping", new LinkedHashMap<>(), options.pingTimeoutMs, 0)
                .whenComplete((value, error) -> {
                    if (error == null) {
                        return;
                    }
                    boolean stillCurrent;
                    synchronized (lock) {
                        stillCurrent = transport == current && connected && !stopped;
                    }
                    if (!stillCurrent) {
                        return;
                    }
                    Throwable cause = unwrap(error);
                    log("Heartbeat failed: " + errorMessage(cause));
                    abortConnection(current, "Heartbeat failed; reconnecting");
                });
    }

    private void clearPingLocked() {
        if (pingTimer != null) {
            pingTimer.cancel(false);
            pingTimer = null;
        }
    }

    private void scheduleRetry(long delayMs) {
        synchronized (lock) {
            if (stopped || retryTimer != null) {
                return;
            }
            try {
                retryTimer = scheduler.schedule(() -> {
                    synchronized (lock) {
                        retryTimer = null;
                    }
                    connect();
                }, Math.max(1, delayMs), TimeUnit.MILLISECONDS);
            } catch (RejectedExecutionException ignored) {
                retryTimer = null;
            }
        }
    }

    private void scheduleRetryAndBackoff() {
        long delay;
        synchronized (lock) {
            if (stopped) {
                return;
            }
            delay = retryDelayMs;
            retryDelayMs = Math.min(Math.max(1, retryDelayMs * 2), options.retryMaxMs);
        }
        scheduleRetry(delay);
    }

    private void clearRetryLocked() {
        if (retryTimer != null) {
            retryTimer.cancel(false);
            retryTimer = null;
        }
    }

    private boolean writeFrame(LocalTransport current, Object message) {
        byte[] frame;
        try {
            frame = (Json.stringify(message) + "\n").getBytes(StandardCharsets.UTF_8);
        } catch (RuntimeException error) {
            log("Dropping connection: could not encode outgoing frame");
            abortConnection(current, "Could not encode connector frame; reconnecting");
            return false;
        }
        if (frame.length > MAX_FRAME_BYTES) {
            log("Dropping connection: outgoing frame exceeds the 8 MiB limit");
            abortConnection(current, "Outgoing frame exceeded the frame limit; reconnecting");
            return false;
        }
        try {
            OutputStream output = current.output();
            synchronized (current) {
                output.write(frame);
                output.flush();
            }
            return true;
        } catch (IOException | RuntimeException error) {
            log("Connection error: " + errorMessage(error));
            abortConnection(current, "Connection write failed; reconnecting");
            return false;
        }
    }

    private void rejectPending(Throwable error) {
        List<Pending> entries;
        synchronized (lock) {
            entries = new ArrayList<>(pending.values());
            pending.clear();
        }
        for (Pending entry : entries) {
            entry.done = true;
            if (entry.timeout != null) {
                entry.timeout.cancel(false);
            }
            entry.future.completeExceptionally(error);
        }
    }

    private void emitStatus(
            String state,
            String detail,
            String endpoint,
            String serverVersion,
            String protocolVersion) {
        ConnectionStatus snapshot;
        synchronized (lock) {
            String resolvedEndpoint = endpoint != null
                    ? endpoint
                    : (runtime == null ? null : runtime.endpoint());
            String resolvedServerVersion = serverVersion != null
                    ? serverVersion
                    : (initialized != null
                            ? initialized.serverVersion()
                            : (runtime == null ? null : runtime.serverVersion()));
            String resolvedProtocolVersion = protocolVersion != null
                    ? protocolVersion
                    : (initialized != null ? initialized.protocolVersion() : null);
            snapshot = new ConnectionStatus(
                    state, detail, resolvedEndpoint, resolvedServerVersion, resolvedProtocolVersion);
            lastStatus = snapshot;
        }
        onStatus.accept(snapshot);
    }

    private void log(String line) {
        try {
            log.accept(line);
        } catch (RuntimeException ignored) {
            // Logging must never break the protocol loop.
        }
    }

    private static void closeQuietly(LocalTransport current) {
        if (current != null) {
            current.close();
        }
    }

    public static String describeCapabilities(InitializeResult.Capabilities capabilities) {
        List<String> features = new ArrayList<>();
        if (capabilities.diagnostics()) {
            features.add("diagnostics");
        }
        if (capabilities.git()) {
            features.add("git");
        }
        if (capabilities.activity()) {
            features.add("activity");
        }
        if (capabilities.analysis()) {
            features.add("analysis");
        }
        if (capabilities.liveUpdates()) {
            features.add("liveUpdates");
        }
        StringBuilder builder = new StringBuilder();
        builder.append(features.isEmpty() ? "no feature flags" : String.join(", ", features));
        builder.append("; ")
                .append(capabilities.supportedMethods().size())
                .append(" advertised methods");
        if (capabilities.rateLimit() != null) {
            builder.append("; rateLimit ")
                    .append(capabilities.rateLimit().requestsPerSecond())
                    .append("/s burst ")
                    .append(capabilities.rateLimit().burst());
        }
        return builder.toString();
    }

    public static String describeRpcError(String context, RpcException error) {
        if ("unsupported_version".equals(error.kind())) {
            List<String> supported = error.supportedVersions();
            String engineSupported = supported.isEmpty()
                    ? "none advertised"
                    : String.join(", ", supported);
            return context + ": incompatible protocol version (engine supports " + engineSupported
                    + "; connector supports " + String.join(", ", SUPPORTED_PROTOCOL_VERSIONS) + ")";
        }
        return context + ": " + error.getMessage();
    }

    public static Throwable unwrap(Throwable error) {
        Throwable current = error;
        while ((current instanceof CompletionException || current instanceof ExecutionException)
                && current.getCause() != null) {
            current = current.getCause();
        }
        return current;
    }

    public static String errorMessage(Throwable error) {
        if (error == null) {
            return "unknown error";
        }
        Throwable cause = unwrap(error);
        String message = cause.getMessage();
        if (message == null || message.isEmpty()) {
            return cause.getClass().getSimpleName();
        }
        return message;
    }
}
