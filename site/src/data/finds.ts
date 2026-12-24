export const LAYERS = ["Caches", "Projects", "Worktrees", "Docker"] as const;
export type Layer = (typeof LAYERS)[number];

export type IconName =
  | "docker"
  | "dotnet"
  | "drama"
  | "folder"
  | "git-branch"
  | "git-merge"
  | "go"
  | "gradle"
  | "hammer"
  | "homebrew"
  | "layers"
  | "lock"
  | "next"
  | "node"
  | "nuget"
  | "pnpm"
  | "rust"
  | "uv";

interface Base {
  id: string;
  name: string;
  /** The row that counts this find at the core. Finds with the same kind share a row. */
  kind?: string;
  layer: Layer;
  icon: IconName;
  gb: number;
  note?: string;
}

/** Can go without a check. */
interface ReadyShape extends Base {
  status: "ready";
  clean: string;
  /** Part of `gb` that other files still use on disk, so deleting the find does not free it. */
  sharedGb?: number;
}

/** Needs a look first, or stays. `why` is the answer to a click. */
interface KeptShape extends Base {
  status: "look" | "stays";
  tag: string;
  why: string;
}

/** A made-up scan. It adds up to 100 GB. */
const SAMPLE = [
  {
    id: "pnpm",
    name: "pnpm store",
    layer: "Caches",
    icon: "pnpm",
    status: "ready",
    gb: 8.4,
    clean: "pnpm store prune",
  },
  {
    id: "app-caches",
    name: "App caches",
    layer: "Caches",
    icon: "layers",
    status: "ready",
    gb: 4.8,
    clean: "Delete the folder",
  },
  {
    id: "nuget",
    name: "NuGet packages",
    layer: "Caches",
    icon: "nuget",
    status: "look",
    gb: 5.2,
    tag: "Needs a look",
    why: "Your .NET projects restore from this folder. Without it, each one downloads its packages again.",
  },
  {
    id: "uv",
    name: "uv cache",
    layer: "Caches",
    icon: "uv",
    status: "ready",
    gb: 2.1,
    clean: "uv cache clean",
  },
  {
    id: "homebrew",
    name: "Homebrew downloads",
    layer: "Caches",
    icon: "homebrew",
    status: "ready",
    gb: 1.6,
    clean: "Delete the folder",
  },
  {
    id: "cargo",
    name: "Cargo registry",
    layer: "Caches",
    icon: "rust",
    status: "ready",
    gb: 1.3,
    clean: "Delete the folder",
  },
  {
    id: "playwright",
    name: "Playwright browsers",
    layer: "Caches",
    icon: "drama",
    status: "look",
    gb: 1.8,
    tag: "Needs a look",
    why: "Your tests run in these browsers. If they go, tests fail until you install them again.",
  },
  {
    id: "go",
    name: "Go build cache",
    layer: "Caches",
    icon: "go",
    status: "ready",
    gb: 1.0,
    clean: "go clean -cache",
  },
  {
    id: "rust-target",
    name: "Rust target",
    layer: "Projects",
    icon: "rust",
    status: "ready",
    gb: 14.2,
    clean: "Delete the folder",
  },
  {
    id: "node-modules",
    name: "node_modules",
    layer: "Projects",
    icon: "node",
    status: "ready",
    gb: 5.7,
    clean: "Delete the folder",
  },
  {
    id: "dotnet",
    name: ".NET bin and obj",
    layer: "Projects",
    icon: "dotnet",
    status: "ready",
    gb: 5.3,
    clean: "Delete the folder",
    sharedGb: 3.1,
  },
  {
    id: "gradle",
    name: "Gradle build",
    layer: "Projects",
    icon: "gradle",
    status: "ready",
    gb: 4.8,
    clean: "Delete the folder",
  },
  {
    id: "next",
    name: "Next.js .next",
    layer: "Projects",
    icon: "next",
    status: "ready",
    gb: 4.3,
    clean: "Delete the folder",
  },
  {
    id: "your-code",
    name: "Your code",
    layer: "Projects",
    icon: "folder",
    status: "stays",
    gb: 6.3,
    tag: "Stays",
    why: "Nothing can make this again. Reclaim counts it, so you see where the space is, and leaves it alone.",
  },
  {
    id: "tax-rules",
    name: "tax-rules",
    kind: "Merged worktrees",
    layer: "Worktrees",
    icon: "git-merge",
    status: "ready",
    gb: 7.4,
    note: "Merged, nobody uses it",
    clean: "git worktree remove tax-rules",
  },
  {
    id: "login-form",
    name: "login-form",
    kind: "Merged worktrees",
    layer: "Worktrees",
    icon: "git-merge",
    status: "ready",
    gb: 5.4,
    note: "Merged, nobody uses it",
    clean: "git worktree remove login-form",
  },
  {
    id: "worktree-builds",
    name: "Worktree builds",
    layer: "Worktrees",
    icon: "hammer",
    status: "ready",
    gb: 8.3,
    note: "Build output inside worktrees",
    clean: "Delete the folder",
  },
  {
    id: "csv-import",
    name: "csv-import",
    kind: "Unmerged worktree",
    layer: "Worktrees",
    icon: "git-branch",
    status: "look",
    gb: 0.4,
    note: "Pull request still open",
    tag: "Needs a look",
    why: "Its pull request is still open. If you remove the worktree, Reclaim saves unfinished work as a commit first, and the branch stays.",
  },
  {
    id: "agent-a41f",
    name: "agent-a41f",
    kind: "Worktree in use",
    layer: "Worktrees",
    icon: "lock",
    status: "stays",
    gb: 0,
    note: "An agent works in it",
    tag: "Stays",
    why: "A coding agent has this worktree open right now. Reclaim does not touch it while a program uses it.",
  },
  {
    id: "docker-build-cache",
    name: "Docker build cache",
    layer: "Docker",
    icon: "docker",
    status: "ready",
    gb: 3.2,
    clean: "docker builder prune",
  },
  {
    id: "untagged-images",
    name: "Untagged images",
    layer: "Docker",
    icon: "docker",
    status: "ready",
    gb: 2.2,
    clean: "docker image rm",
  },
  {
    id: "docker-images",
    name: "Docker images",
    layer: "Docker",
    icon: "docker",
    status: "look",
    gb: 4.4,
    tag: "Needs a look",
    why: "You can pull a public image again. An image you built and never pushed exists only here.",
  },
  {
    id: "docker-volumes",
    name: "Docker volumes",
    layer: "Docker",
    icon: "docker",
    status: "look",
    gb: 1.9,
    tag: "High risk",
    why: "A volume can hold a database, and nothing makes it again.",
  },
] as const satisfies readonly (ReadyShape | KeptShape)[];

