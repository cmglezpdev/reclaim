# 0046. The Overview splits the space by what can go, and groups it by kind

## Status

Proposed.

## Context

The Overview showed three totals (measured, items, files) and a list of the eight biggest items. It did not answer the question a user opens Reclaim with: how much can I free now, and what is it?

The tabs already give each section's size, so a view by section repeats them. The space is easier to act on by kind. On the author's Mac, Rust build output takes about 90 GB, split between Projects and Worktrees, and no view showed it as one number.

Five HTML mockups were compared before this design:

- **A, summary first.** A large "ready to clean" number, a bar by section, one card per section, and the biggest items. Built first, then dropped. The section cards and the bar's legend gave the same sizes twice, and the large number read as decoration.
- **B, a space map.** A treemap of every item and the free space on the disk.
- **C, by verdict.** Three columns: ready, check first, keep.
- **D, by kind.** Chosen. Described below.
- **E, what fills each section.** One bar per section, split by kind.

## Decision

The Overview has three cards and the biggest items:

1. **The measured space, in three parts.** One bar and its legend: what can go without a check, what needs a look first, and what stays (the user's code and other files that Reclaim never cleans).
2. **Can go without a check.** The ready items grouped by kind, biggest first, such as "Rust build output, 4 in Worktrees · 3 in Projects, 61.2 GB". Each row has a box that selects every item of its kind. Kinds past the eighth fold into one row. The footer gives the count and size, and **Select all**.
3. **Needs a look first.** The items that can be cleaned but are not ready, grouped by kind, such as Docker images or NuGet packages. A row opens the section that holds most of its items.
4. **Biggest items.** The eight biggest items, as a table with a checkbox, section, risk, verdict when there is one, last change and size.

An item is **ready** when it can be cleaned and either:

- its verdict is safe (only worktrees get verdicts), or
- it has no verdict and its risk is low, such as a cache that its tool fills again, build output, or the Docker build cache.

## How it works

- `ready` in `src/lib/items.ts` holds the rule above. The ready items are the outermost ones, so a `target` folder inside a ready worktree counts once, under the worktree.
- What needs a look is the outermost cleanable items that are not ready. Each counts its size less the ready items inside it, because a worktree's `target` folder is already in the first part. What stays is the measured total less the other two.
- `kindLabel` in `src/lib/kinds.ts` names a kind, such as `cargo-target` as "Rust build output". Kinds that many items share have an entry in its table. A kind with one item, such as `pnpm-store`, takes that item's name.
- Each row uses the kind's icon from `kindIcon` in `src/lib/icons.ts`.
- The bar's colors are the dataviz skill's status colors, as CSS tokens in `src/index.css`: `--safe` (`#0aac23`) and `--warning` (`#fbb315`), with Tailwind names `bg-safe` and `bg-warning`. What stays is `bg-muted-foreground/40`. The legend names each part next to its color, and the two lists repeat the words in their titles, so no part rests on color alone.
- The size bar in each kind row shows from 1024 px (`lg`), where the card is wide enough for it.
- The two lists sit side by side from 768 px (`md`), so they share one row at the minimum window width of 900 px.
- `viewTitles` is exported from `src/components/view-tabs.tsx`, so the rows use the same section names as the tabs.

## Alternatives considered

- **A, summary first.** Built, then rejected. See Context.
- **B, a space map.** Rejected. It needs a new command for the disk's free space and a treemap layout, and with a thousand items most tiles are too small to read.
- **C, by verdict.** Rejected. Most items have no verdict, so the columns rest mostly on risk. D keeps its split into "can go" and "needs a look" and drops the "keep" column, since what stays cannot be cleaned.
- **E, what fills each section.** Rejected. Worktrees often sit inside project folders, so the section bars count the same space twice and disagree with the total. Short segments also cut their labels.
- **Count only items with a safe verdict as ready.** Rejected. Only worktrees get verdicts, so caches and build output, the easiest space to free, would never count.

## Consequences

- The ready amount trusts the risk that Rust gives each item. An item whose risk is wrongly low would show as ready. The plan dialog still shows every item, its risk and its notes before anything is deleted.
- Worktrees can show in both lists: the ones with a safe verdict in the first, the rest in the second.
- A new kind that many items share needs an entry in `kindLabels`. Without one, its row shows the kind's id, such as `gradle-build`.
