import { FolderGit2Icon } from "lucide-react";
import type { Item, ItemId, Section } from "@/bindings";
import { FilterBar } from "@/components/filter-bar";
import { GlyphIcon, ItemIcon } from "@/components/item-icon";
import { ItemsTable } from "@/components/items-table";
import { SelectBox } from "@/components/select-box";
import { Button } from "@/components/ui/button";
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
import {
  cleanable,
  groups,
  outermost,
  parentsOf,
  totalSize,
} from "@/lib/items";
import { kindGroups } from "@/lib/kinds";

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
  const size = (item: Item) => knownSize(measurements[item.id]);
  const totals = kindGroups(shown.filter(cleanable), parents, size).filter(
    (group) => group.items.length > 1,
  );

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
        <div className="grid grid-cols-2 gap-2 lg:grid-cols-3 xl:grid-cols-4">
          {totals.map((group) => (
            <label
              key={group.kind}
              className="flex min-w-0 items-center gap-2 rounded-xl bg-card px-3 py-2 text-sm transition-colors hover:bg-muted/60 has-data-checked:ring-2 has-data-checked:ring-primary"
            >
              <SelectBox
                label={`Select every ${group.kind}`}
                ids={group.items.map((item) => item.id)}
                selected={selected}
                onSelect={onSelect}
              />
              <GlyphIcon icon={kindIcon(group.kind)} />
              <span className="truncate text-muted-foreground">
                {group.kind}
              </span>
              <span className="-ml-1 shrink-0 text-muted-foreground tabular-nums">
                · {formatCount(group.items.length)}
              </span>
              <span className="ml-auto shrink-0 font-medium tabular-nums">
                {formatBytes(group.size)}
              </span>
            </label>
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
                  {formatBytes(totalSize(list, parents, size))}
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
