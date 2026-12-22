import { Button } from "@/components/ui/button";
import { formatBytes, formatCount } from "@/lib/format";

export function selectionText(count: number, size: number) {
  return `${formatCount(count)} ${count === 1 ? "item" : "items"} · ${formatBytes(size)}`;
}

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
  if (count === 0) return null;
  return (
    <footer className="pointer-events-none absolute inset-x-0 bottom-5 z-20 flex justify-center">
      <div className="pointer-events-auto flex animate-in items-center gap-1 rounded-full bg-primary py-2 pr-2 pl-5 text-primary-foreground shadow-xl duration-200 fade-in slide-in-from-bottom-6 motion-reduce:animate-none">
        <span className="mr-3 text-sm font-medium tabular-nums">
          {selectionText(count, size)}
        </span>
        <Button
          variant="ghost"
          className="rounded-full px-4 hover:bg-primary-foreground/15 hover:text-primary-foreground dark:hover:bg-primary-foreground/15"
          onClick={onClear}
        >
          Clear
        </Button>
        <Button
          variant="secondary"
          className="rounded-full bg-primary-foreground px-4 text-primary hover:bg-primary-foreground/90"
          onClick={onReview}
        >
          Review plan
        </Button>
      </div>
    </footer>
  );
}
