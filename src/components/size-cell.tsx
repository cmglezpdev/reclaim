import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import type { Measurement } from "@/hooks/use-scan";
import { formatBytes } from "@/lib/format";

/**
 * A size as far as it is known: a placeholder, a live count or the final
 * size, or "Unreadable" when Reclaim could read nothing of it.
 */
export function SizeCell({
  measurement,
}: {
  measurement: Measurement | undefined;
}) {
  if (!measurement || measurement.status === "pending") {
    return <Skeleton className="h-4 w-16" />;
  }
  if (
    measurement.status === "done" &&
    measurement.size === 0 &&
    measurement.unreadable > 0
  ) {
    return <span className="text-muted-foreground">Unreadable</span>;
  }
  return (
    <span className="inline-flex items-center gap-1.5 tabular-nums">
      {measurement.status === "measuring" && (
        <Spinner className="size-3 text-muted-foreground" />
      )}
      {formatBytes(measurement.size)}
    </span>
  );
}
