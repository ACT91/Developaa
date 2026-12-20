package dev.developaa.connector;

import java.util.ArrayList;
import java.util.Collection;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * Minimal dependency-free JSON parser and writer for the connector wire
 * protocol. Objects are represented as {@link LinkedHashMap}, arrays as
 * {@link ArrayList}, numbers as {@link Long} or {@link Double}. This keeps the
 * extension package free of third-party runtime dependencies.
 */
public final class Json {
    private Json() {}

    public static Object parse(String text) {
        if (text == null) {
            throw new IllegalArgumentException("JSON input is null");
        }
        Parser parser = new Parser(text);
        Object value = parser.parseValue();
        parser.skipWhitespace();
        if (!parser.atEnd()) {
            throw new IllegalArgumentException("Unexpected trailing JSON content");
        }
        return value;
    }

    @SuppressWarnings("unchecked")
    public static Map<String, Object> parseObject(String text) {
        Object value = parse(text);
        if (!(value instanceof Map<?, ?> map)) {
            throw new IllegalArgumentException("Expected a JSON object");
        }
        return (Map<String, Object>) map;
    }

    public static String stringify(Object value) {
        StringBuilder builder = new StringBuilder();
        writeValue(builder, value);
        return builder.toString();
    }

    private static void writeValue(StringBuilder builder, Object value) {
        if (value == null) {
            builder.append("null");
        } else if (value instanceof String string) {
            writeString(builder, string);
        } else if (value instanceof Boolean bool) {
            builder.append(bool ? "true" : "false");
        } else if (value instanceof Number number) {
            writeNumber(builder, number);
        } else if (value instanceof Map<?, ?> map) {
            builder.append('{');
            boolean first = true;
            for (Map.Entry<?, ?> entry : map.entrySet()) {
                if (!first) {
                    builder.append(',');
                }
                first = false;
                writeString(builder, String.valueOf(entry.getKey()));
                builder.append(':');
                writeValue(builder, entry.getValue());
            }
            builder.append('}');
        } else if (value instanceof Collection<?> collection) {
            builder.append('[');
            boolean first = true;
            for (Object item : collection) {
                if (!first) {
                    builder.append(',');
                }
                first = false;
                writeValue(builder, item);
            }
            builder.append(']');
        } else {
            throw new IllegalArgumentException(
                    "Unsupported JSON value type: " + value.getClass().getName());
        }
    }

    private static void writeNumber(StringBuilder builder, Number number) {
        if (number instanceof Double || number instanceof Float) {
            double parsed = number.doubleValue();
            if (!Double.isFinite(parsed)) {
                builder.append("null");
                return;
            }
        }
        builder.append(number);
    }

    private static void writeString(StringBuilder builder, String value) {
        builder.append('"');
        for (int index = 0; index < value.length(); index++) {
            char ch = value.charAt(index);
            switch (ch) {
                case '"' -> builder.append("\\\"");
                case '\\' -> builder.append("\\\\");
                case '\b' -> builder.append("\\b");
                case '\f' -> builder.append("\\f");
                case '\n' -> builder.append("\\n");
                case '\r' -> builder.append("\\r");
                case '\t' -> builder.append("\\t");
                default -> {
                    if (ch < 0x20) {
                        builder.append(String.format("\\u%04x", (int) ch));
                    } else {
                        builder.append(ch);
                    }
                }
            }
        }
        builder.append('"');
    }

    public static Map<String, Object> object(Object... keyValues) {
        Map<String, Object> result = new LinkedHashMap<>();
        for (int index = 0; index + 1 < keyValues.length; index += 2) {
            result.put(String.valueOf(keyValues[index]), keyValues[index + 1]);
        }
        return result;
    }

    public static List<Object> array(Object... items) {
        List<Object> result = new ArrayList<>();
        for (Object item : items) {
            result.add(item);
        }
        return result;
    }

    public static String string(Map<String, Object> map, String key) {
        if (map == null) {
            return null;
        }
        Object value = map.get(key);
        return value instanceof String string ? string : null;
    }

    public static boolean bool(Map<String, Object> map, String key) {
        if (map == null) {
            return false;
        }
        return map.get(key) instanceof Boolean value && value;
    }

    public static Map<String, Object> map(Map<String, Object> map, String key) {
        if (map == null) {
            return null;
        }
        Object value = map.get(key);
        if (value instanceof Map<?, ?> raw) {
            @SuppressWarnings("unchecked")
            Map<String, Object> typed = (Map<String, Object>) raw;
            return typed;
        }
        return null;
    }

    public static List<?> list(Map<String, Object> map, String key) {
        if (map == null) {
            return null;
        }
        Object value = map.get(key);
        return value instanceof List<?> list ? list : null;
    }

    public static Number number(Map<String, Object> map, String key) {
        if (map == null) {
            return null;
        }
        Object value = map.get(key);
        if (value instanceof Number number) {
            return number;
        }
        return null;
    }

    public static int integer(Map<String, Object> map, String key, int fallback) {
        Number number = number(map, key);
        return number == null ? fallback : number.intValue();
    }

    public static Long longValue(Map<String, Object> map, String key) {
        Number number = number(map, key);
        if (number == null) {
            return null;
        }
        double value = number.doubleValue();
        if (!Double.isFinite(value)) {
            return null;
        }
        return number.longValue();
    }

    public static Double doubleValue(Map<String, Object> map, String key) {
        Number number = number(map, key);
        if (number == null) {
            return null;
        }
        double value = number.doubleValue();
        return Double.isFinite(value) ? value : null;
    }

