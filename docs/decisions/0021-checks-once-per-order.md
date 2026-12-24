# 0021 — The end state of an order is checked once per type

- Status: accepted
- Date: 2026-12-24

## Context

Kernel 0.13 calls hooks of phase `transaction` once per order with the list of the changed objects and
counts a change of a part as a change of its whole. Phase `commit`, one call per object and event, is
deprecated.

## Decision

1. `checkEntry`, `checkClearing` and `checkItem` run in phase `transaction`. Changes of lines reach
   their entry as `part`; lines have no hooks of their own.
2. The checks read as the account `ledger`, not as the caller. What it cannot read is refused, not
   left out.
3. Moving an entry between fiscal years or giving it another debtor is a link, which the list does
   not tell apart from links other objects hold. A `before` hook on the ends `fiscalYear` and `debtor`
   keeps closed years closed.
4. Closed years and accounts with open items are found with one query per call: reading a year or an
   account as a whole also checks up to 100 objects linked to it.

## Consequences

- Deleting a line of a draft in a closed year is refused, as every other change of it.
- Entries outside the rooms of the module, or hidden ones, can no longer be created or changed.
- The module needs kernel 0.13.
