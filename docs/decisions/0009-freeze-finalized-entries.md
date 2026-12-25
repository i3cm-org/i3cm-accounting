# 0009 — Finalized entries are frozen by the kernel

- Status: accepted
- Date: 2026-12-05

## Context

Today hooks refuse every change to a finalized entry (see [0001](0001-finalized-entries-never-change.md)).
Kernel 0.12 can freeze an object: after that the kernel itself refuses every change.

## Decision

1. Finalizing stays the caller's action. When an entry becomes finalized, the module freezes the
   whole entry with its lines and receipt, as its own account.
2. Clearings are frozen when they are created.
3. The guard hooks that refuse changes to finalized entries and clearings are removed; callers get
   the kernel's error for frozen objects instead of the module's.

## Alternatives considered

- **Keeping the guard hooks:** more code that does what the kernel now does.
- **Freezing entries automatically when created:** a draft is built over several orders.

## Consequences

- The rule of [0001](0001-finalized-entries-never-change.md) is enforced by the kernel.
- Error ids change for callers.
- No user profile may freeze; a check refuses freezing an entry that is not finalized.
- Open items, accounts, fiscal years, mandates and the issuer are not frozen; the status of an entry
  stays beside the freeze.
- Accounts, fiscal years and debtors referenced by a frozen entry can no longer be deleted.
- Open: whether `invoiceData` reads the state at finalizing.

Note (2026-12-07): decided, see the note in [0006](0006-invoice-data-read-at-call-time.md).

Note (2026-12-07, accepted with version 0.4.0): built as decided. A filter hook on entering
`@finalized` marks the entry to be frozen as the module's account, so every way of setting the status
freezes; the hook `checkEntry` refuses freezing an entry that is not finalized
(`accounting.not_finalized`); `Clearing` carries `@autoFreeze`. Only the module's account has the
right `freeze`; the head of accounting has `history` on entries, lines, open items and clearings.
The module's `activate` and `upgrade` hook freezes existing finalized entries and clearings in one
go, without checking balance again (it was checked at finalizing). `invoiceData`
still reads the debtor at the time of the call until module code can read a frozen entry's links at
the state of freezing.

Note (2026-12-25, version 0.10.0): the kernel no longer keeps the target of a frozen object from being deleted. The
module refuses it for accounts and fiscal years with entries and for debtors a finalized entry names.
