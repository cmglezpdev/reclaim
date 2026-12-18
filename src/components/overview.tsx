import { ChevronRightIcon, SparklesIcon } from "lucide-react";
import { cn } from "cn";
import type { Item, ItemId, Section } from "@/bindings";
import { ItemIcon } from "@/components/item-icon";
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
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { VerdictBadge } from "@/components/verdict";
import { type View, viewTitles } from "@/components/view-tabs";
import { knownSize, type Measurements } from "@/hooks/use-scan";
import { formatAge, formatBytes, formatCount, formatDate } from "@/lib/format";
import { projectKinds } from "@/lib/icons";
import { cleanable, outermost, parentsOf, ready } from "@/lib/items";

const sections: Section[] = ["caches", "projects", "worktrees", "docker"];

// Whole class names, so Tailwind finds them.
const sectionFills: Record<Section, string> = {
  caches: "bg-section-caches",
  projects: "bg-section-projects",
  worktrees: "bg-section-worktrees",
  docker: "bg-section-docker",
};

function percent(part: number, whole: number) {
  return whole > 0 ? (part / whole) * 100 : 0;
}

/**
 * What the user can free now, where the space goes by section, and the
 * biggest items, each with a box to add it to the plan.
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
  const sizeOf = (list: Item[]) =>
    outermost(list, parents).reduce(
      (sum, item) => sum + knownSize(measurements[item.id]),
      0,
    );
  const total = sizeOf(items);
  const files = outermost(items, parents).reduce((sum, item) => {
    const measurement = measurements[item.id];
    return (
      sum +
      (measurement && measurement.status !== "pending" ? measurement.files : 0)
    );
  }, 0);
  const readyItems = outermost(items.filter(ready), parents);
  const readyIds = readyItems.map((item) => item.id);
  const readySize = sizeOf(readyItems);
  const bySection = sections.map((section) => {
    const list = items.filter((item) => item.section === section);
    return {
      section,
      size: sizeOf(list),
      ready: sizeOf(list.filter(ready)),
    };
  });
  const biggest = [...items]
    .sort(
      (a, b) => knownSize(measurements[b.id]) - knownSize(measurements[a.id]),
    )
    .slice(0, 8);
  const top = Math.max(
    1,
    ...biggest.map((item) => knownSize(measurements[item.id])),
  );
  const judged = biggest.some((item) => item.verdict != null);

  return (
    <div className="flex flex-col gap-4">
      <div className="grid gap-4 md:grid-cols-[minmax(0,1fr)_minmax(0,1.3fr)]">
        <Card>
          <CardHeader>
            <CardDescription className="flex items-center gap-1.5">
              <SparklesIcon className="size-4 text-safe" />
              Ready to clean
            </CardDescription>
          </CardHeader>
          <CardContent className="flex flex-1 flex-col gap-1">
            <p className="font-heading text-5xl font-semibold tracking-tight tabular-nums">
              {formatBytes(readySize)}
            </p>
            <p className="text-muted-foreground">
              {readyItems.length === 0
                ? "Nothing is ready yet. Open a section to review its items."
                : `In ${formatCount(readyItems.length)} ${readyItems.length === 1 ? "item" : "items"} that are low risk, or that Reclaim checked as safe.`}
            </p>
          </CardContent>
          <CardFooter>
            <Button
              disabled={readyIds.every((id) => selected.has(id))}
              onClick={() => onSelect(readyIds, true)}
            >
              Select all ready items
            </Button>
          </CardFooter>
        </Card>
        <Card>
          <CardHeader>
            <CardTitle>Where your space goes</CardTitle>
            <CardDescription>
              {formatBytes(total)} {scanning ? "measured so far" : "measured"}{" "}
              in {formatCount(items.length)} items and {formatCount(files)}{" "}
              files
            </CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-3">
            <div className="flex h-3 gap-0.5 overflow-hidden rounded-full bg-muted">
              {bySection.map(({ section, size }) =>
                size > 0 ? (
                  <Tooltip key={section}>
                    <TooltipTrigger
                      render={
                        <div
                          className={sectionFills[section]}
                          style={{ flexGrow: size }}
                        />
                      }
                    />
                    <TooltipContent>
                      {viewTitles[section]} · {formatBytes(size)}
                    </TooltipContent>
                  </Tooltip>
                ) : null,
              )}
            </div>
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>Section</TableHead>
                  <TableHead className="text-right">Size</TableHead>
                  <TableHead className="text-right">Share</TableHead>
                  <TableHead className="text-right">Ready to clean</TableHead>
                  <TableHead className="w-8" />
                </TableRow>
              </TableHeader>
              <TableBody>
                {bySection.map(({ section, size, ready: readyInSection }) => (
                  <TableRow
                    key={section}
                    className="cursor-default"
                    onClick={() => onView(section)}
                  >
                    <TableCell>
                      <span className="flex items-center gap-2">
                        <span
                          className={cn(
                            "size-2.5 shrink-0 rounded-sm",
                            sectionFills[section],
                          )}
                        />
                        {viewTitles[section]}
                      </span>
                    </TableCell>
                    <TableCell className="text-right">
                      <span className="tabular-nums">{formatBytes(size)}</span>
                    </TableCell>
                    <TableCell className="text-right">
                      <span className="text-muted-foreground tabular-nums">
                        {Math.round(percent(size, total))}%
                      </span>
                    </TableCell>
                    <TableCell className="text-right">
                      <span className="tabular-nums">
                        {formatBytes(readyInSection)}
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
                ))}
              </TableBody>
            </Table>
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
                    <Badge variant="outline">
                      <span
                        className={cn(
                          "size-2 rounded-full",
                          sectionFills[item.section],
                        )}
                      />
                      {viewTitles[item.section]}
                    </Badge>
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
                        value={(knownSize(measurements[item.id]) / top) * 100}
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
