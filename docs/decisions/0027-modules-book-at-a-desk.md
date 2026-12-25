# 0027 — Modules book at a desk of their own

- Status: accepted
- Date: 2026-12-25

## Context

Whoever issued an invoice in another module needed the rights of a bookkeeper, or that module gave its own
account wide rights on all entries. The entry then showed only the account, not the person.

## Decision

1. A module that books uses its own account as the `clerk` of a desk. The profile `accounting:booking`
   holds what it needs besides the desk.
2. An entry booked at such a desk names in `issuedBy` who caused it. The check runs when the entry is
   finalized. A desk belongs to a module if its clerk is a `base:AgentAccount` or a
   `base:DroneAccount`.
3. The head of accounting creates the desk. The other module does not do it itself.

## Alternatives considered

- **Right to book for the person who issues:** they could then book anything at that desk.
- **A mark on the desk set by the module:** the head of accounting may write desks and could change it; the
  kind of the account cannot be wrong.

## Consequences

- The module sees its own entries only, and every open item.
- `ledger` reads desks, rooms below `accounting` and carriers.
- An account named in `issuedBy` of a finalized entry cannot be deleted any more, nor the person it belongs to
  (`object.frozen`), as with debtors: deactivate the account instead.
- A desk whose clerk is a group is not checked, even if a module's account is in the group.
- The module cannot verify `issuedBy`; the kernel's versions show who started the order.
- An agent that a person invited has a `base:AgentAccount` too; at a desk of its own it names `issuedBy` as well.

Note (2026-12-25, version 0.10.0): since kernel 0.13.0-alpha.3 an account named in `issuedBy` can be deleted; the
finalized entry still shows it as it was.