    private static final class Parser {
        private final String text;
        private int index;

        Parser(String text) {
            this.text = text;
        }

        boolean atEnd() {
            return index >= text.length();
        }

        void skipWhitespace() {
            while (index < text.length()) {
                char ch = text.charAt(index);
                if (ch == ' ' || ch == '\t' || ch == '\n' || ch == '\r') {
                    index++;
                } else {
                    break;
                }
            }
        }

        Object parseValue() {
            skipWhitespace();
            if (atEnd()) {
                throw error("Unexpected end of JSON");
            }
            char ch = text.charAt(index);
            return switch (ch) {
                case '{' -> parseObject();
                case '[' -> parseArray();
                case '"' -> parseString();
                case 't' -> parseLiteral("true", Boolean.TRUE);
                case 'f' -> parseLiteral("false", Boolean.FALSE);
                case 'n' -> parseLiteral("null", null);
                default -> {
                    if (ch == '-' || (ch >= '0' && ch <= '9')) {
                        yield parseNumber();
                    }
                    throw error("Unexpected JSON token");
                }
            };
        }

        private Map<String, Object> parseObject() {
            expect('{');
            Map<String, Object> result = new LinkedHashMap<>();
            skipWhitespace();
            if (peek('}')) {
                index++;
                return result;
            }
            while (true) {
                skipWhitespace();
                if (!peek('"')) {
                    throw error("Expected a JSON object key");
                }
                String key = parseString();
                skipWhitespace();
                expect(':');
                Object value = parseValue();
                result.put(key, value);
                skipWhitespace();
                if (peek(',')) {
                    index++;
                    continue;
                }
                expect('}');
                return result;
            }
        }

        private List<Object> parseArray() {
            expect('[');
            List<Object> result = new ArrayList<>();
            skipWhitespace();
            if (peek(']')) {
                index++;
                return result;
            }
            while (true) {
                result.add(parseValue());
                skipWhitespace();
                if (peek(',')) {
                    index++;
                    continue;
                }
                expect(']');
                return result;
            }
        }

        private String parseString() {
            expect('"');
            StringBuilder builder = new StringBuilder();
            while (index < text.length()) {
                char ch = text.charAt(index++);
                if (ch == '"') {
                    return builder.toString();
                }
                if (ch == '\\') {
                    if (index >= text.length()) {
                        throw error("Unterminated JSON escape");
                    }
                    char escaped = text.charAt(index++);
                    switch (escaped) {
                        case '"' -> builder.append('"');
                        case '\\' -> builder.append('\\');
                        case '/' -> builder.append('/');
                        case 'b' -> builder.append('\b');
                        case 'f' -> builder.append('\f');
                        case 'n' -> builder.append('\n');
                        case 'r' -> builder.append('\r');
                        case 't' -> builder.append('\t');
                        case 'u' -> {
                            if (index + 4 > text.length()) {
                                throw error("Incomplete unicode escape");
                            }
                            String hex = text.substring(index, index + 4);
                            index += 4;
                            try {
                                builder.append((char) Integer.parseInt(hex, 16));
                            } catch (NumberFormatException exception) {
                                throw error("Invalid unicode escape");
                            }
                        }
                        default -> throw error("Invalid JSON escape");
                    }
                } else if (ch < 0x20) {
                    throw error("Unescaped control character in JSON string");
                } else {
                    builder.append(ch);
                }
            }
            throw error("Unterminated JSON string");
        }

        private Object parseNumber() {
            int start = index;
            if (peek('-')) {
                index++;
            }
            if (index >= text.length()) {
                throw error("Invalid JSON number");
            }
            if (peek('0')) {
                index++;
                if (index < text.length() && Character.isDigit(text.charAt(index))) {
                    throw error("Leading zero in JSON number");
                }
            } else {
                int digits = 0;
                while (index < text.length() && Character.isDigit(text.charAt(index))) {
                    index++;
                    digits++;
                }
                if (digits == 0) {
                    throw error("Invalid JSON number");
                }
            }
            boolean floating = false;
            if (peek('.')) {
                floating = true;
                index++;
                int digits = 0;
                while (index < text.length() && Character.isDigit(text.charAt(index))) {
                    index++;
                    digits++;
                }
                if (digits == 0) {
                    throw error("Invalid JSON fraction");
                }
            }
            if (peek('e') || peek('E')) {
                floating = true;
                index++;
                if (peek('+') || peek('-')) {
                    index++;
                }
                int digits = 0;
                while (index < text.length() && Character.isDigit(text.charAt(index))) {
                    index++;
                    digits++;
                }
                if (digits == 0) {
                    throw error("Invalid JSON exponent");
                }
            }
            String token = text.substring(start, index);
            try {
                if (!floating) {
                    return Long.parseLong(token);
                }
                return Double.parseDouble(token);
            } catch (NumberFormatException exception) {
                try {
                    return Double.parseDouble(token);
                } catch (NumberFormatException ignored) {
                    throw error("Invalid JSON number");
                }
            }
        }

        private Object parseLiteral(String literal, Object value) {
            if (!text.startsWith(literal, index)) {
                throw error("Invalid JSON literal");
            }
            index += literal.length();
            return value;
        }

        private boolean peek(char expected) {
            return index < text.length() && text.charAt(index) == expected;
        }

        private void expect(char expected) {
            if (!peek(expected)) {
                throw error("Expected '" + expected + "'");
            }
            index++;
        }

        private IllegalArgumentException error(String message) {
            return new IllegalArgumentException(message + " at offset " + index);
        }
    }
}
