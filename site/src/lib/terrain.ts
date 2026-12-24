/** Random numbers from a fixed seed, so every build draws the same ground. */
function dice(seed: number) {
  let state = seed;
  return () => (state = (state * 16807) % 2147483647) / 2147483647;
}

const round = (value: number) => Math.round(value * 10) / 10;

/** The wavy top of a layer, in a box of 1440 by 60. */
export function edge(seed: number): string {
  const roll = dice(seed * 7919);
  let path = "M0 60V30";
  for (let x = 0; x < 1440; x += 180) {
    path += `Q${x + 90} ${round(roll() * 56)} ${x + 180} ${round(22 + roll() * 22)}`;
  }
  return `${path}V60Z`;
}

export interface Stone {
  x: number;
  y: number;
  r: number;
  turn: number;
  light: boolean;
}

/** One stone for each column of the box, whole and apart from its neighbours. */
export function stones(
  seed: number,
  count: number,
  width: number,
  height: number,
): Stone[] {
  const roll = dice(seed * 104729);
  return Array.from({ length: count }, (_, column) => {
    const r = round(5 + roll() * 15);
    return {
      x: round(((column + 0.25 + roll() * 0.5) * width) / count),
      y: round(r + roll() * (height - 2 * r)),
      r,
      turn: round(roll() * 50 - 25),
      light: roll() > 0.5,
    };
  });
}
