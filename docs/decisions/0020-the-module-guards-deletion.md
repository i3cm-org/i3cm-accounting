# 0020 — The module guards the books against deletion

- Status: accepted
- Date: 2026-12-24

## Context

Since [0009](0009-freeze-finalized-entries.md) the kernel's freeze alone kept finalized entries and
clearings from being deleted, and with them the accounts and fiscal years they point to. Freezing
means that the content no longer changes. Whether a frozen object may be deleted is a question of its
own, and the kernel may answer it differently from what bookkeeping needs.

## Decision

1. A `before` hook on `delete` refuses to delete finalized entries, clearings and open items.
2. It refuses to delete an account with journal lines and a fiscal year with entries.
3. The hook reads as the module's account `ledger`, so it does not depend on what the caller reads.
4. Changes to frozen objects stay the kernel's matter; the guard hooks 0009 removed do not return.

## Alternatives considered

- **Relying on the freeze:** ties the completeness of the books to a rule of the kernel made for
  other purposes.
- **Taking the right `delete` out of the profiles:** clerks delete their drafts, and an
  administrator's rights do not come from the module's profiles.

## Consequences

- The rule of [0001](0001-finalized-entries-never-change.md) holds for deletion too, whatever kernel
  the module runs on.
- An account that was used is switched off (`active`), not deleted.
- The consequence in 0009 that accounts and fiscal years of frozen entries cannot be deleted now
  rests on this decision. Debtors are parts of persons; this decision does not cover them.
