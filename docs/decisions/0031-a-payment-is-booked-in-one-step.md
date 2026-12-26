# 0031 — A payment is booked in one step

- Status: accepted
- Date: 2026-12-25

## Context

Booking a payment took an entry by hand and one clearing per open item. A step forgotten left invoices open that
were paid, and a payment sent twice was booked twice.

## Decision

1. `bookPayment` creates the entry, finalizes it and clears the items in one order, for money received and made.
2. A cash discount has lines of its own and clearings of the kind `discount`. Its share of VAT follows from what the entry
   of the invoice booked on the VAT accounts the caller names.
3. An instruction carries the discount taken with it. Booking the payment takes it over, whenever the bank books, so
   a discount taken in time is not lost and a part payment is not mistaken for one.
4. A payment may carry a key, unique per payment account. Booked again, the answer names the payment booked before.
5. At most 30 clearings per payment: 30 items, or 15 with a discount each (40 before 0.13.0).
6. An invoice paid with a discount is reversed only after its payment.

## Alternatives considered

- **One line for payment and discount:** after a reversal nobody could tell the two apart.
- **VAT from the rates of the lines:** entries of suppliers need not carry rates, and the module does not know which
  accounts hold VAT.
- **Booking the discount back when the invoice is reversed:** the reversal would no longer mirror its entry.
- **Trying to book and looking for the payment after a refusal:** nothing can be read any more in an order that failed.

## Consequences

- The caller names the accounts for discounts and VAT; the module has no defaults for them.
- Reversing a payment of 30 clearings takes most of the time the kernel allows.
- A direct order can do the same; the hooks check both alike.
