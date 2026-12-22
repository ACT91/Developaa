import type {
  KeyboardEvent as ReactKeyboardEvent,
  PointerEvent as ReactPointerEvent,
} from "react";

import { cn } from "../lib/utils";
import { Separator } from "./ui/separator";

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
    <Separator
      decorative={false}
      orientation={orientation}
      className={cn(
        "resize-handle group relative z-20 cursor-col-resize border-0 bg-transparent p-0 outline-none data-[orientation=horizontal]:cursor-row-resize",
        vertical
          ? "vertical absolute inset-y-0 right-0 w-1 data-[orientation=vertical]:h-full data-[orientation=vertical]:w-1 data-[orientation=vertical]:bg-transparent"
          : "horizontal h-1 w-full shrink-0 data-[orientation=horizontal]:h-1 data-[orientation=horizontal]:w-full data-[orientation=horizontal]:bg-transparent"
      )}
      aria-label={label}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={Math.round(value)}
      tabIndex={0}
      onPointerDown={onPointerDown}
      onKeyDown={onKeyDown}
    >
      <span
        className={cn(
          "pointer-events-none absolute bg-primary opacity-0 transition-opacity group-hover:opacity-70 group-focus-visible:opacity-100",
          vertical
            ? "inset-y-0 right-0 w-px"
            : "inset-x-0 top-1/2 h-px -translate-y-1/2"
        )}
        aria-hidden="true"
      />
    </Separator>
  );
}
