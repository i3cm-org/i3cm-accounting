# 0026 — An entry can wait for its invoice

- Status: accepted
- Date: 2026-12-25

## Context

Modules prepare entries as drafts, for example a yearly fee, that need an invoice with a number before
they are booked. Any draft could be finalized directly, and the invoice was then missing.

## Decision

1. `JournalEntry.invoiceState` says `pending` while the entry waits for its invoice and `issued` once
   the invoice is out. Empty means the entry needs none.
2. An entry that is `pending` at the end of an order cannot be finalized (`accounting.invoice_pending`).
   The invoicing module sets number, dates and `issued` and finalizes in one order.
3. Whoever may change the draft may remove the value and book without an invoice.

## Alternatives considered

- **A third value of `status`:** every check and view that knows `draft` and `finalized` would have to
  learn it, although such an entry is a draft in every respect.
- **A type attached by the invoicing module:** accounting could not check a type it does not know.

## Consequences

- Existing entries have no value and behave as before.
- Whoever issues needs write on the draft. A module that books at a desk of its own reaches only the drafts there
  ([0027](0027-modules-book-at-a-desk.md)): it issues what it prepared itself. To issue drafts another module or a
  clerk prepared, it needs rights at their desks as well, or prepares the entries itself from their data.
- The value is frozen with the entry. The module does not check that an `issued` entry has an invoice.
