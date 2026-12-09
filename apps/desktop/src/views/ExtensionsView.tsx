import {
  Atom,
  BadgeCheck,
  BookOpen,
  Bot,
  Boxes,
  Braces,
  Cable,
  ChevronRight,
  CircleCheck,
  Container,
  Database,
  Download,
  Flame,
  Gauge,
  GitPullRequest,
  Hexagon,
  Info,
  Layers,
  LayoutGrid,
  Lock,
  PackageOpen,
  Puzzle,
  Rocket,
  ScanSearch,
  ShieldCheck,
  Store,
  Terminal,
  Users,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";

import { Button } from "../components/ui/button";
import {
  EXTENSION_CATALOG,
  KIND_META,
  PERMISSION_RISK,
  type ExtensionEntry,
  type ExtensionIcon,
  type ExtensionKind,
  type ExtensionPermission,
  type PermissionRisk,
} from "../lib/extensions";
import type { ExtensionsSection } from "../lib/types";
import { cn } from "../lib/utils";

interface ExtensionsViewProps {
  query: string;
  section?: ExtensionsSection;
}

const TABS: { id: ExtensionsSection; label: string; icon: LucideIcon }[] = [
  { id: "discover", label: "Discover", icon: Store },
  { id: "installed", label: "Installed", icon: PackageOpen },
  { id: "updates", label: "Updates", icon: Download },
  { id: "mine", label: "My Extensions", icon: Users },
  { id: "categories", label: "Categories", icon: LayoutGrid },
  { id: "developer", label: "Developer Center", icon: Terminal },
];

const KINDS: { id: ExtensionKind | "all"; label: string }[] = [
  { id: "all", label: "All" },
  { id: "integration", label: "Integrations" },
  { id: "development", label: "Development" },
  { id: "plugin", label: "Custom plugins" },
];

const EXTENSION_ICONS: Record<ExtensionIcon, LucideIcon> = {
  container: Container,
  github: GitPullRequest,
  database: Database,
  redis: Boxes,
  kubernetes: Hexagon,
  supabase: Flame,
  laravel: Braces,
  flutter: Layers,
  react: Atom,
  rust: Gauge,
  security: ShieldCheck,
  ai: Bot,
};

const RISK_ORDER: Record<PermissionRisk, number> = {
  low: 0,
  medium: 1,
  high: 2,
};

const DEV_STEPS = [
  {
    title: "Internal architecture",
    body: "Define the plugin host, capability contracts, permission model, and two internal plugins without publishing an SDK.",
  },
  {
    title: "Official SDK",
    body: "Ship the manifest specification, @developaa/sdk, and the developaa plugin CLI for local development.",
  },
  {
    title: "Local installation",
    body: "Enable signed local installs, approval prompts, enable/disable, and audit logs before any public registry.",
  },
  {
    title: "Public marketplace",
    body: "Open discovery, reviews, publisher verification, compatibility checks, and update channels.",
  },
  {
    title: "Community ecosystem",
    body: "Support third-party publishers, paid extensions, and long-term API compatibility guarantees.",
  },
];

function highestRisk(permissions: ExtensionPermission[]): PermissionRisk {
  return permissions.reduce<PermissionRisk>(
    (highest, permission) =>
      RISK_ORDER[permission.risk] > RISK_ORDER[highest]
        ? permission.risk
        : highest,
    "low"
  );
}

function matchesQuery(extension: ExtensionEntry, normalized: string): boolean {
  if (!normalized) {
    return true;
  }
  return [
    extension.name,
    extension.publisher,
    extension.summary,
    extension.description,
    extension.kind,
    KIND_META[extension.kind].label,
    ...extension.capabilities,
    ...extension.permissions.map((permission) => permission.label),
    ...extension.permissions.map((permission) => permission.id),
    ...extension.contributes,
  ]
    .join(" ")
    .toLowerCase()
    .includes(normalized);
}

export function ExtensionsView({ query, section }: ExtensionsViewProps) {
  const [tab, setTab] = useState<ExtensionsSection>(section ?? "discover");
  const [kind, setKind] = useState<ExtensionKind | "all">("all");
  const [selectedId, setSelectedId] = useState(EXTENSION_CATALOG[0].id);

  useEffect(() => {
    if (section) {
      setTab(section);
    }
  }, [section]);

  const normalizedQuery = query.trim().toLowerCase();

  const visible = useMemo(
    () =>
      EXTENSION_CATALOG.filter(
        (extension) =>
          (kind === "all" || extension.kind === kind) &&
          matchesQuery(extension, normalizedQuery)
      ),
    [kind, normalizedQuery]
  );

  const selected =
    visible.find((extension) => extension.id === selectedId) ??
    visible[0] ??
    null;

  const counts = useMemo(
    () => ({
      integration: EXTENSION_CATALOG.filter(
        (extension) => extension.kind === "integration"
      ).length,
      development: EXTENSION_CATALOG.filter(
        (extension) => extension.kind === "development"
      ).length,
      plugin: EXTENSION_CATALOG.filter(
        (extension) => extension.kind === "plugin"
      ).length,
    }),
    []
  );

  const browse = () => {
    setTab("discover");
    setKind("all");
  };

  const select = (id: string) => {
    setSelectedId(id);
    if (!window.matchMedia("(max-width: 1179px)").matches) {
      return;
    }
    window.requestAnimationFrame(() => {
      document
        .getElementById("extension-detail")
        ?.scrollIntoView({ behavior: "smooth", block: "start" });
    });
  };

  return (
    <div className="extensions-view mx-auto flex min-h-full w-full max-w-[1800px] flex-col px-[18px] pt-[14px] pb-[22px]">
      <header className="extensions-head mb-3 flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <h1 className="text-[15px] font-semibold tracking-tight text-foreground">
              Extensions
            </h1>
            <span className="inline-flex items-center gap-1 rounded-[3px] border border-warning/30 bg-warning/10 px-1.5 py-0.5 text-[9px] font-medium tracking-wide text-warning uppercase">
              <Info size={9} />
              Planned direction
            </span>
          </div>
          <p className="mt-1 max-w-[760px] text-[11px] leading-relaxed text-muted-foreground">
            Integrations connect external tools to the workspace. Development
            extensions add language and framework intelligence. Custom plugins
            introduce new panels and workflows. The plugin host, SDK, and
            marketplace are not implemented — this catalog describes the
            intended model.
          </p>
        </div>
        <div className="flex shrink-0 flex-wrap items-center gap-1.5 text-[9.5px] text-faint">
          <span className="inline-flex items-center gap-1 rounded-[3px] border border-line bg-surface px-2 py-1">
            <PackageOpen size={10} />
            0 installed
          </span>
          <span className="inline-flex items-center gap-1 rounded-[3px] border border-line bg-surface px-2 py-1">
            <ShieldCheck size={10} />
            Plugin host not implemented
          </span>
        </div>
      </header>

      <div
        className="extensions-tabs flex flex-wrap items-stretch gap-x-0.5 border-b border-line"
        role="tablist"
        aria-label="Extension marketplace sections"
      >
        {TABS.map((item) => {
          const Icon = item.icon;
          const active = tab === item.id;
          const count =
            item.id === "discover"
              ? EXTENSION_CATALOG.length
              : item.id === "categories"
                ? KINDS.length - 1
                : item.id === "installed" ||
                    item.id === "updates" ||
                    item.id === "mine"
                  ? 0
                  : null;
          return (
            <button
              key={item.id}
              type="button"
              className={cn(
                "extension-tab relative flex h-[30px] items-center gap-1.5 px-2.5 text-[11px] text-muted-foreground transition-colors hover:text-foreground",
                active &&
                  "active text-foreground after:absolute after:inset-x-1.5 after:bottom-0 after:h-[2px] after:rounded-t-sm after:bg-primary"
              )}
              role="tab"
              aria-selected={active}
              id={`extensions-tab-${item.id}`}
              onClick={() => setTab(item.id)}
            >
              <Icon size={12.5} strokeWidth={1.8} className="shrink-0" />
              <span>{item.label}</span>
              {count !== null ? (
                <span className="rounded-[2px] bg-overlay px-1 text-[9px] leading-[14px] text-faint tabular-nums">
                  {count}
                </span>
              ) : null}
            </button>
          );
        })}
      </div>

      <div
        className="min-h-0 flex-1 pt-3"
        role="tabpanel"
        id={`extensions-panel-${tab}`}
        aria-labelledby={`extensions-tab-${tab}`}
      >
        {tab === "discover" ? (
          <>
            <div className="extensions-toolbar mb-3 flex flex-wrap items-center gap-2">
              <div
                className="extension-categories inline-flex flex-wrap items-center gap-px rounded-[4px] border border-line bg-raised p-px"
                role="group"
                aria-label="Filter by extension type"
              >
                {KINDS.map((item) => {
                  const active = kind === item.id;
                  const count =
                    item.id === "all"
                      ? EXTENSION_CATALOG.length
                      : counts[item.id];
                  return (
                    <button
                      key={item.id}
                      type="button"
                      className={cn(
                        "extension-category inline-flex h-[23px] items-center gap-1.5 rounded-[2px] px-2.5 text-[11px] whitespace-nowrap text-muted-foreground transition-colors hover:bg-overlay hover:text-foreground",
                        active && "active bg-primary text-primary-foreground"
                      )}
                      aria-pressed={active}
                      onClick={() => setKind(item.id)}
                    >
                      {item.label}
                      <span
                        className={cn(
                          "text-[10px] tabular-nums text-faint",
                          active && "text-primary-foreground/80"
                        )}
                      >
                        {count}
                      </span>
                    </button>
                  );
                })}
              </div>
              <span className="toolbar-meta ml-auto text-[10.5px] whitespace-nowrap text-faint">
                {normalizedQuery ? `Filtered by “${query}” · ` : ""}
                {visible.length} concept listing
                {visible.length === 1 ? "" : "s"} · nothing installable
              </span>
            </div>

            <div className="extensions-layout grid items-start gap-3 min-[1180px]:grid-cols-[minmax(0,1fr)_356px]">
              <div className="extension-list divide-y divide-line overflow-hidden rounded-lg border border-line bg-surface">
                {visible.length === 0 ? (
                  <div className="flex flex-col items-start gap-2 px-4 py-6 text-[11px] text-muted-foreground">
                    <span className="flex items-center gap-2 text-foreground">
                      <ScanSearch size={14} className="text-info" />
                      No concept listings match this search
                    </span>
                    <span className="max-w-xl leading-relaxed">
                      Try a different capability, publisher, or extension type.
                      The catalog is illustrative and contains no published
                      packages.
                    </span>
                    <Button
                      type="button"
                      variant="secondary"
                      size="sm"
                      className="mt-1 h-6 text-[10.5px]"
                      onClick={() => setKind("all")}
                    >
                      Show all listings
                    </Button>
                  </div>
                ) : (
                  visible.map((extension) => (
                    <ExtensionRow
                      key={extension.id}
                      extension={extension}
                      selected={selected?.id === extension.id}
                      onSelect={() => select(extension.id)}
                    />
                  ))
                )}
              </div>

              {selected ? (
                <ExtensionDetail extension={selected} />
              ) : (
                <div className="rounded-lg border border-dashed border-line-strong bg-surface p-4 text-[11px] text-faint">
                  Select a concept listing to inspect its capabilities and
                  permission model.
                </div>
              )}
            </div>
          </>
        ) : null}

        {tab === "installed" ? (
          <PlannedState
            icon={PackageOpen}
            title="Nothing is installed"
            description="The plugin host does not exist yet. When it does, installed extensions will show their enabled state, granted permissions, version, update channel, and uninstall control here."
            notes={[
              "Enable and disable per workspace",
              "Review granted permissions after every update",
              "Uninstall removes local plugin data",
            ]}
            onBrowse={browse}
          />
        ) : null}

        {tab === "updates" ? (
          <PlannedState
            icon={Download}
            title="No update channels"
            description="Updates require signed packages, compatibility metadata, and a review pipeline. None of that exists today, so there is nothing to check or apply."
            notes={[
              "Compatibility is checked before an update is offered",
              "Permission changes require approval again",
              "Updates can be pinned or deferred per extension",
            ]}
            onBrowse={browse}
          />
        ) : null}

        {tab === "mine" ? (
          <PlannedState
            icon={Users}
            title="No publisher profile"
            description="My Extensions will hold the packages you publish, their version history, review state, and marketplace listing health. The Developer Center below describes the intended toolchain."
            notes={[
              "Local development builds before publishing",
              "Validation for manifest, permissions, and compatibility",
              "Review status and version rollout controls",
            ]}
            onBrowse={browse}
            onDeveloper={() => setTab("developer")}
          />
        ) : null}

        {tab === "categories" ? (
          <div className="extensions-categories flex flex-col gap-3">
            <div className="grid gap-3 min-[1080px]:grid-cols-3">
              <CategoryCard
                kind="integration"
                icon={Cable}
                description="Connect the tools and services a project already uses. Integrations adapt external systems; they do not replace them."
                onBrowse={() => {
                  setKind("integration");
                  setTab("discover");
                }}
              />
              <CategoryCard
                kind="development"
                icon={Braces}
                description="Add language, framework, and platform intelligence through the same plugin contract as every other extension."
                onBrowse={() => {
                  setKind("development");
                  setTab("discover");
                }}
              />
              <CategoryCard
                kind="plugin"
                icon={Puzzle}
                description="Introduce new views, analysis, automation, and workflow surfaces that the core does not ship."
                onBrowse={() => {
                  setKind("plugin");
                  setTab("discover");
                }}
              />
            </div>
            <section className="overflow-hidden rounded-lg border border-line bg-surface">
              <header className="flex h-9 items-center gap-1.5 border-b border-line bg-raised/60 px-3">
                <Info size={12} className="text-info" />
                <h2 className="text-[11.5px] font-medium text-foreground">
                  One platform, one trust model
                </h2>
              </header>
              <div className="grid gap-px bg-line min-[1080px]:grid-cols-3">
                <Guardrail
                  title="Same manifest and lifecycle"
                  body="Category affects presentation and review focus, not the permission or signing model."
                />
                <Guardrail
                  title="Explicit permissions"
                  body="Every category declares capabilities. High-risk permissions are visible and re-approved on change."
                />
                <Guardrail
                  title="Host-mediated execution"
                  body="WASM by default and native only by exception. No extension receives raw desktop commands."
                />
              </div>
            </section>
          </div>
        ) : null}

        {tab === "developer" ? <DeveloperCenter /> : null}
      </div>
    </div>
  );
}

function ExtensionRow({
  extension,
  selected,
  onSelect,
}: {
  extension: ExtensionEntry;
  selected: boolean;
  onSelect: () => void;
}) {
  const Icon = EXTENSION_ICONS[extension.icon];
  const kind = KIND_META[extension.kind];
  const risk = highestRisk(extension.permissions);
  return (
    <button
      type="button"
      className={cn(
        "extension-card group flex w-full items-start gap-3 px-3.5 py-3 text-left transition-colors hover:bg-raised/50",
        selected && "active bg-raised/70"
      )}
      aria-pressed={selected}
      onClick={onSelect}
    >
      <span
        className={cn(
          "extension-icon grid size-8 shrink-0 place-items-center rounded-md border border-line bg-raised",
          kind.tone
        )}
      >
        <Icon size={16} strokeWidth={1.7} />
      </span>
      <span className="min-w-0 flex-1">
        <span className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
          <span className="extension-name truncate text-[12px] font-medium text-foreground">
            {extension.name}
          </span>
          <span
            className={cn(
              "rounded-[2px] border px-1 py-px text-[8.5px] font-medium",
              kind.badge
            )}
          >
            {kind.label}
          </span>
          <span className="rounded-[2px] border border-warning/30 bg-warning/10 px-1 py-px text-[8.5px] font-medium text-warning">
            Concept
          </span>
        </span>
        <span className="extension-publisher mt-0.5 block truncate text-[10px] text-faint">
          {extension.publisher} · v{extension.version}
        </span>
        <span className="extension-summary mt-1 block text-[11px] leading-relaxed text-muted-foreground">
          {extension.summary}
        </span>
        <span className="extension-meta mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-[9.5px] text-faint">
          <span className="inline-flex items-center gap-1">
            <Lock size={9} />
            {extension.permissions.length} permissions
          </span>
          <span className={PERMISSION_RISK[risk].tone}>
            {PERMISSION_RISK[risk].label}
          </span>
          <span className="truncate">{extension.compatibility}</span>
        </span>
      </span>
      <ChevronRight
        size={13}
        className={cn(
          "mt-1 shrink-0 text-faint transition-transform",
          selected && "translate-x-0.5 text-muted-foreground"
        )}
        aria-hidden="true"
      />
    </button>
  );
}

function ExtensionDetail({ extension }: { extension: ExtensionEntry }) {
  const Icon = EXTENSION_ICONS[extension.icon];
  const kind = KIND_META[extension.kind];
  return (
    <aside
      id="extension-detail"
      className="extension-detail min-w-0 scroll-mt-3 self-start overflow-hidden rounded-lg border border-line bg-surface min-[1180px]:sticky min-[1180px]:top-3"
      aria-label={`${extension.name} details`}
    >
      <div className="border-b border-line bg-raised/40 px-3.5 py-3">
        <div className="flex items-start gap-2.5">
          <span
            className={cn(
              "grid size-9 shrink-0 place-items-center rounded-md border border-line bg-surface",
              kind.tone
            )}
          >
            <Icon size={18} strokeWidth={1.7} />
          </span>
          <div className="min-w-0">
            <h2 className="extension-detail-name truncate text-[12.5px] font-semibold text-foreground">
              {extension.name}
            </h2>
            <p className="truncate text-[10px] text-faint">
              {extension.publisher} · v{extension.version}
            </p>
            <span
              className={cn(
                "mt-1 inline-block rounded-[2px] border px-1 py-px text-[8.5px] font-medium",
                kind.badge
              )}
            >
              {kind.label}
            </span>
          </div>
        </div>

        <div className="extension-install mt-3 flex h-7 items-center justify-center gap-1.5 rounded-[4px] border border-dashed border-line-strong bg-surface text-[10.5px] font-medium text-faint">
          <Lock size={11} />
          Installation flow not implemented
        </div>
        <p className="mt-1.5 text-[9.5px] leading-relaxed text-faint">
          A future install would verify the publisher signature, check API
          compatibility, and require approval for every permission below.
        </p>
      </div>

      <div className="flex flex-col gap-3 px-3.5 py-3">
        <DetailSection title="About">
          <p className="text-[10.5px] leading-relaxed text-muted-foreground">
            {extension.description}
          </p>
        </DetailSection>

        <DetailSection title="Capabilities">
          <ul className="flex list-none flex-col gap-1">
            {extension.capabilities.map((capability) => (
              <li
                key={capability}
                className="flex items-start gap-1.5 text-[10.5px] leading-relaxed text-muted-foreground"
              >
                <CircleCheck
                  size={11}
                  className="mt-[3px] shrink-0 text-success"
                />
                {capability}
              </li>
            ))}
          </ul>
        </DetailSection>

        <DetailSection title="Permissions">
          <ul className="flex list-none flex-col gap-1">
            {extension.permissions.map((permission) => (
              <PermissionRow key={permission.id} permission={permission} />
            ))}
          </ul>
          <p className="mt-1.5 text-[9px] leading-relaxed text-faint">
            High-risk permissions are always shown explicitly. A plugin cannot
            inherit the desktop source-viewer command.
          </p>
        </DetailSection>

        <DetailSection title="Contributes">
          <div className="flex flex-wrap gap-1">
            {extension.contributes.map((contribution) => (
              <span
                key={contribution}
                className="rounded-[3px] border border-line bg-raised px-1.5 py-0.5 text-[9.5px] text-muted-foreground"
              >
                {contribution}
              </span>
            ))}
          </div>
        </DetailSection>

        <DetailSection title="Listing details">
          <dl className="grid grid-cols-[88px_minmax(0,1fr)] gap-x-2 gap-y-1 text-[9.5px] leading-relaxed">
            <dt className="text-faint">Version</dt>
            <dd className="text-muted-foreground">{extension.version}</dd>
            <dt className="text-faint">Compatibility</dt>
            <dd className="text-muted-foreground">
              {extension.compatibility}
            </dd>
            <dt className="text-faint">Source</dt>
            <dd className="text-muted-foreground">{extension.source}</dd>
            <dt className="text-faint">License</dt>
            <dd className="text-muted-foreground">{extension.license}</dd>
            <dt className="text-faint">Verification</dt>
            <dd className="flex items-center gap-1 text-warning">
              <BadgeCheck size={10} />
              Unverified concept listing
            </dd>
            <dt className="text-faint">Reviews</dt>
            <dd className="text-muted-foreground">
              None — marketplace not implemented
            </dd>
          </dl>
        </DetailSection>
      </div>
    </aside>
  );
}

function PermissionRow({ permission }: { permission: ExtensionPermission }) {
  const risk = PERMISSION_RISK[permission.risk];
  return (
    <li className="flex items-start gap-2 rounded-[4px] border border-line/70 bg-raised/40 px-2 py-1.5">
      <Lock size={10} className={cn("mt-[3px] shrink-0", risk.tone)} />
      <span className="min-w-0 flex-1">
        <span className="block text-[10.5px] leading-snug text-foreground">
          {permission.label}
        </span>
        <code className="block truncate font-mono text-[9px] text-faint">
          {permission.id}
        </code>
      </span>
      <span
        className={cn(
          "shrink-0 rounded-[2px] border px-1 py-px text-[8.5px] font-medium",
          risk.badge
        )}
      >
        {risk.label}
      </span>
    </li>
  );
}

function DetailSection({
  title,
  children,
}: {
  title: string;
  children: ReactNode;
}) {
  return (
    <section className="extension-detail-section">
      <h3 className="mb-1.5 text-[9.5px] font-semibold tracking-[0.06em] text-faint uppercase">
        {title}
      </h3>
      {children}
    </section>
  );
}

function PlannedState({
  icon: Icon,
  title,
  description,
  notes,
  onBrowse,
  onDeveloper,
}: {
  icon: LucideIcon;
  title: string;
  description: string;
  notes: string[];
  onBrowse: () => void;
  onDeveloper?: () => void;
}) {
  return (
    <div className="planned-state overflow-hidden rounded-lg border border-line bg-surface">
      <div className="flex flex-col items-start gap-3 px-5 py-8">
        <span className="grid size-10 place-items-center rounded-lg border border-line bg-raised text-faint">
          <Icon size={19} strokeWidth={1.6} />
        </span>
        <div className="max-w-[620px]">
          <h2 className="text-[13px] font-semibold text-foreground">{title}</h2>
          <p className="mt-1 text-[11px] leading-relaxed text-muted-foreground">
            {description}
          </p>
        </div>
        <ul className="flex list-none flex-col gap-1.5">
          {notes.map((note) => (
            <li
              key={note}
              className="flex items-start gap-1.5 text-[10.5px] leading-relaxed text-muted-foreground"
            >
              <CircleCheck size={11} className="mt-[3px] shrink-0 text-faint" />
              {note}
            </li>
          ))}
        </ul>
        <div className="mt-1 flex flex-wrap gap-1.5">
          <Button
            type="button"
            size="sm"
            className="h-6 text-[10.5px]"
            onClick={onBrowse}
          >
            Browse concept catalog
          </Button>
          {onDeveloper ? (
            <Button
              type="button"
              variant="secondary"
              size="sm"
              className="h-6 text-[10.5px]"
              onClick={onDeveloper}
            >
              Open Developer Center
            </Button>
          ) : null}
        </div>
      </div>
    </div>
  );
}

function CategoryCard({
  kind,
  icon: Icon,
  description,
  onBrowse,
}: {
  kind: ExtensionKind;
  icon: LucideIcon;
  description: string;
  onBrowse: () => void;
}) {
  const meta = KIND_META[kind];
  const entries = EXTENSION_CATALOG.filter(
    (extension) => extension.kind === kind
  );
  return (
    <button
      type="button"
      className="category-card group flex flex-col rounded-lg border border-line bg-surface p-3.5 text-left transition-colors hover:border-line-strong hover:bg-raised/30"
      onClick={onBrowse}
    >
      <span className="flex items-center gap-2">
        <span
          className={cn(
            "grid size-8 shrink-0 place-items-center rounded-md border border-line bg-raised",
            meta.tone
          )}
        >
          <Icon size={16} strokeWidth={1.7} />
        </span>
        <span className="min-w-0 flex-1">
          <span className="flex min-w-0 items-center gap-1.5">
            <span className="truncate text-[12px] font-medium text-foreground">
              {meta.plural}
            </span>
            <span className="rounded-[2px] bg-overlay px-1 text-[9px] text-faint tabular-nums">
              {entries.length}
            </span>
          </span>
          <span className="block text-[9.5px] text-faint">
            Concept category
          </span>
        </span>
        <ChevronRight
          size={13}
          className="shrink-0 text-faint transition-transform group-hover:translate-x-0.5"
          aria-hidden="true"
        />
      </span>
      <span className="mt-2 block text-[10.5px] leading-relaxed text-muted-foreground">
        {description}
      </span>
      <span className="mt-2 flex flex-wrap gap-1">
        {entries.slice(0, 3).map((entry) => (
          <span
            key={entry.id}
            className="rounded-[3px] border border-line bg-raised px-1.5 py-0.5 text-[9px] text-faint"
          >
            {entry.name}
          </span>
        ))}
        {entries.length > 3 ? (
          <span className="px-1 py-0.5 text-[9px] text-faint">
            +{entries.length - 3} more
          </span>
        ) : null}
      </span>
      <span className="mt-auto pt-2.5 text-[10px] font-medium text-info">
        Browse {meta.plural.toLowerCase()}
      </span>
    </button>
  );
}

function Guardrail({ title, body }: { title: string; body: string }) {
  return (
    <div className="bg-surface px-3.5 py-2.5">
      <h3 className="flex items-center gap-1.5 text-[10.5px] font-medium text-foreground">
        <ShieldCheck size={11} className="text-success" />
        {title}
      </h3>
      <p className="mt-1 text-[9.5px] leading-relaxed text-muted-foreground">
        {body}
      </p>
    </div>
  );
}

function DeveloperCenter() {
  return (
    <div className="developer-center flex flex-col gap-3">
      <section className="overflow-hidden rounded-lg border border-line bg-surface">
        <div className="flex flex-wrap items-start gap-3 border-b border-line bg-raised/40 px-3.5 py-3">
          <span className="grid size-9 shrink-0 place-items-center rounded-md border border-line bg-surface text-purple">
            <Puzzle size={17} strokeWidth={1.7} />
          </span>
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="text-[13px] font-semibold text-foreground">
                Build on a stable, versioned core
              </h2>
              <span className="rounded-[2px] border border-warning/30 bg-warning/10 px-1 py-px text-[8.5px] font-medium text-warning">
                Proposed
              </span>
            </div>
            <p className="mt-1 max-w-[760px] text-[11px] leading-relaxed text-muted-foreground">
              Plugins target public, versioned capabilities rather than internal
              Rust or React implementation details. The plugin host mediates
              capabilities, permissions, lifecycle, and resource limits, so the
              core can evolve without breaking installed extensions.
            </p>
          </div>
        </div>

        <div className="grid gap-px bg-line min-[1080px]:grid-cols-3">
          <DeveloperCard
            icon={BookOpen}
            title="Official SDK"
            detail="Typed capability calls and a single definition entry point."
            code={"@developaa/sdk\nimport { definePlugin } from \"@developaa/sdk\";"}
          />
          <DeveloperCard
            icon={Braces}
            title="Manifest specification"
            detail="Identity, compatibility, runtime, contributions, and permissions."
            code={"plugin.json\napiVersion · runtime · permissions"}
          />
          <DeveloperCard
            icon={Terminal}
            title="Plugin CLI"
            detail="Scaffold, run, validate, package, and publish from the terminal."
            code={
              "developaa plugin init|create|dev\nvalidate|build|publish"
            }
          />
        </div>
      </section>

      <div className="grid items-start gap-3 min-[1180px]:grid-cols-[minmax(0,1fr)_356px]">
        <section className="overflow-hidden rounded-lg border border-line bg-surface">
          <header className="flex h-9 items-center justify-between gap-3 border-b border-line bg-raised/60 px-3">
            <h2 className="text-[11.5px] font-medium text-foreground">
              Manifest shape
            </h2>
            <span className="text-[9.5px] text-faint">
              Illustrative · fields not final
            </span>
          </header>
          <pre className="overflow-x-auto px-3.5 py-3 font-mono text-[10px] leading-[1.7] text-muted-foreground">
            <code>{`{
  "id": "com.example.docker-monitor",
  "name": "Docker Monitor",
  "version": "1.0.0",
  "publisher": "example",
  "apiVersion": "1",
  "runtime": "wasm",
  "permissions": ["docker.read", "docker.logs"],
  "contributes": {
    "views": [{ "id": "docker", "title": "Docker" }]
  }
}`}</code>
          </pre>
          <p className="border-t border-line bg-raised/30 px-3.5 py-2 text-[9.5px] leading-relaxed text-faint">
            No manifest parser, validator, loader, or registry exists today.
            This example defines the intended shape only.
          </p>
        </section>

        <section className="overflow-hidden rounded-lg border border-line bg-surface">
          <header className="flex h-9 items-center gap-1.5 border-b border-line bg-raised/60 px-3">
            <ShieldCheck size={12} className="text-success" />
            <h2 className="text-[11.5px] font-medium text-foreground">
              Host and security model
            </h2>
          </header>
          <ul className="flex list-none flex-col divide-y divide-line">
            <SecurityRow
              icon={Container}
              title="WASM sandbox by default"
              body="Wasmtime isolates plugin code with no ambient filesystem, process, or network access."
            />
            <SecurityRow
              icon={ScanSearch}
              title="Native code in a separate process"
              body="Trusted native plugins run outside the desktop process with explicit, audited capabilities."
            />
            <SecurityRow
              icon={BadgeCheck}
              title="Signing and integrity"
              body="Packages are verified before load; publisher identity and update signatures are checked."
            />
            <SecurityRow
              icon={Gauge}
              title="Resource limits"
              body="CPU, memory, and time budgets are enforced per plugin and surfaced in the UI."
            />
            <SecurityRow
              icon={Lock}
              title="Permission approval and audit"
              body="Every capability is granted explicitly. Disable, uninstall, and audit logs stay available."
            />
          </ul>
        </section>
      </div>

      <section className="overflow-hidden rounded-lg border border-line bg-surface">
        <header className="flex h-9 items-center justify-between gap-3 border-b border-line bg-raised/60 px-3">
          <div className="flex items-center gap-1.5">
            <Rocket size={12} className="text-info" />
            <h2 className="text-[11.5px] font-medium text-foreground">
              Proposed delivery sequence
            </h2>
          </div>
          <span className="text-[9.5px] text-faint">
            No stage has started
          </span>
        </header>
        <ol className="grid list-none gap-px bg-line min-[1080px]:grid-cols-5">
          {DEV_STEPS.map((step, index) => (
            <li key={step.title} className="bg-surface px-3 py-2.5">
              <span className="grid size-5 place-items-center rounded-full border border-line bg-raised text-[9px] font-semibold text-faint tabular-nums">
                {index + 1}
              </span>
              <h3 className="mt-1.5 text-[10.5px] font-medium text-foreground">
                {step.title}
              </h3>
              <p className="mt-0.5 text-[9.5px] leading-relaxed text-muted-foreground">
                {step.body}
              </p>
            </li>
          ))}
        </ol>
      </section>
    </div>
  );
}

function DeveloperCard({
  icon: Icon,
  title,
  detail,
  code,
}: {
  icon: LucideIcon;
  title: string;
  detail: string;
  code: string;
}) {
  return (
    <div className="bg-surface px-3.5 py-3">
      <div className="flex items-center gap-1.5 text-[10.5px] font-medium text-foreground">
        <Icon size={13} className="text-purple" />
        {title}
      </div>
      <p className="mt-1 text-[10px] leading-relaxed text-muted-foreground">
        {detail}
      </p>
      <pre className="mt-2 overflow-x-auto rounded-[4px] border border-line bg-raised/60 px-2 py-1.5 font-mono text-[9px] leading-relaxed whitespace-pre-wrap text-faint">
        <code>{code}</code>
      </pre>
    </div>
  );
}

function SecurityRow({
  icon: Icon,
  title,
  body,
}: {
  icon: LucideIcon;
  title: string;
  body: string;
}) {
  return (
    <li className="flex items-start gap-2 px-3 py-2">
      <Icon size={12} className="mt-0.5 shrink-0 text-info" />
      <span className="min-w-0">
        <span className="block text-[10.5px] font-medium text-foreground">
          {title}
        </span>
        <span className="mt-0.5 block text-[9.5px] leading-relaxed text-muted-foreground">
          {body}
        </span>
      </span>
    </li>
  );
}
