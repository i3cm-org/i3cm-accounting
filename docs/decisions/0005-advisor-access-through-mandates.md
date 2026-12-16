# 0005 — A tax advisor reads through mandates of fiscal years

- Status: accepted
- Date: 2026-11-28
- Note (2026-12-07): the advisor's access to fiscal years and entries is suspended until the rooms
  per fiscal year exist. See [0016](0016-profiles-without-conditions-before-rooms.md) and
  [0015](0015-advisor-rights-at-year-rooms.md).
- Note (2026-12-07, later): restored with version 0.4.0 through the rooms of fiscal years
  ([0015](0015-advisor-rights-at-year-rooms.md)). The advisor no longer reads the mandate itself.

## Context

A tax advisor works for the association on certain years and must not see drafts or other years.
The advisor must not be able to widen their own access.

## Decision

1. A mandate names the advisor's account and the fiscal years it covers.
2. The advisor reads the chart of accounts, and the finalized entries of the covered fiscal years
   with their lines.
3. Only the head of accounting writes mandates. The dates of a mandate document its period; access
   ends by unlinking its fiscal years or deleting it.

## Alternatives considered

- **Access ending by date:** access would change without anyone acting, and the advisor could not
  finish work on a year after the date.

## Consequences

- Access to an advisor is given and taken back by the head of accounting, in one place.
- An advisor never sees drafts.

Note (2026-12-16): shipped with version 0.5.0, not 0.4.0. Version 0.4.0 brought only the freezing of
finalized entries and clearings; rooms, desks and assignments came with 0.5.0.
