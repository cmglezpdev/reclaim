import { ChevronRightIcon, LayersIcon } from "lucide-react";
import { cn } from "cn";
import type { Item, ItemId, Section } from "@/bindings";
import { GlyphIcon, ItemIcon } from "@/components/item-icon";
import { SelectBox } from "@/components/items-table";
import { RiskBadge } from "@/components/risk-badge";
import { SizeCell } from "@/components/size-cell";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Progress } from "@/components/ui/progress";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { VerdictBadge } from "@/components/verdict";
import { type View, viewTitles } from "@/components/view-tabs";
import { knownSize, type Measurements } from "@/hooks/use-scan";
import { formatAge, formatBytes, formatCount, formatDate } from "@/lib/format";
import { kindIcon, projectKinds } from "@/lib/icons";
import { cleanable, outermost, parentsOf, ready } from "@/lib/items";
import { kindLabel } from "@/lib/kinds";

/** The items of one kind, and what they add up to. */
type KindGroup = { kind: string; items: Item[]; size: number };

/** `list` split by kind, biggest kind first. */
function byKind(list: Item[], sizeOf: (item: Item) => number): KindGroup[] {
  const groups = new Map<string, Item[]>();
  for (const item of list) {
    const items = groups.get(item.kind);
    if (items) items.push(item);
    else groups.set(item.kind, [item]);
  }
  return [...groups]
    .map(([kind, items]) => ({
      kind,
      items,
      size: items.reduce((sum, item) => sum + sizeOf(item), 0),
    }))
    .sort((a, b) => b.size - a.size);
}

/** How many of `items` each section holds, most first. */
function sectionCounts(items: Item[]) {
  const counts = new Map<Section, number>();
  for (const item of items) {
    counts.set(item.section, (counts.get(item.section) ?? 0) + 1);
  }
  return [...counts].sort((a, b) => b[1] - a[1]);
}

/** Where `items` are, such as "12 in Worktrees · 3 in Projects". */
function whereText(items: Item[]) {
  return sectionCounts(items)
    .map(
      ([section, count]) => `${formatCount(count)} in ${viewTitles[section]}`,
    )
    .join(" · ");
}

function percent(part: number, whole: number) {
  return whole > 0 ? (part / whole) * 100 : 0;
}

/** Kinds past this many fold into one row. */
const shownKinds = 8;

/**
 * How the measured space splits into what can go now, what needs a look and
 * what stays; what can go and what needs a look, each by kind; and the
 * biggest items.
 */
