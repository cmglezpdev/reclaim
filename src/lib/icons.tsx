import {
  ActivityIcon,
  AppWindowIcon,
  ArrowUpFromLineIcon,
  BoxesIcon,
  CalendarPlusIcon,
  ChartPieIcon,
  CircleDotIcon,
  ClockIcon,
  CloudIcon,
  CodeXmlIcon,
  ContainerIcon,
  CylinderIcon,
  DatabaseIcon,
  DramaIcon,
  FileClockIcon,
  FilePenIcon,
  FlaskConicalIcon,
  FolderCodeIcon,
  FolderGit2Icon,
  FolderIcon,
  FolderXIcon,
  GitBranchIcon,
  GitCommitHorizontalIcon,
  GlobeIcon,
  HammerIcon,
  HandIcon,
  HardDriveIcon,
  InfoIcon,
  LayersIcon,
  LinkIcon,
  ListIcon,
  LockIcon,
  MessageSquareWarningIcon,
  OrbitIcon,
  PackageIcon,
  PowerIcon,
  RefreshCwIcon,
  ScissorsIcon,
  SparklesIcon,
  SquareTerminalIcon,
  TagIcon,
  WrenchIcon,
} from "lucide-react";
import type { ComponentType } from "react";
import {
  type SimpleIcon,
  siAlpinelinux,
  siAngular,
  siApache,
  siApachekafka,
  siApachemaven,
  siAstro,
  siBitbucket,
  siBun,
  siCaddy,
  siClaude,
  siClickhouse,
  siCocoapods,
  siCodeberg,
  siCursor,
  siDart,
  siDebian,
  siDeno,
  siDocker,
  siDocusaurus,
  siDotnet,
  siElasticsearch,
  siGithub,
  siGitlab,
  siGo,
  siGradle,
  siGrafana,
  siHasura,
  siHomebrew,
  siJenkins,
  siKeycloak,
  siMariadb,
  siMinio,
  siMongodb,
  siMysql,
  siN8n,
  siNeo4j,
  siNextdotjs,
  siNginx,
  siNodedotjs,
  siNpm,
  siNuget,
  siNuxt,
  siOllama,
  siOpenjdk,
  siPhp,
  siPnpm,
  siPostgresql,
  siPrometheus,
  siPytest,
  siPython,
  siRabbitmq,
  siRedis,
  siRuby,
  siRuff,
  siRust,
  siStorybook,
  siSupabase,
  siSvelte,
  siSwift,
  siTraefikproxy,
  siTurborepo,
  siUbuntu,
  siUv,
  siVite,
  siYarn,
} from "simple-icons";
import type { Fact, Item } from "@/bindings";
import { cn } from "@/lib/utils";

/** An icon: a lucide icon, or a brand from simple-icons drawn by `brand`. */
export type Glyph = ComponentType<{ className?: string }>;

