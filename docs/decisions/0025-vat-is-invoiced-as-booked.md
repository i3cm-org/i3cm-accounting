# 0025 — VAT is invoiced as booked, up to a cent per rate

- Status: accepted
- Date: 2026-12-25

## Context

VAT taken out of a price that includes it can differ by a cent from the VAT computed on the net:
15.00 at 19 % is 12.61 and 2.39, while 19 % of 12.61 is 2.40. `invoiceData` refused such entries.

## Decision

1. If the computed VAT does not add up to the open item, `invoiceData` takes the VAT as booked, if it
   is at most a cent from the computed VAT for every rate, and sends it in `totals.taxes`.
2. The booked VAT of a rate is the sum of the entry's credit lines on one account that is not a
   revenue account. With several rates, each needs an account of its own; if the accounts do not tell
   which rate they belong to, the answer stays `accounting.invoice_mismatch`.

## Alternatives considered

- **A rounding amount on the invoice (BT-114):** the customer would see 15.01 and a rounding line, and
  a cent more VAT would be shown than the price contains.

## Consequences

- Invoice, booking and price tag show the same amount.
- The templates module must accept `totals.taxes`; an earlier version may refuse such an invoice.
- The cent holds per rate, so VAT must be taken out once per rate from the sum of the prices. Taken out line
  by line it can be further apart, and the answer stays `accounting.invoice_mismatch`.
- Entries whose computed VAT adds up are answered as before, without `totals`.
