package dev.developaa.jetbrains;

import com.intellij.openapi.project.Project;
import com.intellij.openapi.project.ProjectManagerListener;
import org.jetbrains.annotations.NotNull;

/** Ensures the connector releases its connection before a project closes. */
public final class DevelopaaProjectListener implements ProjectManagerListener {
    @Override
    public void projectClosing(@NotNull Project project) {
        DevelopaaProjectService service =
                project.getServiceIfCreated(DevelopaaProjectService.class);
        if (service != null) {
            service.shutdown();
        }
    }
}
