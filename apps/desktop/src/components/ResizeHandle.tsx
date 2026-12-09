import type {
  KeyboardEvent as ReactKeyboardEvent,
  PointerEvent as ReactPointerEvent,
} from "react";

import { cn } from "../lib/utils";

interface ResizeHandleProps {
  orientation: "vertical" | "horizontal";
  value: number;
  min: number;
  max: number;
  label: string;
  onPointerDown: (event: ReactPointerEvent<HTMLDivElement>) => void;
  onStep: (delta: number) => void;
}

export function ResizeHandle({
  orientation,
  value,
  min,
  max,
  label,
  onPointerDown,
  onStep,
}: ResizeHandleProps) {
  const vertical = orientation === "vertical";

  const onKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? 24 : 8;
    if (vertical) {
      if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
        event.preventDefault();
        onStep(event.key === "ArrowLeft" ? -step : step);
      }
      return;
    }
    if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      event.preventDefault();
      onStep(event.key === "ArrowUp" ? -step : step);
    }
  };

  return (
    <div
      className={cn(
        "resize-handle group relative z-20 outline-none",
        vertical
          ? "vertical absolute inset-y-0 right-0 w-1 cursor-col-resize"
          : "horizontal h-1 w-full shrink-0 cursor-row-resize"
      )}
      role="separator"
      aria-label={label}
      aria-orientation={orientation}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={Math.round(value)}
      tabIndex={0}
      onPointerDown={onPointerDown}
      onKeyDown={onKeyDown}
    >
      <span
        className={cn(
          "absolute bg-primary opacity-0 transition-opacity group-hover:opacity-70 group-focus-visible:opacity-100",
          vertical
            ? "inset-y-0 right-0 w-px"
            : "inset-x-0 top-1/2 h-px -translate-y-1/2"
        )}
        aria-hidden="true"
      />
    </div>
  );
}
