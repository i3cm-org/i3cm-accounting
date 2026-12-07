# Types and filters

All types live in the namespace `accounting:`. Source: `i3cm/types/accounting.ts`; the named filters are in `i3cm/module.ts`.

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
- A `JournalLine` is a part of its entry: whoever has a right on the entry has it on its
  lines too, and freezing the entry freezes its lines.
- A finalized `JournalEntry` is frozen with its lines and receipt at the end of the order
  that finalizes it; a draft is never frozen (see [operations.md](operations.md#finalized-entries-are-frozen)).
- `Clearing` carries `@autoFreeze`: a clearing is frozen at the end of the order that
  creates it.
- The dates of a `Mandate` document its period; they do not end access by themselves.
  A mandate ends by unlinking its fiscal years or deleting it. For now a mandate grants no
  access.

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
  [Invoice data](interfaces.md#invoice-data)). `registration` is an entry
  in a register, `sellerId` a legal registration identifier of the seller; `iban`, `bic`
  and `accountName` name the account to pay to.
- An `OpenItem` is what a debit line on an account with open items still claims:
  `amount` is the amount of the line, `openAmount` what is left after its clearings.
  Only the module writes open items.
- A `Clearing` settles an open item (`item`), wholly or in part, with a credit line
  (`by`), e.g. a payment or a credit.

Named filters: `@draft` (`status = 'draft'`) and `@finalized` (`status = 'finalized'`),
both on `JournalEntry`, and `@unpaid` (`status != 'cleared'`) on `OpenItem`.

## Planned

**Planned:** `FiscalYear` gets a required reference `room` to its own room, and a new type for desks
(name, the clerk who books there, its room) is added. The issuer becomes the module's configuration
object. See [../architecture.md](../architecture.md#planned).
