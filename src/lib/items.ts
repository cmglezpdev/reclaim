import type { Item } from "@/bindings";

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
