import { CornerDownLeft } from "lucide-react";
import { useEffect, useState } from "react";

import {
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "./ui/command";
import { Kbd, KbdGroup } from "./ui/kbd";
import { Separator } from "./ui/separator";

export interface PaletteCommand {
  id: string;
  label: string;
  detail?: string;
  keywords?: string;
  run: () => void;
}

interface CommandPaletteProps {
  open: boolean;
  commands: PaletteCommand[];
  onClose: () => void;
}

export function CommandPalette({
  open,
  commands,
  onClose,
}: CommandPaletteProps) {
  const [query, setQuery] = useState("");

  useEffect(() => {
    if (open) setQuery("");
  }, [open]);

  const run = (command: PaletteCommand) => {
    onClose();
    command.run();
  };

  return (
    <CommandDialog
      open={open}
      onOpenChange={(next) => {
        if (!next) onClose();
      }}
      title="Command palette"
      description="Search for a command or project to run."
      showCloseButton={false}
      className="palette-dialog top-14 translate-y-0 flex max-w-[640px] flex-col gap-0 overflow-hidden rounded-md border-line-strong bg-surface p-0 shadow-2xl sm:max-w-[640px]"
    >
      <CommandInput
        value={query}
        onValueChange={setQuery}
        placeholder="Type a command or search projects…"
        aria-label="Command palette input"
        className="text-[12px] text-foreground placeholder:text-faint"
      />

      <CommandList className="palette-results max-h-[min(360px,60vh)]">
        <CommandEmpty className="palette-empty py-6 text-[11px] text-muted-foreground">
          No matching commands.
        </CommandEmpty>
        <CommandGroup className="px-1! py-1">
          {commands.map((command) => (
            <CommandItem
              key={command.id}
              value={`${command.label} ${command.detail ?? ""} ${command.keywords ?? ""}`}
              onSelect={() => run(command)}
              className="palette-item group gap-3 rounded-[4px] px-2.5! py-1.5! text-[11.5px] text-muted-foreground"
            >
              <span className="palette-label min-w-0 flex-1 truncate">
                {command.label}
              </span>
              {command.detail ? (
                <span className="palette-detail max-w-[180px] shrink-0 truncate text-[9.5px] text-faint">
                  {command.detail}
                </span>
              ) : null}
              <CornerDownLeft aria-hidden="true"
                size={12}
                className="palette-enter size-3! shrink-0 text-info opacity-0 group-data-[selected=true]:opacity-100"
              />
            </CommandItem>
          ))}
        </CommandGroup>
      </CommandList>

      <Separator />

      <footer className="palette-footer flex h-8 shrink-0 items-center gap-4 bg-raised/50 px-3 text-[9.5px] text-faint">
        <span className="flex items-center gap-1">
          <KbdGroup>
            <Kbd className="h-4 min-w-4 rounded-[2px] border border-line bg-surface px-1 font-mono text-[9px]">
              ↑
            </Kbd>
            <Kbd className="h-4 min-w-4 rounded-[2px] border border-line bg-surface px-1 font-mono text-[9px]">
              ↓
            </Kbd>
          </KbdGroup>{" "}
          navigate
        </span>
        <span className="flex items-center gap-1">
          <Kbd className="h-4 min-w-4 rounded-[2px] border border-line bg-surface px-1 font-mono text-[9px]">
            Enter
          </Kbd>{" "}
          run
        </span>
        <span className="flex items-center gap-1">
          <Kbd className="h-4 min-w-4 rounded-[2px] border border-line bg-surface px-1 font-mono text-[9px]">
            Esc
          </Kbd>{" "}
          close
        </span>
      </footer>
    </CommandDialog>
  );
}
