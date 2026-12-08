import { Inbox, type LucideIcon } from "lucide-react";
import type { ReactNode } from "react";

interface EmptyStateProps {
  icon?: LucideIcon;
  title: string;
  description: string;
  action?: ReactNode;
}

export function EmptyState({
  icon: Icon = Inbox,
  title,
  description,
  action,
}: EmptyStateProps) {
  return (
    <div className="empty-state">
      <Icon size={16} className="empty-icon" aria-hidden="true" />
      <div className="empty-copy">
        <strong>{title}</strong>
        <span>{description}</span>
      </div>
      {action ? <div className="empty-action">{action}</div> : null}
    </div>
  );
}
