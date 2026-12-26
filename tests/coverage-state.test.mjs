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

test("first-run UI surfaces do not present removed dead connector copy", async () => {
  const onboarding = await readFile(
    new URL("../apps/desktop/src/views/OnboardingView.tsx", import.meta.url),
    "utf8"
  );
  const extensions = await readFile(
    new URL("../apps/desktop/src/views/ExtensionsView.tsx", import.meta.url),
    "utf8"
  );

  assert.doesNotMatch(onboarding, /code --install-extension/);
  assert.doesNotMatch(onboarding, /VSCODE_INSTALL_COMMAND/);
  assert.doesNotMatch(onboarding, /Optional\./);
  assert.match(onboarding, /connector is required/i);
  assert.match(onboarding, /not bundled/i);

  assert.doesNotMatch(extensions, /code --install-extension/);
  assert.doesNotMatch(extensions, /developaa-vscode-0\.1\.0\.vsix/);
  assert.match(extensions, /not bundled/i);
  assert.match(extensions, /still pending/i);
});
