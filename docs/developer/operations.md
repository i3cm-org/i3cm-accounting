# Operations and hooks

The operations and hooks are code in `ops/` (a WebAssembly component); they are declared in `i3cm/module.ts`. Operations are called with `POST /v1/modules/accounting/ops/<name>` and the caller's rights. The invoice data operation is described in [interfaces.md](interfaces.md#invoice-data).

## Finalizing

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

## Finalized entries stay unchanged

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

## Checks at the end of an order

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

## Open items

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

## Clearing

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

## Errors

Errors of the module carry `error_id`, `description`, `hint`, `params` and an HTTP
`status`. An operation name the component does not know answers
`accounting.unknown_operation` (404).

## Planned for kernel 0.12

Kernel 0.12 brings frozen objects: an object the kernel freezes can no longer be changed by anyone.
**Planned**, not yet on `main`:

- Finalizing stays the caller's action through `finalize`. When an entry becomes finalized, a hook of
  the module freezes the whole entry with its lines and receipt. The guard hooks that refuse changes
  to finalized entries today (`guardFinalized`, `guardLink`) are then no longer needed; the balance
  check stays.
- Clearings are frozen when they are created, so the hook that refuses changes to them goes away.
- Callers then see the kernel's error `object.frozen` (409) where they see `accounting.finalized` and
  `accounting.clearing_fixed` today.
- An upgrade step freezes entries that were finalized before, repeatably, and reports those that
  do not balance.
- Once an entry is frozen, the accounts, fiscal year and debtor it references can no longer be
  deleted. The second issuer is refused with the kernel's error for configuration objects instead of
  `accounting.issuer_exists`.
- Whether `invoiceData` will answer from the state at finalizing is still open.
- An operation to move a draft to another desk (see [../architecture.md](../architecture.md#planned-for-kernel-012)).
- New open items and clearings are created in the room `accounting`.
- No user profile may freeze; freezing an entry that is not finalized is refused.
- Open questions: how far the upgrade for existing data goes; whether the history of entries is
  visible to the head of accounting.
