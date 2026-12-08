import type { ReactNode } from "react";

export interface StatStripItem {
  label: string;
  value: ReactNode;
  hint?: ReactNode;
  tone?: "default" | "error" | "warning" | "success" | "accent";
  meter?: number;
}

export function StatStrip({ items }: { items: StatStripItem[] }) {
  return (
    <div className="stat-strip">
      {items.map((item) => {
        const tone = item.tone ?? "default";
        return (
          <div className="stat" data-tone={tone} key={item.label}>
            <span className="stat-label">{item.label}</span>
            <span className="stat-value">{item.value}</span>
            {item.meter !== undefined ? (
              <span className="stat-meter">
                <span
                  style={{
                    width: `${Math.max(0, Math.min(100, item.meter))}%`,
                  }}
                />
              </span>
            ) : null}
            {item.hint ? <span className="stat-hint">{item.hint}</span> : null}
          </div>
        );
      })}
    </div>
  );
}
