# Architecture decisions

Decisions that shape the accounting module, in the format of MADR (Markdown Architectural Decision
Records). A record is never rewritten in substance: a later decision supersedes it and the old record
points to its successor. New records start from [the template](0000-template.md).

| Record | Decision | Status |
|---|---|---|
| [0001](0001-finalized-entries-never-change.md) | Finalized entries never change; corrections are reversing entries | accepted |
| [0002](0002-exact-decimal-amounts.md) | Amounts are summed exactly, per currency | accepted |
| [0003](0003-open-items-written-only-by-the-module.md) | Open items are written only by the module | accepted |
| [0004](0004-clearings-are-never-changed.md) | Clearings are never changed; a negative clearing reverses one | accepted |
| [0005](0005-advisor-access-through-mandates.md) | A tax advisor reads through mandates of fiscal years | accepted |
| [0006](0006-invoice-data-read-at-call-time.md) | Invoice data is read at the time of the call | accepted |
| [0007](0007-no-default-vat-category.md) | The module recommends no VAT category | accepted |
| [0008](0008-rooms-for-desks-and-years.md) | Rooms for desks and fiscal years (kernel 0.12) | accepted |
| [0009](0009-freeze-finalized-entries.md) | Finalized entries are frozen by the kernel (kernel 0.12) | accepted |
| [0010](0010-debtor-is-a-part-of-the-person.md) | A debtor is a part of the person | accepted; extended by 0022 |
| [0011](0011-vat-on-the-revenue-account.md) | VAT category and rate are set on the revenue account | accepted |
| [0012](0012-invoice-data-for-invoices-only.md) | Invoice data covers invoices only and is checked before it is answered | accepted |
| [0013](0013-closed-year-takes-no-entries.md) | A closed fiscal year takes no entries, drafts included | accepted |
| [0014](0014-one-issuer-per-tenant.md) | One issuer per tenant | accepted; the kernel 0.12 form is built |
| [0015](0015-advisor-rights-at-year-rooms.md) | Tax advisors get rights at the rooms of fiscal years (kernel 0.12) | accepted |
| [0016](0016-profiles-without-conditions-before-rooms.md) | Profiles without conditions before the rooms exist (kernel 0.12) | accepted; points 1–2 superseded by 0008 and 0015, point 3 by 0009 |
| [0017](0017-administration-pages-and-icons.md) | Administration pages, icons and colours (kernel 0.12) | accepted |
| [0018](0018-two-accounts-one-that-grants.md) | Two accounts of the module: one that grants, one that does not | accepted |
| [0019](0019-types-bring-a-default-view.md) | Types bring a default view with their icon | accepted |
| [0020](0020-the-module-guards-deletion.md) | The module guards the books against deletion | accepted |
| [0021](0021-checks-once-per-order.md) | The end state of an order is checked once per type | accepted |
| [0022](0022-a-company-can-be-a-debtor.md) | A company can be a debtor | accepted |
| [0023](0023-clear-reads-as-the-module.md) | `clear` reads as the module | accepted |
| [0024](0024-a-reversing-entry-names-what-it-reverses.md) | A reversing entry names the entry it reverses | accepted |
| [0025](0025-vat-is-invoiced-as-booked.md) | VAT is invoiced as booked, up to a cent per rate | accepted |
| [0026](0026-an-entry-can-wait-for-its-invoice.md) | An entry can wait for its invoice | accepted |
| [0027](0027-modules-book-at-a-desk.md) | Modules book at a desk of their own | accepted |
| [0028](0028-tax-rates-by-class-and-day.md) | Tax rates by class and day | accepted |
| [0029](0029-payments-booked-up-to-a-day.md) | Payments are booked up to a day | accepted |
| [0030](0030-what-we-owe-is-an-open-item.md) | What we owe is an open item, with blocks and instructions | accepted |
| [0031](0031-a-payment-is-booked-in-one-step.md) | A payment is booked in one step | accepted |
