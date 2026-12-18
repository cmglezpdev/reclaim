import { InfoIcon } from "lucide-react";
import { Fragment, useEffect, useState } from "react";
import {
  type CleanupRefused,
  commands,
  type Item,
  type ItemId,
  type LeftOut,
  type Outcome,
  type Plan,
  type PlanError,
  type PlanStep,
  type StepAction,
} from "@/bindings";
import { GlyphIcon, ItemIcon } from "@/components/item-icon";
import { RiskBadge } from "@/components/risk-badge";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Spinner } from "@/components/ui/spinner";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { formatBytes, formatCount, formatFact } from "@/lib/format";
import { kindIcon } from "@/lib/icons";
import {
  deletesWhole,
  groupSteps,
  holds,
  switchTo,
  type Mode,
  type StepGroup,
} from "@/lib/plan";
import { cn } from "@/lib/utils";

type Stage =
  | { step: "planning" }
  | { step: "planned"; plan: Plan }
  | { step: "cleaning"; plan: Plan }
  | { step: "done"; plan: Plan; outcome: Outcome }
  | { step: "failed"; title: string; message: string };

function isPlanError(error: unknown): error is PlanError {
  return (
    typeof error === "object" &&
    error !== null &&
    "type" in error &&
    error.type === "bulkHighRisk"
  );
}

function isCleanupRefused(error: unknown): error is CleanupRefused {
  return (
    typeof error === "object" &&
    error !== null &&
    "type" in error &&
    error.type === "updateInstalling"
  );
}

function errorMessage(error: unknown) {
  if (isPlanError(error)) {
    return `High-risk items are cleaned one at a time, never together with other items. Select only one of: ${error.names.join(", ")}.`;
  }
  return String(error);
}

function plural(count: number, word: string) {
  return `${formatCount(count)} ${count === 1 ? word : `${word}s`}`;
}

/**
 * Plans cleaning the items, shows the plan and runs it when the user agrees.
 * Switching a project between cleaning its junk and deleting it whole calls
 * `onSwitch` with the ids to add and take away, and the new `ids` are planned
 * again. Calls `onCleaned` after a run or an unknown result, with the ids it
 * cleaned.
 */
