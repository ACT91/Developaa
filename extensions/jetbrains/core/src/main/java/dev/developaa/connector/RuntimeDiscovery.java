package dev.developaa.connector;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.Map;

public final class RuntimeDiscovery {
    private RuntimeDiscovery() {}

    public static String defaultRuntimeFile() {
        String osName = System.getProperty("os.name", "");
        if (osName.toLowerCase(java.util.Locale.ROOT).contains("win")) {
            String localAppData = System.getenv("LOCALAPPDATA");
            if (localAppData != null && !localAppData.isEmpty()) {
                return Paths.get(localAppData, "Developaa", "runtime.json").toString();
            }
            String profile = System.getenv("USERPROFILE");
            if (profile != null && !profile.isEmpty()) {
                return Paths.get(profile, "AppData", "Local", "Developaa", "runtime.json").toString();
            }
            return Paths.get(System.getProperty("java.io.tmpdir"), "Developaa", "runtime.json").toString();
        }

        String runtimeDir = System.getenv("XDG_RUNTIME_DIR");
        if (runtimeDir != null && !runtimeDir.isEmpty()) {
            return Paths.get(runtimeDir, "developaa", "runtime.json").toString();
        }
        String dataDir = System.getenv("XDG_DATA_HOME");
        if (dataDir != null && !dataDir.isEmpty()) {
            return Paths.get(dataDir, "developaa", "runtime.json").toString();
        }
        String home = System.getenv("HOME");
        if (home != null && !home.isEmpty()) {
            return Paths.get(home, ".local", "share", "developaa", "runtime.json").toString();
        }
        return Paths.get(System.getProperty("java.io.tmpdir"), "Developaa", "runtime.json").toString();
    }

    public static RuntimeInfo read(String file) {
        if (file == null || file.isEmpty()) {
            return null;
        }
        try {
            String raw = Files.readString(Path.of(file), StandardCharsets.UTF_8);
            if (raw.startsWith("\uFEFF")) {
                raw = raw.substring(1);
            }
            Map<String, Object> parsed = Json.parseObject(raw);
            String endpoint = Json.string(parsed, "endpoint");
            String token = Json.string(parsed, "token");
            String protocolVersion = Json.string(parsed, "protocolVersion");
            if (endpoint == null || endpoint.isEmpty()
                    || token == null || token.isEmpty()
                    || protocolVersion == null) {
                return null;
            }
            return new RuntimeInfo(
                    endpoint,
                    token,
                    parsed.get("pid"),
                    protocolVersion,
                    Json.string(parsed, "serverVersion"),
                    Json.string(parsed, "startedAt"));
        } catch (IOException | RuntimeException ignored) {
            return null;
        }
    }
}
