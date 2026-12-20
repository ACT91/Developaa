package dev.developaa.connector;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.time.Instant;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.TimeUnit;

/**
 * Runs one fixed, read-only Git metadata query without a shell:
 * {@code git --no-optional-locks -C <root> status --porcelain=v2 --branch
 * --untracked-files=normal}. No source contents, diffs, or ref mutations are
 * collected. Output is bounded and the process has a hard timeout.
 */
public final class GitCollector {
    public static final int MAX_CHANGED_FILES = 200;
    public static final int MAX_OUTPUT_BYTES = 4 * 1024 * 1024;
    public static final long TIMEOUT_MS = 8_000;

    private GitCollector() {}

    public static GitStatus collect(String root) {
        String collectedAt = Instant.now().toString();
        if (root == null || root.isEmpty()) {
            return GitStatus.empty(collectedAt);
        }
        Process process = null;
        try {
            ProcessBuilder builder = new ProcessBuilder(
                    "git",
                    "--no-optional-locks",
                    "-C",
                    root,
                    "status",
                    "--porcelain=v2",
                    "--branch",
                    "--untracked-files=normal");
            builder.redirectInput(ProcessBuilder.Redirect.from(nullDevice()));
            process = builder.start();

            final Process running = process;
            ByteArrayOutputStream stdout = new ByteArrayOutputStream();
            ByteArrayOutputStream stderr = new ByteArrayOutputStream();
            Thread stdoutReader = readerThread(
                    running.getInputStream(), stdout, MAX_OUTPUT_BYTES, "developaa-git-stdout");
            Thread stderrReader = readerThread(
                    running.getErrorStream(), stderr, 64 * 1024, "developaa-git-stderr");
            if (!process.waitFor(TIMEOUT_MS, TimeUnit.MILLISECONDS)) {
                process.destroyForcibly();
                process.waitFor(500, TimeUnit.MILLISECONDS);
                stdoutReader.join(500);
                stderrReader.join(500);
                return GitStatus.empty(Instant.now().toString());
            }
            stdoutReader.join(1_000);
            stderrReader.join(1_000);
            byte[] out = stdout.toByteArray();
            String err = new String(stderr.toByteArray(), StandardCharsets.UTF_8);
            int exitCode = process.exitValue();
            String finishedAt = Instant.now().toString();
            if ((exitCode == 0 || !err.contains("not a git repository")) && out.length > 0) {
                return parse(new String(out, StandardCharsets.UTF_8), finishedAt);
            }
            return GitStatus.empty(finishedAt);
        } catch (IOException | RuntimeException error) {
            return GitStatus.empty(Instant.now().toString());
        } catch (InterruptedException error) {
            Thread.currentThread().interrupt();
            if (process != null) {
                process.destroyForcibly();
            }
            return GitStatus.empty(Instant.now().toString());
        } finally {
            if (process != null && process.isAlive()) {
                process.destroyForcibly();
            }
        }
    }

    private static java.io.File nullDevice() {
        return new java.io.File(WorkspaceContext.isWindows() ? "NUL" : "/dev/null");
    }

    private static Thread readerThread(
            InputStream input, ByteArrayOutputStream target, int maxBytes, String name) {
        Thread thread = new Thread(() -> {
            byte[] buffer = new byte[8192];
            int stored = 0;
            try (InputStream stream = input) {
                while (true) {
                    int read = stream.read(buffer);
                    if (read < 0) {
                        break;
                    }
                    if (read == 0) {
                        continue;
                    }
                    int remaining = maxBytes - stored;
                    if (remaining > 0) {
                        int keep = Math.min(read, remaining);
                        synchronized (target) {
                            target.write(buffer, 0, keep);
                        }
                        stored += keep;
                    }
                    // Keep draining after the cap so the child cannot block on a full pipe.
                }
            } catch (IOException ignored) {
                // The process may exit or be destroyed while the stream is read.
            }
        }, name);
        thread.setDaemon(true);
        thread.start();
        return thread;
    }

