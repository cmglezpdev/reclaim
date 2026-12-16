import { CheckIcon, CircleHelpIcon, XIcon } from "lucide-react";
import type { Safety, Verdict } from "@/bindings";
import { Badge } from "@/components/ui/badge";

const safetyBadge: Record<
  Safety,
  { label: string; variant: "default" | "secondary" | "outline" }
> = {
  safe: { label: "Safe to delete", variant: "default" },
  unknown: { label: "Unknown", variant: "secondary" },
  notSafe: { label: "Not safe", variant: "outline" },
};

const checkIcon: Record<Safety, React.ReactNode> = {
  safe: <CheckIcon className="size-4 text-muted-foreground" />,
  unknown: <CircleHelpIcon className="size-4 text-muted-foreground" />,
  notSafe: <XIcon className="size-4 text-destructive" />,
};

export function VerdictBadge({ verdict }: { verdict: Verdict }) {
  const badge = safetyBadge[verdict.safety];
  return <Badge variant={badge.variant}>{badge.label}</Badge>;
}

/** Each check behind a verdict, with whether it passed. */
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
