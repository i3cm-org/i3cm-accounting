# Architecture

## Parts of the module

| Part | Path | Content |
|---|---|---|
| Manifest | `i3cm/module.ts` | name, colour start number, required modules, rooms, profiles, the module's own accounts, placement rules, named filters, operations, hooks, pages |
| Types | `i3cm/types/accounting.ts` | with their default views and icon weights: accounts, fiscal years, desks, journal entries and lines, mandates, debtors, creditors, the issuer, open items with payment blocks, releases, instructions and withdrawals, clearings, tax rates, payments booked |
| Aspects | `i3cm/aspects/accounting.ts` | the views `journal`, `drafts`, `accounts`, `mandates`, `openItems`, `payables`, `blockedPayments`, `instructedPayments`, `desks`, `payments`, `paymentDays`, `taxRates`, each with the icons of the types it shows |
| Texts | `i3cm/i18n/{de,en}.ftl` | labels in German and English (error texts come from the code) |
| UI templates | `i3cm/ui/accounting.html` | snippets for journal entries, with the button "Finalize"; the pages `access` and `setup` |
| Icons | `i3cm/ui/icons/` | one SVG per type |
| Code | `ops/` | a Cargo workspace: `logic/` (operations and hooks in plain Rust, tested without the kernel) and `component/` (the WebAssembly component the kernel runs) |

## Data model

| From | Reference | To |
|---|---|---|
| `JournalEntry` | `fiscalYear` | `FiscalYear` |
| `JournalEntry` | `debtor` | `Debtor` (a part of `base:Person` or `base:Company`) |
| `JournalEntry` | `reverses` | `JournalEntry` |
| `JournalLine` (a part of its entry) | `entry`, `account` | `JournalEntry`, `Account` |
| `FiscalYear` | `room` | `base:Room` (linked by the module) |
| `Desk` | `clerk`, `room` | `base:Carrier`, `base:Room` (linked by the module) |
| `Mandate` | `advisor`, `fiscalYears` | `base:Carrier`, `FiscalYear` |
| `OpenItem` | `line`, `debtor` | `JournalLine` (debit), `Debtor` |
| `Clearing` | `item`, `by` | `OpenItem`, `JournalLine` (credit) |

The issuer stands alone: it is the module's configuration object (`base:ModuleConfig`), of which the kernel allows one per tenant ([decision 0014](decisions/0014-one-issuer-per-tenant.md)). A journal entry carries its receipt as content.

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
- **Desks** are places where a clerk books. Each desk has a room; drafts made at the desk lie there
  ([decision 0008](decisions/0008-rooms-for-desks-and-years.md)).
- **Mandates** give a tax advisor read access to the fiscal years they cover and their finalized
  entries, through the rooms of these years
  ([decision 0005](decisions/0005-advisor-access-through-mandates.md),
  [decision 0015](decisions/0015-advisor-rights-at-year-rooms.md)).
- **Debtor** and **issuer** hold what an invoice needs. The operation `invoiceData` assembles the
  data of an invoice for an open item at the time of the call
  ([decision 0006](decisions/0006-invoice-data-read-at-call-time.md)); the module recommends no VAT
  category ([decision 0007](decisions/0007-no-default-vat-category.md)).

## Rooms

The module declares three rooms: `accounting`, and below it `accounting/desks` and
`accounting/years`. The module's account `system` creates one room per desk under `accounting/desks` and one
per fiscal year under `accounting/years`, named by the desk's name or the year. It finds a room
through the object's end `room`, never by its name: room names need not be unique, and a room
keeps its name when the desk is renamed.

| Object | Lies in |
|---|---|
| Account, fiscal year, desk, mandate, issuer, open item, clearing, tax rate | `accounting` (where it was created) |
| Fiscal year | also its own room (rule `yearInRoom`) |
| Desk | also its own room (rule `deskInRoom`) |
| Draft | where it was created: the room of a desk, or `accounting` for drafts of the head of accounting and drafts from before 0.5.0 |
| Finalized entry | also the room of its fiscal year (rule `finalizedInYear`; the room `accounting` if the year has none) |
| Journal line | wherever its entry lies (a part of the entry) |
| Debtor | where the person or company lies (a part of `base:Person` or `base:Company`) |

The placement rules are declared in `i3cm/module.ts` (`placements`); the kernel applies them at the
end of every order as the module's first account, `system`. The ends `FiscalYear.room` and `Desk.room` decide where
the kernel places objects, so only an order in the identity of one of the module's accounts may link or
unlink them; anyone else, administrators included, gets the kernel's `placement.end_reserved`
(409). Both ends are required: the hooks that create a fiscal year's or a desk's room link it in
the same order.

## Rights and the module's own account

Rights come from the module's profiles (see [tenant-admin/README.md](tenant-admin/README.md)) and act
at rooms and every room below. No right carries a condition, and no profile for people places,
removes or freezes objects.

