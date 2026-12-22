import { ChevronRightIcon, LayersIcon } from "lucide-react";
import { cn } from "cn";
import type { Item, ItemId, Section } from "@/bindings";
import { GlyphIcon, ItemIcon } from "@/components/item-icon";
import { Orb, type OrbPhase } from "@/components/orb";
import { RiskBadge } from "@/components/risk-badge";
import { SelectBox } from "@/components/select-box";
import { SizeCell } from "@/components/size-cell";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Progress } from "@/components/ui/progress";
import { VerdictBadge } from "@/components/verdict";
import { type View, viewTitles } from "@/components/view-tabs";
import { knownSize, type Measurements } from "@/hooks/use-scan";
import { formatAge, formatBytes, formatCount, formatDate } from "@/lib/format";
import { kindIcon, projectKinds } from "@/lib/icons";
import { cleanable, parentsOf } from "@/lib/items";
import { kindGroups, kindLabel } from "@/lib/kinds";
import { overviewFigures } from "@/lib/overview";

function sectionCounts(items: Item[]) {
  const counts = new Map<Section, number>();
  for (const item of items) {
    counts.set(item.section, (counts.get(item.section) ?? 0) + 1);
  }
  return [...counts].sort((a, b) => b[1] - a[1]);
}

function whereText(items: Item[]) {
  return sectionCounts(items)
    .map(
      ([section, count]) => `${formatCount(count)} in ${viewTitles[section]}`,
    )
    .join(" · ");
}

function itemsText(count: number) {
  return `${formatCount(count)} ${count === 1 ? "item" : "items"}`;
}

const shownKinds = 6;

