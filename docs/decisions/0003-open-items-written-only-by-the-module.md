# 0003 — Open items are written only by the module

- Status: accepted
- Date: 2026-11-28

## Context

An open item says what a debtor still owes. If a user could create one or change its amount, the
receivables would no longer follow from the bookings.

## Decision

1. When an entry is finalized, the module creates one open item for each of its debit lines with an
   amount above zero on an account marked with `openItems`.
2. Open items are created and written only by the module's own account. No user profile may create
   or write them.
3. A check at the end of every order keeps each open item tied to its line, its debtor and its
   amounts, for every identity.
4. What an open item still claims changes only through clearings.

## Alternatives considered

- **Open items created by the clerk:** receivables could be invented or forgotten.

## Consequences

- Receivables always follow from finalized bookings.
- Entries finalized before an account was marked need a separate step (`backfillOpenItems`).
