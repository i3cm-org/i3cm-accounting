# 0030 — What we owe is an open item, with blocks and instructions

- Status: accepted
- Date: 2026-12-25

## Context

A supplier's invoice is booked when it arrives, but paid only once it is checked. Several modules take part: one
checks invoices, one hands payments to the bank, and the head of accounting may stop a payment. Until now only
receivables became open items.

## Decision

1. An account with `payables` makes an open item of each credit line, as `openItems` does of each debit line. An
   account has one of the two. The item has the direction `payable` and names the `Creditor`, a part of the
   person or company. A line on the other side of the account settles it; reversing works as for receivables.
2. A block is a part of the open item and lists who set it and why. Each account takes off only its own block; the
   head of accounting takes off any, with a reason. The item is free when no block is left.
3. The entry says with `paymentBlock` that its open item starts blocked. The block belongs to
   the account that created the entry.
4. An instruction is a part of the open item with day, amount and key. There is one at most, never beside a block, and
   it goes when the item is cleared. An invoice whose payment is instructed is not reversed.
5. A block stops the instruction, not the booking of a payment that happened.
6. A payable from an entry that debits a payment account starts blocked by the module: it is mostly a refund, to be
   cleared with the credit it pays back.
7. `@unpaid` keeps its meaning and lists receivables only; `@unpaidPayables` lists the others.

## Alternatives considered

- **Payables as a type of their own:** clearing and reversing would exist twice.
- **One flag "blocked":** checking an invoice would take off the block the head of accounting set.
- **The block as a part of the entry too:** a finalized entry is frozen, so its part would stay for good and
  every such part needs rights to be placed and frozen with it.
- **No open item for a refund:** nothing could use up the credit it pays back, and an invoice booked in the same entry
  would be lost.
- **Rights instead of owners:** a right to delete blocks cannot tell whose block it is.

## Consequences

- Blocks are written only by the module, through its operations. An instruction may also be attached directly; the
  checks at the end of the order are the same.
- What was owed before is not made up: book it as an opening entry.
- A payment that leaves something open keeps its instruction until it is withdrawn.
- Since 0.13.0 a person withdraws an instruction only with a reason, which stays at the item: the bank may have the
  payment already.
- Turning `payables` on or off changes nothing for entries already finalized. An account is not switched between
  receivables and payables.
- A refund of a supplier whose bank account is not marked with `payment` starts unblocked, like something we owe.
- An agent a person invited counts as a module's account when it names who released a block.