export function Overview({
  items,
  measurements,
  scanning,
  listing,
  failed,
  selected,
  onSelect,
  onOpen,
  onView,
  onRescan,
  onReview,
}: {
  items: Item[];
  measurements: Measurements;
  scanning: boolean;
  listing: boolean;
  failed: boolean;
  selected: ReadonlySet<ItemId>;
  onSelect: (ids: ItemId[], checked: boolean) => void;
  onOpen: (id: ItemId) => void;
  onView: (view: View) => void;
  onRescan: () => void;
  onReview: (ids: ItemId[]) => void;
}) {
  const parents = parentsOf(items);
  const size = (item: Item) => knownSize(measurements[item.id]);
  const {
    total,
    files,
    readyItems,
    readySize,
    lookItems,
    lookOwn,
    lookSize,
    staysSize,
  } = overviewFigures(items, measurements, parents);
  const readyIds = readyItems.map((item) => item.id);

  function currentPhase(): OrbPhase {
    if (scanning) {
      if (listing) return { type: "listing" };
      const measured = items.filter(
        (item) => measurements[item.id]?.status === "done",
      ).length;
      return { type: "measuring", measured, count: items.length };
    }
    if (readySize > 0) return { type: "ready" };
    return { type: failed ? "stopped" : "clean" };
  }
  const phase = currentPhase();

  const readyKinds = kindGroups(readyItems, parents, size);
  const shown = readyKinds.slice(0, shownKinds);
  const folded = readyKinds.slice(shownKinds);
  const foldedSize = folded.reduce((sum, group) => sum + group.size, 0);
  const lookKinds = kindGroups(
    lookItems,
    parents,
    (item) => lookOwn.get(item.id) ?? 0,
  ).filter((group) => group.size > 0);
  // One scale for both wings, so their bars compare with each other.
  const peak = Math.max(1, readyKinds[0]?.size ?? 0, lookKinds[0]?.size ?? 0);

  const biggest = [...items].sort((a, b) => size(b) - size(a)).slice(0, 8);
  const top = Math.max(1, ...biggest.map(size));

  return (
    <div className="mx-auto flex max-w-7xl flex-col gap-8">
      <div className="grid grid-cols-2 items-start gap-x-6 gap-y-6 lg:grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] xl:gap-x-10">
        <Wing
          tone="safe"
          title="Can go without a check"
          size={readySize}
          help="Your tools make these again. Click a kind to add it."
        >
          {readyKinds.length === 0 ? (
            <WingNote>
              {scanning
                ? "Nothing found yet."
                : "Nothing can go without a check yet."}
            </WingNote>
          ) : (
            <>
              {shown.map((group) => (
                <ReadyRow
                  key={group.kind}
                  kind={group.kind}
                  label={kindLabel(group.kind, group.items)}
                  detail={whereText(group.items)}
                  size={group.size}
                  peak={peak}
                  ids={group.items.map((item) => item.id)}
                  selected={selected}
                  onSelect={onSelect}
                />
              ))}
              {folded.length > 0 && (
                <ReadyRow
                  label={`${formatCount(folded.length)} smaller kinds`}
                  detail={folded
                    .map((group) => kindLabel(group.kind, group.items))
                    .join(", ")}
                  size={foldedSize}
                  peak={peak}
                  ids={folded.flatMap((group) =>
                    group.items.map((item) => item.id),
                  )}
                  selected={selected}
                  onSelect={onSelect}
                />
              )}
            </>
          )}
          <div className="flex items-center justify-between gap-4 pt-1 pl-3">
            <span className="text-sm text-muted-foreground tabular-nums">
              {itemsText(readyItems.length)} · {formatBytes(readySize)}
            </span>
            <Button
              variant="outline"
              size="sm"
              className="rounded-full bg-card px-3"
              disabled={readyIds.every((id) => selected.has(id))}
              onClick={() => onSelect(readyIds, true)}
            >
              Select all
            </Button>
          </div>
        </Wing>
        <div className="col-span-2 flex flex-col items-center gap-5 justify-self-center max-lg:order-first lg:col-span-1">
          <Orb
            phase={phase}
            total={total}
            readySize={readySize}
            segments={[
              { size: readySize, stroke: "stroke-safe" },
              { size: lookSize, stroke: "stroke-warning" },
              { size: staysSize, stroke: "stroke-muted-foreground/40" },
            ]}
            onRescan={onRescan}
          />
          <Button
            size="lg"
            className="h-10 rounded-full px-6 text-base"
            disabled={phase.type !== "ready"}
            onClick={() => onReview(readyIds)}
          >
            Review and clean
          </Button>
          <p className="text-center text-sm text-balance text-muted-foreground tabular-nums lg:max-w-80">
            {formatBytes(total)} {scanning ? "measured so far" : "measured"} in{" "}
            {itemsText(items.length)} and {formatCount(files)} files
          </p>
        </div>
        <div className="flex min-w-0 flex-col gap-6">
          <Wing
            tone="warning"
            title="Needs a look first"
            size={lookSize}
            help="You could lose work here. Click a kind to check it."
          >
            {lookKinds.length === 0 && (
              <WingNote>
                {scanning ? "Nothing found yet." : "Nothing needs a look."}
              </WingNote>
            )}
            {lookKinds.map((group) => {
              const section = sectionCounts(group.items)[0]?.[0];
              if (!section) return null;
              return (
                <Button
                  key={group.kind}
                  variant="ghost"
                  className={cn(
                    rowClass,
                    "h-auto justify-start border-0 font-normal",
                  )}
                  onClick={() => onView(section)}
                >
                  <KindLine
                    tone="warning"
                    kind={group.kind}
                    label={kindLabel(group.kind, group.items)}
                    detail={whereText(group.items)}
                    size={group.size}
                    peak={peak}
                  />
                  <ChevronRightIcon className="text-muted-foreground" />
                  <span className="sr-only">Show {viewTitles[section]}</span>
                </Button>
              );
            })}
          </Wing>
          <Wing
            tone="stays"
            title="Stays"
            size={staysSize}
            help="Your code and other files."
          />
        </div>
      </div>
      {biggest.length > 0 && (
        <section className="flex flex-col gap-3">
          <div className="flex flex-wrap items-baseline gap-x-3">
            <h2 className="font-heading font-semibold">Biggest items</h2>
            <p className="text-sm text-muted-foreground">
              Click an item to see its details. Tick it to add it to the plan.
            </p>
          </div>
          <div className="grid grid-cols-2 gap-2.5 lg:grid-cols-4">
            {biggest.map((item) => (
              <Card
                key={item.id}
                size="sm"
                className="cursor-default gap-2.5 px-3 ring-0 transition-colors hover:bg-muted/60 has-data-checked:ring-2 has-data-checked:ring-primary"
                onClick={() => onOpen(item.id)}
              >
                <div className="flex items-center gap-2">
                  <span
                    className="flex"
                    onClick={(event) => event.stopPropagation()}
                  >
                    <SelectBox
                      label={`Select ${item.name}`}
                      ids={cleanable(item) ? [item.id] : []}
                      selected={selected}
                      onSelect={onSelect}
                      empty={
                        projectKinds.has(item.kind)
                          ? `Open it in ${viewTitles[item.section]} to clean what is inside, or to delete the whole project.`
                          : "Nothing here can be cleaned."
                      }
                    />
                  </span>
                  <ItemIcon item={item} />
                  <span className="truncate font-medium" title={item.path}>
                    {item.name}
                  </span>
                </div>
                <div className="flex items-baseline justify-between gap-2">
                  <span className="text-lg leading-tight font-semibold">
                    <SizeCell measurement={measurements[item.id]} />
                  </span>
                  {item.lastChange != null && (
                    <span
                      className="truncate text-xs text-muted-foreground"
                      title={formatDate(item.lastChange)}
                    >
                      {formatAge(item.lastChange)}
                    </span>
                  )}
                </div>
                <Progress
                  aria-label={`${item.name} next to the biggest item`}
                  value={(size(item) / top) * 100}
                />
                <div className="flex flex-wrap gap-1.5">
                  <Badge variant="outline">{viewTitles[item.section]}</Badge>
                  <RiskBadge risk={item.risk} named />
                  {item.verdict && <VerdictBadge verdict={item.verdict} />}
                </div>
              </Card>
            ))}
          </div>
        </section>
      )}
    </div>
  );
}

