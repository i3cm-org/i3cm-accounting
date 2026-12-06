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
| [0008](0008-rooms-for-desks-and-years.md) | Rooms for desks and fiscal years (kernel 0.12) | proposed |
| [0009](0009-freeze-finalized-entries.md) | Finalized entries are frozen by the kernel (kernel 0.12) | proposed |
