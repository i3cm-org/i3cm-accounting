# 0001 — Finalized entries never change; corrections are reversing entries

- Status: accepted
- Date: 2026-11-27
- Note (2026-12-07): the blocks in the profiles were removed; the hooks remain. See
  [0016](0016-profiles-without-conditions-before-rooms.md).
- Note (2026-12-07, later): the kernel now enforces this rule by freezing finalized entries; the
  guard hooks are gone. See [0009](0009-freeze-finalized-entries.md).

## Context

Bookkeeping rules require that a booked record stays as it was booked. Clerks still need to work on
an entry over several steps (lines, receipt, amounts) before it is complete. A block in a profile binds
only the holders of that profile, so rights alone cannot keep an administrator from changing a
finalized entry.

## Decision

1. An entry is a draft until it is finalized; drafts may be unbalanced and may be changed by whoever
   may write them.
2. Finalizing sets the status to `finalized`. At the end of the order the entry must balance debit
   and credit per currency. Every entry, drafts included, must lie in an open fiscal year.
3. From then on nobody changes the entry, its lines or its receipt: the profiles block it for their
   holders, and hooks refuse it for every identity.
4. Corrections are made by a reversing entry.

## Alternatives considered

- **Rights alone:** an administrator, or anyone with a right without condition, could still change
  the entry.
- **Locking instead of finalizing:** a lock ends; a finalized entry must stay finalized.

## Consequences

- What was finalized can be relied on by reports, open items and invoices.
- Mistakes cost a reversing entry instead of an edit.
- The guards must cover every way of changing an entry: attributes, content, deletion, and links at
  its lines, accounts, debtor and fiscal year.
- On kernel 0.12 the mechanism is proposed to change to freezing by the kernel, see
  [0009](0009-freeze-finalized-entries.md). Note (2026-12-07): freezing is built with version
  0.4.0; the guards are gone.
