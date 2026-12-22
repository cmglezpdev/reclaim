import { ChevronRightIcon, Trash2Icon } from "lucide-react";
import { useState } from "react";
import type { Item, ItemId } from "@/bindings";
import { FactInline } from "@/components/fact";
import { GlyphIcon, ItemIcon } from "@/components/item-icon";
import { RiskBadge } from "@/components/risk-badge";
import { DeleteBox, SelectBox } from "@/components/select-box";
import { SizeCell } from "@/components/size-cell";
import { Button } from "@/components/ui/button";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { Toggle } from "@/components/ui/toggle";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { VerdictBadge } from "@/components/verdict";
import {
  knownSize,
  type Measurement,
  type Measurements,
} from "@/hooks/use-scan";
import { formatAge, formatBytes, formatCount, formatDate } from "@/lib/format";
import { isStackFact, kindIcon, projectKinds } from "@/lib/icons";
import {
  cleanable,
  parentsOf,
  totalSize,
  type TreeRow,
  tree,
} from "@/lib/items";
import { type KindGroup, kindGroups, kindLabel } from "@/lib/kinds";
import { deletesWhole } from "@/lib/plan";
import { cn } from "@/lib/utils";

function visibleRows(rows: TreeRow[], expanded: (id: ItemId) => boolean) {
  const visible: TreeRow[] = [];
  let hiddenBelow = Infinity;
  for (const row of rows) {
    if (row.depth > hiddenBelow) continue;
    hiddenBelow = Infinity;
    visible.push(row);
    if (row.subtree.length > 1 && !expanded(row.item.id)) {
      hiddenBelow = row.depth;
    }
  }
  return visible;
}

function cards(rows: TreeRow[]) {
  const list: TreeRow[][] = [];
  for (const row of rows) {
    if (row.depth === 0) list.push([row]);
    else list[list.length - 1].push(row);
  }
  return list;
}

// WebKit ignores a radius on `tbody` and `tr`, so the corner cells carry it,
// and a pseudo element makes the gap between two cards.
const cardClass = [
  "before:block before:h-2 before:content-['']",
  "[&>tr:first-child>td:first-child]:rounded-tl-xl [&>tr:first-child>td:last-child]:rounded-tr-xl",
  "[&>tr:last-child>td:first-child]:rounded-bl-xl [&>tr:last-child>td:last-child]:rounded-br-xl",
].join(" ");

export function ItemsTable({
  items,
  all,
  measurements,
  compare,
  context,
  selected,
  onSelect,
  onOpen,
}: {
  items: Item[];
  all: Item[];
  measurements: Measurements;
  compare: (a: Item, b: Item) => number;
  context: ReadonlySet<ItemId>;
  selected: ReadonlySet<ItemId>;
  onSelect: (ids: ItemId[], checked: boolean) => void;
  onOpen: (id: ItemId) => void;
}) {
  const [toggled, setToggled] = useState<ReadonlySet<ItemId>>(new Set());
  // A row kept only because something inside it matches the filters starts
  // open, so the match is in sight.
  const expanded = (id: ItemId) => toggled.has(id) !== context.has(id);
  const parents = parentsOf(all);
  const rows = tree(items, parents, (list) => [...list].sort(compare));
  const size = (item: Item) => knownSize(measurements[item.id]);
  const biggest = Math.max(1, ...items.map(size));
  const nested = rows.some((row) => row.subtree.length > 1);
  const dated = items.some((item) => item.lastChange != null);
  const judged = items.some((item) => item.verdict != null);
  const wholes = items.some(deletesWhole);

  function toggle(id: ItemId) {
    setToggled((current) => {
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
      <Table className="table-fixed border-separate border-spacing-0">
        <TableHeader className="[&_th]:sticky [&_th]:top-0 [&_th]:z-10 [&_th]:h-9 [&_th]:bg-background [&_th]:text-muted-foreground">
          <TableRow className="hover:bg-transparent">
            <TableHead className="w-10 pl-3">
              <SelectBox
                label="Select all"
                ids={items.filter(cleanable).map((item) => item.id)}
                selected={selected}
                onSelect={onSelect}
              />
            </TableHead>
            {wholes && (
              <TableHead className="w-9">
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
            {nested && (
              <TableHead className="hidden w-56 min-[1400px]:w-72 xl:table-cell">
                Inside
              </TableHead>
            )}
            <TableHead className="w-40">Size</TableHead>
            <TableHead className="w-20">Risk</TableHead>
            {judged && <TableHead className="w-31">Verdict</TableHead>}
            {dated && <TableHead className="w-30">Last change</TableHead>}
          </TableRow>
        </TableHeader>
        {cards(visibleRows(rows, expanded)).map((card) => (
          <TableBody key={card[0].item.id} className={cardClass}>
            {card.map(({ item, parent, depth, subtree }) => {
              const junk = subtree.slice(1).filter(cleanable);
              return (
                <TableRow
                  key={item.id}
                  className={cn(
                    "cursor-default *:transition-colors hover:bg-transparent has-aria-expanded:bg-transparent data-[state=selected]:bg-transparent data-[state=selected]:*:bg-muted",
                    depth === 0
                      ? "*:bg-card hover:*:bg-muted/60"
                      : "*:border-t *:bg-recess hover:*:bg-muted/60",
                  )}
                  data-state={selected.has(item.id) ? "selected" : undefined}
                  onClick={() => onOpen(item.id)}
                >
                  <TableCell
                    className="pl-3"
                    onClick={(event) => event.stopPropagation()}
                  >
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
                            <DeleteBox
                              item={item}
                              selected={selected}
                              onSelect={onSelect}
                            />
                          </TooltipTrigger>
                          <TooltipContent>
                            Delete the whole project
                          </TooltipContent>
                        </Tooltip>
                      )}
                    </TableCell>
                  )}
                  <TableCell>
                    <div
                      className="flex items-center gap-1"
                      style={{ paddingLeft: `${depth * 1.5}rem` }}
                    >
                      {subtree.length > 1 ? (
                        <Button
                          variant="ghost"
                          size="icon-xs"
                          aria-label={`Show what is inside ${item.name}`}
                          aria-expanded={expanded(item.id)}
                          onClick={(event) => {
                            event.stopPropagation();
                            toggle(item.id);
                          }}
                        >
                          <ChevronRightIcon
                            className={cn(
                              "transition-transform",
                              expanded(item.id) && "rotate-90",
                            )}
                          />
                        </Button>
                      ) : (
                        nested && <span className="size-6 shrink-0" />
                      )}
                      <ItemIcon item={item} />
                      <NameLines
                        item={item}
                        name={
                          parent
                            ? item.path.slice(parent.path.length + 1)
                            : item.name
                        }
                      />
                    </div>
                  </TableCell>
                  {nested && (
                    <TableCell className="hidden xl:table-cell">
                      {junk.length > 0 && (
                        <InsideChips
                          item={item}
                          kinds={kindGroups(junk, parents, size)}
                          selected={selected}
                          onSelect={onSelect}
                        />
                      )}
                    </TableCell>
                  )}
                  <TableCell>
                    <SizeBar
                      measurement={measurements[item.id]}
                      inside={totalSize(junk, parents, size)}
                      biggest={biggest}
                    />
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
                      className="truncate text-muted-foreground"
                      title={
                        item.lastChange != null
                          ? formatDate(item.lastChange)
                          : undefined
                      }
                    >
                      {item.lastChange != null && formatAge(item.lastChange)}
                    </TableCell>
                  )}
                </TableRow>
              );
            })}
          </TableBody>
        ))}
      </Table>
    </div>
  );
}

