# Architecture decision records

An architecture decision record (ADR) keeps one decision that the code cannot explain. The decision is a business rule,
or an architecture choice where an option that looks simpler was rejected.

Write an ADR when a later change could undo the decision without noticing. Do not write one for layout, components,
styling, or anything a reader can see in the code. When a decision changes, rewrite its ADR. Git keeps the old text.

Copy the template into `docs/adr/NNNN-kebab-case-title.md`, with the next free number. `node scripts/check-docs.mjs`
checks the shape of every ADR, and CI runs it.

```markdown
# NNNN. The decision, as one sentence

## Why

The problem and the force behind it. No solution yet.

## Decision

The rule Reclaim follows.

## Rejected

- An alternative. Why it lost, with the number when one was measured.

## Limits

Known gaps that a later change must keep in mind. Leave the section out when there are none.
```
