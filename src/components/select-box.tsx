import type { Item, ItemId } from "@/bindings";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";

export function SelectBox({
  label,
  ids,
  selected,
  onSelect,
  empty,
}: {
  label: string;
  ids: ItemId[];
  selected: ReadonlySet<ItemId>;
  onSelect: (ids: ItemId[], checked: boolean) => void;
  empty?: string;
}) {
  const count = ids.filter((id) => selected.has(id)).length;
  const box = (
    <Checkbox
      aria-label={label}
      disabled={ids.length === 0}
      checked={ids.length > 0 && count === ids.length}
      indeterminate={count > 0 && count < ids.length}
      onCheckedChange={(checked) => onSelect(ids, checked)}
    />
  );
  if (ids.length > 0 || !empty) return box;
  // A disabled control gets no hover, so the tip hangs on a span around it.
  return (
    <Tooltip>
      <TooltipTrigger render={<span className="flex w-fit" />}>
        {box}
      </TooltipTrigger>
      <TooltipContent>{empty}</TooltipContent>
    </Tooltip>
  );
}

/** Takes the user's own files too, so it is red and never part of a `SelectBox`. */
export function DeleteBox({
  item,
  selected,
  onSelect,
}: {
  item: Item;
  selected: ReadonlySet<ItemId>;
  onSelect: (ids: ItemId[], checked: boolean) => void;
}) {
  return (
    <Checkbox
      className="data-checked:border-destructive data-checked:bg-destructive dark:data-checked:bg-destructive"
      aria-label={`Delete ${item.name}`}
      checked={selected.has(item.id)}
      onCheckedChange={(checked) => onSelect([item.id], checked)}
    />
  );
}
