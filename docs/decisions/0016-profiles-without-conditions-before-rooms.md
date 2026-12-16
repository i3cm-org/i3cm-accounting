# 0016 — Profiles without conditions before the rooms exist

- Status: accepted; points 1–2 superseded by [0008](0008-rooms-for-desks-and-years.md) and
  [0015](0015-advisor-rights-at-year-rooms.md), point 3 by [0009](0009-freeze-finalized-entries.md)
- Date: 2026-12-07
- Note (2026-12-07, later): the guard hooks are gone with version 0.4.0; finalized entries and
  clearings are frozen instead. See [0009](0009-freeze-finalized-entries.md).

## Context

Kernel 0.12 refuses a module whose profiles carry conditions or minus rights. The clerk profile
reached only the entries its holder created (`_createdBy = %me`), the advisor profile only the
fiscal years and finalized entries of its mandates, and two blocks kept holders from changing
finalized entries. The rooms per desk and per fiscal year that replace these conditions
([0008](0008-rooms-for-desks-and-years.md), [0015](0015-advisor-rights-at-year-rooms.md)) need
further kernel features and new code. The module has to load on kernel 0.12 before those are there.

## Decision

1. Clerks keep their work: until rooms per desk exist, every clerk reads, writes and deletes every
   draft and reads every finalized entry in the room `accounting`.
2. Tax advisors lose their reach until rooms per fiscal year exist: they read only the chart of
   accounts. For now a mandate grants no access.
3. The blocks go. The hooks that refuse changes to finalized entries for every identity stay until
   finalized entries are frozen ([0009](0009-freeze-finalized-entries.md)).
4. User profiles no longer place or remove objects.
5. Nothing else is widened: no right that held only under a condition becomes a right of every
   holder.

## Alternatives considered

- **Empty the clerk profile, like the advisor profile:** nothing would be widened, but clerks could
  not book entries at all until rooms per desk exist. A customizing module's fee run books its
  entries with the clerk rights of whoever starts it, so fee runs would stop too.
- **Widen the clerk profile (chosen):** this is the one exception to point 5 above. It
  accepts for a while what [0008](0008-rooms-for-desks-and-years.md) rejected: one shared room in
  which every clerk reaches every draft.

## Consequences

- Clerks see each other's drafts for a while. Within the accounting team this is accepted; the
  head of accounting saw every entry already.
- Only holders of `clerk`, `chief`, or a profile that includes them (for example a customizing
  module's) reach more entries.
- Finalized entries stay unchanged throughout.
- When a tenant moves to kernel 0.12, assignments of `advisor`, `clerk` and `chief` (which includes
  `clerk`) are not carried over; the tenant administrator assigns `clerk` and `chief` again.

Note (2026-12-07, end): this interim ends with version 0.4.0. Clerks book at desks and reach only
the drafts of their own desk; `accounting:clerk` no longer carries rights on entries and lines.
Tax advisors read the fiscal years of their mandates again, through the rooms of these years.

Note (2026-12-16): shipped with version 0.5.0, not 0.4.0. Version 0.4.0 brought only the freezing of
finalized entries and clearings; rooms, desks and assignments came with 0.5.0.
