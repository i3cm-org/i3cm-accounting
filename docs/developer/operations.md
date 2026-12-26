# Operations and hooks

The operations and hooks are code in `ops/` (a WebAssembly component); they are declared in `i3cm/module.ts`. Operations are called with `POST /v1/modules/accounting/ops/<name>` and the caller's rights. The invoice data operation is described in [interfaces.md](interfaces.md#invoice-data).

## Finalizing

`POST /v1/modules/accounting/ops/finalize` with `{ "id": "<journal entry>" }`, or the
button "Finalize" on a draft, sets the entry's status to `finalized` and answers
`{ "id", "status": "finalized" }`. The caller needs write on the entry: a clerk finalizes the
drafts of their desk, the head of accounting any draft. The order fails if the entry was changed
after the operation read it. The kernel's placement rule `finalizedInYear` then places the
finalized entry also in the room of its fiscal year.

| Error | Status | When |
|---|---|---|
| `accounting.missing_id` | 400 | no `id` given |
| `accounting.not_an_entry` | 404 | the object is not a journal entry |
| `accounting.already_finalized` | 409 | the entry is already finalized |
| `accounting.not_allowed` | 422 | the caller may not write the entry |

The checks at the end of the order (below) apply as well, so finalizing an unbalanced
entry fails with `accounting.unbalanced`, and one that waits for its invoice with
`accounting.invoice_pending`.

## Finalized entries are frozen

