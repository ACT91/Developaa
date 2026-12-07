import type { CSSProperties } from "react";

import { healthTone } from "../lib/format";

interface HealthRingProps {
  score: number;
  size?: number;
  stroke?: number;
  label?: string;
}

export function HealthRing({
  score,
  size = 96,
  stroke = 9,
  label = "health",
}: HealthRingProps) {
  const radius = (100 - stroke * 2) / 2;
  const circumference = 2 * Math.PI * radius;
  const normalized = Math.max(0, Math.min(100, score));
  const offset = circumference * (1 - normalized / 100);
  const tone = healthTone(normalized);

  return (
    <div
      className={`health-ring health-${tone}`}
      style={
        {
          width: size,
          height: size,
          "--ring-size": `${size}px`,
        } as CSSProperties
      }
      role="img"
      aria-label={`${normalized} ${label}`}
    >
      <svg viewBox="0 0 100 100" width={size} height={size}>
        <circle
          className="ring-track"
          cx="50"
          cy="50"
          r={radius}
          fill="none"
          strokeWidth={stroke}
        />
        <circle
          className="ring-value"
          cx="50"
          cy="50"
          r={radius}
          fill="none"
          strokeWidth={stroke}
          strokeDasharray={circumference}
          strokeDashoffset={offset}
          strokeLinecap="round"
          transform="rotate(-90 50 50)"
        />
      </svg>
      <div className="ring-content">
        <strong>{normalized}</strong>
        <span>{label}</span>
      </div>
    </div>
  );
}
