# 0002 — Amounts are summed exactly, per currency

- Status: accepted
- Date: 2026-11-27

## Context

Money amounts arrive as decimal strings. Floating point arithmetic loses cents in sums, and an entry
may carry lines in more than one currency.

## Decision

1. Amounts are parsed into fixed-point integers (12 decimal places) and summed exactly; floating
   point is never used.
2. Balances are kept per currency; an entry balances when debit equals credit in every currency.
3. Values that are not plain decimal numbers, or that have too many digits, are refused with an
   error that says why.
4. Where the module computes VAT, it rounds once, from the exact product to whole cents, half away
   from zero.

## Alternatives considered

- **Floating point:** wrong sums for ordinary amounts.
- **Whole cents only:** some prices and rates need more places than two.

## Consequences

- Balance checks are exact.
- Very large amounts are refused rather than rounded.
