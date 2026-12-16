import { Button } from "@/components/ui/button";
import { formatBytes, formatCount } from "@/lib/format";

export function SelectionTray({
  count,
  size,
  onClear,
  onReview,
}: {
  count: number;
  size: number;
  onClear: () => void;
  onReview: () => void;
}) {
  return (
    <footer className="flex items-center gap-3 border-t bg-background px-6 py-3">
      <span className="text-sm tabular-nums">
        {count === 0
          ? "No items selected"
          : `${formatCount(count)} ${count === 1 ? "item" : "items"} · ${formatBytes(size)}`}
      </span>
      <div className="ml-auto flex items-center gap-2">
        <Button variant="ghost" disabled={count === 0} onClick={onClear}>
          Clear
        </Button>
        <Button disabled={count === 0} onClick={onReview}>
          Review plan
        </Button>
      </div>
    </footer>
  );
}
