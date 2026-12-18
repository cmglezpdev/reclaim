import {
  ActivityIcon,
  AppWindowIcon,
  ArrowUpFromLineIcon,
  BlocksIcon,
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
  siActix,
  siAlpinelinux,
  siAndroid,
  siAngular,
  siApache,
  siApachekafka,
  siApachemaven,
  siAstro,
  siBevy,
  siBitbucket,
  siBlazor,
  siBun,
  siC,
  siCaddy,
  siCapacitor,
  siClaude,
  siClickhouse,
  siClojure,
  siCocoapods,
  siCodeberg,
  siConvex,
  siCplusplus,
  siCursor,
  siDart,
  siDebian,
  siDeno,
  siDjango,
  siDocker,
  siDocusaurus,
  siDotnet,
  siElasticsearch,
  siElectron,
  siElixir,
  siElm,
  siErlang,
  siExpo,
  siExpress,
  siFastapi,
  siFastify,
  siFlask,
  siFlutter,
  siFsharp,
  siGatsby,
  siGin,
  siGithub,
  siGitlab,
  siGleam,
  siGnubash,
  siGo,
  siGradle,
  siGrafana,
  siHaskell,
  siHasura,
  siHomebrew,
  siHono,
  siHugo,
  siJavascript,
  siJekyll,
  siJenkins,
  siJulia,
  siJupyter,
  siKeycloak,
  siKoa,
  siKotlin,
  siKtor,
  siLaravel,
  siLeptos,
  siLua,
  siMariadb,
  siMinio,
  siMongodb,
  siMysql,
  siN8n,
  siNeo4j,
  siNestjs,
  siNextdotjs,
  siNginx,
  siNixos,
  siNodedotjs,
  siNpm,
  siNuget,
  siNuxt,
  siOcaml,
  siOllama,
  siOpenjdk,
  siPhp,
  siPnpm,
  siPostgresql,
  siPreact,
  siPrometheus,
  siPytest,
  siPython,
  siQuarkus,
  siQwik,
  siR,
  siRabbitmq,
  siReact,
  siRedis,
  siRemix,
  siRocket,
  siRuby,
  siRubyonrails,
  siRuff,
  siRust,
  siScala,
  siSolid,
  siSolidity,
  siSpringboot,
  siStorybook,
  siStreamlit,
  siSupabase,
  siSvelte,
  siSwift,
  siSymfony,
  siTauri,
  siTerraform,
  siTokio,
  siTraefikproxy,
  siTurborepo,
  siTypescript,
  siUbuntu,
  siUv,
  siVite,
  siVitepress,
  siVuedotjs,
  siWails,
  siWxt,
  siYarn,
  siZig,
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
  actix: brand(siActix),
  alpine: brand(siAlpinelinux),
  android: brand(siAndroid),
  angular: brand(siAngular),
  apache: brand(siApache),
  astro: brand(siAstro),
  bash: brand(siGnubash),
  bevy: brand(siBevy),
  bitbucket: brand(siBitbucket),
  blazor: brand(siBlazor),
  bun: brand(siBun),
  c: brand(siC),
  caddy: brand(siCaddy),
  capacitor: brand(siCapacitor),
  claude: brand(siClaude),
  clickhouse: brand(siClickhouse),
  clojure: brand(siClojure),
  cocoapods: brand(siCocoapods),
  codeberg: brand(siCodeberg),
  convex: brand(siConvex),
  cplusplus: brand(siCplusplus),
  cursor: brand(siCursor),
  dart: brand(siDart),
  debian: brand(siDebian),
  deno: brand(siDeno),
  django: brand(siDjango),
  docker: brand(siDocker),
  docusaurus: brand(siDocusaurus),
  dotnet: brand(siDotnet),
  elasticsearch: brand(siElasticsearch),
  electron: brand(siElectron),
  elixir: brand(siElixir),
  elm: brand(siElm),
  erlang: brand(siErlang),
  expo: brand(siExpo),
  express: brand(siExpress),
  fastapi: brand(siFastapi),
  fastify: brand(siFastify),
  flask: brand(siFlask),
  flutter: brand(siFlutter),
  fsharp: brand(siFsharp),
  gatsby: brand(siGatsby),
  gin: brand(siGin),
  github: brand(siGithub),
  gitlab: brand(siGitlab),
  gleam: brand(siGleam),
  go: brand(siGo),
  gradle: brand(siGradle),
  grafana: brand(siGrafana),
  haskell: brand(siHaskell),
  hasura: brand(siHasura),
  homebrew: brand(siHomebrew),
  hono: brand(siHono),
  hugo: brand(siHugo),
  java: brand(siOpenjdk),
  javascript: brand(siJavascript),
  jekyll: brand(siJekyll),
  jenkins: brand(siJenkins),
  julia: brand(siJulia),
  jupyter: brand(siJupyter),
  kafka: brand(siApachekafka),
  keycloak: brand(siKeycloak),
  koa: brand(siKoa),
  kotlin: brand(siKotlin),
  ktor: brand(siKtor),
  laravel: brand(siLaravel),
  leptos: brand(siLeptos),
  lua: brand(siLua),
  mariadb: brand(siMariadb),
  maven: brand(siApachemaven),
  minio: brand(siMinio),
  mongodb: brand(siMongodb),
  mysql: brand(siMysql),
  n8n: brand(siN8n),
  neo4j: brand(siNeo4j),
  nestjs: brand(siNestjs),
  next: brand(siNextdotjs),
  nginx: brand(siNginx),
  nix: brand(siNixos),
  node: brand(siNodedotjs),
  npm: brand(siNpm),
  nuget: brand(siNuget),
  nuxt: brand(siNuxt),
  ocaml: brand(siOcaml),
  ollama: brand(siOllama),
  php: brand(siPhp),
  pnpm: brand(siPnpm),
  postgres: brand(siPostgresql),
  preact: brand(siPreact),
  prometheus: brand(siPrometheus),
  pytest: brand(siPytest),
  python: brand(siPython),
  quarkus: brand(siQuarkus),
  qwik: brand(siQwik),
  r: brand(siR),
  rabbitmq: brand(siRabbitmq),
  rails: brand(siRubyonrails),
  react: brand(siReact),
  redis: brand(siRedis),
  remix: brand(siRemix),
  rocket: brand(siRocket),
  ruby: brand(siRuby),
  ruff: brand(siRuff),
  rust: brand(siRust),
  scala: brand(siScala),
  solid: brand(siSolid),
  solidity: brand(siSolidity),
  springboot: brand(siSpringboot),
  storybook: brand(siStorybook),
  streamlit: brand(siStreamlit),
  supabase: brand(siSupabase),
  svelte: brand(siSvelte),
  swift: brand(siSwift),
  symfony: brand(siSymfony),
  tauri: brand(siTauri),
  terraform: brand(siTerraform),
  tokio: brand(siTokio),
  traefik: brand(siTraefikproxy),
  turborepo: brand(siTurborepo),
  typescript: brand(siTypescript),
  ubuntu: brand(siUbuntu),
  uv: brand(siUv),
  vite: brand(siVite),
  vitepress: brand(siVitepress),
  vue: brand(siVuedotjs),
  wails: brand(siWails),
  wxt: brand(siWxt),
  yarn: brand(siYarn),
  zig: brand(siZig),
};

