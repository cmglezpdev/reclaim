import { useEffect, useState } from "react";
import {
  type CleanupRefused,
  commands,
  type Item,
  type ItemId,
  type Outcome,
  type Plan,
  type PlanError,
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
import { formatBytes, formatCount, formatFact } from "@/lib/format";
import { kindIcon } from "@/lib/icons";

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
 * Calls `onCleaned` after a run or an unknown result, with the ids it cleaned.
 */
export function PlanDialog({
  ids,
  items,
  open,
  onClose,
  onCleaned,
}: {
  ids: ItemId[];
  items: Item[];
  open: boolean;
  onClose: () => void;
  onCleaned: (gone: ItemId[]) => void;
}) {
  const [stage, setStage] = useState<Stage>({ step: "planning" });

  useEffect(() => {
    let current = true;
    commands.planActions(ids).then(
      (plan) => current && setStage({ step: "planned", plan }),
      (error: unknown) =>
        current &&
        setStage({
          step: "failed",
          title: "Nothing was cleaned",
          message: errorMessage(error),
        }),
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
      <DialogContent className="sm:max-w-xl" showCloseButton={!cleaning}>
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
  onCancel,
  onClean,
}: {
  plan: Plan;
  items: Item[];
  nameOf: (id: ItemId) => string;
  onCancel: () => void;
  onClean: () => void;
}) {
  const risky = plan.steps.some((step) => step.risk !== "low");
  const deletes = plan.steps.some(
    (step) =>
      step.action.type === "delete" || step.action.type === "removeWorktree",
  );
  const runsTools = plan.steps.some((step) => step.action.type === "runTool");
  const usesDocker = plan.steps.some((step) => step.action.type === "docker");
  const planned = new Set(plan.steps.map((step) => step.id));
  // Two steps may share a name and a note, so each step's notes stay apart.
  const stepNotes = plan.steps.flatMap((step) =>
    step.notes.map((note, index) => ({
      key: `${step.id}:${index}`,
      text: `${step.name}: ${note}`,
    })),
  );
  const catalogNotes = [
    ...new Set(
      items
        .filter((item) => planned.has(item.id))
        .flatMap((item) => item.facts)
        .filter((fact) => fact.label === "Note")
        .map((fact) => `${formatFact(fact)}.`),
    ),
  ].map((text) => ({ key: text, text }));
  const notes = [...stepNotes, ...catalogNotes];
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
      {plan.steps.length > 0 && (
        <div className="max-h-72 overflow-y-auto">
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
              {plan.steps.map((step) => (
                <TableRow key={step.id}>
                  <TableCell className="max-w-48" title={step.path}>
                    <span className="flex min-w-0 items-center gap-2">
                      <StepIcon
                        item={items.find((item) => item.id === step.id)}
                        kind={step.kind}
                      />
                      <span className="truncate">{step.name}</span>
                    </span>
                  </TableCell>
                  <ActionCell action={step.action} />
                  <TableCell className="text-right tabular-nums">
                    {formatBytes(step.size)}
                  </TableCell>
                  <TableCell>
                    <RiskBadge risk={step.risk} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      )}
      {notes.length > 0 && (
        <Alert>
          <AlertTitle>Before you clean</AlertTitle>
          <AlertDescription>
            <ul>
              {notes.map((note) => (
                <li key={note.key}>{note.text}</li>
              ))}
            </ul>
          </AlertDescription>
        </Alert>
      )}
      {risky && (
        <Alert variant="destructive">
          <AlertTitle>Some items are not low risk</AlertTitle>
          <AlertDescription>
            They may hold data you would miss. Check each one before you clean
            it.
          </AlertDescription>
        </Alert>
      )}
      {plan.leftOut.length > 0 && (
        <Alert>
          <AlertTitle>Left out</AlertTitle>
          <AlertDescription>
            <ul>
              {plan.leftOut.map((left) => (
                <li key={left.id}>
                  {nameOf(left.id)}: {left.reason}
                </li>
              ))}
            </ul>
          </AlertDescription>
        </Alert>
      )}
      <DialogFooter>
        <Button variant="outline" onClick={onCancel}>
          Cancel
        </Button>
        <Button
          variant="destructive"
          disabled={plan.steps.length === 0}
          onClick={onClean}
        >
          Clean
        </Button>
      </DialogFooter>
    </>
  );
}

function ActionCell({ action }: { action: StepAction }) {
  if (action.type === "delete") {
    return <TableCell>Delete folder</TableCell>;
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
