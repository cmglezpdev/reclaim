import type { Item } from "@/bindings";
import { knownSize, type Measurements } from "@/hooks/use-scan";
import { cleanable, outermost, type Parents, ready } from "@/lib/items";

export function overviewFigures(
  items: Item[],
  measurements: Measurements,
  parents: Parents,
) {
  const size = (item: Item) => knownSize(measurements[item.id]);
  const counted = outermost(items, parents);
  const total = counted.reduce((sum, item) => sum + size(item), 0);
  const files = counted.reduce((sum, item) => {
    const measurement = measurements[item.id];
    return (
      sum +
      (measurement && measurement.status !== "pending" ? measurement.files : 0)
    );
  }, 0);

  const readyItems = outermost(items.filter(ready), parents);
  const readySize = readyItems.reduce((sum, item) => sum + size(item), 0);

  // What needs a look, less the ready items inside it: a worktree's
  // `target` folder already counts as ready.
  const lookItems = outermost(
    items.filter((item) => cleanable(item) && !ready(item)),
    parents,
  );
  const lookOwn = new Map(lookItems.map((item) => [item.id, size(item)]));
  for (const item of readyItems) {
    for (let id = item.parent; id; id = parents.get(id) ?? null) {
      const own = lookOwn.get(id);
      if (own !== undefined) {
        lookOwn.set(id, Math.max(0, own - size(item)));
        break;
      }
    }
  }
  const lookSize = [...lookOwn.values()].reduce((sum, own) => sum + own, 0);
  const staysSize = Math.max(0, total - readySize - lookSize);

  return {
    total,
    files,
    readyItems,
    readySize,
    lookItems,
    lookOwn,
    lookSize,
    staysSize,
  };
}
