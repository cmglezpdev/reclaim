import type { Item, ItemId } from "@/bindings";

/**
 * The items of `list` that no other item of `list` holds. Their sizes add up
 * without counting a folder twice: a repo's size already includes the repos
 * inside it.
 */
export function outermost(list: Item[], all: Item[]) {
  const parents = new Map(all.map((item) => [item.id, item.parent]));
  const listed = new Set(list.map((item) => item.id));
  return list.filter((item) => {
    for (let id = item.parent; id; id = parents.get(id) ?? null) {
      if (listed.has(id)) return false;
    }
    return true;
  });
}

/** Whether Reclaim can do more with the item than show it in Finder. */
export function cleanable(item: Item) {
  return item.actions.some((action) => action.type !== "reveal");
}

/**
 * One row of a tree of items: an item, the row it hangs under, how deep it
 * sits, and the item with everything that hangs under it.
 */
export type TreeRow = {
  item: Item;
  parent: Item | null;
  depth: number;
  subtree: Item[];
};

/**
 * The items of `list` as a tree, in `order` at each level. An item hangs
 * under the nearest item of `list` whose folder holds it.
 */
export function tree(
  list: Item[],
  all: Item[],
  order: (items: Item[]) => Item[],
): TreeRow[] {
  const parents = new Map(all.map((item) => [item.id, item.parent]));
  const listed = new Set(list.map((item) => item.id));
  const children = new Map<ItemId | null, Item[]>();
  for (const item of list) {
    let parent = item.parent ?? null;
    while (parent && !listed.has(parent)) parent = parents.get(parent) ?? null;
    children.set(parent, [...(children.get(parent) ?? []), item]);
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
