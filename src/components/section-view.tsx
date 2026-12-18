import { FolderGit2Icon } from "lucide-react";
import type { Item, ItemId, Section } from "@/bindings";
import { FilterBar } from "@/components/filter-bar";
import { GlyphIcon, ItemIcon } from "@/components/item-icon";
import { ItemsTable, SelectBox } from "@/components/items-table";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyTitle,
} from "@/components/ui/empty";
import { knownSize, type Measurements } from "@/hooks/use-scan";
import {
  applyFilters,
  clearFilters,
  type Filters,
  fit,
  sorter,
} from "@/lib/filters";
import { formatBytes, formatCount } from "@/lib/format";
import { kindIcon, projectKinds } from "@/lib/icons";
import { cleanable, groups, outermost, parentsOf } from "@/lib/items";

export function SectionView({
  section,
  items,
  all,
  measurements,
  filters: saved,
  onFiltersChange,
  selected,
  onSelect,
  onOpen,
}: {
  section: Section;
  items: Item[];
  all: Item[];
  measurements: Measurements;
  filters: Filters;
  onFiltersChange: (filters: Filters) => void;
  selected: ReadonlySet<ItemId>;
  onSelect: (ids: ItemId[], checked: boolean) => void;
  onOpen: (id: ItemId) => void;
}) {
  const filters = fit(saved, items);
  const { shown, context } = applyFilters(items, all, filters);
  const parents = parentsOf(all);
  const order = sorter(filters.sort, measurements, parents);
  const kinds = new Map<string, Item[]>();
  for (const item of shown.filter(cleanable)) {
    const list = kinds.get(item.kind);
    if (list) list.push(item);
    else kinds.set(item.kind, [item]);
  }
  const sizeOf = (list: Item[]) =>
    outermost(list, parents).reduce(
      (sum, item) => sum + knownSize(measurements[item.id]),
      0,
    );
  const totals = [...kinds]
    .filter(([, list]) => list.length > 1)
    .map(([kind, list]) => ({ kind, list, size: sizeOf(list) }))
    .sort((a, b) => b.size - a.size);

  return (
    <div className="flex flex-col gap-4">
      <FilterBar
        section={section}
        items={items}
        shown={shown.length}
        filters={filters}
        onChange={onFiltersChange}
      />
      {shown.length === 0 && (
        <Empty>
          <EmptyHeader>
            <EmptyTitle>No matches</EmptyTitle>
            <EmptyDescription>
              {filters.query.trim() === ""
                ? "Nothing here matches these filters."
                : `Nothing here matches “${filters.query.trim()}”.`}
            </EmptyDescription>
          </EmptyHeader>
          <EmptyContent>
            <Button
              variant="outline"
              onClick={() => onFiltersChange(clearFilters(filters))}
            >
              Clear filters
            </Button>
          </EmptyContent>
        </Empty>
      )}
      {totals.length > 0 && (
        <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
          {totals.map(({ kind, list, size }) => (
            <Card key={kind} size="sm" className="min-w-0">
              <CardHeader>
                <CardDescription className="flex min-w-0 items-center gap-1.5">
                  <GlyphIcon icon={kindIcon(kind)} />
                  <span className="truncate">
                    {kind} · {formatCount(list.length)}
                  </span>
                </CardDescription>
                <CardTitle className="tabular-nums">
                  {formatBytes(size)}
                </CardTitle>
                <CardAction>
                  <SelectBox
                    label={`Select every ${kind}`}
                    ids={list.map((item) => item.id)}
                    selected={selected}
                    onSelect={onSelect}
                  />
                </CardAction>
              </CardHeader>
            </Card>
          ))}
        </div>
      )}
      {groups(shown, order.groups).map(([group, list]) => {
        const repo = all.find(
          (item) => item.path === group && projectKinds.has(item.kind),
        );
        return (
          <section key={group ?? ""} className="flex flex-col gap-2">
            {group !== null && (
              <h2 className="flex items-center gap-2 text-sm">
                {repo ? (
                  <ItemIcon item={repo} />
                ) : group.startsWith("/") ? (
                  <FolderGit2Icon className="size-4 shrink-0" />
                ) : (
                  <GlyphIcon icon={kindIcon(list[0].kind)} />
                )}
                <span className="truncate font-mono font-medium" title={group}>
                  {group}
                </span>
                <span className="shrink-0 text-muted-foreground tabular-nums">
                  {formatCount(outermost(list, parents).length)} ·{" "}
                  {formatBytes(sizeOf(list))}
                </span>
              </h2>
            )}
            <ItemsTable
              items={list}
              all={all}
              measurements={measurements}
              compare={order.items}
              context={context}
              selected={selected}
              onSelect={onSelect}
              onOpen={onOpen}
            />
          </section>
        );
      })}
    </div>
  );
}
