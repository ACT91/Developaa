package dev.developaa.jetbrains;

import com.intellij.codeInsight.daemon.impl.HighlightInfo;
import com.intellij.lang.annotation.HighlightSeverity;
import com.intellij.openapi.Disposable;
import com.intellij.openapi.application.ApplicationInfo;
import com.intellij.openapi.application.ApplicationManager;
import com.intellij.openapi.components.Service;
import com.intellij.openapi.editor.Document;
import com.intellij.openapi.editor.Editor;
import com.intellij.openapi.editor.EditorFactory;
import com.intellij.openapi.editor.event.DocumentEvent;
import com.intellij.openapi.editor.event.DocumentListener;
import com.intellij.openapi.editor.impl.DocumentMarkupModel;
import com.intellij.openapi.editor.markup.MarkupModel;
import com.intellij.openapi.editor.markup.RangeHighlighter;
import com.intellij.openapi.fileEditor.FileDocumentManager;
import com.intellij.openapi.fileEditor.FileEditorManager;
import com.intellij.openapi.fileEditor.FileEditorManagerEvent;
import com.intellij.openapi.fileEditor.FileEditorManagerListener;
import com.intellij.openapi.project.Project;
import com.intellij.openapi.util.Computable;
import com.intellij.openapi.vfs.VirtualFile;
import com.intellij.util.messages.MessageBusConnection;
import dev.developaa.connector.ActivityState;
import dev.developaa.connector.ConnectorService;
import dev.developaa.connector.DiagnosticEntry;
import dev.developaa.connector.WorkspaceContext;
import java.time.Instant;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.atomic.AtomicReference;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

/**
 * Per-project connector service. It supplies metadata providers backed by the
 * IDE and delegates all protocol, lifecycle, and rate-limit behavior to the
 * shared {@link ConnectorService} core.
 *
 * <p>Only metadata leaves the IDE: workspace identity, normalized diagnostics,
 * fixed read-only git status, and the active file path plus language. Source
 * contents, diffs, terminal output, env files, clipboard contents, and
 * credentials are never read or sent by this service.
 */
@Service(Service.Level.PROJECT)
public final class DevelopaaProjectService implements Disposable {
    private final Project project;
    private final ConnectorService connector;
    private final MessageBusConnection busConnection;
    private final AtomicReference<ActivityState> lastActivity =
            new AtomicReference<>(ActivityState.empty());
    private final AtomicReference<String> activityRootKey = new AtomicReference<>();
    private final DocumentListener documentListener = new DocumentListener() {
        @Override
        public void documentChanged(@NotNull DocumentEvent event) {
            connector.scheduleDiagnostics();
        }
    };
    private volatile boolean disposed;

    public DevelopaaProjectService(Project project) {
        this.project = project;
        this.connector = new ConnectorService(
                () -> {
                    DevelopaaSettings settings = DevelopaaSettings.getInstance();
                    return settings == null
                            ? ConnectorService.Config.defaults()
                            : settings.toConfig();
                },
                this::currentWorkspace,
                this::collectDiagnostics,
                this::collectActivity,
                ideVersion());
        this.busConnection = project.getMessageBus().connect(this);
        this.busConnection.subscribe(
                FileEditorManagerListener.FILE_EDITOR_MANAGER,
                new FileEditorManagerListener() {
                    @Override
                    public void fileOpened(
                            @NotNull FileEditorManager source, @NotNull VirtualFile file) {
                        connector.scheduleGit();
                        updateActivity(file);
                    }

                    @Override
                    public void fileClosed(
                            @NotNull FileEditorManager source, @NotNull VirtualFile file) {
                        connector.scheduleGit();
                        updateActivity(activeFile());
                    }

                    @Override
                    public void selectionChanged(@NotNull FileEditorManagerEvent event) {
                        connector.scheduleGit();
                        updateActivity(event.getNewFile());
                    }
                });
        EditorFactory.getInstance().getEventMulticaster().addDocumentListener(documentListener, this);
    }

    public void start() {
        if (disposed) {
            return;
        }
        connector.start();
    }

    public void reconfigure() {
        if (disposed) {
            return;
        }
        connector.reconfigure();
    }

    public void reconnect() {
        if (disposed) {
            return;
        }
        connector.reconnect();
    }

    public void shutdown() {
        if (disposed) {
            return;
        }
        connector.stop();
    }

    public Map<String, Object> statusMap() {
        return connector.statusMap();
    }

    public String statusText() {
        return connector.statusText();
    }

    public List<String> logLines() {
        return connector.logLines();
    }

    @Override
    public void dispose() {
        if (disposed) {
            return;
        }
        disposed = true;
        busConnection.disconnect();
        EditorFactory.getInstance()
                .getEventMulticaster()
                .removeDocumentListener(documentListener);
        connector.close();
    }

