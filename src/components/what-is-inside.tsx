import { ChevronRightIcon } from "lucide-react";
import { useState } from "react";
import { cn } from "cn";
import type { Item, ItemId } from "@/bindings";
import { GlyphIcon } from "@/components/item-icon";
import { SelectBox } from "@/components/select-box";
import { SizeCell } from "@/components/size-cell";
import { Button } from "@/components/ui/button";
import { knownSize, type Measurements } from "@/hooks/use-scan";
import { formatBytes, formatCount } from "@/lib/format";
import { kindIcon } from "@/lib/icons";
import { type Parents, totalSize } from "@/lib/items";
import { kindGroups } from "@/lib/kinds";

export function WhatIsInside({
  item,
  inside,
  parents,
  measurements,
  selected,
  onSelect,
}: {
  item: Item;
  inside: Item[];
  parents: Parents;
  measurements: Measurements;
  selected: ReadonlySet<ItemId>;
  onSelect: (ids: ItemId[], checked: boolean) => void;
}) {
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const size = (each: Item) => knownSize(measurements[each.id]);

  function toggle(kind: string) {
    setOpen((current) => {
      const next = new Set(current);
      if (!next.delete(kind)) next.add(kind);
      return next;
    });
  }

  return (
    <section className="flex flex-col gap-2 px-4">
      <h3 className="flex items-baseline justify-between gap-4">
        <span className="font-heading text-base font-medium">
          What is inside
        </span>
        <span className="text-muted-foreground tabular-nums">
          {formatBytes(totalSize(inside, parents, size))} can be cleaned
        </span>
      </h3>
      <ul className="divide-y overflow-hidden rounded-xl border">
        {kindGroups(inside, parents, size).map((group) => (
          <li key={group.kind}>
            <div className="flex items-center gap-1 pl-3">
              <SelectBox
                label={`Select every ${group.kind} in ${item.name}`}
                ids={group.items.map((each) => each.id)}
                selected={selected}
                onSelect={onSelect}
              />
              <Button
                variant="ghost"
                className="h-10 min-w-0 flex-1 justify-start gap-2 rounded-none px-2 font-normal aria-expanded:bg-transparent"
                aria-expanded={open.has(group.kind)}
                onClick={() => toggle(group.kind)}
              >
                <GlyphIcon icon={kindIcon(group.kind)} />
                <span className="truncate font-medium">{group.kind}</span>
                <span className="text-muted-foreground tabular-nums">
                  {formatCount(group.items.length)}
                </span>
                <span className="ml-auto tabular-nums">
                  {formatBytes(group.size)}
                </span>
                <ChevronRightIcon
                  className={cn(
                    "text-muted-foreground transition-transform",
                    open.has(group.kind) && "rotate-90",
                  )}
                />
              </Button>
            </div>
            {open.has(group.kind) && (
              <ul className="border-t bg-recess py-1">
                {[...group.items]
                  .sort((a, b) => size(b) - size(a))
                  .map((each) => {
                    const path = each.path.slice(item.path.length + 1);
                    return (
                      <li key={each.id}>
                        <label className="flex items-center gap-3 py-1.5 pr-8 pl-9 hover:bg-muted">
                          <SelectBox
                            label={`Select ${path}`}
                            ids={[each.id]}
                            selected={selected}
                            onSelect={onSelect}
                          />
                          <span
                            className="min-w-0 flex-1 truncate font-mono text-xs"
                            title={each.path}
                          >
                            {path}
                          </span>
                          <SizeCell measurement={measurements[each.id]} />
                        </label>
                      </li>
                    );
                  })}
              </ul>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}
