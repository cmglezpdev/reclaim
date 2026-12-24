import { format, total, type FindId, type ReadyFind } from "../data/finds";
import { freed } from "./dig";
import { $, $$ } from "./dom";
import { wait } from "./motion";

const dialog = $<HTMLDialogElement>("#plan");
const title = $("#plan-title");
const text = $("#plan-text");
const list = $("#plan-list");
const close = $<HTMLButtonElement>("#plan-close");
const clean = $<HTMLButtonElement>("#plan-clean");
const items = $$<HTMLLIElement>("[data-item]");

let finds: readonly ReadyFind[] = [];
let cleaning = false;

function say(heading: string, detail: string) {
  title.textContent = heading;
  text.textContent = detail;
}

export function openPlan(planned: readonly ReadyFind[]) {
  finds = planned;
  const count = finds.length === 1 ? "1 item" : `${finds.length} items`;
  say(
    "Review plan",
    `${count}, up to ${format(total(finds))} GB. Deleted folders skip the Trash.`,
  );
  const ids = new Set(finds.map((find) => find.id as string));
  for (const item of items) {
    item.hidden = !ids.has(item.dataset.item ?? "");
    delete item.dataset.done;
  }
  close.textContent = "Cancel";
  clean.hidden = false;
  dialog.showModal();
  list.scrollTop = 0;
}

async function run(cleaned: (id: FindId) => void) {
  cleaning = true;
  close.disabled = clean.disabled = true;
  dialog.focus();
  say("Cleaning", "Reclaim checks each item again right before it cleans it.");

  const planned = new Set(finds.map((find) => find.id as string));
  for (const item of items.filter((i) => planned.has(i.dataset.item ?? ""))) {
    item.scrollIntoView({ block: "nearest" });
    await wait(220);
    item.dataset.done = "";
    cleaned(item.dataset.item as FindId);
  }

  const listed = total(finds);
  const gained = freed(finds);
  say(
    `Freed ${format(gained)} GB`,
    gained < listed
      ? `The plan said up to ${format(listed)} GB. .NET output shares disk space with the NuGet packages, so the disk gained less.`
      : "The disk gained the whole amount.",
  );
  cleaning = false;
  close.disabled = clean.disabled = false;
  clean.hidden = true;
  close.textContent = "Done";
  close.focus();
}

export function setUpPlan(on: { cleaned(id: FindId): void; closed(): void }) {
  clean.addEventListener("click", () => void run(on.cleaned));
  close.addEventListener("click", () => dialog.close());
  dialog.addEventListener("close", () => on.closed());
  dialog.addEventListener("cancel", (event) => {
    if (cleaning) event.preventDefault();
  });
}
