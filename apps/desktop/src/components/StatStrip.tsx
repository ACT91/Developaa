import type { ReactNode } from "react";

type StatTone = "default" | "error" | "warning" | "success" | "accent";

export interface StatStripItem {
  label: string;
  value: ReactNode;
  detail?: ReactNode;
  tone?: StatTone;
  detailTone?: StatTone;
  meter?: number;
}

export function StatStrip({
  items,
  band = false,
}: {
  items: StatStripItem[];
  band?: boolean;
}) {
  return (
    <div className={`stat-strip${band ? " band" : ""}`}>
      {items.map((item) => {
        const tone = item.tone ?? "default";
        const detailTone = item.detailTone ?? "default";
        return (
          <div className="stat" data-tone={tone} key={item.label}>
            <span className="stat-label">{item.label}</span>
            <span className="stat-main">
              <span className="stat-value">{item.value}</span>
              {item.detail !== undefined ? (
                <span className="stat-detail" data-tone={detailTone}>
                  {item.detail}
                </span>
              ) : null}
            </span>
            {item.meter !== undefined ? (
              <span className="stat-meter">
                <span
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