/**
 * C#'s hexagon. simple-icons has no C# logo, so it is drawn here, in the
 * lighter of C#'s purples so it shows on both themes.
 */
function CSharpIcon({ className }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 24 24"
      aria-hidden="true"
      className={cn("size-4 shrink-0", className)}
    >
      <path d="M12 1l9.53 5.5v11L12 23l-9.53-5.5v-11z" fill="#9B4F96" />
      <g fill="none" stroke="#fff" strokeLinecap="round">
        <path d="M12.68 8.82a4.5 4.5 0 1 0 0 6.36" strokeWidth="2" />
        <path
          d="M15.6 9.6v4.8M17.9 9.6v4.8M14.6 11.1h4.3M14.6 12.9h4.3"
          strokeWidth="1.1"
        />
      </g>
    </svg>
  );
}

/** Plasmo's purple diamond in a white one. simple-icons has no Plasmo logo. */
function PlasmoIcon({ className }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 24 24"
      aria-hidden="true"
      className={cn("size-4 shrink-0", className)}
    >
      <g transform="rotate(45 12 12)">
        <rect
          x="4.2"
          y="4.2"
          width="15.6"
          height="15.6"
          rx="4"
          fill="#fff"
          stroke="currentColor"
          strokeOpacity="0.25"
        />
        <rect
          x="6.4"
          y="6.4"
          width="11.2"
          height="11.2"
          rx="2.8"
          fill="#7C47CD"
        />
      </g>
    </svg>
  );
}

const monograms = new Map<string, Glyph>();

/**
 * A brand that has no logo, as the first letters of its words in a rounded
 * square: `BT` for Bubble Tea. One glyph per name, made once, so React
 * keeps it between renders.
 */
