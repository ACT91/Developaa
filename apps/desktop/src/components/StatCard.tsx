import type { LucideIcon } from "lucide-react";

interface StatCardProps {
  label: string;
  value: string | number;
  hint: string;
  icon: LucideIcon;
  tone?: "neutral" | "error" | "warning" | "success" | "accent";
  spark?: number[];
}

export function StatCard({
  label,
  value,
  hint,
  icon: Icon,
  tone = "neutral",
  spark,
}: StatCardProps) {
  return (
    <div className={`stat-card tone-${tone}`}>
      <div className="stat-top">
        <span className="stat-icon">
          <Icon size={17} />
        </span>
        <span className="stat-label">{label}</span>
      </div>
      <div className="stat-value">{value}</div>
      <div className="stat-hint">{hint}</div>
      {spark ? (
        <div className="spark-bars" aria-hidden="true">
          {spark.map((height, index) => (
            <span key={index} style={{ height: `${height}%` }} />
          ))}
        </div>
      ) : null}
    </div>
  );
}
