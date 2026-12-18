import type { Item, ItemId, Safety } from "@/bindings";
import { safetyLabels } from "@/components/verdict";
import { knownSize, type Measurements } from "@/hooks/use-scan";
import { isStackFact } from "@/lib/icons";
import { outermost, type Parents } from "@/lib/items";
import { kindLabel } from "@/lib/kinds";

export type Sort = "size" | "name" | "newest" | "oldest";

type Facet = {
  key: string;
  label: string;
  inherit: boolean;
  values: (item: Item) => string[];
  option?: (value: string, items: Item[]) => string;
};

/** `inherit` means a parent's value counts for the items inside it, so Stack = Rust keeps a repo's `target` folder. */
const facets = [
  {
    key: "kind",
    label: "Kind",
    inherit: false,
    values: (item) => [item.kind],
    option: (kind, items) => kindLabel(kind, items),
  },
  {
    key: "stack",
    label: "Stack",
    inherit: true,
    values: (item) => [
      ...new Set(
        item.facts
          .filter(isStackFact)
          .flatMap((fact) => fact.value.text?.split(", ") ?? []),
      ),
    ],
  },
  {
    key: "creator",
    label: "Created by",
    inherit: true,
    values: (item) =>
      item.facts.flatMap((fact) =>
        fact.label === "Created by" && fact.value.text !== undefined
          ? [fact.value.text]
          : [],
      ),
  },
  {
    key: "verdict",
    label: "Verdict",
    inherit: false,
    values: (item) => (item.verdict ? [item.verdict.safety] : []),
    option: (safety) => safetyLabels[safety as Safety],
  },
] as const satisfies readonly Facet[];

export type FacetKey = (typeof facets)[number]["key"];

export type Filters = {
  query: string;
  sort: Sort;
  /** 0 means any time. */
  unchangedDays: number;
  /** An empty or missing set filters nothing. */
  picked: Partial<Record<FacetKey, ReadonlySet<string>>>;
};

export const noFilters: Filters = {
  query: "",
  sort: "size",
  unchangedDays: 0,
  picked: {},
};

/** Date filters and sorts mean nothing on a tab whose items have no last change, such as Docker. */
export function fit(filters: Filters, items: Item[]): Filters {
  if (items.some((item) => item.lastChange != null)) return filters;
  return {
    ...filters,
    unchangedDays: 0,
    sort:
      filters.sort === "newest" || filters.sort === "oldest"
        ? "size"
        : filters.sort,
  };
}

export function clearFilters(filters: Filters): Filters {
  return { ...noFilters, sort: filters.sort };
}

export function isFiltering(filters: Filters) {
  return (
    filters.query.trim() !== "" ||
    filters.unchangedDays > 0 ||
    Object.values(filters.picked).some((set) => set && set.size > 0)
  );
}

export type FacetOption = { value: string; label: string; count: number };

/** A menu with a pick stays, its gone values at 0, so a rescan that empties it never leaves a filter the user cannot undo. */
export function facetOptions(items: Item[], filters: Filters) {
  return facets.flatMap((facet) => {
    const byValue = new Map<string, Item[]>();
    for (const item of items) {
      for (const value of facet.values(item)) {
        const list = byValue.get(value);
        if (list) list.push(item);
        else byValue.set(value, [item]);
      }
    }
    const picked = filters.picked[facet.key] ?? new Set<string>();
    if (byValue.size < 2 && picked.size === 0) return [];
    for (const value of picked) if (!byValue.has(value)) byValue.set(value, []);
    const label = (value: string, list: Item[]) =>
      "option" in facet ? facet.option(value, list) : value;
    const options: FacetOption[] = [...byValue]
      .map(([value, list]) => ({
        value,
        label: label(value, list),
        count: list.length,
      }))
      .sort((a, b) => b.count - a.count || a.label.localeCompare(b.label));
    return [{ key: facet.key, label: facet.label, options }];
  });
}

/** Facts that name an item. Notes and explanations would make a word like "pnpm" match every node_modules. */
const searchedFacts: ReadonlySet<string> = new Set([
  "Branch",
  "Repo",
  "Remote",
  "Created by",
  "Languages",
  "Frameworks",
  "Tool",
  "Tags",
  "Image",
  "Compose project",
]);

