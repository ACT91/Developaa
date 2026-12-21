package dev.developaa.jetbrains;

import com.intellij.openapi.actionSystem.AnAction;
import com.intellij.openapi.actionSystem.AnActionEvent;
import com.intellij.openapi.project.Project;
import com.intellij.openapi.ui.Messages;
import java.util.ArrayList;
import java.util.List;
import org.jetbrains.annotations.NotNull;

public final class ShowLogAction extends AnAction {
    @Override
    public void actionPerformed(@NotNull AnActionEvent event) {
        Project project = event.getProject();
        if (project == null || project.isDisposed()) {
            return;
        }
        DevelopaaProjectService service =
                project.getServiceIfCreated(DevelopaaProjectService.class);
        if (service == null) {
            return;
        }
        List<String> lines = new ArrayList<>(service.logLines());
        if (lines.isEmpty()) {
            lines.add("No Developaa log lines yet.");
        } else if (lines.size() > 100) {
            lines = new ArrayList<>(lines.subList(lines.size() - 100, lines.size()));
        }
        Messages.showInfoMessage(project, String.join("\n", lines), "Developaa Log");
    }

    @Override
    public void update(@NotNull AnActionEvent event) {
        event.getPresentation().setEnabled(event.getProject() != null);
    }
}
