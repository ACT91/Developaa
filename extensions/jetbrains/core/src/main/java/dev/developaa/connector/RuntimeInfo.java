package dev.developaa.connector;

public record RuntimeInfo(
        String endpoint,
        String token,
        Object pid,
        String protocolVersion,
        String serverVersion,
        String startedAt) {
    @Override
    public String toString() {
        // Never expose the runtime token through accidental string formatting.
        return "RuntimeInfo[endpoint=" + endpoint + ", protocolVersion=" + protocolVersion + "]";
    }
}
