import type { totals } from "../scripts/dig.ts";

type Share = ReturnType<typeof totals>;

/** Room for the round ends of two arcs, in GB of the 100 that the ring stands for. */
const GAP = 2.6;

function arc(start: number, length: number) {
  const visible = Math.max(0, length - GAP);
  return {
    dash: `${visible.toFixed(2)} 100`,
    offset: (-(start + GAP / 2)).toFixed(2),
    shown: length > 0,
  };
}

/** The whole ring is the 100 GB of the sample. What is dug up leaves a gap. */
export const arcs = ({ dug, ready, look, stays }: Share) => [
  arc(0, ready),
  arc(ready + dug, look),
  arc(ready + dug + look, stays),
];
