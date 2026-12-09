export type ExtensionKind = "integration" | "development" | "plugin";

export type PermissionRisk = "low" | "medium" | "high";

export type ExtensionIcon =
  | "container"
  | "github"
  | "database"
  | "redis"
  | "kubernetes"
  | "supabase"
  | "laravel"
  | "flutter"
  | "react"
  | "rust"
  | "security"
  | "ai";

export interface ExtensionPermission {
  id: string;
  label: string;
  risk: PermissionRisk;
}

export interface ExtensionEntry {
  id: string;
  name: string;
  publisher: string;
  kind: ExtensionKind;
  icon: ExtensionIcon;
  summary: string;
  description: string;
  version: string;
  compatibility: string;
  capabilities: string[];
  permissions: ExtensionPermission[];
  contributes: string[];
  source: string;
  license: string;
}

export const KIND_META: Record<
  ExtensionKind,
  {
    label: string;
    plural: string;
    description: string;
    tone: string;
    badge: string;
  }
> = {
  integration: {
    label: "Integration",
    plural: "Integrations",
    description:
      "Connect existing tools and services to the Developaa workspace.",
    tone: "text-info",
    badge: "border-info/30 bg-info/10 text-info",
  },
  development: {
    label: "Development extension",
    plural: "Development extensions",
    description:
      "Add language, framework, and platform intelligence the core does not ship.",
    tone: "text-purple",
    badge: "border-purple/30 bg-purple/10 text-purple",
  },
  plugin: {
    label: "Custom plugin",
    plural: "Custom plugins",
    description:
      "Introduce entirely new tools, panels, and workflow capabilities.",
    tone: "text-warning",
    badge: "border-warning/30 bg-warning/10 text-warning",
  },
};

export const PERMISSION_RISK: Record<
  PermissionRisk,
  { label: string; tone: string; badge: string }
> = {
  low: {
    label: "Low risk",
    tone: "text-success",
    badge: "border-success/30 bg-success/10 text-success",
  },
  medium: {
    label: "Medium risk",
    tone: "text-warning",
    badge: "border-warning/30 bg-warning/10 text-warning",
  },
  high: {
    label: "High risk",
    tone: "text-destructive",
    badge: "border-destructive/30 bg-destructive/10 text-destructive",
  },
};

/**
 * Illustrative catalog for the Extensions concept preview.
 *
 * These are not published packages and nothing here is installable or
 * executable. Every entry is intentionally marked as a concept until a plugin
 * host, manifest validator, and signed marketplace exist.
 */
