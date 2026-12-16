# 0015 — Tax advisors get rights at the rooms of fiscal years

- Status: accepted
- Date: 2026-12-05

## Context

On kernel 0.12 rights apply in rooms. A fiscal year can be covered by several mandates, and a room has
only one parent, so a room per mandate cannot hold the years.

## Decision

1. Each fiscal year has a room. For each mandate, the module assigns the advisor's profile at the
   rooms of the covered years and a profile for the chart of accounts at the room `accounting`.
2. The advisor no longer reads the mandate itself.

## Consequences

- Access still follows the mandates (see [0005](0005-advisor-access-through-mandates.md)); the module
  keeps the assignments in step when mandates change.

Note (2026-12-07, later): accepted and built with version 0.4.0: the profile `advisor` is assigned at
the year rooms and `advisor-base` at the room `accounting`, both from the mandates; two mandates of
one advisor for the same year keep the assignment until the last one ends.

Note (2026-12-16): shipped with version 0.5.0, not 0.4.0. Version 0.4.0 brought only the freezing of
finalized entries and clearings; rooms, desks and assignments came with 0.5.0.
