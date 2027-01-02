import { Inbox, type LucideIcon } from "lucide-react";
import type { ReactNode } from "react";

import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "./ui/empty";

interface EmptyStateProps {
  icon?: LucideIcon;
  title: string;
  description: string;
  action?: ReactNode;
  variant?: "compact" | "page";
}

export function EmptyState({
  icon: Icon = Inbox,
  title,
  description,
  action,
  variant = "compact",
}: EmptyStateProps) {
  if (variant === "page") {
    return (
      <Empty className="gap-3 rounded-lg border border-line bg-surface p-10 text-center md:p-10">
        <EmptyHeader className="max-w-[460px] gap-1.5">
          <EmptyMedia variant="icon" className="mb-1 size-9 rounded-lg">
            <Icon size={22} strokeWidth={1.5} className="text-faint" aria-hidden="true" />
          </EmptyMedia>
          <EmptyTitle className="text-[13px] font-medium tracking-normal">
            {title}
          </EmptyTitle>
          <EmptyDescription className="text-[11px] leading-relaxed">
            {description}
          </EmptyDescription>
        </EmptyHeader>
        {action ? (
          <EmptyContent className="max-w-none flex-row justify-center">
            {action}
          </EmptyContent>
        ) : null}
      </Empty>
    );
  }

  return (
    <Empty className="flex-row items-start justify-start gap-3 rounded-none border-0 p-4 text-left md:p-4">
      <EmptyMedia
        variant="icon"
        className="mt-0.5 size-7 shrink-0 rounded-md border border-line bg-raised text-faint [&_svg:not([class*='size-'])]:size-[15px]"
      >
        <Icon aria-hidden="true" className="text-faint" />
      </EmptyMedia>
      <EmptyHeader className="max-w-none flex-1 items-start gap-0.5 text-left">
        <EmptyTitle className="text-[11.5px] leading-snug font-medium tracking-normal text-foreground">
          {title}
        </EmptyTitle>
        <EmptyDescription className="text-[11px] leading-relaxed">
          {description}
        </EmptyDescription>
      </EmptyHeader>
      {action ? (
        <EmptyContent className="ml-auto w-auto max-w-none shrink-0 flex-row items-center">
          {action}
        </EmptyContent>
      ) : null}
    </Empty>
  );
}
