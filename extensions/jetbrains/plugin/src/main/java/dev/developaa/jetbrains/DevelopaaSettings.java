package dev.developaa.jetbrains;

import com.intellij.openapi.application.ApplicationManager;
import com.intellij.openapi.components.PersistentStateComponent;
import com.intellij.openapi.components.Service;
import com.intellij.openapi.components.State;
import com.intellij.openapi.components.Storage;
import dev.developaa.connector.ConnectorService;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

/**
 * Local plugin settings stored in the IDE configuration directory. No runtime
 * token or workspace data is persisted here.
 */
@Service(Service.Level.APP)
@State(name = "DevelopaaSettings", storages = @Storage("developaa.xml"))
public final class DevelopaaSettings
        implements PersistentStateComponent<DevelopaaSettings.State> {

    public static final class State {
        public boolean enabled = true;
        public boolean autoConnect = true;
        public String runtimeFile = "";
        public boolean captureDiagnostics = true;
        public boolean captureGit = true;
        public boolean captureActivity = true;
        public int maxDiagnostics = 2_000;
    }

    private volatile State state = new State();

    public static DevelopaaSettings getInstance() {
        return ApplicationManager.getApplication().getService(DevelopaaSettings.class);
    }

    @Override
    public @Nullable State getState() {
        return state;
    }

    @Override
    public void loadState(@NotNull State state) {
        this.state = state;
    }

    public ConnectorService.Config toConfig() {
        State snapshot = state;
        return new ConnectorService.Config(
                snapshot.enabled,
                snapshot.autoConnect,
                snapshot.runtimeFile == null ? "" : snapshot.runtimeFile.trim(),
                snapshot.captureDiagnostics,
                snapshot.captureGit,
                snapshot.captureActivity,
                snapshot.maxDiagnostics,
                700,
                1_500,
                350);
    }

    public void update(
            boolean enabled,
            boolean autoConnect,
            String runtimeFile,
            boolean captureDiagnostics,
            boolean captureGit,
            boolean captureActivity,
            int maxDiagnostics) {
        State next = new State();
        next.enabled = enabled;
        next.autoConnect = autoConnect;
        next.runtimeFile = runtimeFile == null ? "" : runtimeFile.trim();
        next.captureDiagnostics = captureDiagnostics;
        next.captureGit = captureGit;
        next.captureActivity = captureActivity;
        next.maxDiagnostics = Math.min(5_000, Math.max(100, maxDiagnostics));
        this.state = next;
    }
}