export function PlanDialog({
  ids,
  items,
  open,
  onClose,
  onSwitch,
  onCleaned,
}: {
  ids: ItemId[];
  items: Item[];
  open: boolean;
  onClose: () => void;
  onSwitch: (add: ItemId[], remove: ItemId[]) => void;
  onCleaned: (gone: ItemId[]) => void;
}) {
  const [stage, setStage] = useState<Stage>({ step: "planning" });
  // The project being switched, while its new plan is on its way.
  const [switching, setSwitching] = useState<ItemId | null>(null);

  useEffect(() => {
    let current = true;
    commands.planActions(ids).then(
      (plan) => {
        if (!current) return;
        setStage({ step: "planned", plan });
        setSwitching(null);
      },
      (error: unknown) => {
        if (!current) return;
        setStage({
          step: "failed",
          title: "Nothing was cleaned",
          message: errorMessage(error),
        });
        setSwitching(null);
      },
    );
    return () => {
      current = false;
    };
  }, [ids]);

  async function execute(plan: Plan) {
    setStage({ step: "cleaning", plan });
    try {
      const outcome = await commands.executePlan(
        plan.steps.map(({ id, identity, notes }) => ({ id, identity, notes })),
      );
      setStage({ step: "done", plan, outcome });
      onCleaned(
        outcome.steps
          .filter((step) => step.result.type === "done")
          .map((step) => step.id),
      );
    } catch (error) {
      if (isCleanupRefused(error)) {
        setStage({
          step: "failed",
          title: "Nothing was cleaned",
          message:
            "Reclaim is installing an update and will restart. Clean again after it opens.",
        });
        return;
      }
      setStage({
        step: "failed",
        title: "Some items may have been cleaned",
        message: `${errorMessage(error)} Reclaim is measuring everything again to show what is left.`,
      });
      onCleaned([]);
    }
  }

  function nameOf(id: ItemId, plan: Plan) {
    return (
      plan.steps.find((step) => step.id === id)?.name ??
      items.find((item) => item.id === id)?.name ??
      id
    );
  }

  const cleaning = stage.step === "cleaning";

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => !next && !cleaning && onClose()}
    >
      <DialogContent className="sm:max-w-2xl" showCloseButton={!cleaning}>
        {stage.step === "planning" && (
          <Waiting
            title="Review plan"
            text="Measuring the selected items again…"
          />
        )}
        {stage.step === "planned" && (
          <PlannedView
            plan={stage.plan}
            items={items}
            nameOf={(id) => nameOf(id, stage.plan)}
            switching={switching}
            onSwitch={(project, mode) => {
              setSwitching(project.id);
              const { add, remove } = switchTo(project, mode, items);
              onSwitch(add, remove);
            }}
            onCancel={onClose}
            onClean={() => void execute(stage.plan)}
          />
        )}
        {stage.step === "cleaning" && (
          <Waiting
            title="Cleaning"
            text="Reclaim checks each folder again right before it cleans it. Tool commands can take a few minutes."
          />
        )}
        {stage.step === "done" && (
          <DoneView
            plan={stage.plan}
            outcome={stage.outcome}
            nameOf={(id) => nameOf(id, stage.plan)}
            onClose={onClose}
          />
        )}
        {stage.step === "failed" && (
          <>
            <DialogHeader>
              <DialogTitle>Review plan</DialogTitle>
            </DialogHeader>
            <Alert variant="destructive">
              <AlertTitle>{stage.title}</AlertTitle>
              <AlertDescription>{stage.message}</AlertDescription>
            </Alert>
            <DialogFooter>
              <Button variant="outline" onClick={onClose}>
                Close
              </Button>
            </DialogFooter>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}

function Waiting({ title, text }: { title: string; text: string }) {
  return (
    <DialogHeader>
      <DialogTitle>{title}</DialogTitle>
      <DialogDescription className="flex items-center gap-2">
        <Spinner />
        {text}
      </DialogDescription>
    </DialogHeader>
  );
}

function PlannedView({
  plan,
  items,
  nameOf,
  switching,
  onSwitch,
  onCancel,
  onClean,
}: {
  plan: Plan;
  items: Item[];
  nameOf: (id: ItemId) => string;
  switching: ItemId | null;
  onSwitch: (project: Item, mode: Mode) => void;
  onCancel: () => void;
  onClean: () => void;
}) {
  const groups = groupSteps(plan, items);
  const risky = plan.steps.some((step) => step.risk !== "low");
  const deletes = plan.steps.some(
    (step) =>
      step.action.type === "delete" || step.action.type === "removeWorktree",
  );
  const runsTools = plan.steps.some((step) => step.action.type === "runTool");
  const usesDocker = plan.steps.some((step) => step.action.type === "docker");
  const byId = new Map(items.map((item) => [item.id, item]));
  const deleted = plan.steps.filter((step) => isWhole(step, byId));
  // A group shows why the plan keeps its project, and what the plan leaves
  // out inside a project it deletes goes with that project anyway.
  const leftOut = plan.leftOut.filter((left) => {
    if (groups.some((group) => group.project?.id === left.id)) return false;
    const item = byId.get(left.id);
    return !item || !deleted.some((step) => holds(step.path, item.path));
  });
  return (
    <>
      <DialogHeader>
        <DialogTitle>Review plan</DialogTitle>
        <DialogDescription>
          {plan.steps.length === 0
            ? "None of the selected items can be cleaned."
            : [
                `Clean ${plural(plan.steps.length, "item")} and free up to ${formatBytes(plan.total)}.`,
                deletes &&
                  "Deleted folders skip the Trash, so the space comes back at once.",
                runsTools &&
                  "A tool's own command may keep part of its folder, so it can free less.",
                usesDocker &&
                  "Docker refuses to remove what a container still uses.",
              ]
                .filter(Boolean)
                .join(" ")}
        </DialogDescription>
      </DialogHeader>
      <div className="-mx-4 max-h-[55vh] overflow-y-auto px-4">
        {groups.length > 0 && (
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Name</TableHead>
                <TableHead>Action</TableHead>
                <TableHead className="text-right">Size</TableHead>
                <TableHead>Risk</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {groups.map((group) => (
                <GroupRows
                  key={group.project?.id ?? ""}
                  group={group}
                  items={byId}
                  titled={groups.length > 1}
                  refused={plan.leftOut.find(
                    (left) => left.id === group.project?.id,
                  )}
                  switching={switching}
                  onSwitch={onSwitch}
                />
              ))}
            </TableBody>
          </Table>
        )}
        {leftOut.length > 0 && (
          <div className="mt-4 flex flex-col gap-1 text-sm">
            <h3 className="font-medium">Left out</h3>
            <ul className="flex flex-col gap-1 text-muted-foreground">
              {leftOut.map((left) => (
                <li key={left.id}>
                  {nameOf(left.id)}: {left.reason}
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>
      {risky && (
        <Alert variant="destructive">
          <AlertTitle>Some items are not low risk</AlertTitle>
          <AlertDescription>
            They may hold data you would miss. Check each one before you clean
            it.
          </AlertDescription>
        </Alert>
      )}
      <DialogFooter>
        <Button variant="outline" onClick={onCancel}>
          Cancel
        </Button>
        <Button
          variant="destructive"
          disabled={plan.steps.length === 0 || switching !== null}
          onClick={onClean}
        >
          Clean
        </Button>
      </DialogFooter>
    </>
  );
}

/**
 * A project's header, with its switch between cleaning its junk and deleting
 * it whole, and the steps inside it. The steps in no project get a plain
 * header, and only when `titled`.
 */
function GroupRows({
  group,
  items,
  titled,
  refused,
  switching,
  onSwitch,
}: {
  group: StepGroup;
  items: ReadonlyMap<ItemId, Item>;
  titled: boolean;
  refused: LeftOut | undefined;
  switching: ItemId | null;
  onSwitch: (project: Item, mode: Mode) => void;
}) {
  const { project, mode, steps } = group;
  // A note many steps share, such as pnpm's on each node_modules, shows once.
  const seen = new Set<string>();
  const notesOf = (step: PlanStep) => {
    const facts = (items.get(step.id)?.facts ?? [])
      .filter((fact) => fact.label === "Note")
      .map((fact) => `${formatFact(fact)}.`);
    const fresh = [...step.notes, ...facts].filter((note) => !seen.has(note));
    for (const note of fresh) seen.add(note);
    return fresh;
  };
  return (
    <>
      {project ? (
        <TableRow className="bg-muted/50 hover:bg-muted/50">
          <TableCell colSpan={4} className="whitespace-normal">
            <div className="flex min-w-0 items-center gap-2">
              <ItemIcon item={project} />
              <span className="flex min-w-0 flex-col">
                <span className="flex items-center gap-2">
                  <span className="truncate font-medium">{project.name}</span>
                  <span className="shrink-0 text-muted-foreground tabular-nums">
                    {formatBytes(
                      steps.reduce((sum, step) => sum + step.size, 0),
                    )}
                  </span>
                </span>
                <span className="font-mono text-xs break-all text-muted-foreground select-text">
                  {project.path}
                </span>
              </span>
              <span className="ml-auto flex shrink-0 items-center gap-2">
                {switching === project.id && <Spinner />}
                <ToggleGroup
                  aria-label={`What to do with ${project.name}`}
                  variant="outline"
                  size="sm"
                  spacing={0}
                  value={[mode]}
                  disabled={switching !== null}
                  onValueChange={(value) => {
                    const next = value.find((each) => each !== mode);
                    if (next === "clean" || next === "delete") {
                      onSwitch(project, next);
                    }
                  }}
                >
                  <ToggleGroupItem
                    value="clean"
                    className="text-muted-foreground aria-pressed:bg-background aria-pressed:text-foreground"
                  >
                    Clean
                  </ToggleGroupItem>
                  <ToggleGroupItem
                    value="delete"
                    className="text-muted-foreground aria-pressed:bg-destructive/15 aria-pressed:text-destructive"
                  >
                    Delete project
                  </ToggleGroupItem>
                </ToggleGroup>
              </span>
            </div>
            {refused && (
              <p className="mt-1 text-xs text-destructive">
                Reclaim keeps the project: {refused.reason}
              </p>
            )}
          </TableCell>
        </TableRow>
      ) : (
        titled && (
          <TableRow className="bg-muted/50 hover:bg-muted/50">
            <TableCell colSpan={4} className="font-medium">
              Outside projects
            </TableCell>
          </TableRow>
        )
      )}
      {steps.map((step) => {
        const item = items.get(step.id);
        const whole = isWhole(step, items);
        const notes = whole ? step.notes : notesOf(step);
        const name = !project
          ? step.name
          : step.id === project.id
            ? project.name
            : step.path.slice(project.path.length + 1);
        return (
          <Fragment key={step.id}>
            <TableRow className={whole ? "border-b-0" : undefined}>
              <TableCell
                className={cn("max-w-56", project && "pl-6")}
                title={step.path}
              >
                <span className="flex min-w-0 items-center gap-2">
                  <StepIcon item={item} kind={step.kind} />
                  <span className="truncate">{name}</span>
                  {!whole && notes.length > 0 && (
                    <Tooltip>
                      <TooltipTrigger
                        render={<span className="inline-flex shrink-0" />}
                        aria-label="Notes"
                      >
                        <InfoIcon className="size-3.5 text-muted-foreground" />
                      </TooltipTrigger>
                      <TooltipContent className="max-w-xs">
                        <ul className="flex flex-col gap-1">
                          {notes.map((note) => (
                            <li key={note}>{note}</li>
                          ))}
                        </ul>
                      </TooltipContent>
                    </Tooltip>
                  )}
                </span>
              </TableCell>
              <ActionCell action={step.action} whole={whole} />
              <TableCell className="text-right tabular-nums">
                {formatBytes(step.size)}
              </TableCell>
              <TableCell>
                <RiskBadge risk={step.risk} />
              </TableCell>
            </TableRow>
            {whole && (
              <TableRow className="hover:bg-transparent">
                <TableCell
                  colSpan={4}
                  className={cn(
                    "pt-0 text-xs whitespace-normal text-destructive",
                    project && "pl-6",
                  )}
                >
                  <ul className="flex list-disc flex-col gap-1 pl-4">
                    {notes.map((note) => (
                      <li key={note}>{note}</li>
                    ))}
                  </ul>
                </TableCell>
              </TableRow>
            )}
          </Fragment>
        );
      })}
    </>
  );
}

/** Whether the step deletes a whole project. */
function isWhole(step: PlanStep, items: ReadonlyMap<ItemId, Item>) {
  const item = items.get(step.id);
  return step.action.type === "delete" && !!item && deletesWhole(item);
}

function ActionCell({ action, whole }: { action: StepAction; whole: boolean }) {
  if (action.type === "delete") {
    return (
      <TableCell>{whole ? "Delete whole folder" : "Delete folder"}</TableCell>
    );
  }
  if (action.type === "removeWorktree") {
    return (
      <TableCell title={action.repo}>
        {action.backup ? "Back up, then remove worktree" : "Remove worktree"}
      </TableCell>
    );
  }
  if (action.type === "pruneWorktree") {
    return <TableCell title={action.repo}>Drop git's record</TableCell>;
  }
  return (
    <TableCell
      className="max-w-48 truncate font-mono text-xs"
      title={action.executable}
    >
      {action.command.join(" ")}
    </TableCell>
  );
}

function DoneView({
  plan,
  outcome,
  nameOf,
  onClose,
}: {
  plan: Plan;
  outcome: Outcome;
  nameOf: (id: ItemId) => string;
  onClose: () => void;
}) {
  const notDone = outcome.steps.filter((step) => step.result.type !== "done");
  const ran = outcome.steps.some((step) => step.result.type !== "skipped");
  const backedUp = outcome.steps.flatMap(({ id, backup }) =>
    backup ? [{ id, backup }] : [],
  );
  return (
    <>
      <DialogHeader>
        <DialogTitle>
          {ran ? `Freed ${formatBytes(outcome.freed)}` : "Nothing was cleaned"}
        </DialogTitle>
        {ran && (
          <DialogDescription>
            Measured from the free space on your disk. The items Reclaim cleaned
            or tried to clean held {formatBytes(outcome.estimated)}.
            {plan.steps.some((step) => step.action.type === "docker") &&
              " Docker frees space inside its VM disk first, so your Mac may get it back only after a few minutes."}
          </DialogDescription>
        )}
      </DialogHeader>
      {notDone.length > 0 && (
        <Alert variant="destructive">
          <AlertTitle>
            {plural(notDone.length, "item")} not fully cleaned
          </AlertTitle>
          <AlertDescription>
            <ul>
              {notDone.map(({ id, result }) => (
                <li key={id}>
                  {nameOf(id)}:{" "}
                  {result.type === "skipped"
                    ? `Skipped. ${result.reason}`
                    : result.type === "failed"
                      ? `Failed. ${result.error}`
                      : null}
                </li>
              ))}
            </ul>
          </AlertDescription>
        </Alert>
      )}
      {backedUp.length > 0 && (
        <Alert>
          <AlertTitle>Backed up first</AlertTitle>
          <AlertDescription>
            <ul className="flex flex-col gap-2">
              {backedUp.map(({ id, backup }) => (
                <li key={id}>
                  {nameOf(id)}: saved under {backup.reference} in {backup.repo}.
                  To restore it, run:
                  <code className="mt-1 block rounded bg-muted p-2 font-mono text-xs break-all select-all">
                    {backup.restore}
                  </code>
                </li>
              ))}
            </ul>
          </AlertDescription>
        </Alert>
      )}
      <DialogFooter>
        <Button onClick={onClose}>Close</Button>
      </DialogFooter>
    </>
  );
}

/** The step's item icon, or its kind's when the item is no longer listed. */
function StepIcon({ item, kind }: { item: Item | undefined; kind: string }) {
  if (item) return <ItemIcon item={item} />;
  return <GlyphIcon icon={kindIcon(kind)} className="size-4 shrink-0" />;
}