function NameLines({ item, name }: { item: Item; name: string }) {
  const fact = item.facts.find((each) => !isStackFact(each));
  return (
    <div className="ml-1.5 min-w-0">
      <p className="truncate font-medium" title={item.path}>
        {name}
      </p>
      <div className="flex min-w-0 items-center gap-3 text-xs text-muted-foreground">
        <span className="inline-flex shrink-0 items-center gap-1.5">
          <GlyphIcon icon={kindIcon(item.kind)} className="size-3.5" />
          {item.kind}
        </span>
        {fact && <FactInline fact={fact} />}
      </div>
    </div>
  );
}

function SizeBar({
  measurement,
  inside,
  biggest,
}: {
  measurement: Measurement | undefined;
  inside: number;
  biggest: number;
}) {
  const size = knownSize(measurement);
  const width = (bytes: number) => ({ width: `${(bytes / biggest) * 100}%` });
  return (
    <div className="flex flex-col gap-1.5">
      <SizeCell measurement={measurement} />
      <div
        aria-hidden="true"
        className="flex h-1 overflow-hidden rounded-full bg-foreground/10"
      >
        <div className="bg-safe" style={width(Math.min(inside, size))} />
        <div className="bg-primary" style={width(Math.max(0, size - inside))} />
      </div>
      {inside > 0 && (
        <span className="text-xs text-muted-foreground tabular-nums">
          {formatBytes(inside)} can be cleaned
        </span>
      )}
    </div>
  );
}

const shownChips = 3;

function InsideChips({
  item,
  kinds,
  selected,
  onSelect,
}: {
  item: Item;
  kinds: KindGroup[];
  selected: ReadonlySet<ItemId>;
  onSelect: (ids: ItemId[], checked: boolean) => void;
}) {
  const more = kinds.slice(shownChips);
  return (
    <div className="flex flex-wrap items-center gap-1">
      {kinds.slice(0, shownChips).map(({ kind, items, size }) => (
        <Tooltip key={kind}>
          <TooltipTrigger
            render={
              <Toggle
                size="sm"
                variant="outline"
                aria-label={`Select every ${kind} in ${item.name}`}
                className="h-6 rounded-full px-2 text-xs tabular-nums aria-pressed:border-primary aria-pressed:ring-1 aria-pressed:ring-primary"
                pressed={items.every((each) => selected.has(each.id))}
                onPressedChange={(pressed) =>
                  onSelect(
                    items.map((each) => each.id),
                    pressed,
                  )
                }
                onClick={(event) => event.stopPropagation()}
              />
            }
          >
            <GlyphIcon icon={kindIcon(kind)} />
            {formatBytes(size)}
          </TooltipTrigger>
          <TooltipContent>
            {kindLabel(kind, items)} · {formatCount(items.length)}
          </TooltipContent>
        </Tooltip>
      ))}
      {more.length > 0 && (
        <Tooltip>
          <TooltipTrigger
            render={
              <span className="px-1 text-xs text-muted-foreground tabular-nums" />
            }
          >
            +{more.length}
          </TooltipTrigger>
          <TooltipContent>
            {more
              .map(
                ({ kind, items, size }) =>
                  `${kindLabel(kind, items)} ${formatBytes(size)}`,
              )
              .join(", ")}
          </TooltipContent>
        </Tooltip>
      )}
    </div>
  );
}
