package dev.developaa.connector;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** Structured JSON-RPC error returned by the Developaa engine. */
public class RpcException extends Exception {
    private final int code;
    private final String rpcMessage;
    private final Map<String, Object> data;
    private final String kind;
    private final boolean retryable;
    private final Long retryAfterMs;

    public RpcException(int code, String rpcMessage, Map<String, Object> data) {
        super(rpcMessage + " (" + code + ")");
        this.code = code;
        this.rpcMessage = rpcMessage == null ? "RPC error" : rpcMessage;
        this.data = data == null ? Map.of() : Collections.unmodifiableMap(new LinkedHashMap<>(data));
        this.kind = Json.string(this.data, "kind");
        this.retryable = Json.bool(this.data, "retryable");
        this.retryAfterMs = Json.longValue(this.data, "retryAfterMs");
    }

    @SuppressWarnings("unchecked")
    static RpcException fromPayload(Map<String, Object> payload) {
        if (payload == null) {
            return new RpcException(-32603, "Malformed RPC error", Map.of());
        }
        int code = Json.integer(payload, "code", -32603);
        String message = Json.string(payload, "message");
        Object rawData = payload.get("data");
        Map<String, Object> data = null;
        if (rawData instanceof Map<?, ?> map) {
            data = (Map<String, Object>) map;
        }
        return new RpcException(code, message == null ? "RPC error" : message, data);
    }

    public int code() {
        return code;
    }

    public String rpcMessage() {
        return rpcMessage;
    }

    public Map<String, Object> data() {
        return data;
    }

    public String kind() {
        return kind;
    }

    public boolean retryable() {
        return retryable;
    }

    public Long retryAfterMs() {
        return retryAfterMs;
    }

    public List<String> supportedVersions() {
        Object raw = data.get("supportedVersions");
        List<String> versions = new ArrayList<>();
        if (raw instanceof List<?> list) {
            for (Object item : list) {
                if (item instanceof String string) {
                    versions.add(string);
                }
            }
        }
        return versions;
    }
}
