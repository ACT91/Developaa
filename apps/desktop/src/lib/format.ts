import type { Severity } from "./types";

export function relativeTime(iso?: string | null): string {
  if (!iso) {
    return "never";
  }
  const then = new Date(iso).getTime();
  if (Number.isNaN(then)) {
    return "unknown";
  }
  const seconds = Math.round((Date.now() - then) / 1000);
  if (seconds < 10) {
    return "just now";
  }
  if (seconds < 60) {
    return `${seconds}s ago`;
  }
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) {
    return `${minutes}m ago`;
  }
  const hours = Math.round(minutes / 60);
  if (hours < 24) {
    return `${hours}h ago`;
  }
  const days = Math.round(hours / 24);
  if (days < 7) {
    return `${days}d ago`;
  }
  return new Date(iso).toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
  });
}

export function formatTime(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return "unknown";
  }
  return date.toLocaleTimeString(undefined, {
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function plural(count: number, singular: string, pluralForm = `${singular}s`): string {
  return count === 1 ? singular : pluralForm;
}

export function severityLabel(severity: Severity): string {
  switch (severity) {
    case "error":
      return "Error";
    case "warning":
      return "Warning";
    case "information":
      return "Info";
    default:
      return "Hint";
  }
}

export function healthTone(score: number): "good" | "fair" | "poor" {
  if (score >= 90) {
    return "good";
  }
  if (score >= 70) {
    return "fair";
  }
  return "poor";
}

export function languageColor(language: string): string {
  switch (language.toLowerCase()) {
    case "typescript":
      return "#6ba4ff";
    case "javascript":
      return "#f2d95c";
    case "rust":
      return "#f2a36b";
    case "python":
      return "#71c7a6";
    case "go":
      return "#69d6e8";
    case "kotlin":
      return "#c792ea";
    case "java":
      return "#ff9e64";
    case "c#":
      return "#a7c7ff";
    case "php":
      return "#a78bfa";
    case "ruby":
      return "#ff7b72";
    default:
      return "#aab4c4";
  }
}

export function initials(name: string): string {
  const parts = name.split(/[-_.\s]+/).filter(Boolean);
  if (parts.length === 0) {
    return "?";
  }
  if (parts.length === 1) {
    return parts[0].slice(0, 2).toUpperCase();
  }
  return `${parts[0][0]}${parts[1][0]}`.toUpperCase();
}

export function shortPath(path: string, segments = 3): string {
  const normalized = path.replace(/\\/g, "/");
  const parts = normalized.split("/").filter(Boolean);
  if (parts.length <= segments) {
    return normalized;
  }
  return `…/${parts.slice(-segments).join("/")}`;
}
