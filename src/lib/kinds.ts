import type { Item } from "@/bindings";

/**
 * Kinds that many items share, in words. A kind that one tool owns, such as
 * `pnpm-store`, needs no entry: its one item already has a name.
 */
const kindLabels: Record<string, string> = {
  "node-modules": "node_modules",
  "pnpm-store-in-project": "pnpm stores in projects",
  "web-build": "Web build output",
  "nuxt-build": "Nuxt build output",
  "js-tool-cache": "JavaScript tool caches",
  "test-reports": "Test reports",
  "dotnet-build": ".NET build output",
  "cargo-target": "Rust build output",
  "maven-target": "Maven build output",
  "gradle-build": "Gradle build output",
  "python-venv": "Python virtual environments",
  "python-tool-cache": "Python tool caches",
  cocoapods: "CocoaPods",
  "dart-tool": "Dart tool folders",
  "app-cache": "App caches",
  "temp-files": "Temporary files",
  "git-worktree": "Worktrees",
  "orphan-worktree": "Orphan worktrees",
  "docker-image": "Docker images",
  "docker-dangling-image": "Untagged Docker images",
  "docker-volume": "Docker volumes",
  "docker-container": "Docker containers",
};

/** The name of a group of items of one kind. */
export function kindLabel(kind: string, items: Item[]) {
  const label = kindLabels[kind];
  if (label) return label;
  const [first] = items;
  return first && items.every((item) => item.name === first.name)
    ? first.name
    : kind;
}
