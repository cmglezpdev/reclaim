import { RefreshCwIcon } from "lucide-react";
import { useState } from "react";
import type { ItemId, Section } from "@/bindings";
import { AppSidebar, type View, viewTitles } from "@/components/app-sidebar";
import { ItemDetails } from "@/components/item-details";
import { ItemsTable } from "@/components/items-table";
import { Overview } from "@/components/overview";
import { PlanDialog } from "@/components/plan-dialog";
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
import { formatCount } from "@/lib/format";

const comingSoon: Partial<Record<Section, string>> = {
  projects:
    "Reclaim will find your projects and the build folders they can regenerate.",
  worktrees:
    "Reclaim will list git worktrees and tell you which ones are merged.",
  docker: "Reclaim will show Docker images, containers and volumes.",
};

export default function App() {
  const { items, measurements, scanning, error, rescan } = useScan();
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
  const sectionSizes: Partial<Record<Section, number>> = {};
  for (const item of items) {
    sectionSizes[item.section] =
      (sectionSizes[item.section] ?? 0) + knownSize(measurements[item.id]);
  }
  // A rescan can drop items, so count only selected ids that are still listed.
  const selectedItems = items.filter((item) => selected.has(item.id));
  const selectedSize = selectedItems.reduce(
    (sum, item) => sum + knownSize(measurements[item.id]),
    0,
  );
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
      return (
        <Empty>
          <EmptyHeader>
            <EmptyTitle>Coming soon</EmptyTitle>
            <EmptyDescription>
              {comingSoon[view] ?? "Nothing here yet."}
            </EmptyDescription>
          </EmptyHeader>
        </Empty>
      );
    }
    return (
      <ItemsTable
        items={sectionItems}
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
        <SidebarInset className="min-h-0">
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
                  {scanning
                    ? `Measuring… ${formatCount(measuredCount)} of ${formatCount(items.length)} items`
                    : `${formatCount(items.length)} items measured`}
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
            onReview={() =>
              setReview((current) => ({
                key: (current?.key ?? 0) + 1,
                ids: selectedItems.map((item) => item.id),
                open: true,
              }))
            }
          />
        </SidebarInset>
        <ItemDetails
          item={detailsItem}
          measurement={details ? measurements[details.id] : undefined}
          open={details?.open ?? false}
          onClose={() =>
            setDetails((current) => current && { ...current, open: false })
          }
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
            onDeleted={(outcome) => {
              select(
                outcome.steps
                  .filter((step) => step.result.type === "done")
                  .map((step) => step.id),
                false,
              );
              if (outcome.steps.some((step) => step.result.type !== "skipped"))
                void rescan();
            }}
          />
        )}
      </SidebarProvider>
    </TooltipProvider>
  );
}
