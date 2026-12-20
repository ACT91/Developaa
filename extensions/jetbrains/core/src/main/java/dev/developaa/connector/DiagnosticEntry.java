package dev.developaa.connector;

import java.util.LinkedHashMap;
import java.util.Map;

public record DiagnosticEntry(
        String file,
        String severity,
        String code,
        String source,
        String message,
        int line,
        int column) {

    public DiagnosticEntry {
        file = clamp(file, 1_024);
        message = clamp(message == null ? "" : message.trim(), 2_000);
        code = code == null ? null : clamp(code, 200);
        source = source == null || source.isEmpty() ? null : clamp(source, 200);
        line = Math.max(1, line);
        column = Math.max(1, column);
        if (severity == null
                || (!severity.equals("error")
                        && !severity.equals("warning")
                        && !severity.equals("information")
                        && !severity.equals("hint"))) {
            severity = "hint";
        }
    }

    public Map<String, Object> toMap() {
        Map<String, Object> map = new LinkedHashMap<>();
        map.put("file", file);
        map.put("severity", severity);
        if (code != null) {
            map.put("code", code);
        }
        if (source != null) {
            map.put("source", source);
        }
        map.put("message", message);
        map.put("line", line);
        map.put("column", column);
        return map;
    }

    private static String clamp(String value, int limit) {
        if (value == null) {
            return "";
        }
        if (value.length() <= limit) {
            return value;
        }
        int cut = limit;
        if (cut > 0 && Character.isHighSurrogate(value.charAt(cut - 1))) {
            cut--;
        }
        return value.substring(0, cut);
    }
}
