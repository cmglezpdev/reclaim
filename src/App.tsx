import { CircleAlertIcon, RefreshCwIcon } from "lucide-react";
import { useEffect, useState } from "react";
import { cn } from "cn";
import logo from "@/assets/logo.svg";
import type { Item, ItemId, Section } from "@/bindings";
import { HistoryView } from "@/components/history-view";
import { ItemDetails } from "@/components/item-details";
import { Overview } from "@/components/overview";
import { PlanDialog } from "@/components/plan-dialog";
import { SectionView } from "@/components/section-view";
import { SelectionTray } from "@/components/selection-tray";
import { ThemeMenu } from "@/components/theme-menu";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyTitle,
} from "@/components/ui/empty";
import { Tabs, TabsContent } from "@/components/ui/tabs";
import { TooltipProvider } from "@/components/ui/tooltip";
import { UpdateButton } from "@/components/update-button";
import { type View, ViewTabs } from "@/components/view-tabs";
import { knownSize, useScan } from "@/hooks/use-scan";
import { useWindowControls } from "@/hooks/use-window-controls";
import { type Filters, noFilters } from "@/lib/filters";
import { formatAge, formatCount } from "@/lib/format";
import { cleanableInside, parentsOf, totalSize } from "@/lib/items";
import { pick } from "@/lib/plan";

const emptyViews: Partial<Record<Section, { title: string; text: string }>> = {
  projects: {
    title: "No projects found",
    text: "Reclaim found no git repos or projects in your home folder.",
  },
  worktrees: {
    title: "No worktrees found",
    text: "Reclaim found no git worktrees in your home folder or in the repos there.",
  },
  docker: {
    title: "No Docker engine found",
    text: "Reclaim found neither OrbStack nor Docker Desktop on this Mac.",
  },
};

const searching = {
  title: "Searching…",
  text: "Reclaim is looking for repos, worktrees and projects in your home folder, and asking Docker what it holds.",
};

function ScannedAge({ at }: { at: number }) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 60_000);
    return () => clearInterval(timer);
  }, []);
  return (
    <span title={`Scanned ${formatAge(at, now)}`}>
      {formatAge(at, now, "narrow")}
    </span>
  );
}