From finalizing on nobody changes the entry or its lines: the kernel freezes them and refuses every
change for every identity, administrators included, with `object.frozen` (409, `params.id`); who may not write
or read the entry gets `rights.denied` or `object.not_found` first.
Corrections are made by a reversing entry (see [Reversing](#reversing)).

- `seal` runs when an entry enters the filter `@finalized`, in the order that set the status:
  through `finalize`, through a direct order, or because the entry was created as finalized. Acting
  as the module's account `ledger`, it marks the entry to be frozen (`{"op": "freeze", "id"}`); at the end of
  the order the kernel freezes the entry with its lines and its receipt, at the state the order
  leaves. The caller stays the one who changed the entry. An entry that is already frozen is left
  alone.
- Refused with `object.frozen` from then on: changing the entry or a line, a new
  receipt, adding or removing a line, and linking or unlinking the account of a line or the fiscal
  year or debtor of the entry. Deleting the entry, its debtor, or an account or fiscal year with entries, is
  refused by the module (see [What is never deleted](#what-is-never-deleted)). A carrier named in `issuedBy`
  can be deleted; its state when the entry was frozen stays readable through the entry.
- Open items and links that other objects hold to the entry or its lines stay free: an open item
  still points to its line, and a clearing to its credit line.
- `checkEntry` also counts an entry the order froze, and refuses unless the entry is finalized then. So no draft entry is frozen, also not by an administrator with the right
  `freeze`. The module freezes only whole entries and has no hook on freezing a line: an identity
  with its own right `freeze` on lines could freeze a single line, which the module does not
  prevent.
- If the account `ledger` cannot read the entry `seal` is to freeze, the order is refused with
  `accounting.not_sealable` (409). Entries lie in the rooms of the module, where it reads them.
- Freezing needs `freeze` on a type the object was created with. The account `ledger` has it on
  entries and lines, so a type another module attaches to an entry later does not stand in the way
  of finalizing it, unless that type forbids freezing, as an open task does (`object.no_freeze`).

| Error | Status | When |
|---|---|---|
| `object.frozen` | 409 | a frozen entry, line or clearing is to be changed, or a line of a frozen entry is to be deleted (kernel error) |
| `accounting.not_finalized` | 409 | an entry is frozen that is not finalized at the end of the order |
| `accounting.not_sealable` | 409 | the module's account cannot read the finalized entry it is to freeze |
| `accounting.not_frozen` | 409 | an object the upgrade froze is not frozen (`params.id`), so the upgrade would not end |

## What is never deleted

Freezing keeps an object from being changed. That the books stay whole is a rule of this module, so
it checks deletions itself, whatever the kernel allows for frozen objects. `guardDelete` runs before
an entry, a clearing, an open item, an account, a fiscal year, a debtor or a creditor is deleted (or its type detached),
for every identity, administrators included, and reads as the module's account `ledger`:

| Object | Deleted |
|---|---|
| `JournalEntry` | only as a draft; a finalized entry is corrected with a reversing entry |
| `Clearing` | never; a clearing with the negative amount takes it back |
| `OpenItem` | never; it is settled with a clearing |
| `Account` | only without journal lines; set `active` to false instead |
| `FiscalYear` | only without entries, drafts included |
| `Debtor`, `Creditor` | only as long as no finalized entry names it; so neither is the person or company it belongs to |

Beyond that the kernel refuses to delete whatever a live object still refers to (`object.referenced`, 409): the debtor,
supplier or accounts of a draft, the clerk of a desk, the advisor of a mandate, the account a draft names in `issuedBy`,
and what other modules point at. Unlink the reference or delete the object that holds it first.

A tax rate is not deleted from its first day on (see [Tax rates](#tax-rates)).

| Error | Status | When |
|---|---|---|
| `accounting.not_deletable` | 409 | one of the objects above is to be deleted although it must stay (`params.id`, `params.type`) |
| `accounting.not_checkable` | 409 | the account `ledger` cannot read the object, because it lies outside the rooms of the module (a debtor: outside the root room and those below); place it in one of them first |

The hook runs before the kernel's own checks. It looks at each deletion in the order they stand in:
delete drafts before the account or year they use, also within one order. It does not see an entry an
administrator has hidden, and a debtor deleted in the same moment as its first entry is finalized can still
go; `invoiceData` then answers `accounting.no_debtor`. A caller who cannot read
the object gets the kernel's error instead of the reason.

## Checks at the end of an order

Three hooks of phase `transaction` check the end state of an order: `checkEntry`, `checkClearing` and
`checkItem`. The kernel calls each once per order with the list of the objects changed (in pages of
100), after freezing what the order freezes. They read as the module's account `ledger`, so what the
caller cannot read is never left out, and skip objects the order deleted. An entry `ledger` cannot
read (outside the rooms of the module, or hidden) is refused with `accounting.not_checkable`.

`checkEntry` gets every entry that was created or updated, got a new receipt, or whose lines were created, changed,
deleted or moved to or from it (kind `part`; the entry then also gets a new version). An entry that
was only frozen is checked for its status alone (see above):

| Error | Status | When |
|---|---|---|
| `accounting.year_closed` | 409 | the entry's fiscal year is `closed`; this holds for drafts too |
| `accounting.not_checkable` | 409 | the account `ledger` cannot read the entry (`params.id`) |
| `accounting.invoice_pending` | 409 | a finalized entry still waits for its invoice (`invoiceState` is `pending`) |
| `accounting.missing_issuer` | 422 | a finalized entry was booked at the desk of a module's account (`base:AgentAccount`, `base:DroneAccount`) and does not name in `issuedBy` who caused it |
| `accounting.unbalanced` | 422 | a finalized entry has fewer than two lines, or debit and credit differ in a currency; `params.difference` gives debit minus credit per currency |
| `accounting.bad_line` | 422 | a line of a finalized entry has no side (`debit` or `credit`), no amount or no currency, or its amount is not a plain decimal number (e.g. `abc`, `1e3`), has more than 12 decimal places or more than 24 integer digits, or its `taxCategory` and `taxRate` do not fit; `params.reason` says which |

`guardYear` runs before an entry is linked to or unlinked from its fiscal year or its debtor and
refuses with `accounting.year_closed` if the year is closed, so no draft moves into or out of a closed
year and none in it changes its debtor. An entry `ledger` cannot read (outside the rooms of the
module, or hidden) takes and gives no debtor (`accounting.not_checkable`), since its year is unknown. A caller
who cannot read the entry gets the kernel's error instead of the reason. Links other objects hold to an
entry stay free.

Limit: all module code of an order shares the kernel's 10 seconds, so one order takes only so many
entries; split larger amounts into several orders.

Drafts are not checked for balance. Amounts are summed exactly as decimal numbers
(12 decimal places), never as floating point, and separately per currency.

## Open items

`openItems` runs when an entry enters the filter `@finalized`, that is, when it is
finalized. For every debit line of the entry with an amount above zero, on an account
with `openItems` set (for credit lines on `payables` see [Payables](#payables)), that has no open item yet, it creates one open item in the room
`accounting`, as the module's account `ledger`:

- `amount` and `openAmount` are the amount of the line, `status` is `open`;
- `dueDate` is the entry's `dueDate`, or its document date if the due date is empty;
- `line` points to the debit line, `debtor` to the debtor of the entry, if it has one;
- `direction` is `receivable`.

Credit lines, debit lines of zero or less, lines on other accounts and drafts make no
open items.

An open item keeps its line, its debtor and its amounts. `checkItem` gets every open item
that was created, updated, linked or unlinked. It checks the end state: the item has a line, the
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

## Clearing

`POST /v1/modules/accounting/ops/clear` with
`{ "item": "<open item>", "line": "<credit line>", "amount"?, "date"? }` settles an open
item with a line of the other side: a receivable with a credit line, a payable with a debit line. It creates one `Clearing` in the room `accounting`, linked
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

The line must fit the open item: on the account of the item's
line, on the other side, of a finalized entry, in the currency of the item. The caller needs read on the open item and
on the credit line, and `create` on `accounting:Clearing`; the clearing is made with the
caller's rights. What else the check needs (the line and entry behind the open item, the entry of
the credit line, the other clearings) the operation reads as the module's account `ledger`; the
default amount and `accounting.line_exhausted` therefore count clearings the caller cannot read. So a
clerk settles an open item with a payment booked at their own desk, wherever the invoice was
booked ([decision 0023](../decisions/0023-clear-reads-as-the-module.md)). The answer names only the
clearing, its amount and the open item.

Clearings are never changed: a clearing is frozen at the end of the order that creates it
(`@autoFreeze`), whoever creates it and without the right `freeze`. Changing it, and unlinking
its open item or its line, is refused for every identity, administrators included, with the
kernel's `object.frozen` (409). Neither it nor its open item is ever deleted
(`accounting.not_deletable`), nor is its line. A wrong clearing is taken back by another one with the negative amount on the
same open item and line.

Three more hooks keep open items and lines right, also for a clearing created without
the operation:

- `checkClearing` runs at the end of an order for every clearing created. It refuses a
  clearing without an open item or a line, one whose line does not fit as described
  above, one that brings the clearings of its line above the amount of the line or
  below zero, one that brings the clearings between its open item and its line
  below zero, and one with fractions of a cent on an open item in whole cents.
- `holdLine` runs after a clearing is linked to its line (end `by`), and again at the end of the order or of the
  explicit transaction, before the checks (filter `@anyClearing`). It holds the line, so orders and
  transactions that use the same line end one after the other and `checkClearing` counts what the earlier one
  cleared. `clear` holds the line and the item before it reads what is left. Orders that create clearings
  directly link first and hold then; two of them at once on one line can block each other, and the kernel then
  refuses one with `order.retry` (409). Repeat it after a random pause of 1 to 3 seconds: with three or more at
  once, repeating without a pause can block all of them until the kernel's time limit (`module.timeout`).
- The end of a transaction can answer `order.retry` in the same way. The transaction is then still open: repeat
  the end after such a pause, or roll it back; transactions left open count against the kernel's limit
  (`tx.too_many`). If another one used the line up, the end is refused with `accounting.line_exhausted`.
- `syncItem` runs after a clearing is linked to its open item (end `item`). It sums the
  clearings of the item, reading as the module's account `ledger`, and sets `openAmount` (amount minus
  clearings) and `status`: `open` if nothing is cleared, `cleared` if nothing is left,
  otherwise `partial`. It refuses clearings that exceed the amount of the item or
  reverse more than was cleared, and a clearing in another currency.

| Error | Status | When |
|---|---|---|
| `accounting.missing_id` | 400 | `item` or `line` is not given |
| `accounting.not_an_item` | 404 | `item` is not an open item, or cannot be read |
| `accounting.not_readable` | 404 | the caller cannot read the credit line, or `ledger` cannot read the line of the open item, an entry or a clearing; `params.part` says which |
| `accounting.overcleared` | 409 | the clearings exceed what the open item claims, or reverse more than was cleared, on the open item as a whole or between the open item and the line |
| `accounting.line_exhausted` | 409 | the clearings of the credit line exceed its amount, or reverse more than the line cleared; `params` give the line's `amount` and as `cleared` the sum its clearings would reach |
| `object.frozen` | 409 | a clearing is updated, or unlinked from its open item or its line (kernel error) |
| `accounting.bad_clearing` | 422 | the clearing has no open item or no line; the line is not a journal line, is on the same side as the open item, lies on another account, belongs to an entry that is not finalized, or is in another currency; an amount is not a valid decimal number; the amount is zero, or the item or the line has nothing left; the amount has more decimal places than an open item in whole cents; `description` says which |
| `accounting.too_large` | 422 | the sum of the clearings is too large to compute |

## Booking a payment

`POST /v1/modules/accounting/ops/bookPayment` books a payment received or made as one finalized entry and clears the open
items it pays, all or nothing, with the caller's rights: those of booking at a desk and of clearing.

| Parameter | |
|---|---|
| `account`, `date`, `documentNumber` | the payment account (marked with `payment`), the day of the payment, the number of the bank statement |
| `items` | 1 to 30 of `{ "item", "amount"?, "discount"? }` (an item with a discount counts twice, so 15 with discounts), all receivables or all payables of one currency; without `amount` all that is open less the discount |
| `instruction` | instead of `items`: the key of an instruction. Books the amount and the discount instructed, also when the day of the discount has passed since; the instruction goes, also if a part stays open |
| `amount` | what the bank booked; may exceed the items if they have one account and one party, and the rest stays on the line of the payment to be cleared later. Default: the sum of the items. With `instruction` another amount than instructed is refused: somebody looks into it and names the `items` |
| `key` | the reference of the bank, unique per payment account (see below) |
| `discountAccount`, `taxAccounts` | where discounts are booked, and the VAT accounts they lower |
| `text`, `room`, `fiscalYear`, `issuedBy` | as for any entry; without `room` the caller's only desk, else the room `accounting` |

The answer is `{ "payment", "existing", "amount", "left", "items": [{ "item", "amount", "discount", "openAmount" }] }`.

- **Discount:** `true` takes the best discount of the item that still holds on `date`, in proportion if a part is settled
  already, and only if the item is settled with it (else `accounting.bad_payment`); an amount takes that amount, whatever the terms say. It gets a line of its own and a clearing of the kind
  `discount`. On each of `taxAccounts` the entry of the invoice booked, the discount lowers the VAT by
  its share, rounded to cents; the rest goes to `discountAccount`. Without `taxAccounts` no VAT is
  corrected. None of these accounts may have `openItems`, `payables` or `payment`. A line that books a
  discount clears only as `discount`; `clear` sets the kind. Which accounts are right is for the tenant's tax advice to say.
- **Once only:** `key` is kept as `paymentKey` (`<account>:<key>`) on the entry. If the key was booked before, the answer is
  `{ "payment", "existing": true, "amount" }` and nothing is booked; without `amount` in the call, compare it. Two orders at the same moment: one gets
  `value.not_unique` or `value.reserved` (409); repeat it, and it finds the payment. A reversed payment keeps its key.
- **Reversing:** `reverse` on the payment opens its items again, discount included. An invoice paid with a discount is
  reversed only after its payment (`accounting.discount_taken`); then book the payment again without it.
- A block does not stop the booking of a payment that happened.

| Error | Status | When |
|---|---|---|
| `accounting.bad_payment` | 422 | the account, the amounts or the items do not fit together |
| `accounting.overcleared` | 409 | an item is to be settled by more than is open |
| `accounting.no_discount` | 422 | `discount: true`, but no discount holds on this day |
| `accounting.payment_key_used` | 409 | the key belongs to a payment with another amount, to a reversed one or to a draft (`params.payment`) |
| `accounting.not_instructed` | 409 | no payment is instructed with the key, or another order booked or withdrew it just before |
| `accounting.not_allowed` | 422 | the caller may not book in the room |
| `accounting.missing_param`, `accounting.bad_date` | 400 | a parameter is missing, or the day is none |
| `accounting.no_open_year` | 422 | no open fiscal year holds the day |
| `accounting.discount_taken` | 409 | on reversing an invoice paid with a discount (`params.payment`) |

### Which items a payment is for

`suggestItems` `{ "amount"?, "text"?, "iban"?, "direction"?, "limit"? }` finds open items a payment may be meant for. It
books nothing: a person, or the module that reads the bank statement, decides. At least one of the first three is needed.
Whoever reads open items may call it, and gets only items they read.

| Parameter | Finds | Name in `by` |
|---|---|---|
| `text` | items whose entry has a document number that stands in the text as written there, in capitals, or broken by a space; up to three words in a row. The number has a digit, and at least four characters if it is digits alone | `documentNumber` |
| `iban` | the items of the debtor (or creditor) with this `iban` | `iban` |
| `amount` `{ "amount", "currency" }` | items of which exactly this much is open; items made before 0.13.0 only if their line has at most two decimal places | `amount` |

`direction` is `receivable` (default, money coming in) or `payable`. The answer is `{ "items": [{ "item",
"openAmount", "dueDate", "by" }], "more" }`: a document number weighs more than a bank account, and that more than the
amount; among equals a number few entries have before a common one, then the earliest due. `limit` is a whole number from 1, by default 20, at most 100. With `more` there are others, or
too many to look at. An amount many owe, such as a yearly fee, says little on its own. At most 60 texts are looked up as
document numbers, 300 entries and lines read for them, the latest 200 items of a debtor taken, and 300 items read, the
likeliest first.

Wrong parameters are refused with `accounting.bad_search` (400).

## Copying

An order can copy an entry with its lines (`clone`). The copy is a draft whatever its source
is: `status` is `draft`, `invoiceState`, `issuedBy` and `paymentKey` are empty, and it reverses nothing. For another
invoice set `invoiceState` to `pending` again. Number, dates and receipt are those of the source; change them before
finalizing. The copy of an entry of a closed year gets today as `documentDate` and `postingDate` and the fiscal year open
today (`accounting.no_open_year` if there is none).

The copy links to its source (`clonedFrom`), so the kernel refuses to delete a draft while a copy of it lives
(`object.referenced`); unlink that end of the copy first.

Clearings, open items, desks and fiscal years cannot be copied; the kernel refuses it (`object.no_clone`, 409). For a
further clearing use `clear`. The copy of a person or company is neither debtor nor creditor, because a number belongs to
one of them only, and the copy of an account does not take over up to which day its payments are booked.

## Reversing

`POST /v1/modules/accounting/ops/reverse` with `{ "id": "<finalized entry>", "postingDate": "<date>",
"documentNumber": "<number>", "reason": "<why>", "documentDate"?, "fiscalYear"?, "room"?, "issuedBy"? }` writes the
reversing entry and finalizes it, with the caller's rights. It answers
`{ "id", "reversal", "status": "finalized" }`; `reversal` is the ID of the new entry.

- The new entry has the lines of the reversed one with debit and credit swapped and the same VAT, names the same debtor,
  carries `reason` as `text`, and names the reversed entry in `reverses`.
- `documentDate` is the posting date if it is not given. `fiscalYear` is the open fiscal year that covers
  the posting date; an entry of a closed year is reversed in an open one.
- The new entry lies in the room where the reversed one was booked, or in `room`. A caller who cannot read
  that room, as the head of accounting, books in the room `accounting`. The caller needs read on
  the reversed entry, its accounts, its debtor and the fiscal year, and `create` and `write` on entries and
  lines in that room.
- `issuedBy` is the account of whoever caused the reversal; needed if the new entry lies at the desk of a
  module's account.
- An entry reversed before 0.8.0 names nothing, so the module does not refuse to reverse it again. An entry
  that takes amounts back as negative amounts on the same side is no reversal in this sense.

The operation only saves writing the lines. Every order may write such an entry: the hook `openItems`
does the rest when an entry with `reverses` is finalized, acting as `ledger`
([decision 0024](../decisions/0024-a-reversing-entry-names-what-it-reverses.md)):

- What the open items of the reversed entry still claim is cleared with the credit line of the
  reversing entry. What was already paid stays as the unused rest of that line: the customer's credit.
- What the credit lines of the reversed entry had cleared is taken back, so those items claim it again.
  If the entry of such an item was itself reversed before, the credit kept there settles it.
  If that credit is used up, the item stays open: the customer owes the amount.
- The debit lines of the reversing entry make no open items.
- Everything happens in one order, within the kernel's 10 seconds. Measured on kernel 0.13.0-beta.1, a
  payment that cleared 30 open items is reversed in 4 to 8 seconds; with 40 the order is sometimes refused
  (`module.timeout`). Then nothing changes; send it again when the server is less busy. This concerns payments of
  31 to 40 items booked before 0.13.0. While any object of the tenant is hidden, the kernel reads more slowly and the limit is
  lower (measured: 20 items passed, 30 did not). Take back the clearings of such a payment in several orders first (`clear` with negative
  amounts), then reverse it.
- The open items of the reversed entry are marked `reversed`.

A reversed invoice is told from a paid one by `reversed` on its open item, not by `status`, which is
`cleared` for both. The clearings have the `kind` `reversal`; the ones that take back a reversed payment
have it too, so the kind alone does not say that an invoice was reversed. `clear` sets the kind itself where
it applies: when a payment was moved away from a reversed invoice, the credit kept there clears the item. The
checks at the end of the order refuse a reversing entry that does not mirror the other one or leaves
something unsettled. `checkClearing` refuses the kind `reversal` on any other clearing, a clearing that
takes a reversal back, and a new clearing with the credit line of a reversed entry.

| Error | Status | When |
|---|---|---|
| `accounting.missing_param` | 400 | `id`, `postingDate`, `documentNumber` or `reason` is not given; `params.param` says which |
| `accounting.not_an_entry` | 404 | `id` is not a journal entry, or cannot be read |
| `accounting.not_finalized` | 409 | the entry is a draft |
| `accounting.already_reversed` | 409 | another entry, perhaps a draft, already names this one in `reverses`; the head of accounting can delete such a draft |
| `accounting.no_open_year` | 422 | not exactly one open fiscal year the caller reads covers the posting date |
| `accounting.bad_reversal` | 422 | an entry with `reverses` does not take the other one back in full: other lines, amounts, accounts or debtor; the other entry is a draft, a reversal or the entry itself; or what the other entry left behind is not settled at the end of the order; `description` says which |

## Tax rates

`POST /v1/modules/accounting/ops/taxRate` with `{ "taxClass": "standard" | "reduced" | "none", "reason"?:
"exempt" | "outside", "date": "<day>" }` answers the row in force on the day:
`{ "id", "taxClass", "reason", "rate", "category", "validFrom" }`, `rate` as text, e.g. `"19.00"`. `date` is the day of
the supply, or the last day of its period. It reads with the caller's rights (`accounting:reader`).

The row with the latest `validFrom` that is not after the day holds. The module brings no rates; the head of
accounting enters them. The module checks the rows at the end of an order (`checkTaxRate`) and before a
change (`guardTaxRate`):

- `standard` and `reduced` take category `S` with a rate above 0, or `Z`; `none` needs a `reason`: `exempt` takes `E` or
  `G`, `outside` takes `O`. All but `S` have rate 0. Reverse charge (`AE`) depends on the customer, not on
  the class: it is given on the journal line.
- Per class, reason and day at most one row counts.
- From its first day on a row is neither changed nor deleted. A wrong one is replaced: create a new row, link it
  to the wrong one in `replaces` in the same order, and say why in `correction`. The wrong one no longer counts.
  Finalized entries keep the rate on their lines. A row that replaced one in force is fixed at once, even if its own first
  day is to come.

| Error | Status | When |
|---|---|---|
| `accounting.missing_param` | 400 | `taxClass` or `date` is not given |
| `accounting.bad_date` | 400 | `date` is not a day as `YYYY-MM-DD` |
| `accounting.bad_tax_class` | 422 | unknown class, or the reason does not fit it |
| `accounting.no_tax_rate` | 404 | no row is in force on the day |
| `accounting.tax_rate_ambiguous` | 409 | two rows start on the same day; possible if they were created at the same moment. Before that day delete one; after it replace one with a row for the next day |
| `accounting.bad_tax_rate` | 422 | category and rate of a row do not fit its class |
| `accounting.tax_rate_exists` | 409 | another row of the class and reason starts on the same day (`params.other`), also if deleting a row brings the one it replaced back beside it |
| `accounting.tax_rate_in_force` | 409 | a row is changed, deleted, or made to replace another after its first day, or changed or deleted after it replaced one in force |
| `accounting.no_correction` | 422 | a row replaces another without saying why |

## Payments booked

Reminders are right only if all payments received are booked. Two operations keep the day up to which this
is so, per payment account (an `Account` with `payment`):

- `confirmPayments` with `{ "date"?: "<day>", "account"?: "<account>" }` sets the day, today if not given, at
  every payment account in use (`active`), or at one. It writes with the caller's rights: `accounting:clerk`.
  An earlier day than before is allowed, to correct a mistake. It answers `{ "through", "accounts": [ids] }`.
- `paymentsBooked` answers `{ "through", "accounts": [{ "id", "through" }] }`. The first `through` is the oldest day of all
  payment accounts in use. It is `null` as long as one of them has none, there is no payment account, or the
  caller does not read them all. Payments that arrive later on that day may be missing: leave a margin, and
  do not remind of invoices because of the day `through` itself.
  It reads with the caller's rights (`accounting:reader`) and does not judge how old the day may be.

"Today" is the day in the tenant's time zone. The versions of the account show who confirmed. The hook
`checkPayments` refuses a day to come in direct writes too, and attaching a day to an account without
`payment`. An account that is hidden, or lies outside the rooms of the module, is not counted: the module does
not see it.

| Error | Status | When |
|---|---|---|
| `accounting.bad_date` | 400 | `date` is not a day as `YYYY-MM-DD` |
| `accounting.date_in_future` | 422 | the day is to come |
| `accounting.not_a_payment_account` | 422 | the account has no `payment`, or is not in use |
| `accounting.no_payment_account` | 422 | no account in use has `payment` |

## Payables

A credit line on an account with `payables` becomes an open item with the direction `payable` when its entry is
finalized, for the `creditor` of the entry. It is cleared and reversed like a receivable, with the sides
swapped. An entry names a debtor or a creditor, not both.

**Money coming in starts blocked:** if the entry also debits an account with `payment`, its payables start with a block of
the module's account `ledger`, since such a line is mostly a refund and must not be sent back. Clear a refund with the line
of the credit note or the overpayment it pays back. If we do owe the amount, because our own payment came back
or the entry books an invoice too, the head of accounting takes the block off with a reason; the
clearing of the payment that came back then stays. Mark the bank accounts with `payment`, or refunds start
unblocked.

**Do not switch an account between `openItems` and `payables`.** Its older items stay what they are, and later
payments could no longer clear them. Use a second account.

`paymentBlock` on the entry, a reason, makes the item start blocked. The block belongs to the account that created the entry, whoever
finalizes it: a module that books for people takes it off with its own account. So whoever stops an invoice
somebody else drafted uses `blockPayment` after finalizing; `paymentBlock` would give the block to the author of the draft. `discounts` on the entry lists the cash discounts as
`{ "until": "<day>", "amount": "<decimal>" }`, amounts to deduct; the item takes them over. The module
does not deduct them itself; `bookPayment` does with `discount: true`.

| Operation | Who | Does |
|---|---|---|
| `blockPayment` `{ "item", "reason" }` | `create` on `PaymentBlock`: `accounting:paying`, `accounting:chief` | adds the caller's block, or changes its reason |
| `releasePayment` `{ "item", "by"?, "reason"?, "releasedBy"? }` | the owner of the block; any block (`by`) with a reason: the head of accounting | takes one block off; after the last one `PaymentReleased` names the day and the caller, or the account `releasedBy`, which only a module's account may give |
| `instructPayment` `{ "item", "key", "amount"?, "discount"?, "date"? }` | `create` on `PaymentInstructed`: `accounting:paying` | the payment is on its way; without `amount` all that is open less the discount. `discount` is an amount, or `true` for the best one that holds on `date`, only when it settles the item |
| `withdrawPayment` `{ "item", "key", "reason"? }` | `delete` on `PaymentInstructed`: `accounting:paying`; with a reason: the head of accounting | takes the instruction back. Only a module's account may leave out the reason |

The owner of a block is the account that acts in the order. A module that blocks and releases must do both with its own
account. All four take part in the caller's order and in explicit transactions.

An item is paid only once the payment is booked and cleared. When nothing is left open, the instruction goes by
itself. If a payment leaves something open, withdraw the instruction before the rest is instructed. In one
transaction, clear first and instruct then: the amount is checked against what is open at the end. A block stays
when an item is cleared, in case the clearing is taken back; the view of blocked payments leaves such items out.

The bank may have a payment already when it is withdrawn; the module cannot know. So a person says why, and each
reason stays at the item with day, key, amount, discount and account (`PaymentWithdrawn`), also when the payment is instructed
again. A module that hands payments to the bank reads there what was withdrawn without it.

A key is unique among the instructions in force. It is free again once the instruction is gone, so never use one
twice: a late answer of the bank would meet the wrong item. An instruction may also be attached directly, with the
same rights and checks.

| Error | Status | When |
|---|---|---|
| `accounting.payment_blocked` | 409 | the item has a block (`params.blocks`: how many) |
| `accounting.payment_instructed` | 409 | the payment is already instructed; also when its invoice is to be reversed or the item blocked |
| `accounting.not_payable` | 422 | the item is a receivable, or settled |
| `accounting.bad_instruction` | 422 | the amount is not positive, not in whole cents, with the discount more than is open, or in another currency |
| `value.not_unique` (kernel) | 409 | another item is instructed with the same key; `value.reserved` (409) while an open transaction does so |
| `accounting.not_instructed` | 409 | the item has no instruction with this key |
| `accounting.no_block` | 409 | the account has no block at the item |
| `accounting.not_allowed` | 422 | the caller may not block, not take off this block, or not withdraw |
| `accounting.bad_block` | 422 | a block attached directly names another account, or no reason |
| `accounting.bad_terms` | 422 | `paymentBlock` or `discounts` on an entry without a payable, or a discount without a valid day or amount, or a block without a reason |
| `accounting.two_parties` | 422 | the entry names a debtor and a creditor |
| `accounting.bad_account` | 422 | an account has `openItems` and `payables` |
| `accounting.not_a_receivable` | 422 | `invoiceData` is asked for a payable |

Two orders on one item at the same moment: one of them gets one of these errors, `order.retry`, or in transactions
`lock.held`, which only says that the item is in use. Read the item again before deciding.

## Rooms of fiscal years and desks

Three hooks create the rooms of fiscal years and desks and keep the assignments that give clerks and
tax advisors their access. They run as the module's account `system` and only as hooks; each
computes the assignments of the holders concerned from the data and writes only the difference, so
it can run several times in one order, in any order, and a second run writes nothing. An assignment
is a `base:Assignment` naming its profile (`accounting:desk`, `accounting:advisor`,
`accounting:advisor-base`) with `profileRooms = false`, lying in the room where it acts; the hooks
find a holder's assignments through the holder's end `assignments`, by profile and room, and the
module's rooms with the kernel's list of module rooms. They consider only the assignments the
module made, which the kernel marks with the origin `module:accounting`: an assignment of the same
profile made by hand is neither counted nor ended.

The kernel names in an object's `rooms` only the rooms the identity reads. The account `system`
reads the rooms below `accounting`, not the room `accounting` itself, so an assignment of
`accounting:advisor-base` shows no room to it; the hooks take such an assignment as one at the room
`accounting`, the only room where the module makes it. (Before 0.5.1 they passed it over, made
another one on every run and never ended them.)

The local names the hooks give the objects they create are made from ids (the year or desk of a
room; holder, profile and room of an assignment; an open item is named from its line, a clearing
from item, line and the number of the item's clearings so far), because the kernel keeps one set of
local names for an order and the orders of its hooks. So one order may create several fiscal years
or desks, or a mandate with its advisor and years. One limit remains: an object created, deleted and
created again in one order gets the same name twice (for example the assignment of a desk's clerk
who is linked, unlinked and linked again), and the kernel refuses that order with
`order.duplicate_ref`; make such changes in separate orders. The limit goes once the kernel keeps
local names per call of `order`.

An agent a person invited normally holds no profile of this module: profiles meant for people
(`assign: "person"`) and the assignments module code made are never copied to it, so the kernel refuses it
(`object.not_found` or `room.unknown`). It refuses as well to assign it such a profile by hand, and never lets
module code create or end an assignment in the agent's order (`grant.reserved`, 404); a person does it.

Deleting a fiscal year, a desk or a mandate is seen by a filter hook on leaving `@anyYear`,
`@anyDesk` or `@anyMandate` (filters every such object matches). It runs after the delete with
`deleted` and the object's `old` state, from which the hook takes the clerk, the advisor or the
mandates. A `before` hook on `delete` would not do: its handle is read-only.

- **`yearRoom`** runs after a fiscal year is created. It creates a room under `accounting/years`,
  named by the year, links it at the year's `room` in the same order, and then brings the advisors
  of the year's mandates in step, so a mandate linked before the year had a room is caught up.
  When the year is deleted, the advisors of its mandates lose the assignment at its room; the room
  stays. Answer `{ "id", "room", "created", "assigned", "ended" }`.
- **`syncDesk`** runs after a desk is created, after its `clerk` is linked or unlinked, and when it
  is deleted. The first time it creates a room under `accounting/desks`, named by the desk's name,
  and links it at the desk's `room` in the same order. For the desk's clerk, and for a clerk just
  unlinked, it keeps one assignment of `accounting:desk` at the room of each desk whose clerk they
  are, and ends any other. When the desk is deleted its clerk loses the assignment at its room; the
  room stays with its entries, where the head of accounting reaches them. Answer
  `{ "id", "assigned", "ended" }`.
- **`syncMandate`** runs after a mandate is created, after its `advisor` or `fiscalYears` are linked
  or unlinked, and when it is deleted. For the mandate's advisor, and for the advisor just
  unlinked, it assigns `accounting:advisor` at the room of every fiscal year of all their mandates
  and ends it at any other room, and keeps one assignment of `accounting:advisor-base` at the room
  `accounting` while they have a mandate. Two mandates for the same year keep the assignment until
  the last one is gone. Years without a room are left out. Answer `{ "id", "assigned", "ended" }`.

| Error | Status | When |
|---|---|---|
| `accounting.room_missing` | 409 | a room of the module is not found in the tenant; sync the module again |

Rooms are found through the end `room`, never by name; a renamed desk keeps its room's name. Only
the module's accounts may link or unlink `FiscalYear.room` and `Desk.room`; anyone else with
the right to write them gets the kernel's `placement.end_reserved` (409).

## Upgrade

The hook `upgrade` runs once per tenant when the module is activated (`activate`) and when a newer
version of it is brought into the tenant (`upgrade`), as the module's account `system`: nothing to
call by hand.

1. It freezes every finalized entry that is not frozen yet (with its lines and receipt).
2. Then it freezes every clearing that is not frozen yet.
3. It creates a room for every fiscal year that has none and links it, as `yearRoom` does.
4. It brings the assignments of the advisors in step, as `syncMandate` does: of the advisors of all
   mandates, and of every holder of an `advisor` or `advisor-base` assignment the module made, so
   assignments of holders without a mandate end, and so do the extra `advisor-base` assignments
   that 0.5.0 made on every sync. Coming from 0.3.0 or 0.4.0 there are none.
5. It looks for issuers. The issuer is the module's configuration, of which a tenant has one; data
   from before 0.3.0 may hold several. The hook deletes none and does not stop: it names them under
   `issuers`, and the head of accounting deletes all but one. Until then `invoiceData` answers
   `accounting.issuer_ambiguous`. It writes nothing for the issuer. The kernel does not enforce one
   issuer in such a tenant and warns about it at every server start until only one is left.

Balance is not checked again: every finalized entry was checked when it was finalized. The result
is `{ "frozenEntries", "frozenClearings", "yearRooms", "assigned", "ended", "issuers" }`;
`issuers` lists the ids of the issuers when there is more than one, and is empty otherwise. A
second run finds
nothing and writes nothing. Drafts are not touched, and no desks are created: drafts from before
0.5.0 stay in the room `accounting`, where the head of accounting works on them. The hook sees only
what the account `system` reads, the objects in the rooms of the module. The kernel runs it after
it has carried over the assignments of the tenant and before it applies the placement rules, so
the rules then find the rooms of the fiscal years and place the finalized entries there.

An upgrade works in sections, each an order of its own with the kernel's 10 seconds: one per step above, and one per 20
objects frozen. Coming from 0.5.1 or later it leaves out steps 1 and 2: everything is frozen already.
An activation needs further sections only if there is something to freeze. An object that does not become frozen ends the
upgrade with `accounting.not_frozen` (409). If a section fails with
`module.timeout`, the module stays held in that tenant (`module.upgrade_pending`), and the next sync goes on there.

`checkEntry`, `seal`, `openItems`, `syncItem`, `holdLine`, `checkClearing`, `checkItem`, `yearRoom`,
`syncDesk`, `syncMandate` and `upgrade` run only as hooks of the module (`hookOnly`): the kernel
refuses a direct call with `module.hook_only` (400), and called without the kernel's hook
parameters they answer `accounting.hook_only` (400).

## The module's accounts

The hooks and `backfillOpenItems` act as one of the module's two accounts. `ledger` grants nothing:
`checkEntry`, `seal`, `openItems`, `syncItem`, `holdLine`, `checkClearing`, `checkItem` and `backfillOpenItems`
act as it, and `clear`, `paymentsBooked`, `guardTaxRate`, `checkTaxRate` and `checkPayments` read as it. `system` may grant: only `yearRoom`, `syncDesk` and `syncMandate` act as it, and the
kernel runs `upgrade` and the placement rules as it. The kernel's type check warns about the three
hooks with `operation.grants_without_human`, since an operation acting as an account that may grant
should be started only by a person (`humanOnly`). An operation for hooks cannot be `humanOnly`;
the three only write what the data implies, and the kernel refuses them to create assignments in
the order of an agent a person invited (see above).

## Errors

Errors of the module carry `error_id`, `description`, `hint`, `params` and an HTTP
`status`. An operation name the component does not know answers
`accounting.unknown_operation` (404).

## Planned

**Planned**:

- `invoiceData` will read the debtor in its state at finalizing, once module code can read the
  links of a frozen entry in that state.
