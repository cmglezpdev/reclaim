import {
  DatabaseIcon,
  FolderGit2Icon,
  GitBranchIcon,
  LayoutDashboardIcon,
} from "lucide-react";
import logo from "@/assets/logo.svg";
import type { Section } from "@/bindings";
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuBadge,
  SidebarMenuButton,
  SidebarMenuItem,
} from "@/components/ui/sidebar";
import { UpdateButton } from "@/components/update-button";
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

const viewIcons: Record<View, Glyph> = {
  overview: LayoutDashboardIcon,
  caches: DatabaseIcon,
  projects: FolderGit2Icon,
  worktrees: GitBranchIcon,
  docker: DockerMonochrome,
};

const views: View[] = ["overview", "caches", "projects", "worktrees", "docker"];

export function AppSidebar({
  view,
  onViewChange,
  sectionSizes,
}: {
  view: View;
  onViewChange: (view: View) => void;
  sectionSizes: Partial<Record<Section, number>>;
}) {
  return (
    <Sidebar>
      <SidebarHeader>
        <div className="flex items-center gap-2 px-2 py-1.5">
          <img src={logo} alt="" className="size-6" />
          <span className="font-heading text-base font-semibold">Reclaim</span>
        </div>
      </SidebarHeader>
      <SidebarContent>
        <SidebarGroup>
          <SidebarGroupContent>
            <SidebarMenu>
              {views.map((each) => {
                const Icon = viewIcons[each];
                const size =
                  each === "overview" ? undefined : sectionSizes[each];
                return (
                  <SidebarMenuItem key={each}>
                    <SidebarMenuButton
                      isActive={each === view}
                      onClick={() => onViewChange(each)}
                    >
                      <Icon />
                      <span>{viewTitles[each]}</span>
                    </SidebarMenuButton>
                    {size ? (
                      <SidebarMenuBadge>{formatBytes(size)}</SidebarMenuBadge>
                    ) : null}
                  </SidebarMenuItem>
                );
              })}
            </SidebarMenu>
          </SidebarGroupContent>
        </SidebarGroup>
      </SidebarContent>
      <SidebarFooter>
        <UpdateButton />
      </SidebarFooter>
    </Sidebar>
  );
}
