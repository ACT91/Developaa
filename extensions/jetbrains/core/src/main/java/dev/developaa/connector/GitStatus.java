package dev.developaa.connector;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

public record GitStatus(
        boolean isRepository,
        String branch,
        String upstream,
        int ahead,
        int behind,
        int staged,
        int modified,
        int untracked,
        int deleted,
        int renamed,
        List<String> changedFiles,
        String collectedAt) {

    public GitStatus {
        changedFiles = changedFiles == null ? List.of() : List.copyOf(changedFiles);
        collectedAt = collectedAt == null || collectedAt.isEmpty()
                ? java.time.Instant.now().toString()
                : collectedAt;
    }

    public static GitStatus empty(String collectedAt) {
        return new GitStatus(false, null, null, 0, 0, 0, 0, 0, 0, 0, List.of(), collectedAt);
    }

    public Map<String, Object> toMap() {
        Map<String, Object> map = new LinkedHashMap<>();
        map.put("isRepository", isRepository);
        if (branch != null) {
            map.put("branch", branch);
        }
        if (upstream != null) {
            map.put("upstream", upstream);
        }
        map.put("ahead", ahead);
        map.put("behind", behind);
        map.put("staged", staged);
        map.put("modified", modified);
        map.put("untracked", untracked);
        map.put("deleted", deleted);
        map.put("renamed", renamed);
        map.put("changedFiles", new ArrayList<>(changedFiles));
        map.put("collectedAt", collectedAt);
        return map;
    }
}
