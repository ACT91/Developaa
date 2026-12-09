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
    <div className="flex items-start gap-3 px-4 py-6 text-muted-foreground">
      <span className="mt-0.5 grid size-7 shrink-0 place-items-center rounded-md border border-line bg-raised text-faint">
        <Icon size={15} aria-hidden="true" />
      </span>
      <div className="min-w-0">
        <strong className="block text-[11.5px] font-medium text-foreground">
          {title}
        </strong>
        <span className="mt-0.5 block max-w-2xl text-[11px] leading-relaxed">
          {description}
        </span>
      </div>
      {action ? <div className="ml-auto shrink-0">{action}</div> : null}
    </div>
  );
}
