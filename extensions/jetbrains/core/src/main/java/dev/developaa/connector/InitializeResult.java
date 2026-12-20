package dev.developaa.connector;

import java.util.List;

public record InitializeResult(
        String protocolVersion,
        String serverVersion,
        String connectionId,
        Capabilities capabilities) {

    public record RateLimit(long burst, long requestsPerSecond) {}

    public record Capabilities(
            boolean diagnostics,
            boolean git,
            boolean activity,
            boolean analysis,
            boolean liveUpdates,
            List<String> supportedMethods,
            RateLimit rateLimit) {
        public Capabilities {
            supportedMethods = supportedMethods == null ? List.of() : List.copyOf(supportedMethods);
        }
    }
}
