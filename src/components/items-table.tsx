import { ChevronRightIcon, Trash2Icon } from "lucide-react";
import { useState } from "react";
import type { Item, ItemId } from "@/bindings";
import { FactInline } from "@/components/fact";
import { GlyphIcon, ItemIcon } from "@/components/item-icon";
import { RiskBadge } from "@/components/risk-badge";
import { SizeCell } from "@/components/size-cell";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Progress } from "@/components/ui/progress";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { VerdictBadge } from "@/components/verdict";
import { knownSize, type Measurements } from "@/hooks/use-scan";
import { formatAge, formatBytes, formatDate } from "@/lib/format";
import { isStackFact, kindIcon, projectKinds } from "@/lib/icons";
import {
  cleanable,
  outermost,
  parentsOf,
  type TreeRow,
  tree,
} from "@/lib/items";
import { deletesWhole } from "@/lib/plan";
import { cn } from "@/lib/utils";

/** Measured items first, biggest first; the rest keep the engine's order. */
function sortBySize(items: Item[], measurements: Measurements) {
  const rank = (item: Item) => {
    const measurement = measurements[item.id];
    return measurement?.status === "done" ? measurement.size : -1;
  };
  return [...items].sort((a, b) => rank(b) - rank(a));
}

/** The rows whose parents are all expanded. */
function visibleRows(rows: TreeRow[], expanded: ReadonlySet<ItemId>) {
  const visible: TreeRow[] = [];
  let hiddenBelow = Infinity;
  for (const row of rows) {
    if (row.depth > hiddenBelow) continue;
    hiddenBelow = Infinity;
    visible.push(row);
    if (row.subtree.length > 1 && !expanded.has(row.item.id)) {
      hiddenBelow = row.depth;
    }
  }
  return visible;
}

/**
 * The items as a tree: each item hangs under the item whose folder holds it,
 * such as a `node_modules` under its repo. A row's checkbox selects what can
 * be cleaned in the row and below it. A project's Delete checkbox selects the
 * project itself, to delete it whole.
 */
