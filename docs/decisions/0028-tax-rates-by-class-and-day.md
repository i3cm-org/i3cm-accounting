# 0028 — Tax rates by class and day

- Status: accepted
- Date: 2026-12-25

## Context

The VAT rate stood only on the revenue account. An item in a catalog has a tax class, not a rate, and the rate of a
class changes by law from one day to the next. Entries already booked must keep theirs.

## Decision

1. `TaxRate` holds rate and VAT category per tax class from a day on. The day of the supply decides.
2. From its first day on a row stays as it is. A wrong one is replaced by a new row that names it and says why.
   Such a row is fixed at once, so a replaced row cannot come back unnoticed.
3. A journal line can carry category, rate and exemption reason. They hold before those of the revenue account.
4. The module brings no rates. Which hold is the tenant's decision.

## Alternatives considered

- **One revenue account per rate, as before:** still possible, and used when a line says nothing. It cannot
  answer which rate an item has on a day.
- **Changing a row and keeping its versions:** the answer for a past day would change without a trace in the data.

## Consequences

- Existing accounts and entries behave as before.
- The accounts for VAT and input tax per class are not part of this step; they follow with incoming invoices.
- The module does not list the entries booked with a rate that was replaced; they show it on their lines.
- A new row may start in the past, for the first setup or a change of law entered late. From then on it answers for
  the days since its start, also without a `correction`; who created it and when stays visible.
- Rows created at the same moment for the same day are not prevented; `taxRate` then refuses to answer until one
  is replaced.
