import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

import {
  countDiagnosticCoverage,
  coverageLabel,
  coverageSentence,
  coverageState,
  dashboardDiagnosticsEmptyCopy,
  dashboardFindingsSummary,
  dashboardScanSummary,
  diagnosticsEmptyState,
  isCurrentCoverage,
  projectDiagnosticsEmptyState,
  projectHealthLabel,
} from "../apps/desktop/src/lib/coverage.ts";
import {
  bundledConnectorLabel,
  chooseConnectorEditor,
  connectorHeadline,
  coverageEditorLabel,
  coverageExtensionVersion,
  coverageNeedsReconnect,
  installActionLabel,
  installedConnectorCount,
  liveConnectionLabels,
} from "../apps/desktop/src/lib/connector.ts";

function project(overrides = {}) {
  return {
    id: "workspace",
    name: "workspace",
    rootPath: "D:\\workspace",
    language: "TypeScript",
    ide: { name: "VS Code", version: "1.0.0" },
    available: true,
    analysis: {
      totalDiagnostics: 0,
      errors: 0,
      warnings: 0,
      information: 0,
      hints: 0,
      affectedFiles: 0,
      topFiles: [],
      topRules: [],
      generatedAt: "2026-12-25T12:00:00Z",
    },
    diagnosticCoverage: { state: "not_collected" },
    lastSeenAt: "2026-12-25T12:00:00Z",
    updatedAt: "2026-12-25T12:00:00Z",
    ...overrides,
  };
}

function dashboard(projects, overrides = {}) {
  return {
    projects,
    totalProjects: projects.length,
    totalErrors: projects.reduce((sum, item) => sum + item.analysis.errors, 0),
    totalWarnings: projects.reduce(
      (sum, item) => sum + item.analysis.warnings,
      0
    ),
    diagnosticsCoveredProjects: projects.filter(
      (item) => item.analysis.healthScore !== undefined
    ).length,
    priorityIssues: [],
    generatedAt: "2026-12-25T12:00:00Z",
    ...overrides,
  };
}

test("uncollected workspace has no health score and says diagnostics were not collected", () => {
  const notCollected = project();
  assert.equal(coverageState(undefined), "not_collected");
  assert.equal(coverageState(notCollected.diagnosticCoverage), "not_collected");
  assert.equal(isCurrentCoverage("not_collected"), false);
  assert.equal(coverageLabel(notCollected.diagnosticCoverage), "Not collected");
  assert.equal(
    coverageSentence(notCollected.diagnosticCoverage),
    "No diagnostics collected"
  );
  assert.equal(projectHealthLabel(notCollected), "Not collected");

  const counts = countDiagnosticCoverage([notCollected]);
  assert.equal(counts.current, 0);
  assert.equal(counts.notCollected, 1);

  const copy = dashboardDiagnosticsEmptyCopy([notCollected]);
  assert.match(copy, /No diagnostics collected yet/);
  assert.doesNotMatch(copy.toLowerCase(), /clean/);
  assert.doesNotMatch(copy.toLowerCase(), /connected workspaces are clean/);

  const empty = diagnosticsEmptyState([notCollected]);
  assert.equal(empty.title, "No diagnostics collected");
  assert.doesNotMatch(empty.description.toLowerCase(), /clean/);

  const projectEmpty = projectDiagnosticsEmptyState(
    notCollected.diagnosticCoverage
  );
  assert.equal(projectEmpty.title, "Diagnostics not collected");
  assert.doesNotMatch(projectEmpty.description.toLowerCase(), /clean/);

  const scan = dashboardScanSummary(dashboard([notCollected]));
  assert.match(scan, /not collected/);
  assert.doesNotMatch(scan, /health/);

  const findings = dashboardFindingsSummary(dashboard([notCollected]));
  assert.match(findings, /No diagnostics collected yet/);
});