export function Overview({
  items,
  measurements,
  scanning,
  selected,
  onSelect,
  onOpen,
  onView,
}: {
  items: Item[];
  measurements: Measurements;
  scanning: boolean;
  selected: ReadonlySet<ItemId>;
  onSelect: (ids: ItemId[], checked: boolean) => void;
  onOpen: (id: ItemId) => void;
  onView: (view: View) => void;
}) {
  const parents = parentsOf(items);
  const size = (item: Item) => knownSize(measurements[item.id]);
  const counted = outermost(items, parents);
  const total = counted.reduce((sum, item) => sum + size(item), 0);
  const files = counted.reduce((sum, item) => {
    const measurement = measurements[item.id];
    return (
      sum +
      (measurement && measurement.status !== "pending" ? measurement.files : 0)
    );
  }, 0);

  const readyItems = outermost(items.filter(ready), parents);
  const readyIds = readyItems.map((item) => item.id);
  const readySize = readyItems.reduce((sum, item) => sum + size(item), 0);

  // What needs a look, less the ready items inside it: a worktree's
  // `target` folder already counts as ready.
  const lookItems = outermost(
    items.filter((item) => cleanable(item) && !ready(item)),
    parents,
  );
  const lookOwn = new Map(lookItems.map((item) => [item.id, size(item)]));
  for (const item of readyItems) {
    for (let id = item.parent; id; id = parents.get(id) ?? null) {
      const own = lookOwn.get(id);
      if (own !== undefined) {
        lookOwn.set(id, Math.max(0, own - size(item)));
        break;
      }
    }
  }
  const lookSize = [...lookOwn.values()].reduce((sum, own) => sum + own, 0);
  const staysSize = Math.max(0, total - readySize - lookSize);

  const readyKinds = byKind(readyItems, size);
  const shown = readyKinds.slice(0, shownKinds);
  const folded = readyKinds.slice(shownKinds);
  const foldedSize = folded.reduce((sum, group) => sum + group.size, 0);
  const peak = Math.max(1, readyKinds[0]?.size ?? 0);
  const lookKinds = byKind(
    lookItems,
    (item) => lookOwn.get(item.id) ?? 0,
  ).filter((group) => group.size > 0);

  const parts = [
    { label: "can go without a check", size: readySize, fill: "bg-safe" },
    { label: "needs a look first", size: lookSize, fill: "bg-warning" },
    {
      label: "stays: your code and other files",
      size: staysSize,
      fill: "bg-muted-foreground/40",
    },
  ];

  const biggest = [...items].sort((a, b) => size(b) - size(a)).slice(0, 8);
  const top = Math.max(1, ...biggest.map(size));
  const judged = biggest.some((item) => item.verdict != null);

  return (
    <div className="flex flex-col gap-4">
      <Card>
        <CardHeader>
          <CardTitle>
            {formatBytes(total)} {scanning ? "measured so far" : "measured"}
          </CardTitle>
          <CardDescription>
            In {formatCount(items.length)} items and {formatCount(files)} files
          </CardDescription>
        </CardHeader>
        <CardContent className="flex flex-col gap-3">
          <div className="flex h-2.5 gap-0.5 overflow-hidden rounded-full bg-muted">
            {parts.map((part) =>
              part.size > 0 ? (
                <div
                  key={part.label}
                  className={part.fill}
                  style={{ flexGrow: part.size }}
                />
              ) : null,
            )}
          </div>
          <ul className="flex flex-wrap gap-x-6 gap-y-1 text-sm text-muted-foreground">
            {parts.map((part) => (
              <li key={part.label} className="flex items-center gap-2">
                <span
                  className={cn("size-2.5 shrink-0 rounded-sm", part.fill)}
                />
                <span className="font-medium text-foreground tabular-nums">
                  {formatBytes(part.size)}
                </span>
                {part.label}
              </li>
            ))}
          </ul>
        </CardContent>
      </Card>
      <div className="grid items-start gap-4 md:grid-cols-[minmax(0,1.5fr)_minmax(0,1fr)]">
        <Card>
          <CardHeader>
            <CardTitle>Can go without a check</CardTitle>
            <CardDescription>
              Build output, caches and Docker leftovers that their tools make
              again. Tick a kind to add all of its items to the plan.
            </CardDescription>
          </CardHeader>
          <CardContent>
            {readyKinds.length === 0 ? (
              <p className="text-sm text-muted-foreground">
                Nothing can go without a check yet.
              </p>
            ) : (
              <Table>
                <TableBody>
                  {shown.map((group) => (
                    <KindRow
                      key={group.kind}
                      kind={group.kind}
                      label={kindLabel(group.kind, group.items)}
                      detail={whereText(group.items)}
                      size={group.size}
                      share={percent(group.size, peak)}
                      ids={group.items.map((item) => item.id)}
                      selected={selected}
                      onSelect={onSelect}
                    />
                  ))}
                  {folded.length > 0 && (
                    <KindRow
                      label={`${formatCount(folded.length)} smaller kinds`}
                      detail={folded
                        .map((group) => kindLabel(group.kind, group.items))
                        .join(", ")}
                      size={foldedSize}
                      share={percent(foldedSize, peak)}
                      ids={folded.flatMap((group) =>
                        group.items.map((item) => item.id),
                      )}
                      selected={selected}
                      onSelect={onSelect}
                    />
                  )}
                </TableBody>
              </Table>
            )}
          </CardContent>
          <CardFooter className="justify-between gap-4">
            <span className="text-sm text-muted-foreground tabular-nums">
              {formatCount(readyItems.length)}{" "}
              {readyItems.length === 1 ? "item" : "items"} ·{" "}
              {formatBytes(readySize)}
            </span>
            <Button
              disabled={readyIds.every((id) => selected.has(id))}
              onClick={() => onSelect(readyIds, true)}
            >
              Select all
            </Button>
          </CardFooter>
        </Card>
        <Card>
          <CardHeader>
            <CardTitle>Needs a look first</CardTitle>
            <CardDescription>
              Reclaim can clean these, but you could lose work. Open the section
              to check each one.
            </CardDescription>
          </CardHeader>
          <CardContent>
            {lookKinds.length === 0 ? (
              <p className="text-sm text-muted-foreground">
                Nothing needs a look.
              </p>
            ) : (
              <Table>
                <TableBody>
                  {lookKinds.map((group) => {
                    const section = sectionCounts(group.items)[0]?.[0];
                    if (!section) return null;
                    return (
                      <TableRow
                        key={group.kind}
                        className="cursor-default"
                        onClick={() => onView(section)}
                      >
                        <TableCell className="w-full max-w-0">
                          <KindName
                            kind={group.kind}
                            label={kindLabel(group.kind, group.items)}
                            detail={whereText(group.items)}
                          />
                        </TableCell>
                        <TableCell className="text-right">
                          <span className="tabular-nums">
                            {formatBytes(group.size)}
                          </span>
                        </TableCell>
                        <TableCell>
                          <Button
                            variant="ghost"
                            size="icon-xs"
                            aria-label={`Show ${viewTitles[section]}`}
                            onClick={(event) => {
                              event.stopPropagation();
                              onView(section);
                            }}
                          >
                            <ChevronRightIcon />
                          </Button>
                        </TableCell>
                      </TableRow>
                    );
                  })}
                </TableBody>
              </Table>
            )}
          </CardContent>
        </Card>
      </div>
      <Card>
        <CardHeader>
          <CardTitle>Biggest items</CardTitle>
          <CardDescription>
            Click an item to see its details. Tick it to add it to the plan.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead className="w-10" />
                <TableHead>Name</TableHead>
                <TableHead>Section</TableHead>
                <TableHead>Risk</TableHead>
                {judged && <TableHead>Verdict</TableHead>}
                <TableHead>Last change</TableHead>
                <TableHead className="w-48">Size</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {biggest.map((item) => (
                <TableRow
                  key={item.id}
                  className="cursor-default"
                  data-state={selected.has(item.id) ? "selected" : undefined}
                  onClick={() => onOpen(item.id)}
                >
                  <TableCell onClick={(event) => event.stopPropagation()}>
                    <SelectBox
                      label={`Select ${item.name}`}
                      ids={cleanable(item) ? [item.id] : []}
                      selected={selected}
                      onSelect={onSelect}
                      empty={
                        projectKinds.has(item.kind)
                          ? `Reclaim never deletes a project itself. Open it in ${viewTitles[item.section]} to clean what is inside.`
                          : "Nothing here can be cleaned."
                      }
                    />
                  </TableCell>
                  <TableCell className="max-w-80">
                    <div className="flex items-center gap-2">
                      <ItemIcon item={item} />
                      <span className="truncate font-medium" title={item.path}>
                        {item.name}
                      </span>
                    </div>
                  </TableCell>
                  <TableCell>
                    <Badge variant="outline">{viewTitles[item.section]}</Badge>
                  </TableCell>
                  <TableCell>
                    <RiskBadge risk={item.risk} />
                  </TableCell>
                  {judged && (
                    <TableCell>
                      {item.verdict && <VerdictBadge verdict={item.verdict} />}
                    </TableCell>
                  )}
                  <TableCell>
                    {item.lastChange != null && (
                      <span
                        className="text-muted-foreground"
                        title={formatDate(item.lastChange)}
                      >
                        {formatAge(item.lastChange)}
                      </span>
                    )}
                  </TableCell>
                  <TableCell>
                    <div className="flex flex-col gap-1.5">
                      <SizeCell measurement={measurements[item.id]} />
                      <Progress
                        aria-label={`${item.name} next to the biggest item`}
                        value={(size(item) / top) * 100}
                      />
                    </div>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </CardContent>
      </Card>
    </div>
  );
}

/** A kind's icon and name, with where its items are under it. */
function KindName({
  kind,
  label,
  detail,
}: {
  kind?: string;
  label: string;
  detail: string;
}) {
  return (
    <div className="flex items-center gap-2.5">
      <GlyphIcon icon={kind ? kindIcon(kind) : LayersIcon} />
      <div className="min-w-0">
        <p className="truncate font-medium">{label}</p>
        <p className="truncate text-xs text-muted-foreground" title={detail}>
          {detail}
        </p>
      </div>
    </div>
  );
}

/** One kind that can go: a box for all of its items, where they are, and their size. */
function KindRow({
  kind,
  label,
  detail,
  size,
  share,
  ids,
  selected,
  onSelect,
}: {
  kind?: string;
  label: string;
  detail: string;
  size: number;
  share: number;
  ids: ItemId[];
  selected: ReadonlySet<ItemId>;
  onSelect: (ids: ItemId[], checked: boolean) => void;
}) {
  const all = ids.length > 0 && ids.every((id) => selected.has(id));
  return (
    <TableRow data-state={all ? "selected" : undefined}>
      <TableCell className="w-8">
        <SelectBox
          label={`Select ${label}`}
          ids={ids}
          selected={selected}
          onSelect={onSelect}
        />
      </TableCell>
      <TableCell className="w-full max-w-0">
        <KindName kind={kind} label={label} detail={detail} />
      </TableCell>
      <TableCell className="hidden lg:table-cell">
        <Progress
          aria-label={`${label} next to the biggest kind`}
          value={share}
          className="w-36"
        />
      </TableCell>
      <TableCell className="text-right">
        <span className="tabular-nums">{formatBytes(size)}</span>
      </TableCell>
    </TableRow>
  );
}