export const EXTENSION_CATALOG: ExtensionEntry[] = [
  {
    id: "com.community.docker-monitor",
    name: "Docker Monitor",
    publisher: "Community example",
    kind: "integration",
    icon: "container",
    summary:
      "Monitor containers, inspect resource usage, and read logs without leaving the workspace.",
    description:
      "Brings local container state into the same project context as diagnostics and git. The planned integration would show which containers belong to the active workspace, surface health and resource usage, and stream container logs behind an explicit permission prompt.",
    version: "1.0.0",
    compatibility: "Developaa 0.2+ · plugin API v1 (proposed)",
    capabilities: [
      "Container and image inventory",
      "CPU and memory usage",
      "Container logs",
      "Start and stop containers with approval",
    ],
    permissions: [
      { id: "docker.read", label: "Read container metadata", risk: "low" },
      { id: "docker.logs", label: "Read container logs", risk: "medium" },
      {
        id: "docker.manage",
        label: "Start and stop containers",
        risk: "high",
      },
    ],
    contributes: ["Docker navigation section", "Container dashboard"],
    source: "No source repository in the concept preview",
    license: "MIT (proposed)",
  },
  {
    id: "com.community.github-integration",
    name: "GitHub Integration",
    publisher: "Community example",
    kind: "integration",
    icon: "github",
    summary:
      "See pull requests, checks, and review state beside project health.",
    description:
      "A planned integration that correlates local branches with pull requests, CI checks, and review activity. Network access and credentials stay behind explicit permissions, and no repository content is uploaded.",
    version: "1.2.0",
    compatibility: "Developaa 0.2+ · plugin API v1 (proposed)",
    capabilities: [
      "Pull request status",
      "Checks and review state",
      "Issue references",
      "Branch-to-PR mapping",
    ],
    permissions: [
      {
        id: "network.github",
        label: "Connect to the GitHub API",
        risk: "medium",
      },
      {
        id: "credentials.github",
        label: "Use a stored GitHub token",
        risk: "high",
      },
    ],
    contributes: ["Pull requests view", "Checks panel"],
    source: "No source repository in the concept preview",
    license: "MIT (proposed)",
  },
  {
    id: "com.community.postgres-tools",
    name: "PostgreSQL Tools",
    publisher: "Community example",
    kind: "integration",
    icon: "database",
    summary:
      "Browse schemas and run read-only queries against local databases.",
    description:
      "Connects a workspace to a local PostgreSQL instance for schema inspection and read-only queries. Credentials, connection strings, and query results would stay in the local engine, never in a cloud service.",
    version: "0.9.0",
    compatibility: "Developaa 0.2+ · plugin API v1 (proposed)",
    capabilities: [
      "Schema and table browser",
      "Read-only query runner",
      "Row previews",
      "Connection health",
    ],
    permissions: [
      { id: "database.read", label: "Read schema metadata", risk: "medium" },
      {
        id: "database.query",
        label: "Run read-only queries",
        risk: "medium",
      },
      {
        id: "credentials.database",
        label: "Use a database credential",
        risk: "high",
      },
    ],
    contributes: ["Database section", "Schema inspector"],
    source: "No source repository in the concept preview",
    license: "MIT (proposed)",
  },
  {
    id: "com.community.redis-explorer",
    name: "Redis Explorer",
    publisher: "Community example",
    kind: "integration",
    icon: "redis",
    summary:
      "Inspect keys, TTLs, and memory usage without leaving the workspace.",
    description:
      "A planned read-only Redis explorer for local development instances. It would expose key namespaces, TTLs, and memory pressure while keeping values masked until the developer explicitly reveals them.",
    version: "0.7.0",
    compatibility: "Developaa 0.2+ · plugin API v1 (proposed)",
    capabilities: [
      "Key namespace browser",
      "TTL and memory inspection",
      "Masked value previews",
    ],
    permissions: [
      { id: "database.read", label: "Read Redis metadata", risk: "medium" },
      {
        id: "credentials.database",
        label: "Use a Redis connection credential",
        risk: "high",
      },
    ],
    contributes: ["Redis navigation section", "Key explorer"],
    source: "No source repository in the concept preview",
    license: "MIT (proposed)",
  },
  {
    id: "com.community.kubernetes-manager",
    name: "Kubernetes Manager",
    publisher: "Community example",
    kind: "integration",
    icon: "kubernetes",
    summary:
      "Track pods, deployments, and rollout health across local clusters.",
    description:
      "Surfaces local cluster state beside the project it serves. The concept includes pod inventory, rollout state, and log access, with mutation actions gated behind a separate high-risk permission.",
    version: "1.0.0",
    compatibility: "Developaa 0.2+ · plugin API v1 (proposed)",
    capabilities: [
      "Pod and deployment inventory",
      "Rollout health",
      "Pod logs",
      "Restart and scale actions with approval",
    ],
    permissions: [
      { id: "cluster.read", label: "Read cluster metadata", risk: "medium" },
      { id: "cluster.logs", label: "Read pod logs", risk: "medium" },
      {
        id: "cluster.manage",
        label: "Restart or scale workloads",
        risk: "high",
      },
    ],
    contributes: ["Kubernetes section", "Workload dashboard"],
    source: "No source repository in the concept preview",
    license: "MIT (proposed)",
  },
  {
    id: "com.community.supabase-integration",
    name: "Supabase Integration",
    publisher: "Community example",
    kind: "integration",
    icon: "supabase",
    summary:
      "Connect local projects to Supabase tables, auth, and logs.",
    description:
      "A planned bridge between local projects and Supabase. It would show table metadata, auth configuration, and recent logs while keeping service-role keys out of the plugin unless a high-risk credential permission is approved.",
    version: "0.8.0",
    compatibility: "Developaa 0.2+ · plugin API v1 (proposed)",
    capabilities: [
      "Table metadata",
      "Auth configuration",
      "Recent service logs",
    ],
    permissions: [
      {
        id: "network.supabase",
        label: "Connect to a Supabase project",
        risk: "medium",
      },
      {
        id: "credentials.supabase",
        label: "Use a Supabase service key",
        risk: "high",
      },
    ],
    contributes: ["Supabase section", "Service health panel"],
    source: "No source repository in the concept preview",
    license: "MIT (proposed)",
  },
  {
    id: "com.community.laravel-intelligence",
    name: "Laravel Intelligence",
    publisher: "Community example",
    kind: "development",
    icon: "laravel",
    summary:
      "Laravel-aware routes, migrations, queues, and configuration diagnostics.",
    description:
      "Detects a Laravel project and contributes framework context: PHP and Laravel versions, route inventory, migration state, queue workers, and configuration checks. Artisan commands require a separate process permission.",
    version: "1.1.0",
    compatibility: "Developaa 0.2+ · plugin API v1 (proposed)",
    capabilities: [
      "PHP and Laravel version detection",
      "Route and migration inspection",
      "Queue worker state",
      "Configuration diagnostics",
    ],
    permissions: [
      {
        id: "filesystem.project",
        label: "Read project manifests and config",
        risk: "medium",
      },
      {
        id: "process.artisan",
        label: "Run Laravel Artisan commands",
        risk: "high",
      },
    ],
    contributes: ["Laravel section", "Route and migration views"],
    source: "No source repository in the concept preview",
    license: "MIT (proposed)",
  },
  {
    id: "com.community.flutter-inspector",
    name: "Flutter Inspector",
    publisher: "Community example",
    kind: "development",
    icon: "flutter",
    summary:
      "Inspect widget trees, connected devices, and performance from the desktop.",
    description:
      "A planned Flutter development extension that attaches to a local debug session. It would expose the widget tree, device state, and frame timings without adding Flutter tooling to the core.",
    version: "0.6.0",
    compatibility: "Developaa 0.2+ · plugin API v1 (proposed)",
    capabilities: [
      "Widget tree inspection",
      "Connected device state",
      "Frame timing summaries",
    ],
    permissions: [
      {
        id: "process.flutter",
        label: "Attach to a local Flutter debug session",
        risk: "medium",
      },
      {
        id: "filesystem.project",
        label: "Read pubspec metadata",
        risk: "low",
      },
    ],
    contributes: ["Flutter section", "Widget inspector"],
    source: "No source repository in the concept preview",
    license: "MIT (proposed)",
  },
  {
    id: "com.community.react-intelligence",
    name: "React Project Intelligence",
    publisher: "Community example",
    kind: "development",
    icon: "react",
    summary:
      "Map component usage, hooks, and bundle hotspots for React projects.",
    description:
      "Adds React-specific project intelligence on top of the core dashboard. Source analysis would be opt-in per project and would run through the plugin host, not through the built-in source viewer.",
    version: "1.0.0",
    compatibility: "Developaa 0.2+ · plugin API v1 (proposed)",
    capabilities: [
      "Component and hook inventory",
      "Bundle hotspot hints",
      "Suspicious render patterns",
    ],
    permissions: [
      {
        id: "filesystem.project",
        label: "Read project manifests",
        risk: "low",
      },
      {
        id: "analysis.source",
        label: "Analyze source within the project",
        risk: "high",
      },
    ],
    contributes: ["React section", "Component graph"],
    source: "No source repository in the concept preview",
    license: "MIT (proposed)",
  },
  {
    id: "com.community.rust-analyzer",
    name: "Rust Project Analyzer",
    publisher: "Community example",
    kind: "development",
    icon: "rust",
    summary:
      "Surface crate metadata, Clippy summaries, and build timings.",
    description:
      "A planned Rust-specific extension that reads Cargo metadata and exposes build and lint summaries. Cargo invocations would require an explicit process permission and would stay local.",
    version: "0.9.0",
    compatibility: "Developaa 0.2+ · plugin API v1 (proposed)",
    capabilities: [
      "Workspace and crate inventory",
      "Clippy summary",
      "Build timing hints",
    ],
    permissions: [
      {
        id: "filesystem.project",
        label: "Read Cargo metadata",
        risk: "low",
      },
      {
        id: "process.cargo",
        label: "Run local Cargo commands",
        risk: "medium",
      },
    ],
    contributes: ["Rust section", "Crate inventory"],
    source: "No source repository in the concept preview",
    license: "MIT (proposed)",
  },
  {
    id: "com.community.security-scanner",
    name: "Security Scanner",
    publisher: "Community example",
    kind: "plugin",
    icon: "security",
    summary:
      "Scan dependencies for advisories and flag risky configuration.",
    description:
      "A custom plugin concept for local dependency hygiene. Advisory lookups would use an explicit network permission, while any source or configuration inspection would require a separate opt-in and would never inherit the desktop's file-read command.",
    version: "0.5.0",
    compatibility: "Developaa 0.2+ · plugin API v1 (proposed)",
    capabilities: [
      "Dependency advisory matching",
      "Risky configuration hints",
      "Workspace risk summary",
    ],
    permissions: [
      {
        id: "filesystem.project",
        label: "Read dependency manifests",
        risk: "medium",
      },
      {
        id: "network.advisories",
        label: "Fetch public advisory data",
        risk: "medium",
      },
      {
        id: "source.scan",
        label: "Inspect opted-in project source",
        risk: "high",
      },
    ],
    contributes: ["Security section", "Risk summary panel"],
    source: "No source repository in the concept preview",
    license: "MIT (proposed)",
  },
  {
    id: "com.community.ai-agent-monitor",
    name: "AI Agent Monitor",
    publisher: "Community example",
    kind: "plugin",
    icon: "ai",
    summary:
      "Observe local agent sessions, token usage, and tool activity.",
    description:
      "A custom plugin concept for developers running local coding agents. It would summarize local sessions and tool calls, with process observation and provider connections each gated behind separate high-risk permissions.",
    version: "0.4.0",
    compatibility: "Developaa 0.2+ · plugin API v1 (proposed)",
    capabilities: [
      "Local session timeline",
      "Token and cost estimates",
      "Tool-call activity",
    ],
    permissions: [
      {
        id: "process.observe",
        label: "Observe local agent processes",
        risk: "high",
      },
      {
        id: "filesystem.logs",
        label: "Read local agent logs",
        risk: "medium",
      },
      {
        id: "network.provider",
        label: "Connect to an AI provider",
        risk: "high",
      },
    ],
    contributes: ["Agent monitor section", "Session timeline"],
    source: "No source repository in the concept preview",
    license: "MIT (proposed)",
  },
];
