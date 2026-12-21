package dev.developaa.connector;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

public record WorkspaceContext(
        String id,
        String root,
        String name,
        String language,
        String framework) {

    public static WorkspaceContext fromRoot(String path) {
        String root = displayPath(path);
        String name = Path.of(root).getFileName() == null
                ? root
                : Path.of(root).getFileName().toString();
        if (name == null || name.isEmpty()) {
            name = root;
        }
        DetectedMetadata metadata = detectMetadata(root);
        return new WorkspaceContext(
                workspaceIdFor(root), root, name, metadata.language(), metadata.framework());
    }

    public record DetectedMetadata(String language, String framework) {}

    public static String displayPath(String path) {
        if (path == null) {
            return "";
        }
        String value = path;
        if (isWindows()) {
            if (value.regionMatches(true, 0, "\\\\?\\UNC\\", 0, 8)) {
                value = "\\\\" + value.substring(8);
            } else if (value.startsWith("\\\\?\\")) {
                value = value.substring(4);
            }
            value = value.replace('/', '\\');
            while (value.length() > 3 && value.endsWith("\\")) {
                value = value.substring(0, value.length() - 1);
            }
        } else {
            while (value.length() > 1 && value.endsWith("/")) {
                value = value.substring(0, value.length() - 1);
            }
        }
        return value;
    }

    public static boolean isWindows() {
        return System.getProperty("os.name", "").toLowerCase(Locale.ROOT).contains("win");
    }

    public static String pathKey(String path) {
        String value = displayPath(path);
        return isWindows() ? value.toLowerCase(Locale.ROOT) : value;
    }

    public static String workspaceIdFor(String path) {
        try {
            MessageDigest digest = MessageDigest.getInstance("SHA-1");
            byte[] bytes = digest.digest(pathKey(path).getBytes(StandardCharsets.UTF_8));
            StringBuilder hex = new StringBuilder(bytes.length * 2);
            for (byte value : bytes) {
                hex.append(String.format("%02x", value & 0xff));
            }
            return "ws-" + hex.substring(0, 20);
        } catch (NoSuchAlgorithmException error) {
            throw new IllegalStateException("SHA-1 is unavailable", error);
        }
    }

    /** Workspace-relative path with forward slashes, or null when outside. */
    public static String relativePath(String root, String file) {
        if (root == null || file == null || root.isEmpty() || file.isEmpty()) {
            return null;
        }
        String rootNorm = displayPath(root).replace('\\', '/');
        String fileNorm = displayPath(file).replace('\\', '/');
        String rootCompare = isWindows() ? rootNorm.toLowerCase(Locale.ROOT) : rootNorm;
        String fileCompare = isWindows() ? fileNorm.toLowerCase(Locale.ROOT) : fileNorm;
        String prefix = rootCompare.endsWith("/") ? rootCompare : rootCompare + "/";
        if (!fileCompare.startsWith(prefix) || fileCompare.length() <= prefix.length()) {
            return null;
        }
        return fileNorm.substring(prefix.length());
    }

    public static boolean isInside(String root, String file) {
        return relativePath(root, file) != null;
    }

    public static DetectedMetadata detectMetadata(String root) {
        if (root == null || root.isEmpty()) {
            return new DetectedMetadata(null, null);
        }
        Path packageJson = Path.of(root, "package.json");
        if (isFile(packageJson)) {
            try {
                String raw = Files.readString(packageJson, StandardCharsets.UTF_8);
                if (raw.startsWith("\uFEFF")) {
                    raw = raw.substring(1);
                }
                Map<String, Object> manifest = Json.parseObject(raw);
                java.util.Set<String> dependencies = new java.util.HashSet<>();
                collectKeys(Json.map(manifest, "dependencies"), dependencies);
                collectKeys(Json.map(manifest, "devDependencies"), dependencies);
                String framework = null;
                if (dependencies.contains("next")) {
                    framework = "Next.js";
                } else if (dependencies.contains("nuxt")) {
                    framework = "Nuxt";
                } else if (dependencies.contains("svelte")) {
                    framework = "Svelte";
                } else if (dependencies.contains("vue")) {
                    framework = "Vue";
                } else if (dependencies.contains("@angular/core")) {
                    framework = "Angular";
                } else if (dependencies.contains("astro")) {
                    framework = "Astro";
                } else if (dependencies.contains("react-native")) {
                    framework = "React Native";
                } else if (dependencies.contains("electron")) {
                    framework = "Electron";
                } else if (dependencies.contains("react")) {
                    framework = "React";
                }
                boolean typescript = dependencies.contains("typescript")
                        || isFile(Path.of(root, "tsconfig.json"));
                return new DetectedMetadata(typescript ? "TypeScript" : "JavaScript", framework);
            } catch (IOException | RuntimeException ignored) {
                return new DetectedMetadata("JavaScript", null);
            }
        }
        if (isFile(Path.of(root, "Cargo.toml"))) {
            return new DetectedMetadata("Rust", null);
        }
        if (isFile(Path.of(root, "pyproject.toml"))
                || isFile(Path.of(root, "requirements.txt"))
                || isFile(Path.of(root, "Pipfile"))) {
            return new DetectedMetadata("Python", null);
        }
        if (isFile(Path.of(root, "go.mod"))) {
            return new DetectedMetadata("Go", null);
        }
        if (isFile(Path.of(root, "pom.xml"))) {
            return new DetectedMetadata("Java", "Maven");
        }
        if (isFile(Path.of(root, "build.gradle")) || isFile(Path.of(root, "build.gradle.kts"))) {
            boolean kotlin = isFile(Path.of(root, "build.gradle.kts"));
            return new DetectedMetadata(kotlin ? "Kotlin" : "Java", "Gradle");
        }
        if (isFile(Path.of(root, "composer.json"))) {
            return new DetectedMetadata("PHP", null);
        }
        if (isFile(Path.of(root, "Gemfile"))) {
            return new DetectedMetadata("Ruby", null);
        }
        return new DetectedMetadata(null, null);
    }

    private static void collectKeys(Map<String, Object> map, java.util.Set<String> keys) {
        if (map != null) {
            keys.addAll(map.keySet());
        }
    }

    private static boolean isFile(Path path) {
        try {
            return Files.isRegularFile(path);
        } catch (RuntimeException ignored) {
            return false;
        }
    }

    public Map<String, Object> toRegistrationParams(String ideName, String ideVersion) {
        Map<String, Object> params = new LinkedHashMap<>();
        params.put("workspaceId", id);
        params.put("path", root);
        Map<String, Object> ide = new LinkedHashMap<>();
        ide.put("name", ideName);
        ide.put("version", ideVersion);
        params.put("ide", ide);
        if (language != null) {
            params.put("language", language);
        }
        if (framework != null) {
            params.put("framework", framework);
        }
        return params;
    }

    public static List<String> markers() {
        return List.of(
                ".git",
                "package.json",
                "Cargo.toml",
                "pyproject.toml",
                "go.mod",
                "pom.xml",
                "build.gradle",
                "build.gradle.kts",
                "composer.json",
                "Gemfile");
    }

    public static boolean hasMarker(Path directory) {
        for (String marker : markers()) {
            try {
                if (Files.exists(directory.resolve(marker))) {
                    return true;
                }
            } catch (RuntimeException ignored) {
                // Ignore inaccessible marker paths.
            }
        }
        return false;
    }

    public static Path normalizeRoot(Path path) {
        try {
            return path.toAbsolutePath().normalize();
        } catch (RuntimeException ignored) {
            return path;
        }
    }

    public static Path ofPath(String value) {
        return Paths.get(value);
    }
}