    public static GitStatus parse(String output, String collectedAt) {
        boolean repository = true;
        String branch = null;
        String upstream = null;
        int ahead = 0;
        int behind = 0;
        int stagedCount = 0;
        int modified = 0;
        int untracked = 0;
        int deleted = 0;
        int renamed = 0;
        Set<String> changed = new LinkedHashSet<>();

        String[] lines = (output == null ? "" : output).split("\\r?\\n", -1);
        for (String line : lines) {
            if (line.startsWith("# branch.head ")) {
                String value = line.substring("# branch.head ".length());
                if (!value.equals("(detached)")) {
                    branch = value;
                }
                continue;
            }
            if (line.startsWith("# branch.upstream ")) {
                String value = line.substring("# branch.upstream ".length());
                if (!value.equals("(gone)")) {
                    upstream = value;
                }
                continue;
            }
            if (line.startsWith("# branch.ab ")) {
                String[] parts = line.substring("# branch.ab ".length()).trim().split("\\s+");
                for (String part : parts) {
                    if (part.startsWith("+")) {
                        ahead = parseInt(part.substring(1));
                    } else if (part.startsWith("-")) {
                        behind = parseInt(part.substring(1));
                    }
                }
                continue;
            }
            if (line.startsWith("#")) {
                continue;
            }
            if (line.startsWith("? ")) {
                untracked++;
                changed.add(line.substring(2));
                continue;
            }
            if (line.startsWith("! ") || line.isEmpty()) {
                continue;
            }
            String[] fields = line.split(" ", -1);
            String kind = fields[0];
            String xy = fields.length > 1 ? fields[1] : "..";
            char staged = xy.isEmpty() ? '.' : xy.charAt(0);
            char unstaged = xy.length() > 1 ? xy.charAt(1) : '.';
            if (staged != '.') {
                stagedCount++;
                if (staged == 'R') {
                    renamed++;
                }
            }
            if (unstaged == 'M' || unstaged == 'T') {
                modified++;
            } else if (unstaged == 'D') {
                deleted++;
            } else if (unstaged == 'R') {
                renamed++;
            }
            if (kind.equals("u")) {
                modified++;
            }
            String path = changedPath(kind, fields, line);
            if (path != null && !path.isEmpty()) {
                changed.add(path);
            }
        }

        List<String> changedFiles = new ArrayList<>();
        for (String path : changed) {
            if (changedFiles.size() >= MAX_CHANGED_FILES) {
                break;
            }
            changedFiles.add(path);
        }
        return new GitStatus(
                repository,
                branch,
                upstream,
                ahead,
                behind,
                stagedCount,
                modified,
                untracked,
                deleted,
                renamed,
                changedFiles,
                collectedAt == null || collectedAt.isEmpty()
                        ? Instant.now().toString()
                        : collectedAt);
    }

    private static String changedPath(String kind, String[] fields, String line) {
        String value;
        switch (kind) {
            case "1" -> value = join(fields, 8, fields.length);
            case "2" -> {
                value = join(fields, 9, fields.length);
                int tab = value.indexOf('\t');
                if (tab >= 0) {
                    value = value.substring(0, tab);
                }
            }
            case "u" -> value = join(fields, 10, fields.length);
            default -> value = line.length() > 2 ? line.substring(2).trim() : "";
        }
        return value == null ? null : value.trim();
    }

    private static String join(String[] fields, int start, int end) {
        if (start >= end || start >= fields.length) {
            return "";
        }
        StringBuilder builder = new StringBuilder();
        for (int index = start; index < end && index < fields.length; index++) {
            if (index > start) {
                builder.append(' ');
            }
            builder.append(fields[index]);
        }
        return builder.toString();
    }

    private static int parseInt(String value) {
        try {
            return Integer.parseInt(value.trim());
        } catch (NumberFormatException ignored) {
            return 0;
        }
    }
}
