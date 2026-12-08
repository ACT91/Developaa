import type { ReactNode } from "react";

interface PanelProps {
  title?: ReactNode;
  meta?: ReactNode;
  action?: ReactNode;
  flush?: boolean;
  className?: string;
  children: ReactNode;
}

export function Panel({
  title,
  meta,
  action,
  flush = false,
  className,
  children,
}: PanelProps) {
  const classes = ["panel", className].filter(Boolean).join(" ");
  return (
    <section className={classes}>
      {title || meta || action ? (
        <header className="panel-head">
          <div className="panel-heading">
            {title ? <h2 className="panel-title">{title}</h2> : null}
            {meta ? <span className="panel-meta">{meta}</span> : null}
          </div>
          {action ? <div className="panel-actions">{action}</div> : null}
        </header>
      ) : null}
      <div className={flush ? "panel-body flush" : "panel-body"}>
        {children}
      </div>
    </section>
  );
}