test("connected clean workspace gets a real 100 health score and current-diagnostics copy", () => {
  const connectedClean = project({
    diagnosticCoverage: {
      state: "connected",
      lastPublishedAt: "2026-12-25T12:00:00Z",
      source: "developaa-vscode",
    },
    analysis: {
      ...project().analysis,
      healthScore: 100,
    },
  });

  assert.equal(isCurrentCoverage("connected"), true);
  assert.equal(coverageLabel(connectedClean.diagnosticCoverage), "Connected");
  assert.equal(
    coverageSentence(connectedClean.diagnosticCoverage),
    "Connected via developaa-vscode"
  );
  assert.equal(projectHealthLabel(connectedClean), "100/100");

  const counts = countDiagnosticCoverage([connectedClean]);
  assert.equal(counts.current, 1);
  assert.equal(counts.connected, 1);

  const copy = dashboardDiagnosticsEmptyCopy([connectedClean]);
  assert.match(copy, /current diagnostics/);
  assert.match(copy, /no reported errors or warnings/);
  assert.doesNotMatch(copy.toLowerCase(), /not collected|stale/);

  const empty = diagnosticsEmptyState([connectedClean]);
  assert.equal(empty.title, "No diagnostics reported");
  assert.match(empty.description, /current diagnostics/);

  const projectEmpty = projectDiagnosticsEmptyState(
    connectedClean.diagnosticCoverage
  );
  assert.equal(projectEmpty.title, "No diagnostics reported");
  assert.match(projectEmpty.description, /current diagnostic source/);

  const summary = dashboard([connectedClean], { averageHealth: 100 });
  const scan = dashboardScanSummary(summary);
  assert.match(scan, /health 100/);
  assert.doesNotMatch(scan, /with current diagnostics/);

  const findings = dashboardFindingsSummary(summary);
  assert.match(findings, /0 actionable findings/);
});

test("stale workspace is visibly stale and has no health score", () => {
  const stale = project({
    diagnosticCoverage: {
      state: "stale",
      lastPublishedAt: "2026-12-25T11:00:00Z",
      source: "developaa-vscode",
    },
    analysis: {
      ...project().analysis,
      errors: 2,
      warnings: 1,
      totalDiagnostics: 3,
      healthScore: undefined,
    },
  });

  assert.equal(coverageState(stale.diagnosticCoverage), "stale");
  assert.equal(isCurrentCoverage("stale"), false);
  assert.equal(coverageLabel(stale.diagnosticCoverage), "Stale");
  assert.equal(
    coverageSentence(stale.diagnosticCoverage),
    "Stale diagnostics from developaa-vscode"
  );
  assert.equal(projectHealthLabel(stale), "Stale");

  const counts = countDiagnosticCoverage([stale]);
  assert.equal(counts.current, 0);
  assert.equal(counts.stale, 1);

  const copy = dashboardDiagnosticsEmptyCopy([stale]);
  assert.match(copy, /No current diagnostics/);
  assert.match(copy, /stale stored results/);
  assert.doesNotMatch(copy.toLowerCase(), /clean/);

  const empty = diagnosticsEmptyState([stale]);
  assert.equal(empty.title, "Diagnostics are stale");
  assert.match(empty.description, /stale stored results/);

  const projectEmpty = projectDiagnosticsEmptyState(
    stale.diagnosticCoverage
  );
  assert.equal(projectEmpty.title, "Diagnostics are stale");
  assert.match(projectEmpty.description, /Reconnect the editor/);

  const summary = dashboard([stale], { averageHealth: undefined });
  assert.equal(summary.diagnosticsCoveredProjects, 0);
  const scan = dashboardScanSummary(summary);
  assert.match(scan, /1 workspace · diagnostics stale/);
  assert.match(scan, /0\/1 with current diagnostics/);
  assert.doesNotMatch(scan, /health/);

  const findings = dashboardFindingsSummary(summary);
  assert.match(findings, /Stored diagnostics are stale/);
});

