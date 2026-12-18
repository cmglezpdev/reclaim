import {
  DatabaseIcon,
  FolderGit2Icon,
  GitBranchIcon,
  LayoutDashboardIcon,
} from "lucide-react";
import type { Section } from "@/bindings";
import { TabsList, TabsTrigger } from "@/components/ui/tabs";
import { formatBytes } from "@/lib/format";
import { DockerMonochrome, type Glyph } from "@/lib/icons";

export type View = "overview" | Section;

export const viewTitles: Record<View, string> = {
  overview: "Overview",
  caches: "Caches",
  projects: "Projects",
  worktrees: "Worktrees",
  docker: "Docker",
};

export const viewIcons: Record<View, Glyph> = {
  overview: LayoutDashboardIcon,
  caches: DatabaseIcon,
  projects: FolderGit2Icon,
  worktrees: GitBranchIcon,
  docker: DockerMonochrome,
};

const views: View[] = ["overview", "caches", "projects", "worktrees", "docker"];

/** One tab per view, each section with its size once the window is wide. */
export function ViewTabs({
  sectionSizes,
}: {
  sectionSizes: Partial<Record<Section, number>>;
}) {
  return (
    <TabsList className="group-data-horizontal/tabs:h-9">
      {views.map((each) => {
        const Icon = viewIcons[each];
        const size = each === "overview" ? undefined : sectionSizes[each];
        return (
          <TabsTrigger key={each} value={each} className="px-3">
            <Icon />
            {viewTitles[each]}
            {size ? (
              <span className="hidden text-xs text-muted-foreground tabular-nums xl:inline">
                {formatBytes(size)}
              </span>
            ) : null}
          </TabsTrigger>
        );
      })}
    </TabsList>
  );
}
