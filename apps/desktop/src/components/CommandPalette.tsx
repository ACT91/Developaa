import { CornerDownLeft, Search } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";

import { cn } from "../lib/utils";

export interface PaletteCommand {
  id: string;
  label: string;
  detail?: string;
  keywords?: string;
  run: () => void;
}

interface CommandPaletteProps {
  open: boolean;
  commands: PaletteCommand[];
  onClose: () => void;
}

export function CommandPalette({
  open,
  commands,
  onClose,
}: CommandPaletteProps) {
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) {
      return;
    }
    setQuery("");
    setActiveIndex(0);
    const timer = window.setTimeout(() => inputRef.current?.focus(), 0);
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open, onClose]);

  const filtered = useMemo(() => {
    const normalized = query.trim().toLowerCase();
    if (!normalized) {
      return commands;
    }
    return commands.filter((command) =>
      `${command.label} ${command.detail ?? ""} ${command.keywords ?? ""}`
        .toLowerCase()
        .includes(normalized)
    );
  }, [commands, query]);

  if (!open) {
    return null;
  }

  const run = (command: PaletteCommand) => {
    onClose();
    command.run();
  };

  return (
    <div
      className="palette-overlay fixed inset-0 z-[100] flex items-start justify-center bg-black/30 px-4 pt-14 pb-4"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div
        className="command-palette flex max-h-[min(480px,72vh)] w-full max-w-[640px] flex-col overflow-hidden rounded-md border border-line-strong bg-surface shadow-2xl"
        role="dialog"
        aria-modal="true"
        aria-label="Command palette"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <div className="palette-input-row flex h-11 shrink-0 items-center gap-2 border-b border-line px-3 text-muted-foreground">
          <Search size={14} aria-hidden="true" className="shrink-0" />
          <input
            ref={inputRef}
            value={query}
            onChange={(event) => {
              setQuery(event.target.value);
              setActiveIndex(0);
            }}
            onKeyDown={(event) => {
              if (event.key === "ArrowDown") {
                event.preventDefault();
                setActiveIndex((index) =>
                  Math.min(filtered.length - 1, index + 1)
                );
              } else if (event.key === "ArrowUp") {
                event.preventDefault();
                setActiveIndex((index) => Math.max(0, index - 1));
              } else if (event.key === "Enter") {
                event.preventDefault();
                const command = filtered[activeIndex];
                if (command) {
                  run(command);
                }
              }
            }}
            placeholder="Type a command or search projects…"
            aria-label="Command palette input"
            className="h-full min-w-0 flex-1 border-0 bg-transparent text-[12px] text-foreground outline-none placeholder:text-faint"
          />
          <kbd className="rounded-[3px] border border-line bg-raised px-1.5 py-px font-mono text-[9px] text-faint">
            Esc
          </kbd>
        </div>

        <div
          className="palette-results min-h-0 flex-1 overflow-y-auto p-1"
          role="listbox"
        >
          {filtered.length === 0 ? (
            <p className="palette-empty px-3 py-6 text-center text-[11px] text-muted-foreground">
              No matching commands.
            </p>
          ) : (
            filtered.slice(0, 40).map((command, index) => (
              <button
                key={command.id}
                type="button"
                role="option"
                aria-selected={index === activeIndex}
                className={cn(
                  "palette-item flex h-8 w-full items-center gap-3 rounded-[4px] px-2.5 text-left text-[11.5px] text-muted-foreground",
                  index === activeIndex && "active bg-accent text-foreground"
                )}
                onMouseEnter={() => setActiveIndex(index)}
                onClick={() => run(command)}
              >
                <span className="palette-label min-w-0 flex-1 truncate">
                  {command.label}
                </span>
                {command.detail ? (
                  <span className="palette-detail shrink-0 max-w-[180px] truncate text-[9.5px] text-faint">
                    {command.detail}
                  </span>
                ) : null}
                {index === activeIndex ? (
                  <CornerDownLeft
                    size={12}
                    className="palette-enter shrink-0 text-info"
                  />
                ) : null}
              </button>
            ))
          )}
        </div>

        <footer className="palette-footer flex h-8 shrink-0 items-center gap-4 border-t border-line bg-raised/50 px-3 text-[9.5px] text-faint">
          <span className="flex items-center gap-1">
            <kbd className="rounded-[2px] border border-line bg-surface px-1 font-mono">
              ↑
            </kbd>
            <kbd className="rounded-[2px] border border-line bg-surface px-1 font-mono">
              ↓
            </kbd>{" "}
            navigate
          </span>
          <span className="flex items-center gap-1">
            <kbd className="rounded-[2px] border border-line bg-surface px-1 font-mono">
              Enter
            </kbd>{" "}
            run
          </span>
          <span className="flex items-center gap-1">
            <kbd className="rounded-[2px] border border-line bg-surface px-1 font-mono">
              Esc
            </kbd>{" "}
            close
          </span>
        </footer>
      </div>
    </div>
  );
}
