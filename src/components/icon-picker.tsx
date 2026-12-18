import { CheckIcon, ImageOffIcon, RotateCcwIcon } from "lucide-react";
import { useEffect, useState } from "react";
import { commands, type IconSource, type Item } from "@/bindings";
import { GlyphIcon, iconUrl } from "@/components/item-icon";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { brandIcon, itemBrands } from "@/lib/icons";
import { cn } from "@/lib/utils";

type Candidates =
  | { status: "loading" }
  | { status: "loaded"; files: string[] }
  | { status: "failed"; message: string };

/**
 * Lets the user make an image inside the item's folder its icon, or go back
 * to the icon Reclaim finds.
 */
export function IconPicker({
  item,
  open,
  onOpenChange,
  onChanged,
}: {
  item: Item;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onChanged: (icon: IconSource | null) => void;
}) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-xl">
        {/* The dialog unmounts its content when closed, so each opening starts afresh. */}
        <Choices
          item={item}
          onChanged={(icon) => {
            onChanged(icon);
            onOpenChange(false);
          }}
        />
      </DialogContent>
    </Dialog>
  );
}

/** The last part of a relative path, such as `favicon.svg`. */
function name(file: string) {
  return file.slice(file.lastIndexOf("/") + 1);
}

/** The folders of a relative path, such as `site/public`; empty at the top. */
function folder(file: string) {
  return file.slice(0, Math.max(file.lastIndexOf("/"), 0));
}

function Choices({
  item,
  onChanged,
}: {
  item: Item;
  onChanged: (icon: IconSource | null) => void;
}) {
  const [candidates, setCandidates] = useState<Candidates>({
    status: "loading",
  });
  const [query, setQuery] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    commands
      .iconCandidates(item.id)
      .then((files) => {
        if (current) setCandidates({ status: "loaded", files });
      })
      .catch((caught: unknown) => {
        if (current)
          setCandidates({ status: "failed", message: String(caught) });
      });
    return () => {
      current = false;
    };
  }, [item.id]);

  async function choose(choice: IconSource | null) {
    setSaving(true);
    setError(null);
    try {
      onChanged(await commands.setIcon(item.id, choice));
    } catch (caught) {
      setError(String(caught));
      setSaving(false);
    }
  }

  const brands = itemBrands(item);
  const needle = query.trim().toLowerCase();
  const files =
    candidates.status === "loaded"
      ? candidates.files.filter((file) => file.toLowerCase().includes(needle))
      : [];

  return (
    <>
      <DialogHeader>
        <DialogTitle>Choose an icon</DialogTitle>
        <DialogDescription>
          Pick the logo of what {item.name} is made with, or an image inside it,
          to stand for it in Reclaim.
        </DialogDescription>
      </DialogHeader>
      {brands.length > 0 && (
        <div className="flex flex-wrap gap-2">
          {brands.map((name) => {
            const chosen =
              item.icon?.type === "brand" && item.icon.name === name;
            const glyph = brandIcon(name);
            return (
              <Button
                key={name}
                variant="outline"
                size="sm"
                className={cn(
                  chosen && "border-primary ring-2 ring-primary/30",
                )}
                aria-pressed={chosen}
                disabled={saving}
                onClick={() => void choose({ type: "brand", name })}
              >
                {glyph && <GlyphIcon icon={glyph} />}
                {name}
                {chosen && <CheckIcon />}
              </Button>
            );
          })}
        </div>
      )}
      {candidates.status === "loading" && (
        <div className="flex items-center justify-center gap-2 py-10 text-sm text-muted-foreground">
          <Spinner />
          Looking for images…
        </div>
      )}
      {candidates.status === "failed" && (
        <p className="text-sm text-destructive">{candidates.message}</p>
      )}
      {candidates.status === "loaded" && candidates.files.length === 0 && (
        <Empty>
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <ImageOffIcon />
            </EmptyMedia>
            <EmptyTitle>No images here</EmptyTitle>
            <EmptyDescription>
              Reclaim found no images inside this folder that its .gitignore
              keeps.
            </EmptyDescription>
          </EmptyHeader>
        </Empty>
      )}
      {candidates.status === "loaded" && candidates.files.length > 0 && (
        <>
          <Input
            type="search"
            placeholder="Search by path"
            aria-label="Search by path"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
          {files.length === 0 ? (
            <p className="py-6 text-center text-sm text-muted-foreground">
              No image path matches “{query.trim()}”.
            </p>
          ) : (
            <div className="grid max-h-80 grid-cols-4 gap-2 overflow-y-auto p-0.5">
              {files.map((file) => {
                const chosen =
                  item.icon?.type === "image" && item.icon.file === file;
                return (
                  <Tooltip key={file}>
                    <TooltipTrigger
                      render={
                        <Button
                          variant="outline"
                          className={cn(
                            "relative h-auto min-w-0 flex-col gap-1.5 p-2",
                            chosen && "border-primary ring-2 ring-primary/30",
                          )}
                          aria-label={file}
                          aria-pressed={chosen}
                          disabled={saving}
                          onClick={() => void choose({ type: "image", file })}
                        />
                      }
                    >
                      {chosen && (
                        <CheckIcon className="absolute top-1 right-1 size-3.5" />
                      )}
                      <img
                        src={iconUrl(item.id, file)}
                        alt=""
                        loading="lazy"
                        className="size-12 object-contain"
                      />
                      <span className="w-full truncate text-xs font-normal">
                        {name(file)}
                      </span>
                      <span
                        className="-mt-1 w-full truncate text-xs font-normal text-muted-foreground"
                        // Cut from the start, so the folder nearest the file stays.
                        dir="rtl"
                      >
                        <bdi>{folder(file) || "Top folder"}</bdi>
                      </span>
                    </TooltipTrigger>
                    <TooltipContent>{file}</TooltipContent>
                  </Tooltip>
                );
              })}
            </div>
          )}
        </>
      )}
      {error && <p className="text-sm text-destructive">{error}</p>}
      <DialogFooter>
        <Button
          variant="outline"
          disabled={saving}
          onClick={() => void choose(null)}
        >
          {saving ? <Spinner /> : <RotateCcwIcon />}
          Use the default icon
        </Button>
      </DialogFooter>
    </>
  );
}
