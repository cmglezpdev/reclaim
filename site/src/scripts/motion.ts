import { format } from "../data/finds";

const reduced = matchMedia("(prefers-reduced-motion: reduce)");

export const wait = (ms: number) =>
  new Promise<void>((done) => setTimeout(done, reduced.matches ? 0 : ms));

/** Calls `step` from 0 to 1, or once with 1 when the visitor asked for less motion. */
export function tween(ms: number, step: (progress: number) => void) {
  if (reduced.matches) {
    step(1);
    return Promise.resolve();
  }
  return new Promise<void>((done) => {
    const start = performance.now();
    requestAnimationFrame(function tick(now) {
      const progress = Math.min(1, Math.max(0, (now - start) / ms));
      step(progress);
      if (progress < 1) requestAnimationFrame(tick);
      else done();
    });
  });
}

const targets = new WeakMap<Element, number>();

/** Rolls a number to its new value. The last call wins. */
export function countTo(element: Element, gb: number) {
  if (targets.get(element) === gb) return;
  const from = Number(element.textContent) || 0;
  targets.set(element, gb);
  void tween(500, (progress) => {
    if (targets.get(element) !== gb) return;
    const eased = 1 - (1 - progress) ** 3;
    element.textContent = format(from + (gb - from) * eased);
  });
}

/** Writes text at once and stops a roll that is still running. */
export function setText(element: Element, text: string) {
  targets.delete(element);
  element.textContent = text;
}

function animate(
  element: Element,
  frames: Keyframe[],
  options: KeyframeAnimationOptions,
) {
  if (reduced.matches) return undefined;
  return element.animate(frames, options);
}

export const pop = (element: Element) =>
  animate(element, [{}, { scale: 1.06 }, {}], { duration: 300 });

export const shake = (element: Element) =>
  animate(element, [{}, { translate: "-9px" }, { translate: "9px" }, {}], {
    duration: 400,
  });

/** Throws a copy of a drawing into the pail. */
export function fly(drawing: Element, pail: Element) {
  const from = drawing.getBoundingClientRect();
  if (reduced.matches || from.bottom < 0 || from.top > innerHeight) return;

  const copy = document.createElement("div");
  copy.className = "pointer-events-none fixed z-20";
  copy.style.cssText = `left:${from.left}px;top:${from.top}px;width:${from.width}px`;
  copy.append(drawing.cloneNode(true));
  document.body.append(copy);

  const to = pail.getBoundingClientRect();
  const x = to.left + 60 - from.left - from.width / 2;
  const y = to.top - from.top - from.height / 2;
  const flight = animate(
    copy,
    [
      {},
      {
        translate: `${x}px ${y}px`,
        scale: 0.12,
        rotate: "200deg",
        opacity: 0.4,
      },
    ],
    { duration: 800, easing: "cubic-bezier(.5,-.3,.4,1)" },
  );
  void flight?.finished.finally(() => copy.remove());
}
