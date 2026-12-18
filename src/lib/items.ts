import type { Item, ItemId } from "@/bindings";

/** The parent of each item, by id. */
export type Parents = ReadonlyMap<ItemId, ItemId | null>;

export function parentsOf(all: Item[]): Parents {
  return new Map(all.map((item) => [item.id, item.parent ?? null]));
}

/**
 * The items of `list` that no other item of `list` holds. Their sizes add up
 * without counting a folder twice: a repo's size already includes the repos
 * inside it.
 */
export function outermost(list: Item[], parents: Parents) {
  const listed = new Set(list.map((item) => item.id));
  return list.filter((item) => {
    for (let id = item.parent; id; id = parents.get(id) ?? null) {
      if (listed.has(id)) return false;
    }
    return true;
  });
}

/**
 * Whether a plan can take the item from a checkbox: it does more than show
 * it or start its engine. Deleting a whole project is asked for from its
 * details only, so a project's checkbox still takes only its junk.
 */
export function cleanable(item: Item) {
  return item.actions.some(
    (action) =>
      action.type !== "reveal" &&
      action.type !== "start" &&
      action.type !== "deleteProject",
  );
}

/**
 * Whether the user can clean the item without checking it first: a worktree
 * whose verdict is safe, or a low-risk item with no verdict, such as a cache
 * that its tool fills again.
 */
export function ready(item: Item) {
  if (!cleanable(item)) return false;
  return item.verdict ? item.verdict.safety === "safe" : item.risk === "low";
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

/**
 * The items of `list` split by their group, groups in name order. Items
 * without a group come first, under `null`.
 */
export function groups(list: Item[]) {
  const byGroup = new Map<string | null, Item[]>();
  for (const item of list) {
    const group = item.group ?? null;
    const items = byGroup.get(group);
    if (items) items.push(item);
    else byGroup.set(group, [item]);
  }
  return [...byGroup].sort(([a], [b]) =>
    a === null ? -1 : b === null ? 1 : a.localeCompare(b),
  );
}
