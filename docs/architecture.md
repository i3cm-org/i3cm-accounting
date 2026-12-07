# Architecture

## Parts of the module

| Part | Path | Content |
|---|---|---|
| Manifest | `i3cm/module.ts` | name, required modules, rooms, profiles, the module's own account, named filters, operations, hooks |
| Types | `i3cm/types/accounting.ts` | accounts, fiscal years, journal entries and lines, mandates, debtors, the issuer, open items, clearings |
| Aspects | `i3cm/aspects/accounting.ts` | the views `journal`, `drafts`, `accounts`, `mandates`, `openItems` |
| Texts | `i3cm/i18n/{de,en}.ftl` | labels in German and English (error texts come from the code) |
| UI templates | `i3cm/ui/accounting.html` | snippets for journal entries, with the button "Finalize" |
| Code | `ops/` | a Cargo workspace: `logic/` (operations and hooks in plain Rust, tested without the kernel) and `component/` (the WebAssembly component the kernel runs) |

## Data model

| From | Reference | To |
|---|---|---|
| `JournalEntry` | `fiscalYear` | `FiscalYear` |
| `JournalEntry` | `debtor` | `Debtor` (a part of `base:Person`) |
| `JournalLine` (a part of its entry) | `entry`, `account` | `JournalEntry`, `Account` |
| `Mandate` | `advisor`, `fiscalYears` | `base:Carrier`, `FiscalYear` |
| `OpenItem` | `line`, `debtor` | `JournalLine` (debit), `Debtor` |
| `Clearing` | `item`, `by` | `OpenItem`, `JournalLine` (credit) |

The issuer stands alone; there is one per tenant. A journal entry carries its receipt as content.

- **Journal entries** are double-entry booking records with their lines as parts. A draft may be
  unbalanced. Finalizing sets the status to `finalized`; debit and credit then balance per currency,
  and the module freezes the entry with its lines and receipt at the end of that order, so nobody
  changes it any more ([decision 0001](decisions/0001-finalized-entries-never-change.md),
  [decision 0009](decisions/0009-freeze-finalized-entries.md)).
  Amounts are summed exactly ([decision 0002](decisions/0002-exact-decimal-amounts.md)).
- **Open items** are what a finalized debit line on an account marked with `openItems` still
  claims. Only the module's own account writes them ([decision 0003](decisions/0003-open-items-written-only-by-the-module.md)).
- **Clearings** settle open items with credit lines. A clearing is frozen when it is created
  (`@autoFreeze`); a wrong one is taken back with a negative amount
  ([decision 0004](decisions/0004-clearings-are-never-changed.md)).
- **Mandates** are to give a tax advisor read access to the finalized entries of the fiscal years
  they cover; for now they grant nothing (see Rights below)
  ([decision 0005](decisions/0005-advisor-access-through-mandates.md)).
- **Debtor** and **issuer** hold what an invoice needs. The operation `invoiceData` assembles the
  data of an invoice for an open item at the time of the call
  ([decision 0006](decisions/0006-invoice-data-read-at-call-time.md)); the module recommends no VAT
  category ([decision 0007](decisions/0007-no-default-vat-category.md)).

## Rooms

For now the module has one room, `accounting`. All its objects live there, except debtors,
which are parts of persons and live where the person lives.

## Rights and the module's own account

Rights come from the module's profiles (see [tenant-admin/README.md](tenant-admin/README.md)). On
kernel 0.12 rights carry no conditions, so on `main` every clerk reaches every entry in the room
`accounting`, and so does every profile that includes `accounting:clerk`, for example a
customizing module's. A tax advisor reads only the chart of accounts, and mandates grant no access
for now. Rooms per desk and per fiscal year will narrow this again (below). User profiles no longer
place or remove objects
([decision 0016](decisions/0016-profiles-without-conditions-before-rooms.md)).

The module has one account of its own, `system`, with the profile `accounting:keeper`. Some hooks
read and write as this account, so that their checks do not depend on what the caller can see and
nobody else can create or change open items. It is also the only account that freezes: its profile
carries the right `freeze` on entries, lines and clearings, and no profile for people does.

