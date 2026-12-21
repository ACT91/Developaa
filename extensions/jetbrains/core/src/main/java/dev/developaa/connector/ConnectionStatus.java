package dev.developaa.connector;

public record ConnectionStatus(
        String state,
        String detail,
        String endpoint,
        String serverVersion,
        String protocolVersion) {
    public static final String DISABLED = "disabled";
    public static final String WAITING = "waiting";
    public static final String CONNECTING = "connecting";
    public static final String CONNECTED = "connected";
    public static final String ERROR = "error";
}