export type FindId = (typeof SAMPLE)[number]["id"];
export type ReadyFind = ReadyShape & { id: FindId };
export type KeptFind = KeptShape & { id: FindId };
export type Find = ReadyFind | KeptFind;

export const FINDS: readonly Find[] = SAMPLE;
export const READY = FINDS.filter((find) => find.status === "ready");
export const LOOK = FINDS.filter((find) => find.status === "look");
export const STAYS = FINDS.filter((find) => find.status === "stays");

/** Adds in tenths, because 0.1 steps drift in floating point. */
export const total = (finds: readonly { gb: number }[]) =>
  finds.reduce((sum, find) => sum + Math.round(find.gb * 10), 0) / 10;

export const inLayer = (layer: Layer) =>
  FINDS.filter((find) => find.layer === layer);

export const format = (gb: number) => gb.toFixed(1);

/** A line of the "Can go" list at the core. */
export interface Row {
  id: string;
  name: string;
  icon: IconName;
  /** What the row counts when it is only partly dug: its finds, or the kinds it folds. */
  parts: readonly (readonly ReadyFind[])[];
  finds: readonly ReadyFind[];
}

const ROWS_ON_THEIR_OWN = 5;

function groupRows(finds: readonly ReadyFind[]): Row[] {
  const kinds = [...Map.groupBy(finds, (find) => find.kind ?? find.name)]
    .map(([name, finds]) => ({ name, finds }))
    .toSorted((a, b) => total(b.finds) - total(a.finds));
  const small = kinds.slice(ROWS_ON_THEIR_OWN);

  return [
    ...kinds.slice(0, ROWS_ON_THEIR_OWN).map(({ name, finds }) => ({
      id: finds[0].id,
      name,
      icon: finds[0].icon,
      parts: finds.map((find) => [find]),
      finds,
    })),
    {
      id: "smaller",
      name: `${small.length} smaller kinds`,
      icon: "layers",
      parts: small.map((kind) => kind.finds),
      finds: small.flatMap((kind) => kind.finds),
    },
  ];
}

export const ROWS: readonly Row[] = groupRows(READY);
