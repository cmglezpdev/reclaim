import { Button } from "@/components/ui/button";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { formatBytes, formatCount } from "@/lib/format";

export function SelectionTray({
  count,
  size,
  onClear,
}: {
  count: number;
  size: number;
  onClear: () => void;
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
        <Tooltip>
          {/* A disabled button gets no pointer events, so the span carries the tooltip. */}
          <TooltipTrigger render={<span />}>
            <Button disabled>Review plan</Button>
          </TooltipTrigger>
          <TooltipContent>Coming soon</TooltipContent>
        </Tooltip>
      </div>
    </footer>
  );
}
