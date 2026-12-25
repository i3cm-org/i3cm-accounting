# Interfaces

Other modules and programs use accounting through the kernel's API with the caller's rights: they
read and write its types (see [types.md](types.md)), call its operations (see
[operations.md](operations.md)) and use its named filters. This page describes the operation meant
for other modules, `invoiceData`, and what a module that requires `accounting` may rely on.

## For other modules

A module that requires `accounting` may:

- reference its types, for example an account as the revenue account of something it manages, or
  journal entries it created;
- create draft journal entries with lines in the caller's identity, in the room of a desk of the
  caller (an `accounting:Desk` the caller reads; its end `room`): there the caller holds
  `accounting:desk`, and besides it needs `accounting:clerk` (assigned without a room) for accounts
  and fiscal years. Finalizing stays with `finalize`, and the checks of
  [operations.md](operations.md) apply as to any entry;
- add the part `accounting:Debtor` to a person or a company to make it a debtor;
- include the profiles `accounting:reader` or `accounting:clerk` in its own profiles. A profile that
  includes `accounting:clerk` reaches no journal entry by itself: its holder books at a desk the
  head of accounting creates for them. `accounting:desk`, `accounting:advisor` and
  `accounting:advisor-base` are assigned by the module from its data; do not include them;
- add the part `accounting:Creditor` to a supplier, book its invoice with `creditor`, `paymentBlock` and `discounts`, and
  block, release and instruct its payment with the profile `accounting:paying`
  (see [operations.md](operations.md#payables));
- ask `taxRate` for the VAT rate and category of a tax class on a day, and write both on the journal line;
- ask `paymentsBooked` for the day up to which payments are booked, before writing reminders; payments of that
  day itself may be missing;
- call `invoiceData` to get the data of an invoice for an open item, also with `call-data`: it is a
  data source (see [Invoice data](#invoice-data));
- rely on finalized entries and clearings being frozen: changes to them are refused with the
  kernel's `object.frozen` (409), and an entry that is not finalized is never frozen
  (`accounting.not_finalized`). A type a module attaches to entries needs the right `freeze` for
  the module's account `accounting:ledger`, which freezes finalized entries (hook `seal`), or finalizing such an entry fails. A module that links its own objects to entries (for example a run
  that created them) keeps those links, since they are its own objects' attributes.

### Booking with the account of a module

A module can book with its own account, so that whoever issues an invoice there needs no rights in accounting:

1. The profile of the module's account includes `accounting:booking`. Two rights are not
   in it, so that only modules that need them hold them; the module declares them itself, at the room
   `root`: `read` on `base:Carrier` to name a person in `issuedBy`, and to make a person a debtor `read`,
   `create` and `write` on `accounting:Debtor` with `read` on `base:Person` (or `base:Company`).
2. The head of accounting creates a desk with the module's account as `clerk`. The module `accounting`
   assigns `accounting:desk` there, as for a person.
3. The module creates its entries in the desk's room, names in `issuedBy` the account of the person who
   caused the entry (or its own account if nobody did, as in a schedule), and finalizes them. Without
   `issuedBy` finalizing fails with `accounting.missing_issuer`.

The account reads and changes the entries of its own desk and no others; it reads every open item, and
clears them with its own entries. Drafts that wait for their invoice at other desks are out of its reach. Modules that book with rights of their own, without a desk, work as before.

Type names, attribute names, reference ends, filter, profile and operation names, error ids and the
answer of `invoiceData` are what other modules use. Until version 1.0 they may still change.

Since 0.4.0 the errors `accounting.finalized` and `accounting.clearing_fixed` are gone; callers get
`object.frozen` instead.

Since 0.5.0 drafts are created at desks; `accounting:clerk` no longer carries rights on entries
and lines.

## Invoice data

`POST /v1/modules/accounting/ops/invoiceData` with `{ "id": "<open item>" }` answers
the data of an invoice for an open item. `id` may also name a journal entry that has
exactly one open item. The operation only reads, with the caller's rights: the caller
needs read on the open item, its line and entry, the accounts of the entry's credit
lines, the issuer and the debtor.

`invoiceData` is declared a data source (`dataSource: true`): the kernel runs it read
only, whoever calls it, and other module code may call it with `call-data` in the same
order and identity. It writes nothing and calls nothing that writes.

The answer has the fixed invoice form of the templates module (`tpl`): `invoice`,
`seller`, `buyer`, `lines` and, if the issuer has an IBAN, `payment`. In addition it
carries `accounting`, which `tpl` leaves alone. Example:

```json
{ "invoice": { "number": "R-1", "date": "2026-11-29", "currency": "EUR", "type": "380",
               "dueDate": "2026-12-13", "paymentTerms": "Within 14 days" },
  "seller": { "name": "Example Association", "street": "Main St 1", "postcode": "12345",
              "city": "Springfield", "country": "DE", "taxNumber": "12/345/67890",
              "registration": "VR 1234", "contact": { "name": "Treasurer" } },
  "buyer": { "name": "Erika Example", "street": "Side St 2", "postcode": "12345",
             "city": "Springfield", "country": "DE", "number": "M-001" },
  "payment": { "means": "58", "iban": "DE52 0000 0000 0012 3456 78", "bic": "EXMPDEXX" },
  "lines": [ { "id": "1", "name": "Workshop", "description": "Revenue 19 %", "quantity": "1",
               "unit": "C62", "unitPrice": "100.00", "vatCategory": "S", "vatRate": "19.00" } ],
  "accounting": { "openItem": "<open item>",
                  "openAmount": { "amount": "119.00", "currency": "EUR" }, "status": "open",
                  "reversed": false } }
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
| `invoice.exemptionReasons` | per VAT category `E`, `AE`, `G`, `O` among the lines: the `exemptionReason` of the lines, or of the revenue accounts if they have the same category, different reasons joined by `; ` |
| `seller` | the issuer: `name`, `street`, `postcode`, `city`, `country`, `vatId`, `taxNumber`, `registration`, `email` under the same names, `sellerId` as `id` |
| `seller.contact` | `contactName`, `contactPhone`, `contactEmail` of the issuer as `name`, `phone`, `email`, if one of them is set |
| `buyer.name` | `name` of the debtor; if it has none, the `name` of the debtor's company (`base:Company`), or `firstName` and `lastName` of the debtor's person (`base:Person`), joined by a space |
| `buyer.contact` | `contactName` of the debtor as `name`, if it is set. The templates module does not write it into the XML of an e-invoice; a template can print it |
| `buyer` (other fields) | the debtor: `street`, `postcode`, `city`, `country`, `vatId`, `number`, `email` |
| `payment` | only if the issuer has an `iban`: `means` `58`, `iban`, and `bic`, `accountName` if set |
| `lines` | one per credit line of the entry on an account of the kind `revenue`, in the order of the entry's lines; other lines (the receivable, VAT accounts) are left out |
| `lines[].id` | the position, from `1` |
| `lines[].name` | `text` of the entry, or the name of the revenue account if the entry has no text |
| `lines[].description` | name of the revenue account |
| `lines[].quantity`, `lines[].unit` | always `1` and `C62` (one) |
| `lines[].unitPrice` | amount of the credit line, the net amount; it must be above zero |
| `lines[].vatCategory`, `lines[].vatRate` | `taxCategory` and `taxRate` of the line, or if it has no `taxCategory`, `vatCategory` and `vatRate` of the revenue account; the rate is `0.00` for every category but `S` |
| `accounting` | `openItem` (the ID), `openAmount`, `status` and `reversed` of the open item. The data of a reversed invoice are answered as before; `reversed` is true then |

The debtor is the debtor of the open item, or else of the entry. Fields of the issuer and the
debtor that are empty or blank are left out. Amounts and rates are sent as text, e.g. `"100.00"`. The
answer holds no totals, with one exception below: `tpl` computes the line totals, the VAT and the totals
itself.

Before it answers, the operation computes the total the same way and compares it with
the receivable: the amounts of the revenue lines are rounded to cents and summed per
VAT category and rate; the VAT of each sum is computed from the rate and rounded once
to cents, half away from zero; the sums plus their VAT must equal the `amount` of the
open item. So the receivable must be booked as net plus VAT, and the entry's revenue lines belong to
this one open item.

VAT taken out of a price that includes it can differ by a cent: 15.00 at 19 % is 12.61 and 2.39,
while 19 % of 12.61 is 2.40. If the computed total does not fit, the operation takes the VAT as booked:
per rate above zero the sum of the entry's credit lines on one account that is not a revenue account. If
it is at most a cent from the computed VAT for every rate, and net plus booked VAT equals the open item,
the answer carries it for every category and rate:

```json
"totals": { "taxes": [ { "category": "S", "rate": "19.00", "base": "12.61", "amount": "2.39" } ] }
```

With several rates, each needs a VAT account of its own whose amount fits that rate only. Otherwise the
answer is `accounting.invoice_mismatch`; `params` give `amount` and `computed`. A version of `tpl` that
does not know `totals.taxes` as input may refuse such an invoice
([decision 0025](../decisions/0025-vat-is-invoiced-as-booked.md)).

| Error | Status | When |
|---|---|---|
| `accounting.missing_id` | 400 | no `id` given |
| `accounting.not_an_item` | 404 | the object is neither an open item nor a journal entry, or the entry does not have exactly one open item (`params.openItems` lists them) |
| `accounting.not_readable` | 404 | the caller cannot read the open item, its line, the entry, an account of a credit line or the debtor, or the debtor has no `name` and the company's name or the person's first and last name cannot be read (the module's profiles grant no read on `base:Person` or `base:Company`) or are empty (`name of the debtor`); `params.part` says which |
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

Nothing of the invoice is frozen at the open item; the entry behind it is frozen, since
`invoiceData` answers only for open items, which only finalized entries have. **Planned:** the debtor is read
in its state at finalizing, as soon as module code can read a frozen entry's links in that state.
For now the operation reads the issuer, the
debtor and the revenue accounts with their VAT category and rate at the time of the
call, so a later change of them changes the invoice data of entries booked before. A
new VAT rate therefore means a new revenue account.

There is one issuer per tenant: the issuer is the module's configuration object
(`base:ModuleConfig`), and the kernel refuses a second one with `config.exists` (409). Data from
before that rule may hold several; then `invoiceData` answers `accounting.issuer_ambiguous` until
all but one are deleted.

### Revenue not subject to VAT or exempt: O and E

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

### Use in a template

**Planned:** the templates function is expected to move into another module; the operation
`invoiceData` and its answer stay as they are.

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
