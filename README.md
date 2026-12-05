# i3cm-accounting

**i3cm brings agentic work to systems of record.** AI agents are fast, flexible and productive.
Business software has to be traceable, true to its data and reliable. i3cm joins the two. Every
change is a transaction and creates a new version, nothing is overwritten, and every state can
be traced and restored. That makes it safe to let agents work directly on the data a business
depends on. The same base scales from one person's knowledge store to replacing an ERP.

**Agents work the way they already do.** Today's agents are at home with Unix tools and file
systems: `ls`, `cat`, `grep`, `find`, editors and pipes. i3cm meets them there instead of
inventing a protocol of their own. The data appears as a file system, and Unix tools read and
write it, with the same rights and the same versioning as the API. Agents need no adapter and no
training on a new interface, so they work at full speed; our current tests confirm this.

**From notes to an application — if you want one.** Agents like to work in plain Markdown files:
notes, decisions, task lists. In i3cm such a working folder is data from the first line — every
file is an object with a type and a history — and it can stay that way: flexible, changed by
agents and people as the work requires. When a way of working has proven itself, it can be
turned into an application with rights, checks and a user interface, while the files remain the
same objects. An existing wiki is brought in with one tool, and a mere pile of documents is
first turned into such a wiki the way agents already do well.

**Quickstart.** One command starts i3cm on your machine: `podman run --rm -it -v $XDG_RUNTIME_DIR/podman/podman.sock:/run/podman.sock ghcr.io/i3cm-org/i3cm-start:<version> up single`. Details, Docker, macOS and Windows, and the start prompts for agents are in [i3cm-start](https://github.com/i3cm-org/i3cm-start) ([start prompts](https://github.com/i3cm-org/i3cm-start/tree/main/prompts)).

**Under heavy development.** i3cm is young and moves fast. Interfaces, data formats and module
contracts are not stable yet, and by design they will change until 1.0. Pin exact versions and
expect breaking changes.

**Built with agentic software engineering.** Agents write most of the code, tests and
documentation. People set the direction, make the decisions and are responsible for the result.
Agents built on other models than the one that wrote a change review it, and every design
decision is recorded.

**Free as a base, open for business.** We believe that base software like this should be free:
it opens up many possibilities and leaves users in control of their own systems. That is why
i3cm is open source under Apache-2.0. We invite everyone to contribute general-purpose modules
as open source too, and we also want specialised software on top of i3cm to be offered under
commercial licenses. Apache-2.0 allows both, and its explicit patent grant protects everyone who
uses or contributes to i3cm.

**Contributions welcome.** Ideas, questions, bug reports and code are all welcome. Topics where
help is especially wanted are collected in the
[Discussions](https://github.com/i3cm-org/i3cm-base/discussions). The
[documentation](https://github.com/i3cm-org/i3cm-base/tree/main/docs) explains the concepts.

**This repository** is the `accounting` module of [i3cm](https://github.com/i3cm-org/i3cm-base).
Modules bring the business functions, such as tasks, documents and mail. The kernel provides
objects, versions, rights and the interfaces for people and agents.

## About this module

The accounting module of i3cm, namespace `accounting:`. Package version 0.3.0. It
provides double-entry bookkeeping: a chart of accounts, fiscal years, and journal entries with
their debit and credit lines. An entry is a draft until it is finalized; a draft may be
unbalanced, a finalized entry must balance debit and credit in every currency and is
never changed again. A tax advisor reads only the fiscal years covered by their
mandate.

Receivables are kept as open items: a finalized debit line on an account marked for it
becomes an open item, and clearings settle it with credit lines. With an issuer and a
debtor, the operation `invoiceData` answers the data of an invoice for an open item, in
the form the templates module (`tpl`) needs for an e-invoice.

This repository holds the declarative part of the module (types, views, texts) and its
code (`ops/`, a WebAssembly component).

## Dependencies

Requires `base`. The advisor of a mandate is a `base:Carrier`; a debtor is a part of a
`base:Person`.

The templates module (`tpl`) is not required. It is only needed to make documents from
the answer of `invoiceData` (see [Invoice data](#invoice-data)).

## Types

The objects live in the room `accounting`, except debtors: a debtor is a part of a
person and lives where the person lives.

| Type | Attributes | References (opposite end) |
|---|---|---|
| `accounting:Account` | `number` (string, unique, indexed), `name` (string, indexed), `kind` (`asset`, `liability`, `equity`, `expense`, `revenue`; indexed), `active` (boolean, indexed), `openItems?` (boolean), `vatCategory?` (`S`, `Z`, `E`, `AE`, `G`, `O`), `vatRate?` (Decimal<5,2>, percent), `exemptionReason?` (string) | — |
| `accounting:FiscalYear` | `year` (Int, unique, indexed), `startDate` (LocalDate), `endDate` (LocalDate), `status` (`open`, `closed`; indexed) | — |
| `accounting:JournalEntry` | `documentDate` (LocalDate, indexed), `postingDate` (LocalDate, indexed), `documentNumber` (string, indexed), `text?` (string), `status` (`draft`, `finalized`; indexed), `dueDate?` (LocalDate, indexed), `serviceStart?` (LocalDate), `serviceEnd?` (LocalDate) | `fiscalYear` → `FiscalYear` (`entries`), `debtor?` → `Debtor` (`entries`) |
| `accounting:JournalLine` | `side` (`debit`, `credit`), `amount` (Money) | `entry` → `JournalEntry` (`lines`, 1..n), `account` → `Account` (`lines`) |
| `accounting:Mandate` | `startDate` (LocalDate, indexed), `endDate?` (LocalDate, indexed) | `advisor` → `base:Carrier` (`mandates`), `fiscalYears` → `FiscalYear[]` (`mandates`) |
| `accounting:Debtor` | `number?` (string, indexed), `name?` (string), `street?`, `postcode?`, `city?` (string), `country` (string), `email?` (email), `vatId?` (string) | — |
| `accounting:Issuer` | `name` (string), `street?`, `postcode?`, `city?` (string), `country` (string), `vatId?`, `taxNumber?`, `registration?`, `sellerId?` (string), `email?` (email), `contactName?`, `contactPhone?` (string), `contactEmail?` (email), `iban?` (IBAN), `bic?`, `accountName?`, `paymentTerms?` (string) | — |
| `accounting:OpenItem` | `dueDate` (LocalDate, indexed), `amount` (Money), `openAmount` (Money), `status` (`open`, `partial`, `cleared`; indexed) | `line` → `JournalLine` (`openItem`, 0..1), `debtor?` → `Debtor` (`openItems`) |
| `accounting:Clearing` | `amount` (Money), `date?` (LocalDate, indexed) | `item` → `OpenItem` (`clearings`), `by` → `JournalLine` (`clearings`) |

- `JournalEntry` has content: the receipt.
- A `JournalLine` is a part of its entry and is read and written with the rights on
  that entry.
- The dates of a `Mandate` document its period; they do not end access by themselves.
  A mandate ends by unlinking its fiscal years or deleting it.

- On an `Account`, `openItems` marks an account whose debit lines become open items
  when their entry is finalized (receivables). `vatCategory`, `vatRate` and
  `exemptionReason` describe the revenue booked on a revenue account for invoices: the
  VAT category as in EN 16931, the rate in percent, and why the revenue carries no VAT
  (for `E`, `AE`, `G` and `O`). Which category applies to which revenue is the tenant's
  decision.
- On a `JournalEntry`, `dueDate` says when its open items are due (the document date if
  empty), `serviceStart` and `serviceEnd` give the period of the service invoiced, and
  `debtor` says whom the entry invoices; its open items name the same debtor.
- A `Debtor` holds the billing data of a person who receives invoices. It requires
  `base:Person` and is a part of the person object itself, so the debtor is the person.
  `number` is the debtor's number at the issuer, e.g. a customer or member number;
  `name` is the name on invoices, if it is not the person's first and last name (e.g. a
  household or a firm); `country` is an ISO 3166 code of two capital letters.
- The `Issuer` is who issues the invoices: one per tenant (hook `checkIssuer`, see
  [Invoice data](#invoice-data)). `registration` is an entry
  in a register, `sellerId` a legal registration identifier of the seller; `iban`, `bic`
  and `accountName` name the account to pay to.
- An `OpenItem` is what a debit line on an account with open items still claims:
  `amount` is the amount of the line, `openAmount` what is left after its clearings.
  Only the module writes open items.
- A `Clearing` settles an open item (`item`), wholly or in part, with a credit line
  (`by`), e.g. a payment or a credit.

Named filters: `@draft` (`status = 'draft'`) and `@finalized` (`status = 'finalized'`),
both on `JournalEntry`, and `@unpaid` (`status != 'cleared'`) on `OpenItem`.

## Profiles

- `accounting:reader` reads the chart of accounts, the fiscal years and the issuer.
- `accounting:clerk` (includes `reader`) creates journal entries, and reads, writes and
  deletes the entries the account created (`_createdBy = %me`). It creates and deletes
  lines; lines are read and written with the rights on their entry, so a clerk reaches
  only the lines of their own entries. A clerk reads open items and clearings and
  creates clearings. A clerk also reads debtors (`accounting:Debtor` in the root room).
  Two blocks
  apply to every holder: no write, delete or remove on a finalized entry
  (`@finalized`), nor on a line of a finalized entry (`entry.status = 'finalized'`).
- `accounting:chief` (includes `clerk`), the head of accounting: reads, writes, creates,
  deletes, places and removes accounts, fiscal years, mandates, the issuer, and all
  journal entries and lines. The blocks of `clerk` apply here too, so a chief changes drafts only.
  Mandates are administered with this profile; tax advisors do not get it. To link the
  advisor of a mandate, the profile also reads carriers (`base:Carrier` in the root room).
  The head of accounting keeps the debtors: the profile reads, creates and writes
  `accounting:Debtor` in the root room.
- `accounting:advisor`, a tax advisor: reads the chart of accounts, the mandates whose
  advisor the account is (`advisor = %me`), the fiscal years of those mandates
  (`mandates.advisor = %me`), and the finalized entries of those fiscal years
  (`fiscalYear.mandates.advisor = %me and @finalized`) with their lines.
- `accounting:keeper` is only for the module's own account. It reads accounts, journal
  entries, lines, clearings and the issuer, reads, creates and writes open items, and
  reads debtors (`accounting:Debtor` in the root room).

The module has one account of its own, `system`, with the profile `accounting:keeper`.
The hooks `openItems`, `syncItem`, `checkClearing`, `checkItem` and `checkIssuer` read
as this account, so their checks do not depend on what the caller can read; `openItems`
and `syncItem` also write open items as it, and so does the operation
`backfillOpenItems`. No other profile of the module may create or write open items.

These five hooks are not operations for callers: called directly, without the kernel's
`phase`, they refuse with `accounting.hook_only` (400).

## Operations and hooks

### Finalizing

`POST /v1/modules/accounting/ops/finalize` with `{ "id": "<journal entry>" }`, or the
button "Finalize" on a draft, sets the entry's status to `finalized` and answers
`{ "id", "status": "finalized" }`. The caller needs write on the entry: clerks finalize
the entries they created, the head of accounting any draft. The order fails if the entry
was changed after the operation read it.

| Error | Status | When |
|---|---|---|
| `accounting.missing_id` | 400 | no `id` given |
| `accounting.not_an_entry` | 404 | the object is not a journal entry |
| `accounting.already_finalized` | 409 | the entry is already finalized |
| `accounting.not_allowed` | 422 | the caller may not write the entry |

The checks at the end of the order (below) apply as well, so finalizing an unbalanced
entry fails with `accounting.unbalanced`.

### Finalized entries stay unchanged

From finalizing on nobody changes the entry or its lines: the profiles block it for
their holders, and hooks refuse it for every identity, administrators included, with
`accounting.finalized` (409). Corrections are made by a reversing entry.

- `guardFinalized` runs before `update`, `delete` and new content of an entry, and
  before `update` and `delete` of a line. It refuses when the entry concerned is
  finalized before the change.
- `guardLink` runs before a link at the ends `entry` or `account` of a line, or at the
  ends `debtor` or `fiscalYear` of an entry, is made or ended. It refuses when a
  finalized entry is involved: no line is added to or taken from a finalized entry, the
  account of its lines stays, and the entry keeps its debtor and its fiscal year.

An entry the caller cannot read is left to the rights check.

### Checks at the end of an order

`checkEntry` runs once at the end of an order (phase `commit`) for every entry that was
created or updated, whose lines were created or updated, or to which a line was linked
or from which one was unlinked. It checks the end state:

| Error | Status | When |
|---|---|---|
| `accounting.year_closed` | 409 | the entry's fiscal year is `closed`; this holds for drafts too |
| `accounting.unbalanced` | 422 | a finalized entry has fewer than two lines, or debit and credit differ in a currency; `params.difference` gives debit minus credit per currency |
| `accounting.bad_line` | 422 | a line of a finalized entry has no side (`debit` or `credit`), no amount or no currency, or its amount is not a plain decimal number (e.g. `abc`, `1e3`), has more than 12 decimal places or more than 24 integer digits; `params.reason` says which |

Drafts are not checked for balance. Amounts are summed exactly as decimal numbers
(12 decimal places), never as floating point, and separately per currency.

### Open items

`openItems` runs when an entry enters the filter `@finalized`, that is, when it is
finalized. For every debit line of the entry with an amount above zero, on an account
with `openItems` set, that has no open item yet, it creates one open item in the room
of the entry, as the module's account:

- `amount` and `openAmount` are the amount of the line, `status` is `open`;
- `dueDate` is the entry's `dueDate`, or its document date if the due date is empty;
- `line` points to the debit line, `debtor` to the debtor of the entry, if it has one.

Credit lines, debit lines of zero or less, lines on other accounts and drafts make no
open items.

An open item keeps its line, its debtor and its amounts. `checkItem` runs at the end
of an order (phase `commit`) for every open item that was created or updated, or linked
or unlinked at `line` or `debtor`. It checks the end state: the item has a line, the
line belongs to a finalized entry, the debtor of the item is the debtor of that entry
(or both have none), `amount` is the amount of the line, `openAmount` is what the
item's clearings leave (both with value and currency), and `status` matches them.
Otherwise it refuses with `accounting.item_fixed` (409), for every identity, a tenant
administrator included. The debtor is corrected before the entry is finalized; what an
item still claims changes only through clearings.

`POST /v1/modules/accounting/ops/backfillOpenItems` with `{ "after"?, "limit"? }` makes
the missing open items of entries that were finalized before, e.g. before the account
was marked with `openItems`. It goes through the finalized entries, at most `limit` per
call (default 100, at least 1, at most 500), and creates for each the open items it
lacks, by the rules above. The answer is `{ "created", "entries", "next" }`: the number
of open items created, the number of entries looked at, and the value to pass as
`after` in the next call (`null` at the end). The caller must be allowed to write an
account with `openItems` set, as the head of accounting is; otherwise the answer is
`accounting.not_allowed` (422). If the caller reads no such account, nothing is done
and the answer is `{ "created": 0, "entries": 0, "next": null }`.

### Clearing

`POST /v1/modules/accounting/ops/clear` with
`{ "item": "<open item>", "line": "<credit line>", "amount"?, "date"? }` settles an open
item with a credit line. It creates one `Clearing` in the room of the open item, linked
to the item (`item`) and the line (`by`), with the caller's rights, and answers
`{ "clearing", "item", "amount" }`.

- `amount` is a decimal number in the currency of the open item. Without it the
  clearing takes the smaller of what the item still claims and what the line has left:
  its amount minus the clearings it already carries.
- A positive amount settles at most what is open. A negative amount reverses earlier
  clearings, at most what was cleared, and at most what this line cleared on this open
  item: the clearings between one open item and one line never sum below zero.
- If the amount of the open item is in whole cents, the amount of the clearing is too.
  This holds for clearings made any other way as well.
- A credit line clears at most its amount, over all its clearings. One payment is
  split over several open items with several clearings.
- An amount of zero is refused, also when nothing is given and the item or the line
  has nothing left.
- `date` (optional) becomes the `date` of the clearing.

The line must fit the open item: a credit line, on the account of the item's debit
line, of a finalized entry, in the currency of the item. The operation reads with the
caller's rights, so the caller needs read on the open item and its line, and on the
credit line and its entry.

Clearings are never changed. `guardClearing` runs before `update` and `delete` of a
clearing and before a link at its ends `item` or `by` is ended, and refuses it for every
identity, administrators included, with `accounting.clearing_fixed` (409). A wrong
clearing is taken back by another one with the negative amount on the same open item
and line.

Two more hooks keep open items and lines right, also for a clearing created without
the operation:

- `checkClearing` runs at the end of an order (phase `commit`) for every clearing
  created. It checks the end state, reading as the module's account: it refuses a
  clearing without an open item or a line, one whose line does not fit as described
  above, one that brings the clearings of its line above the amount of the line or
  below zero, one that brings the clearings between its open item and its line
  below zero, and one with fractions of a cent on an open item in whole cents.
- `syncItem` runs after a clearing is linked to its open item (end `item`). It sums the
  clearings of the item, reading as the module's account, and sets `openAmount` (amount minus
  clearings) and `status`: `open` if nothing is cleared, `cleared` if nothing is left,
  otherwise `partial`. It refuses clearings that exceed the amount of the item or
  reverse more than was cleared, and a clearing in another currency.

| Error | Status | When |
|---|---|---|
| `accounting.missing_id` | 400 | `item` or `line` is not given |
| `accounting.not_an_item` | 404 | `item` is not an open item, or cannot be read |
| `accounting.not_readable` | 404 | the line of the open item, the credit line, its entry or a clearing cannot be read; `params.part` says which |
| `accounting.overcleared` | 409 | the clearings exceed what the open item claims, or reverse more than was cleared, on the open item as a whole or between the open item and the line |
| `accounting.line_exhausted` | 409 | the clearings of the credit line exceed its amount, or reverse more than the line cleared; `params` give the line's `amount` and what is `cleared` |
| `accounting.clearing_fixed` | 409 | a clearing is updated or deleted, or unlinked from its open item or its line |
| `accounting.bad_clearing` | 422 | the clearing has no open item or no line; the line is not a journal line, is not a credit line, lies on another account, belongs to an entry that is not finalized, or is in another currency; an amount is not a valid decimal number; the amount is zero, or the item or the line has nothing left; the amount has more decimal places than an open item in whole cents; `description` says which |
| `accounting.too_large` | 422 | the sum of the clearings is too large to compute |

### Invoice data

`POST /v1/modules/accounting/ops/invoiceData` with `{ "id": "<open item>" }` answers
the data of an invoice for an open item. `id` may also name a journal entry that has
exactly one open item. The operation only reads, with the caller's rights: the caller
needs read on the open item, its line and entry, the accounts of the entry's credit
lines, the issuer and the debtor.

The answer has the fixed invoice form of the templates module (`tpl`): `invoice`,
`seller`, `buyer`, `lines` and, if the issuer has an IBAN, `payment`. In addition it
carries `accounting`, which `tpl` leaves alone. Example:

```json
{ "invoice": { "number": "R-1", "date": "2026-11-29", "currency": "EUR", "type": "380",
               "dueDate": "2026-12-13", "paymentTerms": "Within 14 days" },
  "seller": { "name": "Agathe e.V.", "street": "Main St 1", "postcode": "12345",
              "city": "Springfield", "country": "DE", "taxNumber": "12/345/67890",
              "registration": "VR 1234", "contact": { "name": "Treasurer" } },
  "buyer": { "name": "Erika Example", "street": "Side St 2", "postcode": "12345",
             "city": "Springfield", "country": "DE", "number": "M-001" },
  "payment": { "means": "58", "iban": "DE52 0000 0000 0012 3456 78", "bic": "EXMPDEXX" },
  "lines": [ { "id": "1", "name": "Workshop", "description": "Revenue 19 %", "quantity": "1",
               "unit": "C62", "unitPrice": "100.00", "vatCategory": "S", "vatRate": "19.00" } ],
  "accounting": { "openItem": "<open item>",
                  "openAmount": { "amount": "119.00", "currency": "EUR" }, "status": "open" } }
```

| Field | Filled from |
|---|---|
| `invoice.number` | `documentNumber` of the entry |
| `invoice.date` | `documentDate` of the entry |
| `invoice.currency` | currency of the open item's `amount` |
| `invoice.type` | always `380` (invoice) |
| `invoice.dueDate` | `dueDate` of the open item |
| `invoice.paymentTerms` | `paymentTerms` of the issuer, if set |
| `invoice.period` | `{ "start", "end" }` from `serviceStart` and `serviceEnd` of the entry, if both are set |
| `invoice.exemptionReasons` | per VAT category `E`, `AE`, `G`, `O` among the lines: the `exemptionReason` of the revenue accounts of that category, different reasons joined by `; ` |
| `seller` | the issuer: `name`, `street`, `postcode`, `city`, `country`, `vatId`, `taxNumber`, `registration`, `email` under the same names, `sellerId` as `id` |
| `seller.contact` | `contactName`, `contactPhone`, `contactEmail` of the issuer as `name`, `phone`, `email`, if one of them is set |
| `buyer.name` | `name` of the debtor; if it has none, `firstName` and `lastName` of the debtor's person (`base:Person`), joined by a space |
| `buyer` (other fields) | the debtor: `street`, `postcode`, `city`, `country`, `vatId`, `number`, `email` |
| `payment` | only if the issuer has an `iban`: `means` `58`, `iban`, and `bic`, `accountName` if set |
| `lines` | one per credit line of the entry on an account of the kind `revenue`, in the order of the entry's lines; other lines (the receivable, VAT accounts) are left out |
| `lines[].id` | the position, from `1` |
| `lines[].name` | `text` of the entry, or the name of the revenue account if the entry has no text |
| `lines[].description` | name of the revenue account |
| `lines[].quantity`, `lines[].unit` | always `1` and `C62` (one) |
| `lines[].unitPrice` | amount of the credit line, the net amount; it must be above zero |
| `lines[].vatCategory`, `lines[].vatRate` | `vatCategory` and `vatRate` of the revenue account; the rate is `0.00` for every category but `S` |
| `accounting` | `openItem` (the ID), `openAmount` and `status` of the open item |

The debtor is the debtor of the open item, or else of the entry. Fields of the issuer and the
debtor that are empty or blank are left out. Amounts and rates are sent as text, e.g. `"100.00"`. The
answer holds no totals: `tpl` computes the line totals, the VAT and the totals itself.

Before it answers, the operation computes the total the same way and compares it with
the receivable: the amounts of the revenue lines are rounded to cents and summed per
VAT category and rate; the VAT of each sum is computed from the rate and rounded once
to cents, half away from zero; the sums plus their VAT must equal the `amount` of the
open item. The VAT lines of the entry are not read. So the receivable must be booked as
net plus VAT, and the entry's revenue lines belong to this one open item. Otherwise the
answer is `accounting.invoice_mismatch`; `params` give `amount` and `computed`.

| Error | Status | When |
|---|---|---|
| `accounting.missing_id` | 400 | no `id` given |
| `accounting.not_an_item` | 404 | the object is neither an open item nor a journal entry, or the entry does not have exactly one open item (`params.openItems` lists them) |
| `accounting.not_readable` | 404 | the caller cannot read the open item, its line, the entry, an account of a credit line or the debtor, or the debtor has no `name` and the person's first and last name cannot be read or are empty (`name of the debtor`); `params.part` says which |
| `accounting.bad_line` | 422 | the open item or a revenue line has no valid amount, or a revenue line is zero or negative (credit notes are not invoiced) or has more than 6 decimal places |
| `accounting.no_document_number` | 422 | the entry has no document number, or it spans several lines |
| `accounting.no_debtor` | 422 | neither the open item nor the entry has a debtor |
| `accounting.no_issuer` | 422 | there is no issuer, or the caller cannot read it: the issuer is searched among the objects the caller can read |
| `accounting.issuer_ambiguous` | 422 | the caller can read more than one issuer |
| `accounting.no_lines` | 422 | the entry has no credit line on a revenue account |
| `accounting.mixed_currencies` | 422 | a revenue line is in another currency than the open item |
| `accounting.no_vat_category` | 422 | a revenue account has no `vatCategory`, has category `S` without `vatRate`, or its `vatRate` is not a valid number |
| `accounting.bad_vat_rate` | 422 | the `vatRate` of a revenue account does not fit its category: `S` needs a rate above 0 and at most 100, every other category the rate 0 (or none) |
| `accounting.no_exemption_reason` | 422 | a revenue account of category `E`, `AE`, `G` or `O` has no `exemptionReason` |
| `accounting.mixed_categories` | 422 | category `O` together with another category in one entry |
| `accounting.invoice_mismatch` | 422 | net amounts and VAT of the revenue lines do not add up to the amount of the open item |
| `accounting.too_large` | 422 | the amounts of the invoice are too large to compute |
| `accounting.issuer_incomplete` | 422 | the issuer lacks what the invoice needs; `params.rule` names the rule of EN 16931. With category `S`, `Z` or `E`: `vatId` or `taxNumber` (BR-S-02, BR-Z-02, BR-E-02). With `AE`: `vatId` or `taxNumber` (BR-AE-02). With `G`: `vatId` (BR-G-02). Always: `sellerId`, `registration` or `vatId`; with category `O` the `vatId` does not count (BR-CO-26) |
| `accounting.debtor_incomplete` | 422 | category `AE` and the debtor has no `vatId` (BR-AE-02) |
| `accounting.bad_identifier` | 422 | an identifier spans several lines or is longer than 200 characters: the document number, `vatId`, `taxNumber`, `registration`, `sellerId`, `bic` or `accountName` of the issuer, `number` or `vatId` of the debtor; `params.field` says which |

Nothing of the invoice is frozen at the open item. The operation reads the issuer, the
debtor and the revenue accounts with their VAT category and rate at the time of the
call, so a later change of them changes the invoice data of entries booked before. A
new VAT rate therefore means a new revenue account.

There is one issuer per tenant: `checkIssuer` runs at the end of an order (phase
`commit`) for every issuer created, counts the issuers as the module's account and
refuses a second one with `accounting.issuer_exists` (409).

#### Revenue not subject to VAT or exempt: O and E

The module supports both categories equally: `O` (not subject to VAT, outside the scope
of VAT) and `E` (exempt from VAT). The choice is made per revenue account, with
`vatCategory` and `exemptionReason`; there is no default.

Their meaning is that of EN 16931:

- `O`: not subject to VAT, that is, outside the scope of VAT.
- `E`: exempt from VAT. The reason text names the rule that exempts the revenue.

The module recommends no category for any kind of revenue. Which one applies depends on
the country and on the facts; the tenant decides it with its tax advisor.

`invoiceData` treats the two alike, with these differences:

- Both need the rate 0 on the account (`vatRate` 0 or empty), else
  `accounting.bad_vat_rate`, and an `exemptionReason`, else
  `accounting.no_exemption_reason`. The reason is sent in `invoice.exemptionReasons`
  under `O` or `E`, and the lines carry the rate `0.00`.
- `O` stands alone in an invoice. An entry that mixes `O` with any other category, for
  example revenue in `O` and revenue in `S`, is refused with
  `accounting.mixed_categories`; book them as separate entries. `E` may stand beside
  other categories in one entry.
- With `E` the issuer needs a `vatId` or a `taxNumber`; with `O` alone it does not.
- The issuer always needs a `sellerId`, a `registration` or a `vatId`. With `O` the
  `vatId` does not count, so a `sellerId` or a `registration` is needed. Both are
  `accounting.issuer_incomplete` otherwise.

#### Use in a template

A template of `tpl` reads its data through this operation with the data rule

```json
{"op": "accounting:invoiceData", "params": {"id": "$id"}}
```

`$id` is replaced by the ID of the object the document is requested for: an open item,
or an entry with exactly one open item. `tpl` calls the operation in the identity of
whoever requests the document, so that person needs the rights named above.

The operation must be on the tenant's allow-list: `accounting:invoiceData` is listed in
`dataOperations` of a `tpl:Settings` object, which the holders of `tpl:admin` keep.
Without that entry `tpl` refuses the request.

`tpl` checks the data against its invoice form and the rules of EN 16931 when it makes
the document, and reports what does not fit with its own errors; see its documentation
for the form and the rules. This operation checks beforehand only what is listed above.

### Errors

Errors of the module carry `error_id`, `description`, `hint`, `params` and an HTTP
`status`. An operation name the component does not know answers
`accounting.unknown_operation` (404).

## Views

| View | Shows |
|---|---|
| `journal` ("Journal") | fiscal years with year, status and number of entries; below each its entries in a folder |
| `drafts` ("Drafts") | entries matching `@draft`, grouped by month of posting |
| `accounts` ("Chart of accounts") | accounts grouped by kind, with number, name, kind and active flag |
| `mandates` ("Mandates") | mandates with start and end date; advisor and fiscal years in tabs |
| `openItems` ("Open items") | open items matching `@unpaid`, grouped by month due, with due date, amount, open amount and status; their clearings (date, amount) in a tab |

An entry shows document number, document date, posting date, text, status and number of
lines, its lines (side, amount) in a tab and the receipt as a file.

UI snippets (`i3cm/ui/accounting.html`): an entry in `journal` shows status, posting
date and number of lines; an entry in `drafts` shows posting date, number of lines and
the button "Finalize", which runs `finalize` for that entry.

Texts are available in English and German.

## Build

```sh
cd ops && cargo test -p accounting-logic
cargo build --release --target wasm32-wasip2 -p accounting-ops
```

`accounting-logic` holds the operations and hooks in plain Rust, written against a small
`Host` trait and tested without the kernel. `accounting-ops` is the component for the
kernel's WIT world `i3cm:module` (`ops/wit/module.wit`); it dispatches by operation name
to the logic crate.

## Layout

- `i3cm/module.ts` — module manifest
- `i3cm/types/` — types
- `i3cm/aspects/` — aspects
- `i3cm/i18n/{de,en}.ftl` — texts
- `i3cm/ui/<namespace>.html` — UI templates
- `ops/` — module code: `logic/` (testable without the kernel), `component/` (WebAssembly component), `wit/`

## License

Apache License 2.0, see [LICENSE](LICENSE).
