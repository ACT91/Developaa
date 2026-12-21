package dev.developaa.jetbrains;

import com.intellij.openapi.project.Project;
import com.intellij.openapi.startup.StartupActivity;
import org.jetbrains.annotations.NotNull;

/** Starts the connector service when a non-default project opens. */
public final class DevelopaaStartupActivity implements StartupActivity {
    @Override
    public void runActivity(@NotNull Project project) {
        if (project.isDisposed() || project.isDefault()) {
            return;
        }
        DevelopaaProjectService service =
                project.getService(DevelopaaProjectService.class);
        if (service != null) {
            service.start();
        }
    }
}
