import type { Item, ItemId } from "@/bindings";

export type Parents = ReadonlyMap<ItemId, ItemId | null>;

export function parentsOf(all: Item[]): Parents {
  return new Map(all.map((item) => [item.id, item.parent ?? null]));
}

/** Their sizes add up without counting a folder twice: a repo's size already includes the repos inside it. */
export function outermost(list: Item[], parents: Parents) {
  const listed = new Set(list.map((item) => item.id));
  return list.filter((item) => {
    for (let id = item.parent; id; id = parents.get(id) ?? null) {
      if (listed.has(id)) return false;
    }
    return true;
  });
}

/** Deleting a whole project has its own checkbox, so a project's select checkbox takes only its junk. */
export function cleanable(item: Item) {
  return item.actions.some(
    (action) =>
      action.type !== "reveal" &&
      action.type !== "start" &&
      action.type !== "deleteProject",
  );
}

/** A low-risk item with no verdict, such as a cache its tool fills again, needs no check. */
export function ready(item: Item) {
  if (!cleanable(item)) return false;
  return item.verdict ? item.verdict.safety === "safe" : item.risk === "low";
}

export type TreeRow = {
  item: Item;
  parent: Item | null;
  depth: number;
  subtree: Item[];
};

export function tree(
  list: Item[],
  parents: Parents,
  order: (items: Item[]) => Item[],
): TreeRow[] {
  const listed = new Set(list.map((item) => item.id));
  const children = new Map<ItemId | null, Item[]>();
  for (const item of list) {
    let parent = item.parent ?? null;
    while (parent && !listed.has(parent)) parent = parents.get(parent) ?? null;
    const siblings = children.get(parent);
    if (siblings) siblings.push(item);
    else children.set(parent, [item]);
  }
  const rows: TreeRow[] = [];
  const add = (parent: Item | null, depth: number) => {
    const subtree: Item[] = [];
    for (const item of order(children.get(parent?.id ?? null) ?? [])) {
      const row: TreeRow = { item, parent, depth, subtree: [item] };
      rows.push(row);
      row.subtree.push(...add(item, depth + 1));
      subtree.push(...row.subtree);
    }
    return subtree;
  };
  add(null, 0);
  return rows;
}

export function groups(
  list: Item[],
  order: (a: [string, Item[]], b: [string, Item[]]) => number,
) {
  const byGroup = new Map<string | null, Item[]>();
  for (const item of list) {
    const group = item.group ?? null;
    const items = byGroup.get(group);
    if (items) items.push(item);
    else byGroup.set(group, [item]);
  }
  return [...byGroup].sort((a, b) =>
    a[0] === null ? -1 : b[0] === null ? 1 : order([a[0], a[1]], [b[0], b[1]]),
  );
}
