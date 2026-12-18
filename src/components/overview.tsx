import type { Item, ItemId } from "@/bindings";
import { ItemIcon } from "@/components/item-icon";
import { SizeCell } from "@/components/size-cell";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Progress } from "@/components/ui/progress";
import { knownSize, type Measurements } from "@/hooks/use-scan";
import { formatBytes, formatCount } from "@/lib/format";
import { outermost, parentsOf } from "@/lib/items";

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <Card size="sm">
      <CardHeader>
        <CardDescription>{label}</CardDescription>
        <CardTitle className="text-2xl tabular-nums">{value}</CardTitle>
      </CardHeader>
    </Card>
  );
}

export function Overview({
  items,
  measurements,
  scanning,
  onOpen,
}: {
  items: Item[];
  measurements: Measurements;
  scanning: boolean;
  onOpen: (id: ItemId) => void;
}) {
  const counted = outermost(items, parentsOf(items));
  const total = counted.reduce(
    (sum, item) => sum + knownSize(measurements[item.id]),
    0,
  );
  const files = counted.reduce((sum, item) => {
    const measurement = measurements[item.id];
    return (
      sum +
      (measurement && measurement.status !== "pending" ? measurement.files : 0)
    );
  }, 0);
  const biggest = [...items]
    .sort(
      (a, b) => knownSize(measurements[b.id]) - knownSize(measurements[a.id]),
    )
    .slice(0, 8);
  const top = Math.max(
    1,
    ...biggest.map((item) => knownSize(measurements[item.id])),
  );

  return (
    <div className="flex flex-col gap-4">
      <div className="grid grid-cols-3 gap-4">
        <Stat
          label={scanning ? "Measured so far" : "Measured"}
          value={formatBytes(total)}
        />
        <Stat label="Items" value={formatCount(items.length)} />
        <Stat label="Files" value={formatCount(files)} />
      </div>
      <Card>
        <CardHeader>
          <CardTitle>Biggest items</CardTitle>
          <CardDescription>Click an item to see its details.</CardDescription>
        </CardHeader>
        <CardContent>
          <ul className="flex flex-col">
            {biggest.map((item) => (
              <li key={item.id}>
                <button
                  type="button"
                  className="flex w-full flex-col gap-1.5 rounded-md px-2 py-2 text-left text-sm hover:bg-muted"
                  onClick={() => onOpen(item.id)}
                >
                  <span className="flex items-center justify-between gap-4">
                    <span className="flex min-w-0 items-center gap-2">
                      <ItemIcon item={item} />
                      <span className="truncate font-medium">{item.name}</span>
                    </span>
                    <SizeCell measurement={measurements[item.id]} />
                  </span>
                  <Progress
                    value={(knownSize(measurements[item.id]) / top) * 100}
                  />
                </button>
              </li>
            ))}
          </ul>
        </CardContent>
      </Card>
    </div>
  );
}
