import type { ReactNode } from "react";

import { cn } from "../lib/utils";

type StatTone = "default" | "error" | "warning" | "success" | "accent";

export interface StatStripItem {
  label: string;
  value: ReactNode;
  detail?: ReactNode;
  tone?: StatTone;
  detailTone?: StatTone;
  meter?: number;
}

const TONE_TEXT: Record<StatTone, string> = {
  default: "text-foreground",
  accent: "text-info",
  success: "text-success",
  warning: "text-warning",
  error: "text-destructive",
};

const TONE_METER: Record<StatTone, string> = {
  default: "bg-primary",
  accent: "bg-info",
  success: "bg-success",
  warning: "bg-warning",
  error: "bg-destructive",
};

export function StatStrip({
  items,
  band = false,
}: {
  items: StatStripItem[];
  band?: boolean;
}) {
  return (
    <div
      className={cn(
        "stat-strip mb-3 overflow-hidden rounded-lg border border-line bg-raised",
        band ? "band grid grid-cols-4 max-[1120px]:grid-cols-2" : "flex"
      )}
    >
      {items.map((item) => {
        const tone = item.tone ?? "default";
        const detailTone = item.detailTone ?? "default";
        return (
          <div
            className="stat min-w-0 flex-1 border-r border-line px-3.5 py-2 last:border-r-0 max-[1120px]:[&:nth-child(2n)]:border-r-0 max-[1120px]:[&:nth-child(-n+2)]:border-b max-[1120px]:[&:nth-child(-n+2)]:border-line"
            key={item.label}
          >
            <span className="block truncate text-[10px] font-medium text-muted-foreground">
              {item.label}
            </span>
            <span className="mt-0.5 flex items-baseline gap-2">
              <span
                className={cn(
                  "truncate text-[15px] leading-5 font-semibold tracking-tight tabular-nums",
                  TONE_TEXT[tone]
                )}
              >
                {item.value}
              </span>
              {item.detail !== undefined ? (
                <span
                  className={cn(
                    "ml-auto shrink-0 truncate text-[10px] tabular-nums",
                    detailTone === "default"
                      ? "text-muted-foreground"
                      : TONE_TEXT[detailTone]
                  )}
                >
                  {item.detail}
                </span>
              ) : null}
            </span>
            {item.meter !== undefined ? (
              <span className="mt-1.5 block h-[3px] overflow-hidden rounded-full bg-line-strong/60">
                <span
                  className={cn(
                    "block h-full rounded-full",
                    TONE_METER[tone]
                  )}
                  style={{
                    width: `${Math.max(0, Math.min(100, item.meter))}%`,
                  }}
                />
              </span>
            ) : null}
          </div>
        );
      })}
    </div>
  );
}
