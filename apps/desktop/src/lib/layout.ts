import { useCallback, useEffect, useState } from "react";
import type { PointerEvent as ReactPointerEvent } from "react";

export const EXPLORER_WIDTH_MIN = 220;
export const EXPLORER_WIDTH_MAX = 380;
export const EXPLORER_WIDTH_DEFAULT = 256;

export const PANEL_HEIGHT_MIN = 120;
export const PANEL_HEIGHT_DEFAULT = 188;

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

export function panelHeightMax(): number {
  return Math.max(260, Math.round(window.innerHeight * 0.55));
}

export function loadLayoutSize(
  key: string,
  fallback: number,
  min: number,
  max: number
): number {
  try {
    const stored = Number(window.localStorage.getItem(key));
    if (Number.isFinite(stored) && stored > 0) {
      return clamp(stored, min, max);
    }
  } catch {
    // Layout persistence is best-effort.
  }
  return fallback;
}

export function saveLayoutSize(key: string, value: number) {
  try {
    window.localStorage.setItem(key, String(Math.round(value)));
  } catch {
    // Layout persistence is best-effort.
  }
}

interface ResizeOptions {
  storageKey: string;
  initial: number;
  min: number;
  max: number | (() => number);
  axis: "x" | "y";
  invert?: boolean;
}

export function useResize({
  storageKey,
  initial,
  min,
  max,
  axis,
  invert = false,
}: ResizeOptions) {
  const readMax = useCallback(
    () => (typeof max === "function" ? max() : max),
    [max]
  );
  const [size, setSize] = useState(() =>
    loadLayoutSize(storageKey, initial, min, readMax())
  );

  useEffect(() => {
    saveLayoutSize(storageKey, size);
  }, [size, storageKey]);

  useEffect(() => {
    const onWindowResize = () => {
      setSize((current) => clamp(current, min, readMax()));
    };
    window.addEventListener("resize", onWindowResize);
    return () => window.removeEventListener("resize", onWindowResize);
  }, [min, readMax]);

  const startResize = useCallback(
    (event: ReactPointerEvent<HTMLDivElement>) => {
      if (event.button !== 0) {
        return;
      }

      event.preventDefault();
      const start = axis === "x" ? event.clientX : event.clientY;
      const origin = size;
      const limit = readMax();

      const onMove = (moveEvent: PointerEvent) => {
        const current =
          axis === "x" ? moveEvent.clientX : moveEvent.clientY;
        const delta = (current - start) * (invert ? -1 : 1);
        setSize(clamp(origin + delta, min, limit));
      };

      const stop = () => {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", stop);
        window.removeEventListener("pointercancel", stop);
        document.body.classList.remove("is-resizing");
        delete document.body.dataset.resizeAxis;
      };

      document.body.classList.add("is-resizing");
      document.body.dataset.resizeAxis = axis;
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", stop);
      window.addEventListener("pointercancel", stop);
    },
    [axis, invert, min, readMax, size]
  );

  const step = useCallback(
    (delta: number) => {
      setSize((current) =>
        clamp(current + delta * (invert ? -1 : 1), min, readMax())
      );
    },
    [invert, min, readMax]
  );

  return { size, startResize, step, max: readMax() };
}