export default function App() {
  const {
    items,
    measurements,
    scanning,
    listing,
    error,
    scannedAt,
    rescan,
    changeIcon,
  } = useScan();
  const controlsWidth = useWindowControls();
  const [view, setView] = useState<View>("overview");
  const [selected, setSelected] = useState<ReadonlySet<ItemId>>(new Set());
  const [filters, setFilters] = useState<Partial<Record<Section, Filters>>>({});
  const [cleans, setCleans] = useState(0);
  const [details, setDetails] = useState<{ id: ItemId; open: boolean } | null>(
    null,
  );
  const [review, setReview] = useState<{
    key: number;
    ids: ItemId[];
    open: boolean;
  } | null>(null);

  const measuredCount = items.filter(
    (item) => measurements[item.id]?.status === "done",
  ).length;
  const parents = parentsOf(items);
  const sizeOf = (list: Item[]) =>
    totalSize(list, parents, (item) => knownSize(measurements[item.id]));
  const sectionSizes: Partial<Record<Section, number>> = {};
  for (const section of new Set(items.map((item) => item.section))) {
    sectionSizes[section] = sizeOf(
      items.filter((item) => item.section === section),
    );
  }
  const selectedItems = items.filter((item) => selected.has(item.id));
  const selectedSize = sizeOf(selectedItems);
  const detailsItem = details
    ? items.find((item) => item.id === details.id)
    : undefined;

  function select(ids: ItemId[], checked: boolean) {
    setSelected((current) => pick(current, ids, checked, items));
  }

  function open(id: ItemId) {
    setDetails({ id, open: true });
  }

  function startReview(ids: ItemId[]) {
    setReview((current) => ({
      key: (current?.key ?? 0) + 1,
      ids,
      open: true,
    }));
  }

  function renderView() {
    if (view === "overview") {
      return (
        <Overview
          items={items}
          measurements={measurements}
          scanning={scanning}
          listing={listing}
          failed={error !== null}
          selected={selected}
          onSelect={select}
          onOpen={open}
          onView={setView}
          onRescan={() => void rescan()}
          onReview={startReview}
        />
      );
    }
    if (view === "history") return <HistoryView key={cleans} />;
    const sectionItems = items.filter((item) => item.section === view);
    if (sectionItems.length === 0) {
      const empty =
        listing &&
        (view === "projects" || view === "worktrees" || view === "docker")
          ? searching
          : emptyViews[view];
      return (
        <Empty>
          <EmptyHeader>
            <EmptyTitle>{empty?.title ?? "Nothing here"}</EmptyTitle>
            <EmptyDescription>
              {empty?.text ?? "Nothing here yet."}
            </EmptyDescription>
          </EmptyHeader>
        </Empty>
      );
    }
    return (
      <SectionView
        key={view}
        section={view}
        items={sectionItems}
        all={items}
        measurements={measurements}
        filters={filters[view] ?? noFilters}
        onFiltersChange={(next) =>
          setFilters((current) => ({ ...current, [view]: next }))
        }
        selected={selected}
        onSelect={select}
        onOpen={open}
      />
    );
  }

  return (
    <TooltipProvider>
      <Tabs
        value={view}
        onValueChange={(value: View) => setView(value)}
        className="relative h-svh gap-0 overflow-hidden"
      >
        <header
          data-tauri-drag-region="deep"
          className="grid grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-2 px-4 py-2.5 lg:gap-4"
        >
          <div
            className="flex min-w-0 items-center gap-2"
            style={{ paddingLeft: `max(0px, ${controlsWidth}px - 1rem)` }}
          >
            <img
              src={logo}
              alt=""
              className="size-7 shrink-0 max-[1400px]:hidden"
            />
            <div className="min-w-0">
              <h1 className="truncate font-heading text-base leading-tight font-semibold">
                Reclaim
              </h1>
              {error ? (
                <p className="truncate text-xs text-destructive">
                  The scan stopped
                </p>
              ) : (
                <p className="truncate text-xs text-muted-foreground tabular-nums">
                  {scanning ? (
                    `Measuring… ${formatCount(measuredCount)} of ${formatCount(items.length)} items`
                  ) : scannedAt === null ? (
                    `${formatCount(items.length)} items measured`
                  ) : (
                    <>
                      {formatCount(items.length)} items ·{" "}
                      <ScannedAge at={scannedAt} />
                    </>
                  )}
                </p>
              )}
            </div>
          </div>
          <ViewTabs sectionSizes={sectionSizes} />
          <div className="flex items-center justify-end gap-2">
            <UpdateButton />
            <ThemeMenu />
            {view !== "overview" && (
              <Button
                variant="outline"
                className="bg-card"
                disabled={scanning}
                onClick={() => void rescan()}
              >
                <RefreshCwIcon
                  data-icon="inline-start"
                  className={cn(scanning && "animate-spin")}
                />
                <span className="max-lg:sr-only">Rescan</span>
              </Button>
            )}
          </div>
        </header>
        <TabsContent
          value={view}
          className={cn(
            "min-h-0 overflow-y-auto px-6",
            selectedItems.length > 0 ? "pb-24" : "pb-6",
          )}
        >
          <div className="pt-4 text-base">
            {error && (
              <Alert variant="destructive" className="mb-4">
                <CircleAlertIcon />
                <AlertTitle>The scan stopped</AlertTitle>
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            )}
            {renderView()}
          </div>
        </TabsContent>
        <SelectionTray
          count={selectedItems.length}
          size={selectedSize}
          onClear={() => setSelected(new Set())}
          onReview={() => startReview(selectedItems.map((item) => item.id))}
        />
        <ItemDetails
          item={detailsItem}
          inside={
            detailsItem ? cleanableInside(detailsItem, items, parents) : []
          }
          parents={parents}
          measurements={measurements}
          selected={selected}
          selectedCount={selectedItems.length}
          selectedSize={selectedSize}
          onSelect={select}
          open={details?.open ?? false}
          onClose={() =>
            setDetails((current) => current && { ...current, open: false })
          }
          onClean={(item) => {
            setDetails((current) => current && { ...current, open: false });
            startReview([item.id]);
          }}
          onReview={() => {
            setDetails((current) => current && { ...current, open: false });
            startReview(selectedItems.map((item) => item.id));
          }}
          onStarted={(id) => {
            setDetails(
              (current) =>
                current && {
                  ...current,
                  open: current.id !== id && current.open,
                },
            );
            void rescan();
          }}
          onIconChanged={changeIcon}
        />
        {review && (
          <PlanDialog
            key={review.key}
            ids={review.ids}
            items={items}
            open={review.open}
            onClose={() =>
              setReview((current) => current && { ...current, open: false })
            }
            onSwitch={(add, remove) => {
              select(remove, false);
              select(add, true);
              setReview(
                (current) =>
                  current && {
                    ...current,
                    ids: [
                      ...current.ids.filter(
                        (id) => !remove.includes(id) && !add.includes(id),
                      ),
                      ...add,
                    ],
                  },
              );
            }}
            onCleaned={(gone) => {
              setCleans((count) => count + 1);
              select(gone, false);
              void rescan();
            }}
          />
        )}
      </Tabs>
    </TooltipProvider>
  );
}