test("mixed coverage reports partial coverage without hiding unscored workspaces", () => {
  const connected = project({
    id: "connected",
    name: "connected",
    diagnosticCoverage: {
      state: "collected",
      lastPublishedAt: "2026-12-25T12:00:00Z",
      source: "core",
    },
    analysis: { ...project().analysis, healthScore: 96 },
  });
  const stale = project({
    id: "stale",
    name: "stale",
    diagnosticCoverage: { state: "stale" },
  });
  const projects = [connected, stale];

  assert.equal(projectHealthLabel(connected), "96/100");
  const counts = countDiagnosticCoverage(projects);
  assert.equal(counts.total, 2);
  assert.equal(counts.current, 1);
  assert.equal(counts.collected, 1);
  assert.equal(counts.stale, 1);

  const copy = dashboardDiagnosticsEmptyCopy(projects);
  assert.match(copy, /1 of 2 workspaces have current diagnostics/);
  assert.match(copy, /1 workspace has no current diagnostics/);

  const empty = diagnosticsEmptyState(projects);
  assert.equal(empty.title, "No diagnostics reported");
  assert.match(empty.description, /1 of 2 workspaces/);

  const scan = dashboardScanSummary(
    dashboard(projects, { averageHealth: 96 })
  );
  assert.match(scan, /health 96/);
  assert.match(scan, /1\/2 with current diagnostics/);
});

test("empty dashboard copy does not imply a clean result", () => {
  const copy = dashboardDiagnosticsEmptyCopy([]);
  assert.match(copy, /No workspaces registered/);
  assert.doesNotMatch(copy.toLowerCase(), /clean/);

  const empty = diagnosticsEmptyState([]);
  assert.equal(empty.title, "No projects registered");

  const summary = dashboard([]);
  assert.equal(dashboardScanSummary(summary), "0 workspaces");
  assert.equal(dashboardFindingsSummary(summary), "No workspaces registered");
});

