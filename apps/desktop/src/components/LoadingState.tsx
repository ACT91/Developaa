export function LoadingState({ label = "Loading workspace…" }: { label?: string }) {
  return (
    <div className="loading-state" role="status">
      <div className="loading-orbit" aria-hidden="true">
        <span />
        <span />
        <span />
      </div>
      <p>{label}</p>
    </div>
  );
}

export function Splash() {
  return (
    <div className="splash">
      <div className="splash-mark">D</div>
      <strong>developaa</strong>
      <span>Waking up your local intelligence engine…</span>
    </div>
  );
}
