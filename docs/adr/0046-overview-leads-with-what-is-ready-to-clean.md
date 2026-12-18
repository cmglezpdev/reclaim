# 0046. The Overview leads with what is ready to clean

## Status

Proposed.

## Context

The Overview showed three totals (measured, items, files) and a list of the eight biggest items. It did not answer the question a user opens Reclaim with: how much can I free now, and where is it? To act on an item, the user had to open a section.

Three mockups were compared in plain HTML before any code:

- **A, summary first.** The amount ready to clean, where the space goes, one card per section, and the biggest items.
- **B, a space map.** A treemap of every item and the free space on the disk.
- **C, by verdict.** Three columns: ready, check first, keep.

The user chose A.

## Decision

The Overview has two rows:

1. **Ready to clean.** The size of the items that are ready, how many there are, and **Select all ready items**. Beside it, **Where your space goes**: one stacked bar of the four sections, then a table with one row per section. Each row gives the section's size, its share and how much of it is ready to clean. A row opens that section's tab.
2. **Biggest items.** The eight biggest items, as a table with a checkbox, the section, the risk, the verdict when there is one, the last change and the size. A row opens the item's details. The checkbox adds the item to the plan.

An item is **ready** when it can be cleaned and either:

- its verdict is safe (today only worktrees get verdicts), or
- it has no verdict and its risk is low, such as a cache that its tool fills again, build output, or a dangling Docker image.

## How it works

- `ready` in `src/lib/items.ts` holds the rule above. Sums run through `outermost`, so a ready `target` folder inside a ready worktree counts once.
- **Select all ready items** selects the outermost ready items. The selection tray and the plan dialog work as they do from a section.
- Each section has a color, as CSS tokens in `src/index.css`: `--section-caches`, `--section-projects`, `--section-worktrees` and `--section-docker`, with Tailwind names such as `bg-section-caches`. They are the first four slots of the dataviz skill's palette. In this fixed order, `validate_palette.js` passes the colorblind and normal-vision checks for neighboring segments in both themes. On the light background, three of them are below 3:1 contrast, so the table names every section next to its color.
- `--safe` colors the sparkles icon next to **Ready to clean**.
- The bar keeps the section order of the tabs, not size order, so a section keeps its place and color between scans. Each segment has a tooltip with the section name and size.
- `viewTitles` is now exported from `src/components/view-tabs.tsx`, so the tables use the same section names as the tabs.
- The two summary cards sit side by side from 768 px (`md`), so they share one row at the minimum window width of 900 px.

## Alternatives considered

- **B, a space map.** Rejected for now. It needs a new command for the disk's free space and a treemap layout, and with a thousand items most tiles are too small to read.
- **C, by verdict.** Rejected for now. Most items have no verdict, so the columns would mostly rest on risk anyway. Grouping by readiness could come back later as a filter.
- **Count only items with a safe verdict as ready.** Rejected. Only worktrees get verdicts, so caches and build output, which are the easiest space to free, would never count.

- **One card per section, under the summary.** Tried and dropped. The cards repeated the size of each section that the bar's legend already gave, and pushed the biggest items down. Their one new number, the ready amount per section, is now a column of the section table.

## Consequences

- The ready amount trusts the risk that Rust gives each item. An item whose risk is wrongly low would show as ready. The plan dialog still shows every item, its risk and its notes before anything is deleted.
- The headline can be large. Build output inside projects counts, because it is low risk.
- A fifth section would need a fifth color from the same palette, and its own validation run.
