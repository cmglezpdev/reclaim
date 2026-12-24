import {
  LOOK,
  READY,
  ROWS,
  STAYS,
  total,
  type FindId,
  type ReadyFind,
  type Row,
} from "../data/finds.ts";

/** The one state of the page: what is out of the ground, and which rows are picked at the core. */
export interface Dig {
  readonly dug: ReadonlySet<FindId>;
  readonly picked: ReadonlySet<Row["id"]>;
}

export const untouched: Dig = { dug: new Set(), picked: new Set() };

const undug = (dig: Dig, finds: readonly ReadyFind[]) =>
  finds.filter((find) => !dig.dug.has(find.id));

/** Takes finds out of the ground. A row with nothing left cannot stay picked. */
export function digUp(dig: Dig, ids: Iterable<FindId>): Dig {
  const dug = new Set([...dig.dug, ...ids]);
  const picked = ROWS.filter(
    (row) =>
      dig.picked.has(row.id) && row.finds.some((find) => !dug.has(find.id)),
  );
  return { dug, picked: new Set(picked.map((row) => row.id)) };
}

export function toggleFind(dig: Dig, id: FindId): Dig {
  if (!dig.dug.has(id)) return digUp(dig, [id]);
  return { ...dig, dug: new Set([...dig.dug].filter((other) => other !== id)) };
}

export function togglePick(dig: Dig, id: Row["id"]): Dig {
  const row = ROWS.find((row) => row.id === id);
  if (!row || !undug(dig, row.finds).length) return dig;
  const picked = new Set(dig.picked);
  if (!picked.delete(id)) picked.add(id);
  return { ...dig, picked };
}

/** What "Review" opens: the picked rows, or everything left when none is picked. */
export function plan(dig: Dig): ReadyFind[] {
  const rows = dig.picked.size
    ? ROWS.filter((row) => dig.picked.has(row.id))
    : ROWS;
  return undug(
    dig,
    rows.flatMap((row) => row.finds),
  );
}

export const totals = (dig: Dig) => ({
  dug: total(READY.filter((find) => dig.dug.has(find.id))),
  ready: total(undug(dig, READY)),
  look: total(LOOK),
  stays: total(STAYS),
});

export const rowLeft = (dig: Dig, row: Row) => ({
  gb: total(undug(dig, row.finds)),
  parts: row.parts.filter((finds) => undug(dig, finds).length).length,
});

/** What the disk gains, which is less than the listed sizes when files share their space. */
export const freed = (finds: readonly ReadyFind[]) =>
  total([
    { gb: total(finds) },
    ...finds.map((find) => ({ gb: -(find.sharedGb ?? 0) })),
  ]);
