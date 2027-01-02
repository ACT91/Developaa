import { Spinner } from "./ui/spinner";

export function LoadingState({
  label = "Loading workspace…",
}: {
  label?: string;
}) {
  return (
    <div
      role="status"
      aria-live="polite"
      className="flex items-center gap-2.5 px-3 py-4 text-[11px] text-muted-foreground"
    >
      <Spinner className="size-3.5 text-muted-foreground" aria-hidden="true" />
      <span>{label}</span>
    </div>
  );
}
