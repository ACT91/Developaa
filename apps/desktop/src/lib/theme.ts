export type Theme =
  | "light"
  | "dark"
  | "solarized-light"
  | "solarized-dark"
  | "catppuccin-latte"
  | "catppuccin-mocha";

export type ThemeScheme = "light" | "dark";

export interface ThemePreview {
  background: string;
  surface: string;
  primary: string;
}

export interface ThemeDefinition {
  id: Theme;
  label: string;
  scheme: ThemeScheme;
  description: string;
  pair: Theme;
  preview: ThemePreview;
}

export const THEMES: ThemeDefinition[] = [
  {
    id: "light",
    label: "Daylight",
    scheme: "light",
    description: "Neutral light surfaces with a crisp blue accent.",
    pair: "dark",
    preview: {
      background: "#f3f3f3",
      surface: "#ffffff",
      primary: "#005fb8",
    },
  },
  {
    id: "dark",
    label: "Graphite",
    scheme: "dark",
    description: "Charcoal surfaces with a sky-blue accent.",
    pair: "light",
    preview: {
      background: "#181818",
      surface: "#1f1f1f",
      primary: "#3b9eff",
    },
  },
  {
    id: "solarized-light",
    label: "Solarized Light",
    scheme: "light",
    description: "Warm paper tones with a deep teal-blue accent.",
    pair: "solarized-dark",
    preview: {
      background: "#fdf6e3",
      surface: "#fffdf7",
      primary: "#186791",
    },
  },
  {
    id: "solarized-dark",
    label: "Solarized Dark",
    scheme: "dark",
    description: "Deep teal surfaces with a soft cyan accent.",
    pair: "solarized-light",
    preview: {
      background: "#002b36",
      surface: "#073642",
      primary: "#58c7be",
    },
  },
  {
    id: "catppuccin-latte",
    label: "Catppuccin Latte",
    scheme: "light",
    description: "Soft cream surfaces with a periwinkle accent.",
    pair: "catppuccin-mocha",
    preview: {
      background: "#eff1f5",
      surface: "#ffffff",
      primary: "#1552cc",
    },
  },
  {
    id: "catppuccin-mocha",
    label: "Catppuccin Mocha",
    scheme: "dark",
    description: "Warm mauve surfaces with a pastel blue accent.",
    pair: "catppuccin-latte",
    preview: {
      background: "#11111b",
      surface: "#1e1e2e",
      primary: "#9bc0fb",
    },
  },
];

const THEME_BY_ID = new Map(THEMES.map((theme) => [theme.id, theme]));

export function isTheme(value: string): value is Theme {
  return THEME_BY_ID.has(value as Theme);
}

export function themeDefinition(theme: Theme): ThemeDefinition {
  return THEME_BY_ID.get(theme) ?? THEMES[0];
}

export function pairedTheme(theme: Theme): Theme {
  return themeDefinition(theme).pair;
}

export function themeScheme(theme: Theme): ThemeScheme {
  return themeDefinition(theme).scheme;
}

const STORAGE_KEY = "developaa.theme";

export function getInitialTheme(): Theme {
  try {
    const stored = window.localStorage.getItem(STORAGE_KEY);
    if (stored && isTheme(stored)) {
      return stored;
    }
  } catch {
    // Storage can be unavailable in hardened webviews; fall back to the OS.
  }
  return window.matchMedia?.("(prefers-color-scheme: light)").matches
    ? "light"
    : "dark";
}

export function applyTheme(theme: Theme, persist = true) {
  const definition = themeDefinition(theme);
  document.documentElement.dataset.theme = definition.id;
  document.documentElement.dataset.scheme = definition.scheme;
  if (!persist) {
    return;
  }
  try {
    window.localStorage.setItem(STORAGE_KEY, definition.id);
  } catch {
    // Persistence is best-effort; the in-memory theme still applies.
  }
}
