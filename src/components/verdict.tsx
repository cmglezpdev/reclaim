import { CheckIcon, CircleHelpIcon, XIcon } from "lucide-react";
import type { Safety, Verdict } from "@/bindings";
import { Badge } from "@/components/ui/badge";

export const safetyLabels: Record<Safety, string> = {
  safe: "Safe to delete",
  unknown: "Unknown",
  notSafe: "Not safe",
};

const safetyVariant: Record<Safety, "default" | "secondary" | "outline"> = {
  safe: "default",
  unknown: "secondary",
  notSafe: "outline",
};

const checkIcon: Record<Safety, React.ReactNode> = {
  safe: <CheckIcon className="size-4 text-muted-foreground" />,
  unknown: <CircleHelpIcon className="size-4 text-muted-foreground" />,
  notSafe: <XIcon className="size-4 text-destructive" />,
};

export function VerdictBadge({ verdict }: { verdict: Verdict }) {
  return (
    <Badge variant={safetyVariant[verdict.safety]}>
      {safetyLabels[verdict.safety]}
    </Badge>
  );
}

export function VerdictChecks({ verdict }: { verdict: Verdict }) {
  return (
    <ul className="flex flex-col gap-1.5">
      {verdict.checks.map((check) => (
        <li key={check.text} className="flex items-start gap-2">
          <span className="mt-0.5 shrink-0">{checkIcon[check.safety]}</span>
          <span>{check.text}</span>
        </li>
      ))}
    </ul>
  );
}