function monogram(name: string): Glyph {
  const known = monograms.get(name);
  if (known) return known;
  const letters = name
    .split(/[\s-]+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((word) => word[0].toUpperCase())
    .join("");
  function Monogram({ className }: { className?: string }) {
    return (
      <svg
        viewBox="0 0 24 24"
        aria-hidden="true"
        className={cn("size-4 shrink-0", className)}
      >
        <rect
          x="1.5"
          y="1.5"
          width="21"
          height="21"
          rx="5"
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
        />
        <text
          x="12"
          y="12"
          textAnchor="middle"
          dominantBaseline="central"
          fill="currentColor"
          fontSize={letters.length > 1 ? 10 : 13}
          fontWeight="700"
        >
          {letters}
        </text>
      </svg>
    );
  }
  monograms.set(name, Monogram);
  return Monogram;
}

/** The Docker whale in the text color, for the Docker tab. */
export const DockerMonochrome = monochrome(siDocker);

/** The languages that the `Languages` fact names, as stack.toml calls them. */
const languageIcons: Record<string, Glyph> = {
  TypeScript: brands.typescript,
  JavaScript: brands.javascript,
  "C#": CSharpIcon,
  "F#": brands.fsharp,
  Rust: brands.rust,
  Go: brands.go,
  Python: brands.python,
  "Jupyter Notebook": brands.jupyter,
  Java: brands.java,
  Kotlin: brands.kotlin,
  Scala: brands.scala,
  Swift: brands.swift,
  C: brands.c,
  "C++": brands.cplusplus,
  Dart: brands.dart,
  Ruby: brands.ruby,
  PHP: brands.php,
  Elixir: brands.elixir,
  Erlang: brands.erlang,
  Haskell: brands.haskell,
  OCaml: brands.ocaml,
  Clojure: brands.clojure,
  Lua: brands.lua,
  Zig: brands.zig,
  Gleam: brands.gleam,
  Elm: brands.elm,
  Julia: brands.julia,
  R: brands.r,
  Solidity: brands.solidity,
  Terraform: brands.terraform,
  Nix: brands.nix,
  Shell: brands.bash,
  PowerShell: SquareTerminalIcon,
  Vue: brands.vue,
  Svelte: brands.svelte,
  Astro: brands.astro,
};

/** The frameworks and runtimes that the `Frameworks` fact names, as stack.toml calls them. */
const frameworkIcons: Record<string, Glyph> = {
  "Next.js": brands.next,
  Nuxt: brands.nuxt,
  Remix: brands.remix,
  Astro: brands.astro,
  SvelteKit: brands.svelte,
  Gatsby: brands.gatsby,
  Docusaurus: brands.docusaurus,
  VitePress: brands.vitepress,
  Expo: brands.expo,
  "React Native": brands.react,
  Electron: brands.electron,
  Tauri: brands.tauri,
  Capacitor: brands.capacitor,
  WXT: brands.wxt,
  Plasmo: PlasmoIcon,
  NestJS: brands.nestjs,
  Convex: brands.convex,
  Express: brands.express,
  Fastify: brands.fastify,
  Hono: brands.hono,
  Koa: brands.koa,
  Angular: brands.angular,
  React: brands.react,
  Vue: brands.vue,
  Svelte: brands.svelte,
  Solid: brands.solid,
  Qwik: brands.qwik,
  Preact: brands.preact,
  Vite: brands.vite,
  Leptos: brands.leptos,
  // Axum is made by Tokio and has no logo of its own.
  Axum: brands.tokio,
  Bevy: brands.bevy,
  "Actix Web": brands.actix,
  Rocket: brands.rocket,
  Wails: brands.wails,
  Hugo: brands.hugo,
  Gin: brands.gin,
  Django: brands.django,
  FastAPI: brands.fastapi,
  Flask: brands.flask,
  Streamlit: brands.streamlit,
  Blazor: brands.blazor,
  "ASP.NET Core": brands.dotnet,
  ".NET MAUI": brands.dotnet,
  Android: brands.android,
  "Spring Boot": brands.springboot,
  Quarkus: brands.quarkus,
  Ktor: brands.ktor,
  "Ruby on Rails": brands.rails,
  Jekyll: brands.jekyll,
  Laravel: brands.laravel,
  Symfony: brands.symfony,
  Flutter: brands.flutter,
  Node: brands.node,
  Deno: brands.deno,
  ".NET": brands.dotnet,
};

/**
 * The logo of a framework or language, by the name the engine gives it;
 * its first letters when the app has no logo for it.
 */
export function brandIcon(name: string): Glyph {
  return frameworkIcons[name] ?? languageIcons[name] ?? monogram(name);
}

const stackLabels: ReadonlySet<string> = new Set(["Languages", "Frameworks"]);

/** Whether a fact names a project's languages or frameworks. */
export function isStackFact(fact: Fact) {
  return stackLabels.has(fact.label);
}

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

/**
 * The frameworks of a project, main one first, then its languages, most
 * files first: the brands that can stand for it.
 */
export function itemBrands(item: Item): string[] {
  return ["Frameworks", "Languages"].flatMap(
    (label) => factText(item, label)?.split(", ") ?? [],
  );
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
   * A brand that names a part of the value, such as `React` in
   * Frameworks. A part with one shows as its icon alone.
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
  Languages: { icon: CodeXmlIcon, iconOnly: true, part: brandIcon, list: true },
  Frameworks: { icon: BlocksIcon, iconOnly: true, part: brandIcon, list: true },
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
