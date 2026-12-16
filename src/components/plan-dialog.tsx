import { useEffect, useState } from "react";
import {
  commands,
  type Item,
  type ItemId,
  type Outcome,
  type Plan,
  type PlanError,
} from "@/bindings";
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
import { formatBytes, formatCount } from "@/lib/format";

type Stage =
  | { step: "planning" }
  | { step: "planned"; plan: Plan }
  | { step: "deleting"; plan: Plan }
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

function errorMessage(error: unknown) {
  if (isPlanError(error)) {
    return `High-risk items are deleted one at a time, never together with other items. Select only one of: ${error.names.join(", ")}.`;
  }
  return String(error);
}

function plural(count: number, word: string) {
  return `${formatCount(count)} ${count === 1 ? word : `${word}s`}`;
}

/**
 * Plans deleting the items, shows the plan and runs it when the user agrees.
 * Calls `onDeleted` after a run or an unknown result, with the ids it deleted.
 */
export function PlanDialog({
  ids,
  items,
  open,
  onClose,
  onDeleted,
}: {
  ids: ItemId[];
  items: Item[];
  open: boolean;
  onClose: () => void;
  onDeleted: (gone: ItemId[]) => void;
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
          title: "Nothing was deleted",
          message: errorMessage(error),
        }),
    );
    return () => {
      current = false;
    };
  }, [ids]);

  async function execute(plan: Plan) {
    setStage({ step: "deleting", plan });
    try {
      const outcome = await commands.executePlan(
        plan.steps.map((step) => step.id),
      );
      setStage({ step: "done", plan, outcome });
      onDeleted(
        outcome.steps
          .filter((step) => step.result.type === "done")
          .map((step) => step.id),
      );
    } catch (error) {
      // Only a PlanError comes before anything is touched.
      if (isPlanError(error)) {
        setStage({
          step: "failed",
          title: "Nothing was deleted",
          message: errorMessage(error),
        });
        return;
      }
      setStage({
        step: "failed",
        title: "Some items may have been deleted",
        message: `${errorMessage(error)} Reclaim is measuring everything again to show what is left.`,
      });
      onDeleted([]);
    }
  }

  function nameOf(id: ItemId, plan: Plan) {
    return (
      plan.steps.find((step) => step.id === id)?.name ??
      items.find((item) => item.id === id)?.name ??
      id
    );
  }

  const deleting = stage.step === "deleting";

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => !next && !deleting && onClose()}
    >
      <DialogContent className="sm:max-w-xl" showCloseButton={!deleting}>
        {stage.step === "planning" && (
          <Waiting
            title="Review plan"
            text="Measuring the selected items again…"
          />
        )}
        {stage.step === "planned" && (
          <PlannedView
            plan={stage.plan}
            nameOf={(id) => nameOf(id, stage.plan)}
            onCancel={onClose}
            onDelete={() => void execute(stage.plan)}
          />
        )}
        {stage.step === "deleting" && (
          <Waiting
            title="Deleting"
            text="Reclaim checks each folder again right before it deletes it."
          />
        )}
        {stage.step === "done" && (
          <DoneView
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
  nameOf,
  onCancel,
  onDelete,
}: {
  plan: Plan;
  nameOf: (id: ItemId) => string;
  onCancel: () => void;
  onDelete: () => void;
}) {
  const risky = plan.steps.some((step) => step.risk !== "low");
  return (
    <>
      <DialogHeader>
        <DialogTitle>Review plan</DialogTitle>
        <DialogDescription>
          {plan.steps.length === 0
            ? "None of the selected items can be deleted."
            : `Delete ${plural(plan.steps.length, "item")} and free up to ${formatBytes(plan.total)}. Deleted folders skip the Trash, so the space comes back at once.`}
        </DialogDescription>
      </DialogHeader>
      {plan.steps.length > 0 && (
        <div className="max-h-72 overflow-y-auto">
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Name</TableHead>
                <TableHead className="text-right">Size</TableHead>
                <TableHead>Risk</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {plan.steps.map((step) => (
                <TableRow key={step.id}>
                  <TableCell className="max-w-72 truncate" title={step.path}>
                    {step.name}
                  </TableCell>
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
      {risky && (
        <Alert variant="destructive">
          <AlertTitle>Some items are not low risk</AlertTitle>
          <AlertDescription>
            They may hold data you would miss. Check each one before you delete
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
          onClick={onDelete}
        >
          Delete
        </Button>
      </DialogFooter>
    </>
  );
}

function DoneView({
  outcome,
  nameOf,
  onClose,
}: {
  outcome: Outcome;
  nameOf: (id: ItemId) => string;
  onClose: () => void;
}) {
  const notDone = outcome.steps.filter((step) => step.result.type !== "done");
  const ran = outcome.steps.some((step) => step.result.type !== "skipped");
  return (
    <>
      <DialogHeader>
        <DialogTitle>
          {ran ? `Freed ${formatBytes(outcome.freed)}` : "Nothing was deleted"}
        </DialogTitle>
        {ran && (
          <DialogDescription>
            Measured from the free space on your disk. The items Reclaim deleted
            or tried to delete held {formatBytes(outcome.estimated)}.
          </DialogDescription>
        )}
      </DialogHeader>
      {notDone.length > 0 && (
        <Alert variant="destructive">
          <AlertTitle>
            {plural(notDone.length, "item")} not fully deleted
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
      <DialogFooter>
        <Button onClick={onClose}>Close</Button>
      </DialogFooter>
    </>
  );
}
