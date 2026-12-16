import type { Item, ItemId } from "@/bindings";
import { RiskBadge } from "@/components/risk-badge";
import { SizeCell } from "@/components/size-cell";
import { Checkbox } from "@/components/ui/checkbox";
import { Progress } from "@/components/ui/progress";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { knownSize, type Measurements } from "@/hooks/use-scan";
import { formatFact } from "@/lib/format";

/** Measured items first, biggest first; the rest keep the engine's order. */
function sortBySize(items: Item[], measurements: Measurements) {
  const rank = (item: Item) => {
    const measurement = measurements[item.id];
    return measurement?.status === "done" ? measurement.size : -1;
  };
  return [...items].sort((a, b) => rank(b) - rank(a));
}

export function ItemsTable({
  items,
  measurements,
  selected,
  onSelect,
  onOpen,
}: {
  items: Item[];
  measurements: Measurements;
  selected: ReadonlySet<ItemId>;
  onSelect: (ids: ItemId[], checked: boolean) => void;
  onOpen: (id: ItemId) => void;
}) {
  const rows = sortBySize(items, measurements);
  const biggest = Math.max(
    1,
    ...items.map((item) => knownSize(measurements[item.id])),
  );
  const selectedCount = items.filter((item) => selected.has(item.id)).length;

  return (
    <Table>
      <TableHeader>
        <TableRow>
          <TableHead className="w-10">
            <Checkbox
              aria-label="Select all"
              checked={items.length > 0 && selectedCount === items.length}
              indeterminate={selectedCount > 0 && selectedCount < items.length}
              onCheckedChange={(checked) =>
                onSelect(
                  items.map((item) => item.id),
                  checked,
                )
              }
            />
          </TableHead>
          <TableHead>Name</TableHead>
          <TableHead>Kind</TableHead>
          <TableHead className="w-48">Size</TableHead>
          <TableHead>Risk</TableHead>
          <TableHead>Key fact</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((item) => {
          const measurement = measurements[item.id];
          const fact = item.facts[0];
          return (
            <TableRow
              key={item.id}
              className="cursor-default"
              data-state={selected.has(item.id) ? "selected" : undefined}
              onClick={() => onOpen(item.id)}
            >
              <TableCell onClick={(event) => event.stopPropagation()}>
                <Checkbox
                  aria-label={`Select ${item.name}`}
                  checked={selected.has(item.id)}
                  onCheckedChange={(checked) => onSelect([item.id], checked)}
                />
              </TableCell>
              <TableCell className="max-w-64 truncate font-medium">
                {item.name}
              </TableCell>
              <TableCell className="text-muted-foreground">
                {item.kind}
              </TableCell>
              <TableCell>
                <div className="flex flex-col gap-1.5">
                  <SizeCell measurement={measurement} />
                  <Progress value={(knownSize(measurement) / biggest) * 100} />
                </div>
              </TableCell>
              <TableCell>
                <RiskBadge risk={item.risk} />
              </TableCell>
              <TableCell className="text-muted-foreground">
                {fact && `${fact.label}: ${formatFact(fact)}`}
              </TableCell>
            </TableRow>
          );
        })}
      </TableBody>
    </Table>
  );
}