/** WCAG relative luminance of a `RRGGBB` color. */
function luminance(hex: string) {
  const [r, g, b] = [0, 2, 4].map((at) => {
    const channel = parseInt(hex.slice(at, at + 2), 16) / 255;
    return channel <= 0.04045
      ? channel / 12.92
      : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

// The luminance of `--background` in each theme (oklch 1 and oklch 0.145).
const lightBackground = 1;
const darkBackground = 0.145 ** 3;
// Below this contrast a brand color is hard to see, so the icon takes the text color.
const minContrast = 2;

function contrast(a: number, b: number) {
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

/**
 * Draws a simple-icons brand in its color. In a theme where that color
 * would not stand out from the background, such as GitHub's near-black in
 * dark mode, it takes the color of the text around it instead.
 */
export function brand(icon: SimpleIcon): Glyph {
  const color = luminance(icon.hex);
  const tint = cn(
    contrast(color, lightBackground) >= minContrast
      ? "text-(color:--brand)"
      : "text-current",
    contrast(color, darkBackground) >= minContrast
      ? "dark:text-(color:--brand)"
      : "dark:text-current",
  );
  function Brand({ className }: { className?: string }) {
    return (
      <svg
        viewBox="0 0 24 24"
        fill="currentColor"
        aria-hidden="true"
        className={cn("size-4 shrink-0", tint, className)}
        style={{ "--brand": `#${icon.hex}` } as React.CSSProperties}
      >
        <path d={icon.path} />
      </svg>
    );
  }
  return Brand;
}

/** A brand drawn in the text color, to sit among monochrome lucide icons. */
export function monochrome(icon: SimpleIcon): Glyph {
  function Brand({ className }: { className?: string }) {
    return (
      <svg
        viewBox="0 0 24 24"
        fill="currentColor"
        aria-hidden="true"
        className={cn("size-4 shrink-0", className)}
      >
        <path d={icon.path} />
      </svg>
    );
  }
  return Brand;
}

const brands = {
  alpine: brand(siAlpinelinux),
  angular: brand(siAngular),
  apache: brand(siApache),
  astro: brand(siAstro),
  bitbucket: brand(siBitbucket),
  bun: brand(siBun),
  caddy: brand(siCaddy),
  claude: brand(siClaude),
  clickhouse: brand(siClickhouse),
  cocoapods: brand(siCocoapods),
  codeberg: brand(siCodeberg),
  cursor: brand(siCursor),
  dart: brand(siDart),
  debian: brand(siDebian),
  deno: brand(siDeno),
  docker: brand(siDocker),
  docusaurus: brand(siDocusaurus),
  dotnet: brand(siDotnet),
  elasticsearch: brand(siElasticsearch),
  github: brand(siGithub),
  gitlab: brand(siGitlab),
  go: brand(siGo),
  gradle: brand(siGradle),
  grafana: brand(siGrafana),
  hasura: brand(siHasura),
  homebrew: brand(siHomebrew),
  java: brand(siOpenjdk),
  jenkins: brand(siJenkins),
  kafka: brand(siApachekafka),
  keycloak: brand(siKeycloak),
  mariadb: brand(siMariadb),
  maven: brand(siApachemaven),
  minio: brand(siMinio),
  mongodb: brand(siMongodb),
  mysql: brand(siMysql),
  n8n: brand(siN8n),
  neo4j: brand(siNeo4j),
  next: brand(siNextdotjs),
  nginx: brand(siNginx),
  node: brand(siNodedotjs),
  npm: brand(siNpm),
  nuget: brand(siNuget),
  nuxt: brand(siNuxt),
  ollama: brand(siOllama),
  php: brand(siPhp),
  pnpm: brand(siPnpm),
  postgres: brand(siPostgresql),
  prometheus: brand(siPrometheus),
  pytest: brand(siPytest),
  python: brand(siPython),
  rabbitmq: brand(siRabbitmq),
  redis: brand(siRedis),
  ruby: brand(siRuby),
  ruff: brand(siRuff),
  rust: brand(siRust),
  storybook: brand(siStorybook),
  supabase: brand(siSupabase),
  svelte: brand(siSvelte),
  swift: brand(siSwift),
  traefik: brand(siTraefikproxy),
  turborepo: brand(siTurborepo),
  ubuntu: brand(siUbuntu),
  uv: brand(siUv),
  vite: brand(siVite),
  yarn: brand(siYarn),
};

/** The Docker whale in the text color, for the sidebar. */
export const DockerMonochrome = monochrome(siDocker);

/** The kinds of project that the `Project types` fact names, as projects.toml calls them. */
export const projectTypeIcons: Record<string, Glyph> = {
  Node: brands.node,
  ".NET": brands.dotnet,
  Rust: brands.rust,
  Go: brands.go,
  Python: brands.python,
  Java: brands.java,
  Swift: brands.swift,
  Dart: brands.dart,
  Ruby: brands.ruby,
  PHP: brands.php,
};

/** The kinds whose folder holds a project, so it can have its own icon. */
export const projectKinds: ReadonlySet<string> = new Set([
  "git-repo",
  "project",
  "git-worktree",
  "orphan-worktree",
]);

/** Each item kind's icon: cache ids, junk kinds, worktree and Docker kinds. */
const kindIcons: Record<string, Glyph> = {
  // caches.toml
  npm: brands.npm,
  "pnpm-store": brands.pnpm,
  "pnpm-metadata": brands.pnpm,
  corepack: brands.node,
  "node-gyp": brands.node,
  playwright: DramaIcon,
  homebrew: brands.homebrew,
  "go-build": brands.go,
  "go-modules": brands.go,
  uv: brands.uv,
  "nuget-packages": brands.nuget,
  "nuget-http-cache": brands.nuget,
  "cargo-registry": brands.rust,
  "cargo-git": brands.rust,
  "app-cache": AppWindowIcon,
  "temp-files": FileClockIcon,
  // projects.toml
  "git-repo": FolderGit2Icon,
  project: FolderCodeIcon,
  "node-modules": brands.node,
  "pnpm-store-in-project": brands.pnpm,
  "web-build": HammerIcon,
  "nuxt-build": brands.nuxt,
  "js-tool-cache": PackageIcon,
  "test-reports": FlaskConicalIcon,
  "dotnet-build": brands.dotnet,
  "cargo-target": brands.rust,
  "maven-target": brands.maven,
  "gradle-build": brands.gradle,
  "python-venv": brands.python,
  "python-tool-cache": brands.python,
  cocoapods: brands.cocoapods,
  "dart-tool": brands.dart,
  // Worktrees
  "git-worktree": GitBranchIcon,
  "orphan-worktree": FolderXIcon,
  "prunable-worktree": ScissorsIcon,
  // Docker
  "docker-vm-disk": HardDriveIcon,
  "docker-image": brands.docker,
  "docker-dangling-image": LayersIcon,
  "docker-container": ContainerIcon,
  "docker-volume": CylinderIcon,
  "docker-build-cache": HammerIcon,
};

/** The icon of a kind of item, such as `git-repo`. */
export function kindIcon(kind: string): Glyph {
  return kindIcons[kind] ?? FolderIcon;
}

/** Build folders whose name tells which tool made them. */
const folderIcons: Record<string, Glyph> = {
  ".next": brands.next,
  ".svelte-kit": brands.svelte,
  ".astro": brands.astro,
  ".angular": brands.angular,
  ".docusaurus": brands.docusaurus,
  "storybook-static": brands.storybook,
  ".nuxt": brands.nuxt,
  ".output": brands.nuxt,
  ".turbo": brands.turborepo,
  ".vite": brands.vite,
  coverage: ChartPieIcon,
  "playwright-report": DramaIcon,
  "test-results": FlaskConicalIcon,
  ".pytest_cache": brands.pytest,
  ".ruff_cache": brands.ruff,
};

/**
 * Docker images by repository, the last part of the name first: `postgres`
 * for `postgres:16`, `mssql` for `mcr.microsoft.com/mssql/server`.
 */
const imageIcons: Record<string, Glyph> = {
  postgres: brands.postgres,
  postgis: brands.postgres,
  pgvector: brands.postgres,
  redis: brands.redis,
  nginx: brands.nginx,
  mongo: brands.mongodb,
  mongodb: brands.mongodb,
  mysql: brands.mysql,
  mariadb: brands.mariadb,
  rabbitmq: brands.rabbitmq,
  elasticsearch: brands.elasticsearch,
  node: brands.node,
  python: brands.python,
  golang: brands.go,
  rust: brands.rust,
  ruby: brands.ruby,
  php: brands.php,
  openjdk: brands.java,
  "eclipse-temurin": brands.java,
  amazoncorretto: brands.java,
  dotnet: brands.dotnet,
  swift: brands.swift,
  dart: brands.dart,
  deno: brands.deno,
  bun: brands.bun,
  ubuntu: brands.ubuntu,
  alpine: brands.alpine,
  debian: brands.debian,
  grafana: brands.grafana,
  prometheus: brands.prometheus,
  minio: brands.minio,
  kafka: brands.kafka,
  "cp-kafka": brands.kafka,
  jenkins: brands.jenkins,
  traefik: brands.traefik,
  caddy: brands.caddy,
  httpd: brands.apache,
  keycloak: brands.keycloak,
  n8n: brands.n8n,
  ollama: brands.ollama,
  neo4j: brands.neo4j,
  clickhouse: brands.clickhouse,
  "clickhouse-server": brands.clickhouse,
  hasura: brands.hasura,
  supabase: brands.supabase,
  gitlab: brands.gitlab,
  docker: brands.docker,
  mssql: DatabaseIcon,
};

/** The icon of a Docker image reference, such as `ghcr.io/org/app:1.2@sha256:…`. */
export function imageIcon(reference: string): Glyph | undefined {
  const name = reference.split(/[\s@]/)[0].toLowerCase();
  const parts = name.split("/");
  // A colon after the last slash starts the tag; one before it is a registry port.
  parts[parts.length - 1] = parts[parts.length - 1].split(":")[0];
  for (const part of parts.reverse()) {
    const icon = imageIcons[part];
    if (icon) return icon;
  }
  return undefined;
}

const engineIcons: Record<string, Glyph> = {
  OrbStack: OrbitIcon,
  "Docker Desktop": brands.docker,
};

function factText(item: Item, label: string) {
  return item.facts.find((fact) => fact.label === label)?.value.text;
}

function lastSegment(path: string) {
  return path.slice(path.lastIndexOf("/") + 1);
}

/** Kinds whose items say more than their kind does, such as the image a container runs. */
const itemIcons: Record<string, (item: Item) => Glyph | undefined> = {
  "web-build": (item) => folderIcons[lastSegment(item.path)],
  "nuxt-build": (item) => folderIcons[lastSegment(item.path)],
  "js-tool-cache": (item) => folderIcons[lastSegment(item.path)],
  "test-reports": (item) => folderIcons[lastSegment(item.path)],
  "python-tool-cache": (item) => folderIcons[lastSegment(item.path)],
  "docker-image": (item) => imageIcon(item.name),
  "docker-container": (item) => imageIcon(factText(item, "Image") ?? ""),
  "docker-vm-disk": (item) => engineIcons[factText(item, "Engine") ?? ""],
};

/** The icon that stands for an item: its tool, image or engine, else its kind's. */
export function itemIcon(item: Item): Glyph {
  return itemIcons[item.kind]?.(item) ?? kindIcon(item.kind);
}

/** The language of a project's first `Project types`, if it names one. */
export function projectTypeIcon(item: Item): Glyph | undefined {
  const first = factText(item, "Project types")?.split(", ")[0];
  return first === undefined ? undefined : projectTypeIcons[first];
}

/** How the UI shows one fact label. */
export type FactIcon = {
  /** Stands for the label. */
  icon: Glyph;
  /** Stands for the label in place of `icon` when the value names a brand, as an image does. */
  valueIcon?: (value: string) => Glyph | undefined;
  /** The icon says what the label says, so the label's words go. */
  iconOnly: boolean;
  /**
   * A brand that names a part of the value, such as `Node` in Project
   * types. A part with one shows as its icon alone.
   */
  part?: (part: string) => Glyph | undefined;
  /** The value is a comma-separated list; each item is a part. */
  list?: boolean;
};

const createdByIcons: Record<string, Glyph> = {
  "Claude Code": brands.claude,
  "T3 Code": CodeXmlIcon,
  Codex: SquareTerminalIcon,
  Cursor: brands.cursor,
  "By hand": HandIcon,
  "A tool, in a temporary folder": ClockIcon,
};

const toolIcons: Record<string, Glyph> = {
  npm: brands.npm,
  pnpm: brands.pnpm,
  yarn: brands.yarn,
  Corepack: brands.node,
  "node-gyp": brands.node,
  Playwright: DramaIcon,
  Homebrew: brands.homebrew,
  Go: brands.go,
  uv: brands.uv,
  ".NET": brands.dotnet,
  NuGet: brands.nuget,
  Cargo: brands.rust,
};

/** Forges by the host of a remote, matched on the end of the host. */
const forgeIcons: [string, Glyph][] = [
  ["github.com", brands.github],
  ["gitlab.com", brands.gitlab],
  ["bitbucket.org", brands.bitbucket],
  ["codeberg.org", brands.codeberg],
  ["dev.azure.com", CloudIcon],
  ["visualstudio.com", CloudIcon],
];

function remoteIcon(host: string): Glyph | undefined {
  if (host === "a local folder") return FolderIcon;
  // The value can also be a sentence, such as "None, its history is only on this computer".
  if (!/^[a-z0-9.-]+\.[a-z]+$/i.test(host)) return undefined;
  return (
    forgeIcons.find(
      ([forge]) => host === forge || host.endsWith(`.${forge}`),
    )?.[1] ?? GlobeIcon
  );
}

/** Each fact label the engine emits and how it shows. */
const factIcons: Record<string, FactIcon> = {
  Branch: { icon: GitBranchIcon, iconOnly: true },
  Repo: { icon: FolderGit2Icon, iconOnly: true },
  Remote: { icon: GlobeIcon, iconOnly: true, part: remoteIcon, list: true },
  "Project types": {
    icon: FolderCodeIcon,
    iconOnly: true,
    part: (part) => projectTypeIcons[part],
    list: true,
  },
  "Created by": {
    icon: WrenchIcon,
    iconOnly: true,
    part: (part) => createdByIcons[part],
  },
  Tool: { icon: WrenchIcon, iconOnly: true, part: (part) => toolIcons[part] },
  Engine: {
    icon: HardDriveIcon,
    iconOnly: true,
    part: (part) => engineIcons[part],
  },
  Image: { icon: brands.docker, iconOnly: true, valueIcon: imageIcon },
  Tags: { icon: TagIcon, iconOnly: true },
  "Compose project": { icon: BoxesIcon, iconOnly: true },
  "Uncommitted changes": { icon: FilePenIcon, iconOnly: false },
  "Unpushed commits": { icon: ArrowUpFromLineIcon, iconOnly: false },
  "Last commit": { icon: GitCommitHorizontalIcon, iconOnly: false },
  "In use": { icon: ActivityIcon, iconOnly: false },
  "In use, kept": { icon: LockIcon, iconOnly: false },
  Regenerates: { icon: RefreshCwIcon, iconOnly: false },
  Cleaning: { icon: SparklesIcon, iconOnly: false },
  Note: { icon: InfoIcon, iconOnly: false },
  State: { icon: PowerIcon, iconOnly: false },
  Created: { icon: CalendarPlusIcon, iconOnly: false },
  Status: { icon: CircleDotIcon, iconOnly: false },
  Entries: { icon: ListIcon, iconOnly: false },
  "Used by": { icon: LinkIcon, iconOnly: false },
  "Docker said": { icon: MessageSquareWarningIcon, iconOnly: false },
  Folder: { icon: FolderIcon, iconOnly: false },
  Holds: { icon: PackageIcon, iconOnly: false },
  Size: { icon: HardDriveIcon, iconOnly: false },
  "Size with shared layers": { icon: LayersIcon, iconOnly: false },
};

/** How a fact shows; a label the table does not know keeps its words. */
export function factIcon(fact: Fact): FactIcon | undefined {
  return factIcons[fact.label];
}
