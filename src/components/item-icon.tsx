import { convertFileSrc } from "@tauri-apps/api/core";
import type { Item, ItemId } from "@/bindings";
import { Avatar, AvatarFallback, AvatarImage } from "@/components/ui/avatar";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import {
  brandIcon,
  type Glyph,
  itemBrands,
  itemIcon,
  kindIcon,
  projectKinds,
} from "@/lib/icons";
import { cn } from "@/lib/utils";

export function iconUrl(id: ItemId, file: string) {
  return `${convertFileSrc(id, "icon")}?file=${encodeURIComponent(file)}`;
}

const sizes = {
  sm: { box: "size-5", glyph: "size-4" },
  lg: { box: "size-10", glyph: "size-6" },
};

export function ItemIcon({
  item,
  size = "sm",
}: {
  item: Item;
  size?: keyof typeof sizes;
}) {
  if (!projectKinds.has(item.kind)) {
    return (
      <span
        className={cn(
          "flex shrink-0 items-center justify-center rounded-md",
          sizes[size].box,
          size === "lg" && "bg-muted",
        )}
      >
        <GlyphIcon icon={itemIcon(item)} className={sizes[size].glyph} />
      </span>
    );
  }
  const { icon } = item;
  const brand = icon?.type === "brand" ? icon.name : itemBrands(item)[0];
  const fallback = brand ? brandIcon(brand) : kindIcon(item.kind);
  return (
    <Avatar
      className={cn(
        "rounded-md after:rounded-md",
        sizes[size].box,
        size === "sm" && "after:hidden",
      )}
    >
      {icon?.type === "image" && (
        <AvatarImage
          className="rounded-md object-contain"
          src={iconUrl(item.id, icon.file)}
          alt=""
        />
      )}
      <AvatarFallback
        className={cn(
          "rounded-md text-foreground",
          size === "sm" && "bg-transparent",
        )}
      >
        <GlyphIcon icon={fallback} className={sizes[size].glyph} />
      </AvatarFallback>
    </Avatar>
  );
}

export function GlyphIcon({
  icon: Icon,
  className,
}: {
  icon: Glyph;
  className?: string;
}) {
  return <Icon className={cn("size-4 shrink-0", className)} />;
}

export function IconTip({
  icon,
  label,
  className,
}: {
  icon: Glyph;
  label: string;
  className?: string;
}) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={<span className="inline-flex shrink-0 items-center" />}
      >
        <GlyphIcon icon={icon} className={className} />
        <span className="sr-only">{label}</span>
      </TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  );
}
