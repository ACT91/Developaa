package dev.developaa.jetbrains;

import com.intellij.openapi.options.ConfigurationException;
import com.intellij.openapi.options.SearchableConfigurable;
import com.intellij.openapi.project.Project;
import com.intellij.openapi.project.ProjectManager;
import com.intellij.ui.components.JBCheckBox;
import com.intellij.ui.components.JBTextField;
import com.intellij.util.ui.FormBuilder;
import javax.swing.JComponent;
import javax.swing.JPanel;
import javax.swing.JSpinner;
import javax.swing.SpinnerNumberModel;
import org.jetbrains.annotations.Nls;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

/** Settings UI for the metadata-only connector. */
public final class DevelopaaConfigurable implements SearchableConfigurable {
    private JBCheckBox enabled;
    private JBCheckBox autoConnect;
    private JBTextField runtimeFile;
    private JBCheckBox captureDiagnostics;
    private JBCheckBox captureGit;
    private JBCheckBox captureActivity;
    private JSpinner maxDiagnostics;
    private JPanel panel;

    @Override
    public @NotNull String getId() {
        return "dev.developaa.settings";
    }

    @Override
    public @Nls String getDisplayName() {
        return "Developaa";
    }

    @Override
    public @Nullable JComponent createComponent() {
        if (panel == null) {
            enabled = new JBCheckBox("Enable Developaa connector");
            autoConnect = new JBCheckBox("Connect automatically when Developaa starts");
            runtimeFile = new JBTextField();
            runtimeFile.getEmptyText().setText("Use the platform default runtime.json");
            captureDiagnostics = new JBCheckBox("Publish diagnostics metadata");
            captureGit = new JBCheckBox("Publish read-only git status metadata");
            captureActivity = new JBCheckBox("Publish active file path and language");
            maxDiagnostics = new JSpinner(new SpinnerNumberModel(2_000, 100, 5_000, 100));
            panel = FormBuilder.createFormBuilder()
                    .addComponent(enabled)
                    .addComponent(autoConnect)
                    .addLabeledComponent("Runtime handshake file:", runtimeFile)
                    .addComponent(captureDiagnostics)
                    .addComponent(captureGit)
                    .addComponent(captureActivity)
                    .addLabeledComponent("Maximum diagnostics (100-5000):", maxDiagnostics)
                    .addComponentFillVertically(new JPanel(), 0)
                    .getPanel();
        }
        return panel;
    }

    @Override
    public boolean isModified() {
        DevelopaaSettings.State state = state();
        return state == null
                || enabled.isSelected() != state.enabled
                || autoConnect.isSelected() != state.autoConnect
                || !trimmed(runtimeFile.getText()).equals(trimmed(state.runtimeFile))
                || captureDiagnostics.isSelected() != state.captureDiagnostics
                || captureGit.isSelected() != state.captureGit
                || captureActivity.isSelected() != state.captureActivity
                || ((Number) maxDiagnostics.getValue()).intValue() != state.maxDiagnostics;
    }

    @Override
    public void apply() throws ConfigurationException {
        DevelopaaSettings settings = DevelopaaSettings.getInstance();
        settings.update(
                enabled.isSelected(),
                autoConnect.isSelected(),
                runtimeFile.getText(),
                captureDiagnostics.isSelected(),
                captureGit.isSelected(),
                captureActivity.isSelected(),
                ((Number) maxDiagnostics.getValue()).intValue());
        for (Project project : ProjectManager.getInstance().getOpenProjects()) {
            DevelopaaProjectService service =
                    project.getServiceIfCreated(DevelopaaProjectService.class);
            if (service != null) {
                service.reconfigure();
            }
        }
    }

    @Override
    public void reset() {
        DevelopaaSettings.State state = state();
        if (state == null) {
            return;
        }
        enabled.setSelected(state.enabled);
        autoConnect.setSelected(state.autoConnect);
        runtimeFile.setText(state.runtimeFile == null ? "" : state.runtimeFile);
        captureDiagnostics.setSelected(state.captureDiagnostics);
        captureGit.setSelected(state.captureGit);
        captureActivity.setSelected(state.captureActivity);
        maxDiagnostics.setValue(
                Math.min(5_000, Math.max(100, state.maxDiagnostics)));
    }

    @Override
    public void disposeUIResources() {
        panel = null;
        enabled = null;
        autoConnect = null;
        runtimeFile = null;
        captureDiagnostics = null;
        captureGit = null;
        captureActivity = null;
        maxDiagnostics = null;
    }

    private static DevelopaaSettings.State state() {
        DevelopaaSettings settings = DevelopaaSettings.getInstance();
        return settings == null ? null : settings.getState();
    }

    private static String trimmed(String value) {
        return value == null ? "" : value.trim();
    }
}
