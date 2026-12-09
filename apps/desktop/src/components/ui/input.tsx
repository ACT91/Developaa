import type { ComponentProps } from "react";

import { cn } from "../../lib/utils";

function Input({ className, type, ...props }: ComponentProps<"input">) {
  return (
    <input
      type={type}
      data-slot="input"
      className={cn(
        "h-7 w-full min-w-0 rounded-[4px] border border-line bg-surface px-2 text-[11.5px] text-foreground outline-none placeholder:text-faint focus:border-line-strong disabled:opacity-50",
        className
      )}
      {...props}
    />
  );
}

export { Input };