    private static String ideVersion() {
        try {
            ApplicationInfo info = ApplicationInfo.getInstance();
            if (info != null && info.getBuild() != null) {
                return info.getBuild().asString();
            }
        } catch (RuntimeException ignored) {
            // Fall back to the connector version in non-IDE test contexts.
        }
        return ConnectorService.VERSION;
    }

    private @Nullable WorkspaceContext currentWorkspace() {
        String basePath = project.getBasePath();
        if (basePath == null || basePath.isEmpty()) {
            return null;
        }
        return WorkspaceContext.fromRoot(basePath);
    }

    private @Nullable VirtualFile activeFile() {
        if (project.isDisposed()) {
            return null;
        }
        Editor selected = FileEditorManager.getInstance(project).getSelectedTextEditor();
        if (selected == null) {
            return null;
        }
        return FileDocumentManager.getInstance().getFile(selected.getDocument());
    }

    private void updateActivity(@Nullable VirtualFile file) {
        if (disposed || project.isDisposed()) {
            return;
        }
        WorkspaceContext workspace = currentWorkspace();
        if (workspace == null || file == null || !file.isValid() || file.isDirectory()) {
            lastActivity.set(ActivityState.empty());
            activityRootKey.set(workspace == null ? null : WorkspaceContext.pathKey(workspace.root()));
            connector.scheduleActivity();
            return;
        }
        String relative = WorkspaceContext.relativePath(workspace.root(), file.getPath());
        if (relative == null) {
            lastActivity.set(ActivityState.empty());
        } else {
            String language = file.getFileType().getName().toLowerCase(Locale.ROOT);
            lastActivity.set(new ActivityState(relative, language, Instant.now().toString()));
        }
        activityRootKey.set(WorkspaceContext.pathKey(workspace.root()));
        connector.scheduleActivity();
    }

    private List<DiagnosticEntry> collectDiagnostics(String root, int maxDiagnostics) {
        if (project.isDisposed()) {
            return List.of();
        }
        return ApplicationManager.getApplication()
                .runReadAction(
                        (Computable<List<DiagnosticEntry>>)
                                () -> collectDiagnosticsInReadAction(root, maxDiagnostics));
    }

    private List<DiagnosticEntry> collectDiagnosticsInReadAction(
            String root, int maxDiagnostics) {
        if (project.isDisposed()) {
            return List.of();
        }
        FileEditorManager manager = FileEditorManager.getInstance(project);
        Set<String> seenPaths = new LinkedHashSet<>();
        List<DiagnosticEntry> entries = new ArrayList<>();
        for (VirtualFile file : manager.getOpenFiles()) {
            if (entries.size() >= maxDiagnostics) {
                break;
            }
            if (file == null || !file.isValid() || file.isDirectory()) {
                continue;
            }
            String relative = WorkspaceContext.relativePath(root, file.getPath());
            if (relative == null || !seenPaths.add(relative)) {
                continue;
            }
            Document document = FileDocumentManager.getInstance().getCachedDocument(file);
            if (document == null) {
                continue;
            }
            MarkupModel markup = DocumentMarkupModel.forDocument(document, project, false);
            if (markup == null) {
                continue;
            }
            for (RangeHighlighter highlighter : markup.getAllHighlighters()) {
                if (entries.size() >= maxDiagnostics) {
                    break;
                }
                if (highlighter == null || !highlighter.isValid()) {
                    continue;
                }
                DiagnosticEntry entry =
                        toDiagnostic(
                                relative,
                                document,
                                HighlightInfo.fromRangeHighlighter(highlighter));
                if (entry != null) {
                    entries.add(entry);
                }
            }
        }
        return entries;
    }

    private static @Nullable DiagnosticEntry toDiagnostic(
            String relativePath, Document document, HighlightInfo info) {
        if (info == null) {
            return null;
        }
        String description = info.getDescription();
        if (description == null || description.isBlank()) {
            return null;
        }
        HighlightSeverity severity = info.getSeverity();
        String mapped;
        if (HighlightSeverity.ERROR.equals(severity)) {
            mapped = "error";
        } else if (HighlightSeverity.WARNING.equals(severity)
                || HighlightSeverity.WEAK_WARNING.equals(severity)) {
            mapped = "warning";
        } else if (HighlightSeverity.INFORMATION.equals(severity)) {
            mapped = "information";
        } else {
            mapped = "hint";
        }
        int offset = Math.max(0, Math.min(document.getTextLength(), info.getActualStartOffset()));
        int line = document.getLineNumber(offset) + 1;
        int lineStart = document.getLineStartOffset(line - 1);
        int column = offset - lineStart + 1;
        String code = info.getInspectionToolId();
        return new DiagnosticEntry(
                relativePath,
                mapped,
                code == null || code.isBlank() ? null : code,
                "jetbrains",
                description,
                line,
                column);
    }

    private ActivityState collectActivity(String root) {
        String key = WorkspaceContext.pathKey(root);
        if (!key.equals(activityRootKey.get())) {
            return ActivityState.empty();
        }
        return lastActivity.get();
    }
}