- **Clerks** need two profiles: `accounting:clerk`, assigned by the tenant administrator without a
  room (its rights act at the rooms they name: `accounting`, and the root room for debtors), for
  accounts, fiscal years, debtors, open items and clearings; and
  `accounting:desk` at the room of their desk, assigned by the module, for entries and lines.
  A clerk reaches only the entries of their own desk; `desk` alone reads no account.
- **The head of accounting** (`accounting:chief`, assigned without a room like `clerk`) works at the
  room `accounting` and so reaches every desk room and year room below it; they read debtors and
  carriers in the root room.
- **Tax advisors** get `accounting:advisor` at the room of each fiscal year their mandates cover and
  `accounting:advisor-base` (the chart of accounts) at the room `accounting` while they have a
  mandate, both assigned by the module. A finalized entry lies in its year's room; drafts never do,
  so an advisor reaches no draft and no desk room. The advisor does not read the mandate itself.
- `desk`, `advisor` and `advisor-base` are marked `assign: "data"`: they come from the data, and the
  tenant administrator does not assign them by hand. `desk` and `advisor` name no room in their
  rights; they act at the room of the assignment.

The module has two accounts of its own. Some hooks read and write as one of them, so that their
checks do not depend on what the caller can see and nobody else can create or change open items.

- **`system`** (profile `accounting:keeper`) comes first: the kernel runs the placement rules and
  the module's `activate` and `upgrade` hook as this account. It is the only account that places
  and assigns: its profile carries `place` on every type, because an entry goes to the room of its
  year with whatever other modules attached, and `remove` on entries, lines, fiscal years and desks,
  writes desks and fiscal years to link their rooms, creates rooms (`create` on `base:Room` in the
  room `accounting`, which covers the module rooms below it; a new room needs no `place` or `remove`
  on rooms) and assignments (`grant` on `base:Assignment`), and reads carriers in the root room to
  find their assignments. It holds every right of `desk`, `advisor` and `advisor-base` itself, as
  the kernel requires of whoever assigns a profile, and `freeze` on entries, lines and clearings
  for the upgrade.
- **`ledger`** (profile `accounting:ledger`) grants nothing. The hooks on entries, open items and
  clearings and the operation `backfillOpenItems` act as it, and `clear` and `suggestItems` read as it: it reads accounts, fiscal years,
  entries, lines, clearings, tax rates, the days payments are booked up to, desks and their rooms in the room `accounting` and debtors, creditors and carriers in the root room, creates and
  writes open items and their payment blocks, releases and withdrawals, takes instructions off cleared items and for the head of accounting, creates the clearings of reversing entries, holds credit lines while they are
  cleared (the kernel asks for `write` on lines for that; the module writes none), and freezes finalized entries with
  their lines.

Only the hooks `yearRoom`, `syncDesk` and `syncMandate` act as `system`. The kernel's type check
warns about them (`operation.grants_without_human`): an operation that acts as an account which may
grant should be one only a person starts (`humanOnly`). These three run only as hooks, and an
operation for hooks cannot be `humanOnly`. They are safe nevertheless: they only write what the
data of desks, mandates and fiscal years implies, and the kernel never lets module code create an
assignment in the order of an agent a person invited (`grant.reserved`), so such an agent cannot
gain or hand out rights through them.

### Keeping assignments in step

| Hook | When | What it does |
|---|---|---|
| `yearRoom` | after a fiscal year is created; when one is deleted | creates the year's room under `accounting/years` and links it at `room`, then brings the advisors of the year's mandates in step. When the year is deleted, they lose the assignment at its room; the room stays |
| `syncDesk` | after a desk is created, after its `clerk` is linked or unlinked; when one is deleted | creates the desk's room under `accounting/desks` the first time and links it; gives the clerk `desk` at the room of each of their desks and ends it elsewhere, for the current and the former clerk. Deleting the desk ends the assignment; the room stays with its entries, where the head of accounting reaches them |
| `syncMandate` | after a mandate is created, after its `advisor` or `fiscalYears` are linked or unlinked; when one is deleted | for the advisor, and an advisor just unlinked: `advisor` at the rooms of all years of their mandates, `advisor-base` at `accounting` while they have one. Two mandates for the same year keep the assignment until both are gone |

Deleting is seen by filter hooks on leaving the filters `@anyYear`, `@anyDesk` and `@anyMandate`,
which every fiscal year, desk and mandate matches: they run after the delete, with the object's
old state, and may write (a `before` hook may not). Each hook computes the assignments of the
holders concerned from the data and writes only the difference, so it may run several times in one
order and in any order: a mandate linked before its year has a room is caught up when the year's
room is created. An assignment names its profile by name (`accounting:desk`); the hooks find a
holder's assignments through its end `assignments`, by profile and room, and consider only those
the module made: the kernel marks them with the origin `module:accounting`. An assignment a tenant
administrator made by hand is never ended by the module. All three run as the account `system` and
only as hooks.

## Freezing