function haystack(item: Item) {
  return [
    item.name,
    item.path,
    item.group ?? "",
    ...item.facts
      .filter((fact) => searchedFacts.has(fact.label))
      .map((fact) => fact.value.text ?? ""),
  ]
    .join("\n")
    .toLowerCase();
}

/**
 * Returns the items to show: those that match, and their ancestors so a match
 * stays under its repo. `context` holds the ancestors that do not match on their own.
 */
export function applyFilters(
  items: Item[],
  all: Item[],
  filters: Filters,
): { shown: Item[]; context: ReadonlySet<ItemId> } {
  if (!isFiltering(filters)) return { shown: items, context: new Set() };
  const byId = new Map(all.map((item) => [item.id, item]));
  const lineage = (item: Item) => {
    const chain = [item];
    for (let id = item.parent; id; id = byId.get(id)?.parent) {
      const parent = byId.get(id);
      if (!parent) break;
      chain.push(parent);
    }
    return chain;
  };

  const words = filters.query.toLowerCase().split(/\s+/).filter(Boolean);
  const before = Date.now() / 1000 - filters.unchangedDays * 86_400;
  const tests: ((item: Item) => boolean)[] = [];
  if (words.length > 0) {
    tests.push((item) =>
      lineage(item).some((each) => {
        const text = haystack(each);
        return words.every((word) => text.includes(word));
      }),
    );
  }
  if (filters.unchangedDays > 0) {
    tests.push((item) => item.lastChange == null || item.lastChange < before);
  }
  for (const facet of facets) {
    const picked = filters.picked[facet.key];
    if (!picked || picked.size === 0) continue;
    tests.push((item) =>
      (facet.inherit ? lineage(item) : [item]).some((each) =>
        facet.values(each).some((value) => picked.has(value)),
      ),
    );
  }

  const listed = new Set(items.map((item) => item.id));
  const matched = new Set<ItemId>();
  const kept = new Set<ItemId>();
  for (const item of items) {
    if (!tests.every((test) => test(item))) continue;
    matched.add(item.id);
    for (const each of lineage(item)) kept.add(each.id);
  }
  const shown = items.filter((item) => kept.has(item.id));
  const context = new Set(
    [...kept].filter((id) => listed.has(id) && !matched.has(id)),
  );
  return { shown, context };
}

type Ranked = { name: string; size: number; lastChange: number | null };

const missingLast = (
  a: number | null,
  b: number | null,
  by: (a: number, b: number) => number,
) => (a === null ? (b === null ? 0 : 1) : b === null ? -1 : by(a, b));

const comparators: Record<Sort, (a: Ranked, b: Ranked) => number> = {
  size: (a, b) => b.size - a.size,
  name: (a, b) =>
    a.name.localeCompare(b.name, undefined, {
      numeric: true,
      sensitivity: "base",
    }),
  newest: (a, b) => missingLast(a.lastChange, b.lastChange, (x, y) => y - x),
  oldest: (a, b) => missingLast(a.lastChange, b.lastChange, (x, y) => x - y),
};

export function sorter(
  sort: Sort,
  measurements: Measurements,
  parents: Parents,
) {
  const compare = comparators[sort];
  const rankItem = (item: Item): Ranked => {
    const measurement = measurements[item.id];
    return {
      name: item.name,
      size: measurement?.status === "done" ? measurement.size : -1,
      lastChange: item.lastChange ?? null,
    };
  };
  const rankGroup = ([key, list]: [string, Item[]]): Ranked => {
    const dates = list.flatMap((item) =>
      item.lastChange == null ? [] : [item.lastChange],
    );
    return {
      name: key,
      size: outermost(list, parents).reduce(
        (sum, item) => sum + knownSize(measurements[item.id]),
        0,
      ),
      lastChange:
        dates.length === 0
          ? null
          : sort === "oldest"
            ? Math.min(...dates)
            : Math.max(...dates),
    };
  };
  return {
    items: (a: Item, b: Item) => compare(rankItem(a), rankItem(b)),
    groups: (a: [string, Item[]], b: [string, Item[]]) =>
      compare(rankGroup(a), rankGroup(b)),
  };
}