export function ItemsTable({
  items,
  all,
  measurements,
  selected,
  onSelect,
  onOpen,
}: {
  items: Item[];
  all: Item[];
  measurements: Measurements;
  selected: ReadonlySet<ItemId>;
  onSelect: (ids: ItemId[], checked: boolean) => void;
  onOpen: (id: ItemId) => void;
}) {
  const [expanded, setExpanded] = useState<ReadonlySet<ItemId>>(new Set());
  const parents = parentsOf(all);
  const rows = tree(items, parents, (list) => sortBySize(list, measurements));
  const biggest = Math.max(
    1,
    ...items.map((item) => knownSize(measurements[item.id])),
  );
  const sizeOf = (list: Item[]) =>
    outermost(list, parents).reduce(
      (sum, item) => sum + knownSize(measurements[item.id]),
      0,
    );
  const dated = items.some((item) => item.lastChange != null);
  const judged = items.some((item) => item.verdict != null);
  const wholes = items.some(deletesWhole);

  function toggle(id: ItemId) {
    setExpanded((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }

  // The header sticks to the top of the page as it scrolls, so the table's
  // container must not scroll on its own.
  return (
    <div className="*:data-[slot=table-container]:overflow-visible">
      <Table>
        <TableHeader className="[&_th]:sticky [&_th]:top-0 [&_th]:z-10 [&_th]:bg-background [&_th]:shadow-[inset_0_-1px_0_var(--color-border)]">
          <TableRow className="border-b-0 hover:bg-transparent">
            <TableHead className="w-10">
              <SelectBox
                label="Select all"
                ids={items.filter(cleanable).map((item) => item.id)}
                selected={selected}
                onSelect={onSelect}
              />
            </TableHead>
            {wholes && (
              <TableHead className="w-10">
                <Tooltip>
                  <TooltipTrigger
                    render={<span className="flex w-fit" />}
                    aria-label="Delete the whole project"
                  >
                    <Trash2Icon className="size-4 text-destructive" />
                  </TooltipTrigger>
                  <TooltipContent>Delete the whole project</TooltipContent>
                </Tooltip>
              </TableHead>
            )}
            <TableHead>Name</TableHead>
            <TableHead>Kind</TableHead>
            <TableHead className="w-48">Size</TableHead>
            <TableHead>Risk</TableHead>
            {judged && <TableHead>Verdict</TableHead>}
            {dated && <TableHead>Last change</TableHead>}
            <TableHead>Key fact</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {visibleRows(rows, expanded).map(
            ({ item, parent, depth, subtree }) => {
              const measurement = measurements[item.id];
              // A project's languages and frameworks already show as its icon.
              const fact = item.facts.find((each) => !isStackFact(each));
              const inside = sizeOf(subtree.slice(1).filter(cleanable));
              const name = parent
                ? item.path.slice(parent.path.length + 1)
                : item.name;
              return (
                <TableRow
                  key={item.id}
                  className="cursor-default"
                  data-state={selected.has(item.id) ? "selected" : undefined}
                  onClick={() => onOpen(item.id)}
                >
                  <TableCell onClick={(event) => event.stopPropagation()}>
                    <SelectBox
                      label={`Select ${item.name}`}
                      ids={subtree.filter(cleanable).map((each) => each.id)}
                      selected={selected}
                      onSelect={onSelect}
                      empty={
                        projectKinds.has(item.kind)
                          ? "Nothing inside can be cleaned."
                          : "Nothing here can be cleaned."
                      }
                    />
                  </TableCell>
                  {wholes && (
                    <TableCell onClick={(event) => event.stopPropagation()}>
                      {deletesWhole(item) && (
                        <Tooltip>
                          <TooltipTrigger
                            render={<span className="flex w-fit" />}
                          >
                            <Checkbox
                              className="data-checked:border-destructive data-checked:bg-destructive dark:data-checked:bg-destructive"
                              aria-label={`Delete ${item.name}`}
                              checked={selected.has(item.id)}
                              onCheckedChange={(checked) =>
                                onSelect([item.id], checked)
                              }
                            />
                          </TooltipTrigger>
                          <TooltipContent>
                            Delete the whole project
                          </TooltipContent>
                        </Tooltip>
                      )}
                    </TableCell>
                  )}
                  <TableCell className="max-w-80 font-medium">
                    <div
                      className="flex items-center gap-1"
                      style={{ paddingLeft: `${depth * 1.5}rem` }}
                    >
                      {subtree.length > 1 ? (
                        <Button
                          variant="ghost"
                          size="icon-xs"
                          aria-label={`Show what is inside ${item.name}`}
                          aria-expanded={expanded.has(item.id)}
                          onClick={(event) => {
                            event.stopPropagation();
                            toggle(item.id);
                          }}
                        >
                          <ChevronRightIcon
                            className={cn(
                              "transition-transform",
                              expanded.has(item.id) && "rotate-90",
                            )}
                          />
                        </Button>
                      ) : (
                        <span className="size-6 shrink-0" />
                      )}
                      <ItemIcon item={item} />
                      <span className="ml-1 truncate" title={item.path}>
                        {name}
                      </span>
                    </div>
                  </TableCell>
                  <TableCell className="text-muted-foreground">
                    <span className="inline-flex items-center gap-1.5">
                      <GlyphIcon icon={kindIcon(item.kind)} />
                      {item.kind}
                    </span>
                  </TableCell>
                  <TableCell>
                    <div className="flex flex-col gap-1.5">
                      <SizeCell measurement={measurement} />
                      <Progress
                        value={(knownSize(measurement) / biggest) * 100}
                      />
                      {inside > 0 && (
                        <span className="text-xs text-muted-foreground tabular-nums">
                          {formatBytes(inside)} can be cleaned
                        </span>
                      )}
                    </div>
                  </TableCell>
                  <TableCell>
                    <RiskBadge risk={item.risk} />
                  </TableCell>
                  {judged && (
                    <TableCell>
                      {item.verdict && <VerdictBadge verdict={item.verdict} />}
                    </TableCell>
                  )}
                  {dated && (
                    <TableCell
                      className="text-muted-foreground"
                      title={
                        item.lastChange != null
                          ? formatDate(item.lastChange)
                          : undefined
                      }
                    >
                      {item.lastChange != null && formatAge(item.lastChange)}
                    </TableCell>
                  )}
                  <TableCell className="max-w-64 text-muted-foreground">
                    {fact && <FactInline fact={fact} />}
                  </TableCell>
                </TableRow>
              );
            },
          )}
        </TableBody>
      </Table>
    </div>
  );
}

/**
 * A checkbox for a group of items: checked when all are selected. With
 * nothing to select it is off, and `empty`, if given, says why on hover.
 */
export function SelectBox({
  label,
  ids,
  selected,
  onSelect,
  empty,
}: {
  label: string;
  ids: ItemId[];
  selected: ReadonlySet<ItemId>;
  onSelect: (ids: ItemId[], checked: boolean) => void;
  empty?: string;
}) {
  const count = ids.filter((id) => selected.has(id)).length;
  const box = (
    <Checkbox
      aria-label={label}
      disabled={ids.length === 0}
      checked={ids.length > 0 && count === ids.length}
      indeterminate={count > 0 && count < ids.length}
      onCheckedChange={(checked) => onSelect(ids, checked)}
    />
  );
  if (ids.length > 0 || !empty) return box;
  // A disabled control gets no hover, so the tip hangs on a span around it.
  return (
    <Tooltip>
      <TooltipTrigger render={<span className="flex w-fit" />}>
        {box}
      </TooltipTrigger>
      <TooltipContent>{empty}</TooltipContent>
    </Tooltip>
  );
}