A frozen object refuses every change with the kernel's error `object.frozen` (409), for every
identity that may write it, administrators included; the kernel enforces this, not module hooks.

- **Finalized entries.** The filter hook `seal` runs when an entry enters the filter `@finalized`,
  in the order that set the status, whatever way it was set (the operation `finalize`, a direct
  order, an entry created as finalized). Acting as the module's account `ledger`, it marks the entry to be
  frozen; at the end of the order the kernel freezes it with its lines and receipt. The caller who
  finalized stays the one who changed the entry. If the account `ledger` cannot read the entry
  (for example outside the rooms of the module), the order is refused (`accounting.not_sealable`).
  The transaction hook `checkEntry` also gets the entries an order froze and refuses one unless the entry is
  finalized (`accounting.not_finalized`), so no draft entry is frozen, also not by an administrator
  with the right `freeze`. The module freezes only whole entries and has no hook on freezing a
  line: an identity with its own right `freeze` on lines could freeze a single line, which the
  module does not prevent.
- **Freezing needs the right on every type.** Freezing needs `freeze` on each explicit type of the
  object. The module's accounts have it on entries, lines and clearings only; if another module
  attaches a type of its own to an entry, finalizing that entry fails unless the account `ledger`
  may freeze that type too.
- **Clearings** are frozen when they are created (`@autoFreeze` on the type); this needs no right.
- **What stays free:** references held by other objects, such as an open item's `line`, a
  clearing's `by` pointing to a line, or a link from another module's object to an entry.
- **Deleting** is checked by the module itself, not left to the freeze: `guardDelete` runs before
  entries, clearings, open items, accounts and fiscal years are deleted and lets go only drafts and
  unused accounts and years ([decision 0020](decisions/0020-the-module-guards-deletion.md)).
- **Existing data.** The module's `activate` and `upgrade` hook freezes, in one go per tenant, every
  finalized entry not frozen yet and then every clearing not frozen yet, as the account `system`.
  Then it creates a room for every fiscal year without one and assigns the advisors from their
  mandates. It creates no desks. A second run finds nothing and writes nothing. The hook has the kernel's deadline for module code, 10 seconds per order; a tenant with very many finalized entries and clearings may need more time, and then the upgrade fails and the module stays held.

The head of accounting (`accounting:chief`) holds the right `history` (earlier versions) on entries,
lines, open items and clearings; no other profile does. The kernel asks for it when earlier
versions are read; the version in which an entry was frozen is read without it.

## How the code runs

The kernel calls the component with the name of an operation or hook and its parameters as JSON.
The component hands the call to the logic crate, which talks to the kernel only through a small
`Host` trait: read an object, follow a reference end, query a type with a filter, check a right,
send an order, act as one of the module's accounts. All calls carry the rights of the identity the kernel
gives: the caller's, or one of the module's own accounts where a hook or operation acts as it (see
above). The handlers of hooks are marked `hookOnly`: the kernel runs them only as hooks.
Hooks in the phase `transaction` check the end state of an order, once per type with the list of the
changed objects, so an order is accepted or refused as a whole. See [developer/operations.md](developer/operations.md).

## Dependencies

Requires only `base`. The clerk of a desk and the advisor of a mandate are `base:Carrier`s; a
debtor is a part of a `base:Person` or `base:Company`. Rooms are `base:Room`s and assignments `base:Assignment`s. The templates module (`tpl`) is not required; it only uses the answer of
`invoiceData` to make invoice documents.

## Pages, icons and colours

The work is done in the views. Two pages serve administration
([decision 0017](decisions/0017-administration-pages-and-icons.md)): `access` (user administration,
for the head of accounting: mandates and desks, the sources of the profiles `advisor` and `desk`)
and `setup` (module administration, for every reader: chart of accounts, fiscal years, issuer; only
the head of accounting writes). Each page holds a short text pointing to the views, since the kernel
offers no way to show a view inside a page. The server lists the pages (`GET /v1/ui/pages`), and
the kernel's frame places both under **Administration** in the tree. The types bring a default
view with their icon and the view they open in
([decision 0019](decisions/0019-types-bring-a-default-view.md)); the debtor and the issuer, which
no view shows, have none. Each view names an icon per type it shows, which replaces the type's icon
there; a view has no icon of its own, for the kernel offers no place for one. Each type carries an
icon weight (50, the debtor 10). The module's colour start number is 11. The module ships no fixed
colours.

## Planned

**Planned**:

- **Classes for states.** Draft and finalized entries, open, partly paid and cleared items, and open
  and closed years are to be marked with classes for states once the colour scheme names them; the
  templates name none yet.
- **`invoiceData` at the state of finalizing.** The operation is to read the debtor of a frozen entry
  in its state when the entry was frozen, as soon as module code can read links at that state.
- **Personal data.** The debtor's `number`, `name`, `contactName`, address, `email`, `vatId` and `iban` are personal data;
  they can be blanked on request as the kernel provides.
