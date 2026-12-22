import type { Risk } from "@/bindings";
import { Badge } from "@/components/ui/badge";

const riskBadge: Record<
  Risk,
  { label: string; variant: "secondary" | "outline" | "destructive" }
> = {
  low: { label: "Low", variant: "secondary" },
  medium: { label: "Medium", variant: "outline" },
  high: { label: "High", variant: "destructive" },
};

export function RiskBadge({
  risk,
  named = false,
}: {
  risk: Risk;
  named?: boolean;
}) {
  const { label, variant } = riskBadge[risk];
  return <Badge variant={variant}>{named ? `${label} risk` : label}</Badge>;
}