test("first-run UI uses live connector setup without dead install copy", async () => {
  const onboarding = await readFile(
    new URL("../apps/desktop/src/views/OnboardingView.tsx", import.meta.url),
    "utf8"
  );
  const extensions = await readFile(
    new URL("../apps/desktop/src/views/ExtensionsView.tsx", import.meta.url),
    "utf8"
  );

  for (const [name, source] of [
    ["OnboardingView", onboarding],
    ["ExtensionsView", extensions],
  ]) {
    assert.doesNotMatch(source, /code --install-extension/, name);
    assert.doesNotMatch(source, /VSCODE_INSTALL_COMMAND/, name);
    assert.doesNotMatch(source, /developaa-vscode-\d+\.\d+\.\d+\.vsix/, name);
    assert.doesNotMatch(source, /not bundled in this preview/i, name);
    assert.doesNotMatch(source, /still pending/i, name);
  }

  assert.doesNotMatch(onboarding, /Optional\./);
  assert.match(onboarding, /no diagnostics or health score/i);
  assert.match(onboarding, /<ConnectorSetup\b/);
  assert.match(onboarding, /useConnectorSetup\(/);
  assert.match(onboarding, /JetBrains and Neovim connectors are build-from-source/i);

  assert.match(extensions, /<ConnectorSetup\b/);
  assert.match(extensions, /useConnectorSetup\(/);
  assert.match(extensions, /JetBrains and Neovim connectors: build from source/);
  assert.match(extensions, /Reconnect editor/);
});

test("connector helpers describe bundled package and editor install states honestly", () => {
  const installed = {
    id: "vscode",
    name: "Visual Studio Code",
    cli: "code",
    installed: true,
    installedVersion: "0.1.0",
    probeError: null,
  };
  const notInstalled = {
    ...installed,
    installed: false,
    installedVersion: null,
  };
  const bundled = {
    available: true,
    path: "C:\\Developaa\\connector\\developaa-vscode-0.1.0.vsix",
    folder: "C:\\Developaa\\connector",
    fileName: "developaa-vscode-0.1.0.vsix",
    version: "0.1.0",
    extensionId: "developaa.developaa-vscode",
  };
  const missing = {
    available: false,
    path: null,
    folder: null,
    fileName: null,
    version: null,
    extensionId: null,
  };
  const status = (editors, liveConnections = [], bundledStatus = bundled) => ({
    bundled: bundledStatus,
    editors,
    liveConnections,
  });

  assert.equal(bundledConnectorLabel(status([installed])), "Bundled VS Code extension v0.1.0");
  assert.equal(
    bundledConnectorLabel(status([installed], [], missing)),
    "No bundled VS Code extension package"
  );
  assert.equal(bundledConnectorLabel(null), "Connector package status unavailable");

  assert.equal(installedConnectorCount(status([installed, notInstalled])), 1);
  assert.equal(installedConnectorCount(status([])), 0);
  assert.equal(installedConnectorCount(null), 0);

  assert.equal(connectorHeadline(null), "Connector status unavailable");
  assert.equal(
    connectorHeadline(
      status([installed], [{ clientName: "Visual Studio Code", extensionVersion: "0.1.0" }])
    ),
    "1 live connector"
  );
  assert.equal(
    connectorHeadline(status([installed, { ...installed, id: "cursor", name: "Cursor" }])),
    "2 of 2 detected editors have the extension installed"
  );
  assert.equal(
    connectorHeadline(status([installed])),
    "1 of 1 detected editor has the extension installed"
  );
  assert.equal(
    connectorHeadline(status([notInstalled, { ...notInstalled, id: "cursor", name: "Cursor" }])),
    "2 editors detected; extension not installed"
  );
  assert.equal(connectorHeadline(status([])), "No supported editor CLI detected");

  const cursor = { ...installed, id: "cursor", name: "Cursor" };
  assert.equal(chooseConnectorEditor(status([notInstalled, installed, cursor]), "cursor"), cursor);
  assert.equal(chooseConnectorEditor(status([notInstalled, installed]), "Unknown"), installed);
  assert.equal(chooseConnectorEditor(status([notInstalled, installed])), installed);
  assert.equal(chooseConnectorEditor(status([notInstalled])), notInstalled);
  assert.equal(chooseConnectorEditor(status([])), undefined);
  assert.equal(chooseConnectorEditor(null), undefined);

  assert.equal(installActionLabel(notInstalled, "0.1.0"), "Install v0.1.0");
  assert.equal(installActionLabel(installed, "0.1.0"), "Reinstall v0.1.0");
  assert.equal(
    installActionLabel({ ...installed, installedVersion: "0.0.9" }, "0.1.0"),
    "Replace with v0.1.0"
  );
  assert.equal(installActionLabel(notInstalled, null), "Install extension");
  assert.equal(installActionLabel(installed, undefined), "Reinstall extension");

  assert.deepEqual(
    liveConnectionLabels(
      status([installed], [
        { clientName: "Visual Studio Code", extensionVersion: "0.1.0" },
        { clientName: "Cursor", extensionVersion: "0.2.0" },
      ])
    ),
    ["Visual Studio Code (extension v0.1.0)", "Cursor (extension v0.2.0)"]
  );
  assert.deepEqual(liveConnectionLabels(null), []);

  const projectInfo = { ide: { name: "Visual Studio Code", version: "1.96.0" } };
  assert.equal(
    coverageEditorLabel(projectInfo, { state: "connected", source: "Visual Studio Code" }),
    "Visual Studio Code"
  );
  assert.equal(coverageEditorLabel(projectInfo, { state: "connected" }), "Visual Studio Code");
  assert.equal(coverageEditorLabel({ ide: { name: "", version: "" } }), "Unknown editor");

  assert.equal(
    coverageExtensionVersion(
      projectInfo,
      { state: "connected", extensionVersion: "0.1.0" },
      status([])
    ),
    "0.1.0"
  );
  assert.equal(
    coverageExtensionVersion(
      projectInfo,
      { state: "connected", source: "Visual Studio Code" },
      status([installed], [{ clientName: "Visual Studio Code", extensionVersion: "0.1.1" }])
    ),
    "0.1.1"
  );
  assert.equal(
    coverageExtensionVersion(projectInfo, { state: "stale" }, status([installed])),
    undefined
  );
  assert.equal(coverageExtensionVersion(projectInfo, { state: "stale" }, null), undefined);

  assert.equal(coverageNeedsReconnect({ state: "stale" }), true);
  assert.equal(coverageNeedsReconnect({ state: "connected" }), false);
  assert.equal(coverageNeedsReconnect({ state: "collected" }), false);
  assert.equal(coverageNeedsReconnect({ state: "not_collected" }), false);
  assert.equal(coverageNeedsReconnect(null), false);
});
