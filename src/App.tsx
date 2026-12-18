import { RefreshCwIcon } from "lucide-react";
import { useEffect, useState } from "react";
import type { Item, ItemId, Section } from "@/bindings";
import { AppSidebar, type View, viewTitles } from "@/components/app-sidebar";
import { ItemDetails } from "@/components/item-details";
import { Overview } from "@/components/overview";
import { PlanDialog } from "@/components/plan-dialog";
import { SectionView } from "@/components/section-view";
import { SelectionTray } from "@/components/selection-tray";
import { Button } from "@/components/ui/button";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyTitle,
} from "@/components/ui/empty";
import { SidebarInset, SidebarProvider } from "@/components/ui/sidebar";
import { TooltipProvider } from "@/components/ui/tooltip";
import { knownSize, useScan } from "@/hooks/use-scan";
import { formatAge, formatCount } from "@/lib/format";
import { outermost, parentsOf } from "@/lib/items";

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

/** "scanned 3 hours ago", redrawn each minute on its own so the app is not. */
function ScannedAge({ at }: { at: number }) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 60_000);
    return () => clearInterval(timer);
  }, []);
  return <>scanned {formatAge(at, now)}</>;
}

export default function App() {
  const { items, measurements, scanning, listing, error, scannedAt, rescan } =
    useScan();
  const [view, setView] = useState<View>("overview");
  const [selected, setSelected] = useState<ReadonlySet<ItemId>>(new Set());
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
    outermost(list, parents).reduce(
      (sum, item) => sum + knownSize(measurements[item.id]),
      0,
    );
  const sectionSizes: Partial<Record<Section, number>> = {};
  for (const section of new Set(items.map((item) => item.section))) {
    sectionSizes[section] = sizeOf(
      items.filter((item) => item.section === section),
    );
  }
  // A rescan can drop items, so count only selected ids that are still listed.
  const selectedItems = items.filter((item) => selected.has(item.id));
  const selectedSize = sizeOf(selectedItems);
  const detailsItem = details
    ? items.find((item) => item.id === details.id)
    : undefined;

  function select(ids: ItemId[], checked: boolean) {
    setSelected((current) => {
      const next = new Set(current);
      for (const id of ids) {
        if (checked) next.add(id);
        else next.delete(id);
      }
      return next;
    });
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
          onOpen={open}
        />
      );
    }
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
        items={sectionItems}
        all={items}
        measurements={measurements}
        selected={selected}
        onSelect={select}
        onOpen={open}
      />
    );
  }

  return (
    <TooltipProvider>
      <SidebarProvider className="h-svh overflow-hidden">
        <AppSidebar
          view={view}
          onViewChange={setView}
          sectionSizes={sectionSizes}
        />
        <SidebarInset className="min-h-0 min-w-0">
          <header className="flex items-center gap-4 border-b px-6 py-4">
            <div>
              <h1 className="font-heading text-xl font-semibold">
                {viewTitles[view]}
              </h1>
              {error ? (
                <p className="text-sm text-destructive">
                  The scan stopped: {error}
                </p>
              ) : (
                <p className="text-sm text-muted-foreground tabular-nums">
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
            <Button
              className="ml-auto"
              variant="outline"
              disabled={scanning}
              onClick={() => void rescan()}
            >
              <RefreshCwIcon
                className={scanning ? "animate-spin" : undefined}
              />
              Rescan
            </Button>
          </header>
          <div className="min-h-0 flex-1 overflow-y-auto p-6">
            {renderView()}
          </div>
          <SelectionTray
            count={selectedItems.length}
            size={selectedSize}
            onClear={() => setSelected(new Set())}
            onReview={() => startReview(selectedItems.map((item) => item.id))}
          />
        </SidebarInset>
        <ItemDetails
          item={detailsItem}
          measurement={details ? measurements[details.id] : undefined}
          open={details?.open ?? false}
          onClose={() =>
            setDetails((current) => current && { ...current, open: false })
          }
          onClean={(item) => {
            setDetails((current) => current && { ...current, open: false });
            startReview([item.id]);
          }}
          onStarted={(id) => {
            // Starting takes a while; the user may have opened another item.
            setDetails(
              (current) =>
                current && {
                  ...current,
                  open: current.id !== id && current.open,
                },
            );
            void rescan();
          }}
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
            onCleaned={(gone) => {
              select(gone, false);
              void rescan();
            }}
          />
        )}
      </SidebarProvider>
    </TooltipProvider>
  );
}
