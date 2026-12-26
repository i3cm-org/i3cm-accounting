# Types and filters

All types live in the namespace `accounting:`. Source: `i3cm/types/accounting.ts`; the named filters are in `i3cm/module.ts`.

The objects are created in the room `accounting`, except drafts made at a desk, which are created in
the desk's room, and debtors: a debtor is a part of a person or a company and lives where that object lives.
Fiscal years and desks lie also in their own rooms, and finalized entries also in the room of their
fiscal year (see [../architecture.md](../architecture.md#rooms)).

| Type | Attributes | References (opposite end) |
|---|---|---|
| `accounting:Account` | `number` (string, unique, indexed, searchable), `name` (string, indexed, searchable), `kind` (`asset`, `liability`, `equity`, `expense`, `revenue`; indexed), `active` (boolean, indexed), `openItems?` (boolean), `payables?` (boolean), `payment?` (boolean, indexed), `vatCategory?` (`S`, `Z`, `E`, `AE`, `G`, `O`), `vatRate?` (Decimal<5,2>, percent), `exemptionReason?` (string) | — |
| `accounting:FiscalYear` | `year` (Int, unique, indexed), `startDate` (LocalDate), `endDate` (LocalDate), `status` (`open`, `closed`; indexed) | `room` → `base:Room` (`fiscalYear`, 0..1; required, linked by the module) |
| `accounting:Desk` | `name` (string, indexed, searchable) | `clerk` → `base:Carrier` (`desks`), `room` → `base:Room` (`desk`, 0..1; required, linked by the module) |
| `accounting:JournalEntry` | `documentDate` (LocalDate, indexed), `postingDate` (LocalDate, indexed), `documentNumber` (string, indexed, searchable), `text?` (string, searchable), `status` (`draft`, `finalized`; indexed), `dueDate?` (LocalDate, indexed), `invoiceState?` (`pending`, `issued`; indexed), `serviceStart?` (LocalDate), `serviceEnd?` (LocalDate), `paymentBlock?` (string), `paymentKey?` (string, unique, indexed), `discounts?` (list of `until`, `amount`) | `fiscalYear` → `FiscalYear` (`entries`), `debtor?` → `Debtor` (`entries`), `creditor?` → `Creditor` (`supplierEntries`), `reverses?` → `JournalEntry` (`reversedBy`, 0..1), `issuedBy?` → `base:Carrier` (`issuedEntries`) |
| `accounting:JournalLine` | `side` (`debit`, `credit`), `amount` (Money), `taxCategory?` (`S`, `Z`, `E`, `AE`, `G`, `O`), `taxRate?` (Decimal<5,2>, percent), `exemptionReason?` (string) | `entry` → `JournalEntry` (`lines`, 1..n), `account` → `Account` (`lines`) |
| `accounting:Mandate` | `startDate` (LocalDate, indexed), `endDate?` (LocalDate, indexed) | `advisor` → `base:Carrier` (`mandates`), `fiscalYears` → `FiscalYear[]` (`mandates`) |
| `accounting:Debtor` | `number?` (string, indexed), `name?` (string), `contactName?` (string), `street?`, `postcode?`, `city?` (string), `country` (string), `email?` (email), `vatId?` (string), `iban?` (IBAN, indexed) | — |
| `accounting:Creditor` | `number?` (string, indexed), `name?` (string), `street?`, `postcode?`, `city?` (string), `country` (string), `email?` (email), `vatId?` (string), `iban?` (IBAN, indexed) | — |
| `accounting:Issuer` (subtype of `base:ModuleConfig`) | `name` (string), `street?`, `postcode?`, `city?` (string), `country` (string), `vatId?`, `taxNumber?`, `registration?`, `sellerId?` (string), `email?` (email), `contactName?`, `contactPhone?` (string), `contactEmail?` (email), `iban?` (IBAN), `bic?`, `accountName?`, `paymentTerms?` (string) | — |
| `accounting:OpenItem` | `dueDate` (LocalDate, indexed), `amount` (Money), `openAmount` (Money), `status` (`open`, `partial`, `cleared`; indexed), `direction?` (`receivable`, `payable`; indexed), `reversed?` (boolean, indexed), `discounts?` (list of `until`, `amount`) | `line` → `JournalLine` (`openItem`, 0..1), `debtor?` → `Debtor` (`openItems`), `creditor?` → `Creditor` (`payables`) |
| `accounting:Clearing` | `amount` (Money), `date?` (LocalDate, indexed), `kind?` (`reversal`, `discount`; indexed) | `item` → `OpenItem` (`clearings`), `by` → `JournalLine` (`clearings`) |
| `accounting:PaymentBlock` (part of an `OpenItem`) | `blocks` (list of `by`, an account, `reason`, `since`) | — |
| `accounting:PaymentReleased` (part of an `OpenItem`) | `date` (LocalDate, indexed), `reason?` (string), `releasedBy?` (string, the ID of an account) | – |
| `accounting:PaymentInstructed` (part of an `OpenItem`) | `date` (LocalDate, indexed), `amount` (Money), `discount?` (Money), `key` (string, unique, indexed) | — |
| `accounting:PaymentWithdrawn` (part of an `OpenItem`) | `withdrawals` (list of `key`, `amount`, `discount?`, `by`, an account, `reason`, `date`) | — |
| `accounting:TaxRate` | `taxClass` (`standard`, `reduced`, `none`; indexed), `reason?` (`exempt`, `outside`; indexed), `rate` (Decimal<5,2>, percent), `category` (`S`, `Z`, `E`, `G`, `O`), `validFrom` (LocalDate, indexed), `correction?` (string) | `replaces?` → `TaxRate` (`replacedBy`, 0..1) |
| `accounting:PaymentsBooked` (part of an `Account`) | `through` (LocalDate, indexed) | — |

- `JournalEntry` has content: the receipt.
- A `JournalLine` is a part of its entry: whoever has a right on the entry has it on its
  lines too, and freezing the entry freezes its lines.
- A finalized `JournalEntry` is frozen with its lines and receipt at the end of the order
  that finalizes it; a draft is never frozen (see [operations.md](operations.md#finalized-entries-are-frozen)).
- `Clearing` carries `@autoFreeze`: a clearing is frozen at the end of the order that
  creates it.
- The dates of a `Mandate` document its period; they do not end access by themselves.
  A mandate ends by unlinking its fiscal years or deleting it. The module assigns the advisor
  `accounting:advisor` at the rooms of the mandate's years and `accounting:advisor-base` at the
  room `accounting`; the advisor does not read the mandate.
- A `Desk` is where a clerk books. Only the head of accounting creates, changes and deletes
  desks. The module creates the desk's room, named by the desk's name (names need not be
  unique), and assigns `accounting:desk` there to the desk's `clerk`; changing the clerk moves the
  assignment, deleting the desk ends it and leaves the room with its entries.
- `FiscalYear.room` and `Desk.room` are required and linked only by the module's account in the
  order that creates the year or the desk; anyone else who links or unlinks them gets
  `placement.end_reserved` (409).

- On an `Account`, `openItems` marks an account whose debit lines become open items
  when their entry is finalized (receivables). `vatCategory`, `vatRate` and
  `exemptionReason` describe the revenue booked on a revenue account for invoices: the
  VAT category as in EN 16931, the rate in percent, and why the revenue carries no VAT
  (for `E`, `AE`, `G` and `O`). Which category applies to which revenue is the tenant's
  decision.
- `payment` on an `Account` marks a payment account, a bank account or the cash box. `PaymentsBooked` is attached to
  such an account and says up to which day its payments are booked
  (see [operations.md](operations.md#payments-booked)).
- `taxCategory` and `taxRate` on a `JournalLine` say which VAT held for the line. A rate can change, a
  finalized line cannot, so modules that know the rate write it here. If they are empty, the VAT of the
  revenue account holds; if both say something, the line holds. `exemptionReason` goes with a `taxCategory`
  without VAT, since the reason on the account is for the account's own category.
- A `TaxRate` says which rate a tax class has from `validFrom` on
  (see [operations.md](operations.md#tax-rates)).
- On a `JournalEntry`, `dueDate` says when its open items are due (the document date if
  empty), `serviceStart` and `serviceEnd` give the period of the service invoiced, and
  `debtor` says whom the entry invoices; its open items name the same debtor. `reverses` names the
  finalized entry this one takes back in full (see [operations.md](operations.md#reversing)).
- `issuedBy` names who caused an entry that a module books with its own account; it is required at the
  desk of such an account ([interfaces.md](interfaces.md#booking-with-the-account-of-a-module)). The module cannot check that the
  name is right; the versions of the entry show who started the order.
- `invoiceState` is for modules that prepare entries which need an invoice: `pending` keeps the entry a
  draft until an invoicing module sets number, dates and `issued` and finalizes it. Whoever may change
  the draft may also remove it and book without an invoice. Empty means the entry needs none.
- A `Debtor` holds the billing data of a person or a company that receives invoices. It requires
  `base:Person` or `base:Company` and is a part of that object itself, so the debtor is the person
  or the company. Because it has two possible hosts, a path, filter or grouping rule at `Debtor`
  cannot name their attributes (`lastName` of the person, for example). The same holds for types of
  other modules that require `Debtor`.
  `number` is the debtor's number at the issuer, e.g. a customer or member number;
  `name` is the name on invoices, if it is not the person's first and last name or the
  company's name (e.g. a household); `contactName` is the contact person at the debtor, for the
  line "Attn." of an invoice; `country` is an ISO 3166 code of two capital letters.
- The `Issuer` is who issues the invoices. It is a subtype of `base:ModuleConfig`, the module's
  configuration in the tenant, and brings that type's `colorScheme` (the colour scheme chosen for
  the module); a right on the issuer names both types, `accounting:Issuer` and
  `base:ModuleConfig`. The kernel allows one per tenant and refuses a second one with
  `config.exists` (409), see
  [Invoice data](interfaces.md#invoice-data). `registration` is an entry
  in a register, `sellerId` a legal registration identifier of the seller; `iban`, `bic`
  and `accountName` name the account to pay to.
- `payables` on an `Account` marks an account whose credit lines become open items: what we owe. `creditor`,
  `paymentBlock` and `discounts` on a `JournalEntry` belong to a supplier's invoice
  (see [operations.md](operations.md#payables)).
- An `OpenItem` is what a debit line on an account with `openItems` still claims, or a credit line on an account with
  `payables` still owes (`direction`; empty on items made before 0.11.0, all receivables):
  `amount` is the amount of the line, `openAmount` what is left after its clearings.
  `reversed` is true if the entry behind it is reversed; `cleared` then does not mean paid.
  Only the module writes open items.
- A `Clearing` settles an open item (`item`), wholly or in part, with a line of the other side
  of the account (`by`), e.g. a payment or a credit. The `kind` `reversal` marks the clearings that belong to a
  reversing entry, `discount` those of a cash discount; every other clearing has none.

Named filters: `@draft` (`status = 'draft'`) and `@finalized` (`status = 'finalized'`),
both on `JournalEntry`, `@unpaid` (receivables not cleared) and `@unpaidPayables` on `OpenItem`, and `@paymentAccounts`
(`payment = true`) on `Account`. `@anyClearing` (every `Clearing`) serves the hook that holds
credit lines. Internal to the
hooks that clean up after a delete: `@anyDesk` (`name.exists()`) on `Desk`, `@anyMandate`
(`startDate.exists()`) on `Mandate` and `@anyYear` (`year.exists()`) on `FiscalYear`; every such
object matches, so deleting one leaves the filter and runs the hook. They are not meant for views
or queries.

Icon weight (`@iconWeight`): 50 on every type, 10 on `Debtor`, `Creditor`, `PaymentsBooked` and the parts of an `OpenItem`, which are parts of another object and stand
behind its icon. The views name an icon per type (see [views.md](views.md)).

Default views (`@defaultView`): how an object shows in the search and in mixed lists, with its icon,
its name, a short description (`accounting-<Type>--view-description`) and the view it opens in.
Only types with a default view are found by the search.

| Type | Icon | Opens in |
|---|---|---|
| `Account` | `account.svg` | `accounts` |
| `FiscalYear` | `fiscal-year.svg` | `journal` |
| `Desk` | `desk.svg` | `desks` |
| `JournalEntry` | `journal-entry.svg` | `drafts` (only while it is a draft) |
| `JournalLine` | `journal-line.svg` | none: no view starts at lines |
| `Mandate` | `mandate.svg` | `mandates` |
| `OpenItem` | `open-item.svg` | `openItems` or `payables` (only while not cleared) |
| `Clearing` | `clearing.svg` | none: no view starts at clearings |
| `TaxRate` | `tax-rate.svg` | `taxRates` |

`Debtor`, `Creditor`, `Issuer`, `PaymentsBooked` and the parts of an `OpenItem` have no default view of their own; they are not
found by the search unless the caller asks for all types.
