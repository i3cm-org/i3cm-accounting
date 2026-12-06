# 0011 — VAT category and rate are set on the revenue account

- Status: accepted
- Date: 2026-11-29

## Context

An invoice line needs a VAT category and rate. Journal lines carry only side, account and amount.

## Decision

1. VAT category, rate and exemption reason are attributes of the revenue account.
2. A different rate means a different revenue account.

## Alternatives considered

- **VAT on each journal line:** every clerk would decide VAT per booking.

## Consequences

- The chart of accounts carries the VAT decisions of the tenant in one place.
- Changing the rate of an account changes the invoice data of entries booked before (see
  [0006](0006-invoice-data-read-at-call-time.md)).
