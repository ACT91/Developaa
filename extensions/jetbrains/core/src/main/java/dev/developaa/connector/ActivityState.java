package dev.developaa.connector;

import java.util.LinkedHashMap;
import java.util.Map;

public record ActivityState(String activeFile, String languageId, String updatedAt) {
    public ActivityState {
        updatedAt = updatedAt == null || updatedAt.isEmpty()
                ? java.time.Instant.now().toString()
                : updatedAt;
        activeFile = activeFile == null ? null : clamp(activeFile, 1_024);
        languageId = languageId == null || languageId.isEmpty() ? null : clamp(languageId, 100);
    }

    public static ActivityState empty() {
        return new ActivityState(null, null, java.time.Instant.now().toString());
    }

    public Map<String, Object> toMap() {
        Map<String, Object> map = new LinkedHashMap<>();
        if (activeFile != null) {
            map.put("activeFile", activeFile);
        }
        if (languageId != null) {
            map.put("languageId", languageId);
        }
        map.put("updatedAt", updatedAt);
        return map;
    }

    private static String clamp(String value, int limit) {
        return value.length() <= limit ? value : value.substring(0, limit);
    }
}