type Tone = "safe" | "warning" | "stays";

const toneFill: Record<Tone, string> = {
  safe: "bg-safe",
  warning: "bg-warning",
  stays: "bg-muted-foreground/40",
};

const toneBar: Record<Exclude<Tone, "stays">, string> = {
  safe: "[&_[data-slot=progress-indicator]]:bg-safe",
  warning: "[&_[data-slot=progress-indicator]]:bg-warning",
};

const rowClass =
  "flex w-full cursor-default items-center gap-3 rounded-xl bg-card px-3 py-2 transition-colors hover:bg-muted/60";

function Wing({
  tone,
  title,
  size,
  help,
  children,
}: {
  tone: Tone;
  title: string;
  size: number;
  help: string;
  children?: React.ReactNode;
}) {
  return (
    <section className="flex min-w-0 flex-col gap-2">
      <div className="px-3 pb-1">
        <h2 className="flex items-center gap-2 font-heading text-sm font-semibold xl:text-base">
          <span
            className={cn("size-2.5 shrink-0 rounded-full", toneFill[tone])}
          />
          <span className="truncate">{title}</span>
          <span className="ml-auto shrink-0 tabular-nums">
            {formatBytes(size)}
          </span>
        </h2>
        <p className="text-sm text-muted-foreground">{help}</p>
      </div>
      {children}
    </section>
  );
}

function WingNote({ children }: { children: React.ReactNode }) {
  return (
    <p className="rounded-xl bg-card px-3 py-4 text-sm text-muted-foreground">
      {children}
    </p>
  );
}

function KindLine({
  tone,
  kind,
  label,
  detail,
  size,
  peak,
}: {
  tone: keyof typeof toneBar;
  kind?: string;
  label: string;
  detail: string;
  size: number;
  peak: number;
}) {
  return (
    <>
      <GlyphIcon icon={kind ? kindIcon(kind) : LayersIcon} />
      <span className="min-w-0 flex-1 text-left">
        <span className="block truncate text-sm font-medium">{label}</span>
        <span
          className="block truncate text-xs text-muted-foreground"
          title={detail}
        >
          {detail}
        </span>
      </span>
      <span className="flex w-16 shrink-0 flex-col items-end gap-1.5 text-sm xl:w-24">
        <span className="tabular-nums">{formatBytes(size)}</span>
        <Progress
          aria-label={`${label} next to the biggest kind`}
          value={(size / peak) * 100}
          className={cn("w-full", toneBar[tone])}
        />
      </span>
    </>
  );
}

function ReadyRow({
  ids,
  selected,
  onSelect,
  ...line
}: {
  kind?: string;
  label: string;
  detail: string;
  size: number;
  peak: number;
  ids: ItemId[];
  selected: ReadonlySet<ItemId>;
  onSelect: (ids: ItemId[], checked: boolean) => void;
}) {
  return (
    <label
      className={cn(
        rowClass,
        "has-data-checked:ring-2 has-data-checked:ring-primary",
      )}
    >
      <SelectBox
        label={`Select ${line.label}`}
        ids={ids}
        selected={selected}
        onSelect={onSelect}
      />
      <KindLine tone="safe" {...line} />
    </label>
  );
}
