# 0012 — Invoice data covers invoices only and is checked before it is answered

- Status: accepted
- Date: 2026-11-29

## Context

A document made from wrong data is worse than no document. The templates module checks its own
form; accounting knows whether the bookings add up.

## Decision

1. `invoiceData` answers invoices (type 380) only; credit notes are not invoiced.
2. Before it answers, it computes net amounts and VAT per category and rate and compares them with
   the open item; a mismatch is refused.
3. It checks the rules of EN 16931 that depend on its own data (issuer and debtor identifiers per
   category, exemption reasons, category `O` standing alone) and refuses with an error that names
   the rule.

## Consequences

- Errors are found in accounting, where they can be fixed, not in the finished document.
- Credit notes need a later decision.
