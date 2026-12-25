# 0023 — `clear` reads as the module

- Status: accepted
- Date: 2026-12-25

## Context

`clear` read everything with the caller's rights. A clerk reads entries and lines only at their own
desk, so a clerk could not settle an open item whose invoice was booked anywhere else, for example by
a fee run or at another desk, although they may read every open item and create clearings.

## Decision

1. The caller must read the open item and the credit line; otherwise the operation refuses before it
   reads anything else.
2. The rest of the check (the line and entry behind the open item, the entry of the credit line, the
   other clearings) reads as the module's account `ledger`, which grants nothing.
3. The clearing is created with the caller's rights, so `create` on `accounting:Clearing` still
   decides who may clear.

## Alternatives considered

- **Give clerks read on all entries:** far more than settling a payment needs.
- **Create the clearing as `ledger` too:** anyone who may call the operation could then clear.

## Consequences

- Clerks settle open items with payments of their own desk, wherever the invoice was booked.
- The caller must read the open item and the line themselves, not only a part another module attached
  to the same object.
- An error can tell a caller that the line behind an open item they read lies on another account, or
  that the entry of the credit line is not finalized. It never carries data of the entry behind the
  item.
- A caller who reads the line but no clearings can learn how much of the line is used, from the
  default amount and from `accounting.line_exhausted`.
- The number of clearings at an item, used for local names, no longer depends on what the caller reads.
