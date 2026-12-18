import type { Item, ItemId, Plan, PlanStep } from "@/bindings";
import { cleanable } from "@/lib/items";

/** What a plan does to a project: clean the junk inside, or delete it whole. */
export type Mode = "clean" | "delete";

/**
 * The steps of a plan that lie in one project, and what the plan does to
 * it. Steps in no project, such as caches, worktrees or Docker, share one
 * group with no project.
 */
export type StepGroup = {
  project: Item | null;
  mode: Mode;
  steps: PlanStep[];
};

/** Whether the user can delete the item whole. */
export function deletesWhole(item: Item) {
  return item.actions.some((action) => action.type === "deleteProject");
}

/** Whether the folder at `folder` is `path` or holds it. */
export function holds(folder: string, path: string) {
  return path === folder || path.startsWith(`${folder}/`);
}

/**
 * The plan's steps by the outermost project that holds each one, projects in
 * the plan's order and the steps in no project last.
 */
export function groupSteps(plan: Plan, items: Item[]): StepGroup[] {
  const projects = items
    .filter(deletesWhole)
    .sort((a, b) => a.path.length - b.path.length);
  const byProject = new Map<ItemId | null, StepGroup>();
  for (const step of plan.steps) {
    const project =
      projects.find((each) => holds(each.path, step.path)) ?? null;
    const key = project?.id ?? null;
    let group = byProject.get(key);
    if (!group) {
      group = { project, mode: "clean", steps: [] };
      byProject.set(key, group);
    }
    group.steps.push(step);
    if (step.id === key) group.mode = "delete";
  }
  const rest = byProject.get(null);
  byProject.delete(null);
  return rest ? [...byProject.values(), rest] : [...byProject.values()];
}

/**
 * The ids to add to and take from a plan to switch `project` to `mode`.
 * Deleting it adds the project and takes away the junk inside it. Cleaning
 * it takes the project away and adds what inside it can be cleaned.
 */
export function switchTo(project: Item, mode: Mode, items: Item[]) {
  const junk = items
    .filter(
      (item) =>
        item.id !== project.id &&
        item.section === project.section &&
        holds(project.path, item.path) &&
        cleanable(item),
    )
    .map((item) => item.id);
  return mode === "delete"
    ? { add: [project.id], remove: junk }
    : { add: junk, remove: [project.id] };
}

/**
 * The selection after checking or unchecking `ids`. A project to delete and
 * what is selected inside it exclude each other, so the last one checked
 * wins: checking an item drops the selected projects that hold it, and
 * checking a project drops what is selected inside it.
 */
export function pick(
  selected: ReadonlySet<ItemId>,
  ids: ItemId[],
  checked: boolean,
  items: Item[],
) {
  const next = new Set(selected);
  if (!checked) {
    for (const id of ids) next.delete(id);
    return next;
  }
  const byId = new Map(items.map((item) => [item.id, item]));
  for (const id of ids) {
    const item = byId.get(id);
    if (item) {
      for (const other of next) {
        const each = byId.get(other);
        if (!each || other === id) continue;
        const clash =
          (deletesWhole(each) && holds(each.path, item.path)) ||
          (deletesWhole(item) && holds(item.path, each.path));
        if (clash) next.delete(other);
      }
    }
    next.add(id);
  }
  return next;
}
