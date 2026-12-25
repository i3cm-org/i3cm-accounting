# 0029 — Payments are booked up to a day

- Status: accepted
- Date: 2026-12-25

## Context

A reminder for an invoice that was paid but not booked yet annoys the customer. Whoever writes reminders must know
how recent the payments in the books are.

## Decision

1. Accounts where payments are booked are marked with `payment`. `PaymentsBooked`, attached to such an account,
   holds the day.
2. One click sets today at all payment accounts in use. A module that fetches bank statements can set the
   day of its own account; its profile declares `create` and `write` on `PaymentsBooked`.
3. The answer is one day: the oldest of all payment accounts in use, or none if one of them has no day.
4. How old the day may be is up to the module that asks.

## Alternatives considered

- **The day of the last payment booked:** a week without payments would look like a week without booking.
- **One day per tenant:** with several bank accounts it would hide the one nobody looked at.

## Consequences

- The click is made during the day, so payments that arrive later on that day may be missing.
- Until the head of accounting marks the payment accounts and somebody clicks, there is no day.
- A new payment account takes the day away until its payments are confirmed.
- Who confirmed is in the versions of the account.
