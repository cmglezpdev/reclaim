# 0041. Show an icon for each project, repo and worktree, from an image inside its folder, served through an `icon:` protocol

## Status

Proposed. Updates [ADR 0038](0038-strict-csp-and-no-opener-access.md): `img-src` also allows the `icon:` protocol.

## Context

Projects, repos and worktrees all look alike in the list: a name and a path. Most projects already hold an image that says what they are: a favicon, an app icon or a logo. Where it lives depends on the project type. A Next.js app keeps it in `app/icon.svg`, a Vite app in `public/favicon.svg`, an ASP.NET app in `wwwroot/favicon.ico`, a Tauri app in `src-tauri/icons/`. When Reclaim guesses wrong, or finds nothing, the user should be able to pick one of the project's own images.

The page names items only by id and never sends a path ([ADR 0002](0002-ui-shows-rust-decides.md)). An icon is a file inside the item's folder, so the page has to name which file. Showing it also means getting the bytes into an `<img>` under the CSP of ADR 0038.

## Decision

- `Item.icon` is an image inside the item's folder, as a path relative to it with forward slashes, or, since [ADR 0043](0043-languages-and-frameworks.md), the logo of one of its frameworks or languages. Only items of kind `git-repo`, `project`, `git-worktree` and `orphan-worktree` have one.
- Reclaim finds the icon from the frameworks and languages of the item. Each `[[framework]]` and `[[language]]` in `stack.toml` has an optional `icons` list, and `[icons] paths` lists files for any project. The first file that is an image Reclaim may show wins.
- Each list names the places the tools of that kind put their icon: Next.js `app/icon.svg`, a Vite or Astro `public/favicon.svg`, electron-builder's `build/icon.png`, electron-vite's `resources/icon.png`, Tauri's `src-tauri/icons/icon.png`, Expo's `assets/images/icon.png`, Android's `mipmap-xxxhdpi/ic_launcher.png`, ASP.NET's `wwwroot` and `ClientApp`. A `*` part stands for any one folder, such as each app of a monorepo in `apps/*/public/favicon.svg`, a site next to a desktop app in `*/public/favicon.svg`, or a Tauri crate in a workspace in `*/*/icons/icon.png`. A path listed under a framework is tried only for projects that use it.
- The user can pick another image inside the folder. `icon_candidates(id)` lists them, and `set_icon(id, file)` keeps the choice in `icons.json` in the data folder. `set_icon(id, null)` forgets it.
- The page loads each icon from a custom protocol, `icon://localhost/<item id>?file=<file>`. Rust finds the item by id, checks the file, and returns its bytes.
- One function, `Image::inside` in `crates/core/src/icon.rs`, decides whether a file may be shown. Detection, the choice store, the candidate list and the protocol all call it.

## How it works

- **The check.** `Image::inside(folder, file)` accepts `file` only when all of these hold:
  - It is not empty, and every part of it is a plain name: no `/` at the start, no `..`, no `.`.
  - `folder.join(file).canonicalize()` succeeds. `canonicalize` follows every link and returns the real path, so a missing file fails here.
  - The real path starts with the real path of `folder`, so a link cannot lead out of it.
  - The real file ends in `svg`, `png`, `ico`, `jpg`, `jpeg`, `webp` or `gif`. The extension of the real file counts, so a link named `logo.svg` that points to a text file is refused.
  - It is a regular file of 1 to 1,048,576 bytes. An empty file is refused, because a new Laravel app ships an empty `public/favicon.ico`.
