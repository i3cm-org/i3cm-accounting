# 0015 — Tax advisors get rights at the rooms of fiscal years

- Status: proposed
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
