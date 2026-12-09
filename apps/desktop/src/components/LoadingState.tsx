export function LoadingState({
  label = "Loading workspace…",
}: {
  label?: string;
}) {
  return (
    <div
      className="flex items-center gap-2.5 px-3 py-4 text-[11px] text-muted-foreground"
      role="status"
    >
      <span
        className="size-3.5 animate-spin rounded-full border-2 border-line-strong border-t-primary"
        aria-hidden="true"
      />
      <span>{label}</span>
    </div>
  );
}