- **Reading.** `Image::read` reads at most 1 MB and one byte. A file that grew past the limit since the check is refused.
- **Detection.** `Registry::discover` sets the icon of each folder item after the search. `Catalog::detect` reads the item's `Frameworks` and `Languages` facts, tries the `icons` list of each framework, then each language, in that order, then `[icons] paths`. A missing file fails at `canonicalize`, the first system call, so the dozens of files tried per item cost about one `stat` each.
- **Wildcards.** `Catalog::expand` turns a path with `*` parts into the files it names, reading each folder a `*` stands for. It lists real folders only, by name, never a link and never a folder `[skip] names`, such as `node_modules`. A `*` must be a whole part, never part of a name, and never the file name; a test checks the built-in catalog for that.
- **The choice store.** `icons.json` in `Platform::data_dir` maps each folder's absolute path to the file the user picked, such as `{ "/Users/me/Dev/app": "docs/brand/mark.svg" }`. `icon::choose` reads it, changes one entry, writes `icons.json.tmp`, and renames that over `icons.json`, so a reader never sees half a file. A file that cannot be read counts as no choice.
- **Which icon wins.** `Registry::icon` uses the choice when it is still an image Reclaim may show, and otherwise detection. So a choice whose file is gone falls back to what Reclaim finds, and comes back if the file does.
- **Keeping the list current.** `set_icon` changes the store, then sets the new icon on the items of that folder in `Registry::discovered`, so `list_items` and the protocol see it before the next search. `Registry::choosing`, a `Mutex<()>`, is held while `discover` reads the choices and stores its items, and while `set_icon` writes. A search that ends during a change cannot keep the old icon.
- **Candidates.** `Catalog::candidates(folder)` walks the folder breadth first, 6 folders deep. It never follows a link and never enters a folder named in `[skip] names` or in any `[[junk]] names`, such as `.git`, `node_modules`, `bin`, `obj` or `.next`. It also never enters a folder that holds its own `.git`: a nested repo or worktree has its own icon, and a worktree inside a repo holds a copy of the same images. It skips what the repo's `.gitignore` files leave out: before the walk, `git::ignored` asks `git ls-files -z --others --ignored --exclude-standard --directory` once, which names each ignored folder, such as `dist/`, without listing what it holds. A build's `dist` or `out` only copies the project's real images. Outside a checkout, or without git, nothing is skipped this way. It keeps the first 300 images that pass `Image::inside`, so the shallowest ones. It sorts them: names with `icon` or `logo` first (which covers `favicon`), then fewer folders deep, then by path.
- **Finding the item.** `Registry::with_icon(id)` looks the id up among the items of the last search, keeps it only for the four kinds, and asks `Discovery::confirm` whether the folder is still what the search found. It does not ask the cache providers, so 100 icons do not list the caches 100 times.
- **The protocol.** `run` in `src-tauri/src/lib.rs` calls `register_asynchronous_uri_scheme_protocol("icon", ...)`. Its handler moves the request to `tauri::async_runtime::spawn_blocking`, since reading a file can wait on the disk. `icon_request` percent-decodes the path into the item id and the `file` query value into the file. `Registry::icon_file` returns the bytes and the media type, or `None`. `icon_response` sends:
  - `Content-Type`: `image/svg+xml`, `image/png`, `image/x-icon`, `image/jpeg`, `image/webp` or `image/gif`.
  - `Cache-Control: max-age=3600`.
  - For an SVG, `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'`. An `<img>` never runs an SVG's scripts, and this header also stops them if the file is opened some other way.
  - Anything that fails, from a bad address to a file Reclaim may not show, is a 404 with an empty body. The page cannot tell a missing file from a refused one.
- **The address.** The page builds it with `convertFileSrc(id, "icon")` and adds `?file=` with `encodeURIComponent(icon)`. On macOS and Linux that is `icon://localhost/...`, and on Windows `http://icon.localhost/...`.
- **CSP.** `img-src` in `src-tauri/tauri.conf.json` is `'self' icon: http://icon.localhost`. The two new sources are the protocol's address on each platform. Nothing else changes.

## Alternatives considered

- **`data:` URLs in `Item`.** Rejected. Every `list_items` would carry every icon, up to 1 MB each, through the IPC on every rescan, and `img-src` would need `data:`, which ADR 0038 left out.
- **A command that returns the bytes.** Rejected. The page would turn each answer into a `blob:` URL and free it by hand, and `img-src` would need `blob:`. With a protocol, an `<img src>` loads lazily, the webview caches it, and a row that never shows never loads.
- **Tauri's `asset:` protocol with an allowed scope.** Rejected. Its scope is a list of path patterns, so the page would send a full path, which ADR 0002 forbids, and the scope would have to cover every folder under home.
- **The page sends the id only, and Rust picks the file.** Rejected for the picker. The page has to show every candidate before the user picks one. The page sends a relative path, and `Image::inside` decides what it may name. The path can only name an image of at most 1 MB inside a folder the user already sees in the list.
- **Keeping the choice in `Item` facts or in the catalog.** Rejected. A fact comes from the search and the catalog is built into the binary, so neither can hold what the user picked.

## Consequences

- A new project type, or a new place a framework keeps its icon, is one more path in `projects.toml`.
- The picker shows each image's name, with its whole folder under it, cut from the start when it is long, so `site/public/icon.svg` never reads as `public/icon.svg`.
- `icons.json` is keyed by absolute path. A moved folder loses its choice and falls back to detection.
- An icon can be up to an hour old in the webview after its file changes, because of `Cache-Control`. A new choice is a new address, so it shows at once.
- The `icon:` protocol is one more way the page reads the disk. Everything it reads passes the id lookup of ADR 0002 and `Image::inside`.
- `src-tauri` depends on `percent-encoding`, already in `Cargo.lock` through `url`, to decode the address.