## Freezing

A frozen object refuses every change with the kernel's error `object.frozen` (409), for every
identity, administrators included; the kernel enforces this, not module hooks.

- **Finalized entries.** The filter hook `seal` runs when an entry enters the filter `@finalized`,
  in the order that set the status, whatever way it was set (the operation `finalize`, a direct
  order, an entry created as finalized). Acting as the module's account, it marks the entry to be
  frozen; at the end of the order the kernel freezes it with its lines and receipt. The caller who
  finalized stays the one who changed the entry. If the module's account cannot read the entry
  (for example outside the room `accounting`), the order is refused (`accounting.not_sealable`).
  The commit hook `checkEntry` also runs when an entry is frozen and refuses it unless the entry is
  finalized (`accounting.not_finalized`), so no draft entry is frozen, also not by an administrator
  with the right `freeze`. The module freezes only whole entries and has no hook on freezing a
  line: an identity with its own right `freeze` on lines could freeze a single line, which the
  module does not prevent.
- **Freezing needs the right on every type.** Freezing needs `freeze` on each explicit type of the
  object. The module's account has it on entries, lines and clearings only; if another module
  attaches a type of its own to an entry, finalizing that entry fails unless the module's account
  may freeze that type too.
- **Clearings** are frozen when they are created (`@autoFreeze` on the type); this needs no right.
- **What stays free:** references held by other objects, such as an open item's `line`, a
  clearing's `by` pointing to a line, or a link from another module's object to an entry.
- **What can no longer be deleted:** the accounts, fiscal year and debtor of a frozen entry, the line
  of a clearing, and an open item with clearings.
- **Existing data.** The module's `activate` and `upgrade` hook freezes, in one go per tenant, every
  finalized entry not frozen yet and then every clearing not frozen yet, as the module's account. A
  second run finds nothing and writes nothing. The hook has the kernel's deadline for module code, 10 seconds per order; a tenant with very many finalized entries and clearings may need more time, and then the upgrade fails and the module stays held.

The head of accounting (`accounting:chief`) holds the right `history` (earlier versions) on entries,
lines, open items and clearings; no other profile does. The kernel does not yet check this right
when versions are read.

## How the code runs

The kernel calls the component with the name of an operation or hook and its parameters as JSON.
The component hands the call to the logic crate, which talks to the kernel only through a small
`Host` trait: read an object, follow a reference end, query a type with a filter, check a right,
send an order, act as the module's account. All calls carry the rights of the identity the kernel
gives: the caller's, or the module's own account where a hook or operation acts as it (see above).
Hooks in the phase `commit` check the end state of an order, so an order is accepted or refused as
a whole. See [developer/operations.md](developer/operations.md).

## Dependencies

Requires only `base`. The advisor of a mandate is a `base:Carrier`; a debtor is a part of a
`base:Person`. The templates module (`tpl`) is not required; it only uses the answer of
`invoiceData` to make invoice documents.

## Planned

Kernel 0.12 takes rights only from rooms. **Planned**, not yet on `main`:

- **Rooms for fiscal years and desks.** Each fiscal year gets a room; a new type for desks (a place
  where a clerk books) gets one room per desk. Drafts live in the room of the desk they were made at;
  a finalized entry is placed in the room of its fiscal year as well. Clerks and tax advisors get
  their rights at these rooms instead of at the module's room
  ([decision 0008](decisions/0008-rooms-for-desks-and-years.md)).
- **`invoiceData` at the state of finalizing.** The operation is to read the debtor of a frozen entry
  in its state when the entry was frozen, as soon as module code can read links at that state.
- **Configuration.** The issuer becomes the module's configuration object, one per tenant
  ([decision 0014](decisions/0014-one-issuer-per-tenant.md)).
- **Personal data.** The debtor's `number`, `name`, address, `email` and `vatId` are personal data;
  they can be blanked on request as the kernel provides.
