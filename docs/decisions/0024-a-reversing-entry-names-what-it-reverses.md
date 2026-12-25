# 0024 — A reversing entry names the entry it reverses

- Status: accepted
- Date: 2026-12-25

## Context

A finalized entry is corrected with a reversing entry. Until now that was an entry like any other:
nothing said that it belongs to the entry it takes back, its credit line had to be cleared by hand
against the open item, and the item then looked paid.

## Decision

1. `JournalEntry.reverses` names the finalized entry that is taken back. An entry is reversed at most
   once, always in full, and a reversal is not reversed.
2. When the reversing entry is finalized, the module settles what the reversed one left behind, in
   the same order. What its open items still claim is cleared with the credit line of the reversing
   entry. What its credit lines had cleared is taken back, so those items claim it again.
3. These clearings carry the kind `reversal`; no other clearing can carry it. The open items of the
   reversed entry are marked `reversed`.
4. What was already paid on a reversed invoice is not moved. It stays as the unused rest of the credit
   line of the reversing entry and can be cleared against other items of the customer.
5. While it settles, the module holds the lines and items involved, so a payment and its invoice
   reversed at the same time end as if reversed one after the other.
6. A debit line of a reversing entry makes no open item, and the credit line of a reversed entry
   clears nothing more.
7. The rules hold for every order that writes such an entry. The operation `reverse` only saves
   writing the lines.

## Alternatives considered

- **Only an operation:** other modules would have to call it, and an entry written directly would
  settle nothing.
- **Partial reversals:** the reversing entry would no longer say which line it takes back; a credit
  note is an entry of its own.
- **Clear as the caller:** a reversal would depend on the right to clear items, and could end half
  done.

## Consequences

- The account `ledger` creates clearings, for reversing entries only.
- Reversing entries finalized before 0.8.0 name nothing and stay as they are. The module does not know
  that those entries were reversed, so it would let someone reverse them again.
- If the credit of a reversed invoice is used up and its payment is reversed afterwards, the item of that
  invoice claims again: the customer owes the amount. The item stays marked `reversed`.
- A draft that names an entry in `reverses` keeps others from reversing it until the draft is deleted.
- Amounts written off or deducted by hand with a clearing count as paid when the invoice is
  reversed: the module cannot tell them from payments yet.
