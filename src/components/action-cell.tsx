import { cn } from "cn";
import type { StepAction } from "@/bindings";
import { TableCell } from "@/components/ui/table";

export function ActionCell({
  action,
  whole = false,
  wrap = false,
}: {
  action: StepAction;
  whole?: boolean;
  wrap?: boolean;
}) {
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
      className={cn(
        "font-mono text-xs",
        wrap ? "break-all whitespace-normal" : "max-w-48 truncate",
      )}
      title={action.executable}
    >
      {action.command.join(" ")}
    </TableCell>
  );
}
