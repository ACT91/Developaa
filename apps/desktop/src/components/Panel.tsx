import type { ReactNode } from "react";

import { cn } from "../lib/utils";

interface PanelProps {
  title?: ReactNode;
  meta?: ReactNode;
  action?: ReactNode;
  flush?: boolean;
  className?: string;
  children: ReactNode;
}

export function Panel({
  title,
  meta,
  action,
  flush = false,
  className,
  children,
}: PanelProps) {
  return (
    <section
      className={cn(
        "flex min-h-0 flex-col overflow-hidden rounded-lg border border-line bg-surface",
        className
      )}
    >
      {title || meta || action ? (
        <header className="flex h-9 shrink-0 items-center justify-between gap-3 border-b border-line bg-raised/60 px-3">
          <div className="flex min-w-0 items-center gap-2">
            {title ? (
              <h2 className="truncate text-[11.5px] font-medium text-foreground">
                {title}
              </h2>
            ) : null}
            {meta ? (
              <span className="text-[10px] tabular-nums text-muted-foreground">
                {meta}
              </span>
            ) : null}
          </div>
          {action ? (
            <div className="flex shrink-0 items-center gap-1">{action}</div>
          ) : null}
        </header>
      ) : null}
      <div className={cn("min-h-0", flush ? "flex-1" : "flex-1 p-3")}>
        {children}
      </div>
    </section>
  );
}
