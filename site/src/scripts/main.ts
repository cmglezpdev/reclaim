import "./copy";
import { FINDS, format, READY, ROWS, total, type FindId } from "../data/finds";
import { arcs } from "../lib/ring";
import {
  digUp,
  plan,
  rowLeft,
  toggleFind,
  togglePick,
  totals,
  untouched,
  type Dig,
} from "./dig";
import { $, $$ } from "./dom";
import { countTo, fly, pop, setText, shake, tween } from "./motion";
import { openPlan, setUpPlan } from "./plan";

const pail = $("#pail");
const digAll = $("#dig-all");
const orb = $<HTMLButtonElement>("#orb");
const orbLabel = $('[data-orb="label"]');
const orbAmount = $('[data-orb="amount"]');
const orbUnit = $('[data-orb="unit"]');
const review = $<HTMLButtonElement>("#review");
const done = $("#done");
const announcement = $("#announce");
const finds = $$<HTMLButtonElement>("[data-find]");
const rows = ROWS.map((row) => {
  const button = $<HTMLButtonElement>(`[data-row="${row.id}"]`);
  return {
    row,
    button,
    part: $("[data-part]", button),
    amount: $("[data-amount]", button),
    bar: $("[data-bar]", button),
  };
});
const rings = ["ready", "look", "stays"].map((status) =>
  $<SVGCircleElement>(`[data-arc="${status}"]`),
);

const everything = total(READY);
const peak = Math.max(...ROWS.map((row) => total(row.finds)));

let dig = untouched;
let scanning = false;
let shown = totals(dig);
let quiet: ReturnType<typeof setTimeout>;

function drawRing(share: typeof shown) {
  for (const [index, arc] of arcs(share).entries()) {
    const circle = rings[index];
    circle.style.opacity = arc.shown ? "1" : "0";
    circle.setAttribute("stroke-dasharray", arc.dash);
    circle.setAttribute("stroke-dashoffset", arc.offset);
  }
}

/** Waits for a pause, so a run of changes is read out once. */
function announce(text: string) {
  clearTimeout(quiet);
  quiet = setTimeout(() => (announcement.textContent = text), 700);
}

function renderRows() {
  for (const { row, button, part, amount, bar } of rows) {
    const { gb, parts } = rowLeft(dig, row);
    button.disabled = parts === 0;
    button.ariaPressed = String(dig.picked.has(row.id));
    part.textContent =
      parts > 0 && parts < row.parts.length
        ? `${parts} of ${row.parts.length} left`
        : "";
    amount.textContent = parts ? `${format(gb)} GB` : "Dug up";
    bar.style.scale = `${gb / peak} 1`;
  }
}

function render() {
  const now = totals(dig);
  const before = shown;
  shown = now;

  for (const button of finds) {
    button.ariaPressed = String(dig.dug.has(button.dataset.find as FindId));
  }
  for (const element of $$("[data-count]")) {
    countTo(element, element.dataset.count === "dug" ? now.dug : now.ready);
  }
  digAll.textContent = now.ready ? "Dig it all up" : "Bury it again";

  renderRows();
  review.hidden = now.ready === 0;
  done.hidden = now.ready > 0;
  review.textContent = dig.picked.size
    ? `Review ${format(total(plan(dig)))} GB`
    : "Review and clean";

  if (scanning) return;
  orbLabel.textContent = now.ready
    ? "Can go without a check"
    : "Nothing left to clean";
  orbUnit.textContent = now.ready ? "GB" : "";
  if (now.ready) countTo(orbAmount, now.ready);
  else setText(orbAmount, "Done");
  void tween(600, (progress) => {
    if (shown !== now || scanning) return;
    const ready = before.ready + (now.ready - before.ready) * progress;
    drawRing({ ...now, ready, dug: everything - ready });
  });
}

function set(next: Dig) {
  if (totals(next).dug !== shown.dug) {
    announce(`${format(totals(next).dug)} of ${format(everything)} GB dug up`);
  }
  dig = next;
  render();
}

function throwInPail(button: Element) {
  const drawing = $("svg", button);
  fly(drawing, pail);
}

for (const button of finds) {
  button.addEventListener("click", () => {
    const id = button.dataset.find as FindId;
    if (!dig.dug.has(id)) throwInPail(button);
    pop(pail);
    set(toggleFind(dig, id));
  });
}

for (const button of $$("[data-kept]")) {
  button.addEventListener("click", () =>
    shake($(".find-art, .find-knob", button)),
  );
}

digAll.addEventListener("click", () => {
  if (!totals(dig).ready) return set(untouched);
  for (const button of finds) {
    if (button.ariaPressed === "false") throwInPail(button);
  }
  pop(pail);
  set(
    digUp(
      dig,
      READY.map((find) => find.id),
    ),
  );
});

for (const { row, button } of rows) {
  button.addEventListener("click", () => set(togglePick(dig, row.id)));
}

review.addEventListener("click", () => openPlan(plan(dig)));

setUpPlan({
  cleaned: (id) => set(digUp(dig, [id])),
  // The browser gives focus back to Review, which is gone when nothing is left.
  closed: () => totals(dig).ready || done.focus(),
});

async function rescan() {
  if (scanning) return;
  scanning = true;
  orb.ariaBusy = "true";
  review.disabled = true;
  set(untouched);
  orbLabel.textContent = "Measuring";
  orbUnit.textContent = "GB so far";

  const { ready, look, stays } = totals(untouched);
  await tween(1900, (progress) => {
    const measured = progress * total(FINDS);
    setText(orbAmount, format(measured));
    drawRing({
      dug: 0,
      ready: Math.min(ready, measured),
      look: Math.min(look, Math.max(0, measured - ready)),
      stays: Math.min(stays, Math.max(0, measured - ready - look)),
    });
  });

  scanning = false;
  orb.ariaBusy = "false";
  review.disabled = false;
  render();
  announce(`Scan done. ${format(ready)} GB can go without a check`);
}

orb.addEventListener("click", () => void rescan());

new IntersectionObserver(([core]) => {
  pail.toggleAttribute("data-away", core.isIntersecting);
}).observe($("#core"));
