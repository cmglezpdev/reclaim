import { ChevronDownIcon, SearchIcon, XIcon } from "lucide-react";
import { useEffect, useRef } from "react";
import type { Item, Section } from "@/bindings";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  type FacetKey,
  type FacetOption,
  type Filters,
  clearFilters,
  facetOptions,
  isFiltering,
  type Sort,
} from "@/lib/filters";
import { formatCount } from "@/lib/format";

const placeholders: Record<Section, string> = {
  projects: "Search projects by name, path, branch or stack",
  worktrees: "Search worktrees by name, branch or repo",
  caches: "Search caches by name or tool",
  docker: "Search Docker by name, tag or compose project",
};

const ages = [
  { label: "Any time", value: 0 },
  { label: "1 month", value: 30 },
  { label: "3 months", value: 90 },
  { label: "6 months", value: 180 },
  { label: "1 year", value: 365 },
];

const sorts: { label: string; value: Sort; dated?: boolean }[] = [
  { label: "Largest first", value: "size" },
  { label: "Name A–Z", value: "name" },
  { label: "Recently changed", value: "newest", dated: true },
  { label: "Least recently changed", value: "oldest", dated: true },
];

export function FilterBar({
  section,
  items,
  shown,
  filters,
  onChange,
}: {
  section: Section;
  items: Item[];
  shown: number;
  filters: Filters;
  onChange: (filters: Filters) => void;
}) {
  const search = useRef<HTMLInputElement>(null);
  const dated = items.some((item) => item.lastChange != null);
  const sortOptions = sorts.filter((sort) => dated || !sort.dated);

  useEffect(() => {
    // The Tauri webview has no find bar, so ⌘F searches the list instead.
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.metaKey || event.key !== "f") return;
      event.preventDefault();
      search.current?.focus();
      search.current?.select();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  function pick(key: FacetKey, picked: ReadonlySet<string>) {
    onChange({ ...filters, picked: { ...filters.picked, [key]: picked } });
  }

  return (
    <div className="flex flex-wrap items-center gap-2 text-sm">
      <div className="relative w-full max-w-sm min-w-56 flex-1">
        <SearchIcon className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
        <Input
          ref={search}
          value={filters.query}
          placeholder={placeholders[section]}
          aria-label="Search"
          autoComplete="off"
          spellCheck={false}
          className="bg-card pr-8 pl-8"
          onChange={(event) =>
            onChange({ ...filters, query: event.target.value })
          }
          onKeyDown={(event) => {
            if (event.key === "Escape" && filters.query !== "") {
              event.preventDefault();
              onChange({ ...filters, query: "" });
            }
          }}
        />
        {filters.query !== "" && (
          <Button
            variant="ghost"
            size="icon-xs"
            aria-label="Clear search"
            className="absolute top-1/2 right-1 -translate-y-1/2"
            onClick={() => {
              onChange({ ...filters, query: "" });
              search.current?.focus();
            }}
          >
            <XIcon />
          </Button>
        )}
      </div>
      {facetOptions(items, filters).map((facet) => (
        <FacetMenu
          key={facet.key}
          label={facet.label}
          options={facet.options}
          picked={filters.picked[facet.key] ?? new Set()}
          onPick={(picked) => pick(facet.key, picked)}
        />
      ))}
      {dated && (
        <div className="flex items-center gap-2">
          <span className="text-muted-foreground">Unchanged for at least</span>
          <Select
            items={ages}
            value={filters.unchangedDays}
            onValueChange={(days) =>
              onChange({ ...filters, unchangedDays: days ?? 0 })
            }
          >
            <SelectTrigger
              size="sm"
              className="bg-card"
              aria-label="Unchanged for at least"
            >
              <SelectValue />
            </SelectTrigger>
            <SelectContent alignItemWithTrigger={false}>
              {ages.map((age) => (
                <SelectItem key={age.value} value={age.value}>
                  {age.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      )}
      <Select
        items={sortOptions}
        value={filters.sort}
        onValueChange={(sort) => onChange({ ...filters, sort: sort ?? "size" })}
      >
        <SelectTrigger size="sm" className="bg-card" aria-label="Sort">
          <SelectValue />
        </SelectTrigger>
        <SelectContent alignItemWithTrigger={false}>
          {sortOptions.map((sort) => (
            <SelectItem key={sort.value} value={sort.value}>
              {sort.label}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      <div className="ml-auto flex items-center gap-1 text-muted-foreground tabular-nums">
        {isFiltering(filters) ? (
          <>
            {formatCount(shown)} of {formatCount(items.length)}
            <Button
              variant="ghost"
              size="sm"
              onClick={() => onChange(clearFilters(filters))}
            >
              Clear filters
            </Button>
          </>
        ) : (
          `${formatCount(items.length)} items`
        )}
      </div>
    </div>
  );
}

function FacetMenu({
  label,
  options,
  picked,
  onPick,
}: {
  label: string;
  options: FacetOption[];
  picked: ReadonlySet<string>;
  onPick: (picked: ReadonlySet<string>) => void;
}) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={<Button variant="outline" size="sm" className="bg-card" />}
      >
        {label}
        {picked.size > 0 && (
          <span className="tabular-nums"> · {formatCount(picked.size)}</span>
        )}
        <ChevronDownIcon data-icon="inline-end" />
      </DropdownMenuTrigger>
      <DropdownMenuContent className="w-auto min-w-48">
        {options.map((option) => (
          <DropdownMenuCheckboxItem
            key={option.value}
            checked={picked.has(option.value)}
            onCheckedChange={(checked) => {
              const next = new Set(picked);
              if (checked) next.add(option.value);
              else next.delete(option.value);
              onPick(next);
            }}
          >
            <span className="truncate">{option.label}</span>
            <span className="ml-auto pl-4 text-muted-foreground tabular-nums">
              {formatCount(option.count)}
            </span>
          </DropdownMenuCheckboxItem>
        ))}
        {picked.size > 0 && (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuItem onClick={() => onPick(new Set())}>
              Clear
            </DropdownMenuItem>
          </>
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
