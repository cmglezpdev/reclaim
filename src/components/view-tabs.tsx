import {
  DatabaseIcon,
  FolderGit2Icon,
  GitBranchIcon,
  HistoryIcon,
  LayoutDashboardIcon,
} from "lucide-react";
import type { Section } from "@/bindings";
import { TabsList, TabsTrigger } from "@/components/ui/tabs";
import { formatBytes } from "@/lib/format";
import { DockerMonochrome, type Glyph } from "@/lib/icons";

export type View = "overview" | Section | "history";

export const viewTitles: Record<View, string> = {
  overview: "Overview",
  caches: "Caches",
  projects: "Projects",
  worktrees: "Worktrees",
  docker: "Docker",
  history: "History",
};

const viewIcons: Record<View, Glyph> = {
  overview: LayoutDashboardIcon,
  caches: DatabaseIcon,
  projects: FolderGit2Icon,
  worktrees: GitBranchIcon,
  docker: DockerMonochrome,
  history: HistoryIcon,
};

const views: View[] = [
  "overview",
  "caches",
  "projects",
  "worktrees",
  "docker",
  "history",
];

export function ViewTabs({
  sectionSizes,
}: {
  sectionSizes: Partial<Record<Section, number>>;
}) {
  return (
    <TabsList className="rounded-full group-data-horizontal/tabs:h-9">
      {views.map((each) => {
        const Icon = viewIcons[each];
        const size =
          each === "overview" || each === "history"
            ? undefined
            : sectionSizes[each];
        return (
          <TabsTrigger
            key={each}
            value={each}
            className="rounded-full px-3 data-active:bg-card"
          >
            <Icon className="max-xl:hidden" />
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
