import { FolderGit2Icon } from "lucide-react";
import { useEffect, useState } from "react";
import type { Item, ItemId } from "@/bindings";
import { GlyphIcon, ItemIcon } from "@/components/item-icon";
import { ItemsTable, SelectBox } from "@/components/items-table";
import {
  Card,
  CardAction,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { knownSize, type Measurements } from "@/hooks/use-scan";
import { formatBytes, formatCount } from "@/lib/format";
import { kindIcon, projectKinds } from "@/lib/icons";
import { cleanable, groups, outermost, parentsOf } from "@/lib/items";

const ages = [
  { label: "Any time", value: 0 },
  { label: "1 month", value: 30 },
  { label: "3 months", value: 90 },
  { label: "6 months", value: 180 },
  { label: "1 year", value: 365 },
];

/**
 * The items of one section: what each kind adds up to, a filter for items
 * nobody changed lately, and the items as a tree, one tree per group.
 */
export function SectionView({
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
  const [unchanged, setUnchanged] = useState({ days: 0, before: 0 });
  const isShown = (item: Item) =>
    unchanged.days === 0 ||
    item.lastChange == null ||
    item.lastChange < unchanged.before;
  const shown = items.filter(isShown);
  const hiddenSelected = items
    .filter((item) => selected.has(item.id) && !isShown(item))
    .map((item) => item.id);
  useEffect(() => {
    if (hiddenSelected.length > 0) onSelect(hiddenSelected, false);
  });
  const parents = parentsOf(all);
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
      {items.some((item) => item.lastChange != null) && (
        <div className="flex items-center gap-2 text-sm">
          <span className="text-muted-foreground">Unchanged for at least</span>
          <Select
            items={ages}
            value={unchanged.days}
            onValueChange={(days) =>
              setUnchanged({
                days: days ?? 0,
                before: Date.now() / 1000 - (days ?? 0) * 86_400,
              })
            }
          >
            <SelectTrigger size="sm" aria-label="Unchanged for at least">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {ages.map((age) => (
                <SelectItem key={age.value} value={age.value}>
                  {age.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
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
      {groups(shown).map(([group, list]) => {
        // A group is the folder of a repo, or a kind of thing inside Docker.
        // A repo's group shows the repo's icon when it is listed.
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
