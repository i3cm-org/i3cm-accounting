# 0016 — Profiles without conditions before the rooms exist

- Status: accepted
- Date: 2026-12-07

## Context

Kernel 0.12 refuses a module whose profiles carry conditions or minus rights. The clerk profile
reached only the entries its holder created (`_createdBy = %me`), the advisor profile only the
fiscal years and finalized entries of its mandates, and two blocks kept holders from changing
finalized entries. The rooms per clerk and per fiscal year that replace these conditions
([0008](0008-rooms-for-desks-and-years.md), [0015](0015-advisor-rights-at-year-rooms.md)) need
further kernel features and new code. The module has to load on kernel 0.12 before those are there.

## Decision

1. Clerks keep their work: until rooms per clerk exist, every clerk reads, writes and deletes every
   entry in the room `accounting`.
2. Tax advisors lose their reach until rooms per fiscal year exist: they read only the chart of
   accounts.
3. The blocks go. The hooks that refuse changes to finalized entries for every identity stay until
   finalized entries are frozen ([0009](0009-freeze-finalized-entries.md)).
4. User profiles no longer place or remove objects.

## Consequences

- Clerks see each other's drafts for a while. Within the accounting team this is accepted; the
  head of accounting saw every entry already.
- No entry is reachable from outside the clerk and chief profiles that was not reachable before.
- Finalized entries stay unchanged throughout.
