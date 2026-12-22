import type { ReactNode } from "react";

import { cn } from "../lib/utils";
import { Card, CardHeader, CardTitle } from "./ui/card";
import { ScrollArea } from "./ui/scroll-area";
import { Separator } from "./ui/separator";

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
  return (
    <Card
      className={cn(
        "flex min-h-0 flex-col gap-0 overflow-hidden rounded-lg border border-line bg-surface py-0 text-card-foreground shadow-none",
        className
      )}
    >
      {title || meta || action ? (
        <>
          <CardHeader className="flex h-9 shrink-0 flex-row items-center justify-between gap-3 space-y-0 rounded-none bg-raised/60 px-3 py-0 [.border-b]:pb-0">
            <div className="flex min-w-0 items-center gap-2">
              {title ? (
                <CardTitle className="truncate text-[11.5px] leading-none font-medium text-foreground">
                  {title}
                </CardTitle>
              ) : null}
              {meta ? (
                <span className="text-[10px] tabular-nums text-muted-foreground">
                  {meta}
                </span>
              ) : null}
            </div>
            {action ? (
              <div className="flex shrink-0 items-center gap-1">{action}</div>
            ) : null}
          </CardHeader>
          <Separator />
        </>
      ) : null}
      {flush ? (
        <div className="min-h-0 flex-1">{children}</div>
      ) : (
        <ScrollArea className="flex-1">
          <div className="p-3">{children}</div>
        </ScrollArea>
      )}
    </Card>
  );
}
