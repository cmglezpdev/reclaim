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
 * Deleting it adds the project; the plan leaves out the junk inside it.
 * Cleaning it takes the project away and adds what inside it can be cleaned.
 */
export function switchTo(project: Item, mode: Mode, items: Item[]) {
  if (mode === "delete") return { add: [project.id], remove: [] };
  const junk = items.filter(
    (item) =>
      item.id !== project.id &&
      item.section === project.section &&
      holds(project.path, item.path) &&
      cleanable(item),
  );
  return { add: junk.map((item) => item.id), remove: [project.id] };
}
