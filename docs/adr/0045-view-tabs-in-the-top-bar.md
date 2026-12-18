# 0045. The views are tabs centered in a top bar, not a sidebar

## Status

Proposed.

## Context

The sidebar took about a fifth of the window for five entries. The tables and the Overview had less room, and the page header repeated the name of the selected entry as its title.

## Decision

- A top bar replaces the sidebar. It has three columns: the logo with the scan status on the left, the tabs in the middle, and the update button and **Rescan** on the right.
- The tabs are Overview, Caches, Projects, Worktrees and Docker. Each section's tab shows its size when the window is at least 1280 px wide.
- The view title is gone, because the selected tab already names the view.
- A failed scan shows **The scan stopped** under the logo, and an alert with the error above the view.

## How it works

- `src/components/ui/tabs.tsx` is the shadcn Tabs component (`pnpm dlx shadcn@latest add tabs`), built on Base UI's `Tabs`.
- In `src/App.tsx`, `Tabs` is the root of the window. The header holds `ViewTabs` (`src/components/view-tabs.tsx`), and one `TabsContent` with the current view holds the scrolling content. The tab list and panel get their ARIA roles from Base UI, and the arrow keys move between tabs.
- The header is a grid of `minmax(0,1fr) auto minmax(0,1fr)`, so the tabs stay centered whatever the sides hold. The status text truncates before the tabs move.
- The sizes use `hidden xl:inline`. At the minimum width of 900 px, the five tabs with sizes do not fit between the sides.
- `src/components/ui/sidebar.tsx`, `src/hooks/use-mobile.ts` and the `--sidebar` color tokens are deleted, since nothing else used them.
- The update button of [ADR 0039](0039-update-in-place-from-github-releases.md) moves from the sidebar footer to the top bar. Its tooltip and popover open below it.

## Alternatives considered

- **A collapsible sidebar.** Rejected: it still takes room when open, and an icon-only rail hides the names and sizes.
- **Tabs on the left, under the logo.** Rejected: the user asked for them in the middle.

## Consequences

- Below 1280 px, the section sizes show only in each view, not in the tabs.
- A sixth view would make the tab list wider. At 900 px it has room for about one more tab without sizes.
