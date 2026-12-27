# i3cm-accounting

Due to limitations in my Claude plan, work on the next milestone is paused: this repo contains the current implementation plus the spec and decisions for the next milestone; its implementation will be delivered soon.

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

The accounting module of i3cm, namespace `accounting:`. It provides double-entry bookkeeping: a
chart of accounts, fiscal years, and journal entries with their debit and credit lines. An entry is
a draft until it is finalized; a finalized entry must balance debit and credit in every currency.
Finalizing freezes the entry with its lines and receipt, and a clearing is frozen when it is
created: from then on the kernel refuses every change to them, for everyone. Clerks book at desks,
each with a room of its own; a tax advisor reads the fiscal years covered by their mandates.
Receivables are kept as open items, settled by clearings, and the operation `invoiceData` answers
the data of an e-invoice for an open item.

The module requires kernel 0.13.0 (from its pre-release 0.13.0-beta.1) or later and only the module `base`. It uses assignments as
objects (`base:Assignment`), placement rules (`placements`), `assign` on profiles, rights without a
room in profiles, pages per level, the module configuration type `base:ModuleConfig` (with the error
`config.exists` and `GET /v1/modules/accounting/config`), default views and icon weights on types,
icons on views and the colour start number. An earlier kernel refuses to install the package
(`module.kernel_too_old`). This repository holds
the declarative part (types, views, texts) and the code (`ops/`, a WebAssembly component).

## Rights through rooms

Rights act at rooms and every room below. The module keeps one room per desk and one per fiscal year,
below its room `accounting`, and creates them itself. Drafts lie in the room of the desk they were
made at; a finalized entry lies also in the room of its fiscal year.

- **Desks.** The head of accounting creates a desk for each clerk. A clerk needs two things that
  belong together: the profile `accounting:clerk`, assigned by the tenant administrator without a
  room (see below), and a desk, at whose room the module assigns `accounting:desk`. A clerk reaches
  only the entries of their own desk. Deleting a desk ends the assignment; the room stays with its
  entries, where the head of accounting reaches them.
- **Fiscal year rooms and mandates.** For each mandate the module assigns the tax advisor
  `accounting:advisor` at the rooms of the covered years (the year and its finalized entries) and
  `accounting:advisor-base` at the room `accounting` (the chart of accounts). Unlinking a year or
  deleting the mandate ends that access. An advisor never reaches a draft or a desk, and no longer
  reads the mandate itself.
- **The head of accounting** (`accounting:chief`) works at the room `accounting` and reaches every
  desk and year room.
- **Assign the profiles for people without a room** (at the root, `profileRooms`): each right then
  acts at the room the profile names, the room `accounting` or the root room. `accounting:clerk`
  reads debtors and `accounting:chief` also reads carriers in the root room; assigned at the room
  `accounting`, every right of the profile acts only there, and the head of accounting can no
  longer link a desk's clerk or a mandate's advisor (`object.not_found`).
- Only the module links a desk's or a fiscal year's room; anyone else gets
  `placement.end_reserved` (409).
- The module keeps only the assignments it made itself (the kernel marks them with the origin
  `module:accounting`); an assignment a tenant administrator made by hand stays as it is. Versions
  before 0.5.0 made no assignments, so there are none without that origin to take over.

## Agents

- An agent a person invited gets a copy of that person's rights, but never a profile meant for
  people (`assign: "person"`): `accounting:reader`, `accounting:clerk` and `accounting:chief` are
  not copied, nor the assignments the module makes (`desk`, `advisor`, `advisor-base`). Such an
  agent normally reaches nothing in accounting and gets `object.not_found` or `room.unknown`.
- The kernel refuses to assign such a profile to an agent a person invited by hand (`grant.reserved`, 404), and to let
  module code create or end an assignment in the agent's order. A person does it.
- Agent accounts that no person invited, with assignments a tenant administrator made, are not
  affected: they work like any other account.

## Frozen entries and clearings

- A finalized journal entry is frozen at the end of the order that finalizes it, whatever way the
  status was set. Changing, deleting, adding or removing a line, a new receipt, and relinking the
  account, fiscal year or debtor are refused with the kernel's error `object.frozen` (409). A
  correction is a reversing entry.
- A clearing is frozen when it is created; a wrong one is taken back by a clearing with the negative
  amount.
- Finalized entries, clearings and open items are never deleted, nor are accounts and fiscal years
  with entries and debtors a finalized entry names (`accounting.not_deletable`, 409).
- Freezing an entry that is not finalized is refused with `accounting.not_finalized` (409). No
  profile for people may freeze; the module's own account does it. If another module attaches a
  type of its own to an entry, the module's account needs `freeze` on that type as well, or
  finalizing the entry fails.
- **Change for callers in 0.4.0:** `object.frozen` replaces the module's errors
  `accounting.finalized` and `accounting.clearing_fixed`.
- **Upgrading from 0.3:** the module upgrade freezes all entries finalized before and all clearings,
  in one go per tenant, within the kernel's 10-second deadline for module code. A second run changes
  nothing. See [operating the module](docs/operator/README.md#upgrades).
- A module that sends invoices made from this module's data should freeze the invoice document in
  the order that sends it; this module does not send invoices itself.

## The issuer is the module's configuration

The issuer of invoices (`accounting:Issuer`) is the module's configuration object in the tenant: a
subtype of the kernel's `base:ModuleConfig`. The kernel allows at most one per tenant and refuses a
second one with `config.exists` (409); `GET /v1/modules/accounting/config` answers it to whoever
may read it. It lies in the room `accounting`: `accounting:reader` reads it, the head of
accounting creates, changes and deletes it.

- **Change for callers in 0.5.0:** `config.exists` replaces the module's error
  `accounting.issuer_exists`.
- An issuer from before 0.5.0 becomes the configuration object without anyone touching it; the
  upgrade writes nothing for it.
- A right on the configuration names both types, `accounting:Issuer` and `base:ModuleConfig`: the
  colour scheme chosen for the module (`colorScheme`) belongs to `base:ModuleConfig`.
- Data from before 0.3.0 may hold several issuers. The upgrade deletes none: it names them in its
  result (`issuers`) and goes on; `invoiceData` answers `accounting.issuer_ambiguous` until the head
  of accounting has deleted all but one. The kernel does not enforce one issuer in such a tenant and
  warns about it at every server start until only one is left.

## Pages, icons and colours

The module's work is in its views (`journal`, `drafts`, `accounts`, `mandates`, `openItems`,
`desks`). Beside them it declares two administration pages. Each page holds a short text that says
where the data is kept and points to the views: the kernel offers no way to show a view inside a
page.

| Page | Level | Shown to | Content today |
|---|---|---|---|
| `access` "Mandates and desks" | user administration | holders of `accounting:chief` | a text pointing to the views `mandates` and `desks`, from which the module assigns `accounting:advisor`, `accounting:advisor-base` and `accounting:desk` |
| `setup` "Accounts, years and issuer" | module administration | holders of `accounting:reader` (clerks and the head of accounting included) | a text pointing to the chart of accounts, the fiscal years and the issuer; only the head of accounting changes them |

The server lists the pages a caller may see (`GET /v1/ui/pages`), and the kernel's frame places them
by level: both pages appear under **Administration** in the tree, `access` for the head of
accounting and `setup` for every reader (tenant administrators see both). A page is only shown;
every change is still checked against the caller's rights. The kernel's generic page "Profiles of a
module" is not listed yet; it is meant to offer only the profiles assigned to persons (`reader`,
`clerk`, `chief`), and `access` is its counterpart for the profiles the module assigns from data.

The types bring a default view with their icon (`@defaultView`): search hits and mixed lists show
their objects with it, and the search finds only types that have one. Each default view names the
view the object opens in; journal lines and clearings have no view of their own, and the debtor and
the issuer, which no view shows, have no default view. Every view names an icon for each type it
shows (`icons`), which replaces the type's icon there. The icons of the types are in
`i3cm/ui/icons/`, drawn in `currentColor` only, so they follow the colour scheme; the packer checks
them and puts them into the package. A view has no icon of its own: the kernel offers no place for
one. Icon weights: 50, and 10 for the debtor, which is part of a person or company and stands
behind its icon. The module's colour start number is 11 (`color.start`).

**Planned:** classes for states (draft and finalized entries; open, partly paid and cleared items;
open and closed years) once the colour scheme names them. The module ships no fixed colours.

## Upgrading from 0.3 or 0.4

The upgrade to 0.5.0 runs in one go per tenant: it freezes the entries finalized before and all
clearings (nothing left to do after 0.4.0), gives every fiscal year its room, and assigns the tax
advisors from their mandates. A second run changes nothing. Then, by hand:

1. Assign `accounting:clerk` and `accounting:chief` again, without a room (the kernel does not carry
   them over), and a customizing module's profile that includes `accounting:clerk`, such as a
   treasurer.
2. As the head of accounting, create a desk for each clerk (and for the treasurer). The upgrade
   creates no desks.
3. Drafts from before stay in the room `accounting`; only the head of accounting reaches them there.
4. If the upgrade's result names several `issuers`, delete all but one as the head of accounting.

See [setting up a tenant](docs/tenant-admin/README.md#moving-a-tenant-to-kernel-012-and-accounting-050).

**Changes in 0.5.1.** The module needs kernel 0.12.8 or later, and its code is built against the
kernel's interface of that version.

- A tax advisor holds one assignment of `accounting:advisor-base`, which ends with their last
  mandate. 0.5.0 did not recognise this assignment (the module's account does not read the room
  `accounting`, where it lies), made another one on every change of a mandate and never ended them.
  The upgrade to 0.5.1 ends the extra ones and those of advisors without a mandate.
- Several fiscal years or desks, or a mandate with its advisor and years, can be created in one
  order (0.5.0 failed with `order.duplicate_ref`).
- The documentation now says to assign `accounting:clerk` and `accounting:chief` without a room;
  assigned at the room `accounting`, the head of accounting cannot link clerks or advisors. If
  `accounting:clerk` or `accounting:chief` (or a profile that includes them, such as a treasurer)
  is assigned at the room `accounting`, remove that assignment and assign the profile again without
  a room.

**Changes in 0.5.2.** No change in behaviour and no data changes; the upgrade hook finds everything
in place from 0.5.1. The documentation states a known limit of `clear`: the name of a new clearing
counts only the clearings the caller can read, so a caller who cannot read all clearings of an open
item may make the kernel refuse an order that clears the item twice with the same line
(`order.duplicate_ref`); clerks and the head of accounting read all clearings (see
[operations](docs/developer/operations.md)). The CI checks that `ops/wit/module.wit` is the
interface file of the kernel named by `minKernel`.

**Changes in 0.5.3.** The module itself refuses to delete finalized entries, clearings, open items,
accounts with journal lines and fiscal years with entries (`accounting.not_deletable`, 409; see
[operations](docs/developer/operations.md#what-is-never-deleted)). Until now only the kernel's freeze
and its rules on references stood in the way. Drafts are deleted as before. Account numbers and
names, desk names, and the document number and text of entries are in the full-text search; the kernel
rebuilds the index of the module's types in the background after the upgrade. No data changes.

**Changes in 0.6.0.** The module needs kernel 0.13. The checks at the end of an order run once per type
(phase `transaction`) instead of once per object ([decision
0021](docs/decisions/0021-checks-once-per-order.md)). No data changes. Newly refused:

- in a closed fiscal year, deleting a line of a draft, changing its receipt or debtor, and moving a
  draft into or out of the year (`accounting.year_closed`);
- creating or changing an entry the module's account cannot read, outside the rooms of the module or
  hidden (`accounting.not_checkable`).

**Changes in 0.6.1.** Linking or unlinking the debtor of an entry the module's account cannot read is
refused as well (`accounting.not_checkable`); until now such an entry in a closed year could still change
its debtor. No data changes.

**Changes in 0.13.1.** No data changes.

- The upgrade and the hooks on desks, mandates and years no longer read every entry of a fiscal year, or of the user
  account of a clerk or advisor, to find its room or assignments (a hook still does before the first assignment of an
  account); in a database restored from a dump, without statistics, that could take longer than the kernel allows
  (`module.timeout`).
- It works in sections with 10 seconds each, instead of 10 seconds for all of it, and coming from 0.5.1 or later it no
  longer searches all entries for something to freeze. See [Upgrades](docs/operator/README.md#upgrades).
- Kernel 0.13.0-beta.2 still answers module code for an object its order deleted; the module treats it as deleted.

**Changes in 0.13.0.** No data changes. Needs kernel 0.13.0-beta.1 or later.

- `withdrawPayment` asks a person for a `reason`, which stays at the open item (new type `PaymentWithdrawn`).
  Accounts of modules withdraw as before. `accounting:chief` loses the right `delete` on `PaymentInstructed`: the head
  of accounting withdraws through the operation, no longer by detaching the type.
- `suggestItems` finds the open items a payment may be meant for, by document number, bank account and amount. `Debtor` and
  `Creditor` can carry an `iban` for it.
- The copy of an entry (`clone` in an order) is a draft: it is not booked, no invoice and reverses nothing. Clearings, open
  items, desks and fiscal years cannot be copied (`object.no_clone`). The copy of a person or company is neither debtor nor
  creditor.
- `PaymentReleased` names the account in the attribute `releasedBy`, no longer by the reference `by`, which would keep the
  account from ever being deleted. Releases made before this version no longer show who made them.
- Kernel 0.13.0-beta.1 refuses to delete what a live object refers to, such as the debtor of a draft or the clerk of a desk
  ([What is never deleted](docs/developer/operations.md#what-is-never-deleted)).
- `bookPayment` takes at most 30 open items, 15 with a discount (before: 40 and 20), as reversing a payment of 40 sometimes
  took longer than the kernel allows.
- **Fixed:** an entry carrying a type of another module, such as a task that is done, could not be finalized
  (`placement.denied`).
- Upgrade the kernel first, then the module: kernels before 0.13.0-beta.1 do not take this version.

**Changes in 0.12.0.** No data changes.

- `bookPayment` books a payment received or made and clears the open items it pays in one step, with cash discount and a
  key against booking twice ([decision 0031](docs/decisions/0031-a-payment-is-booked-in-one-step.md)).
- An invoice paid with a discount through `bookPayment` is reversed only after its payment.

**Changes in 0.11.0.** No data changes.

- What we owe: credit lines on accounts with `payables` become open items for a supplier (new type `Creditor`), cleared
  and reversed like receivables, with a view "Payables". `@unpaid` still lists receivables only
  ([decision 0030](docs/decisions/0030-what-we-owe-is-an-open-item.md)).
- Payables can be blocked for payment, released and instructed (`blockPayment`, `releasePayment`,
  `instructPayment`, `withdrawPayment`); new profile `accounting:paying` for modules that pay. An entry can carry
  the cash discounts of the supplier.

**Changes in 0.10.0.** No data changes. Needs kernel 0.13.0-alpha.3 or later.

- **Fixed:** on kernel 0.13.0-alpha.3 two explicit transactions ending at the same moment could use the same credit
  line twice, so a payment settled more than its amount. Do not run 0.8.0 or 0.9.0 on that kernel with clearings
  in explicit transactions.
- **Fixed:** kernel 0.13.0-alpha.3 lets the target of a frozen object be deleted. A debtor a finalized entry names
  stays (`accounting.not_deletable`), or `invoiceData` would lose its data.
- Upgrade the kernel first, then the module: kernel 0.13.0-alpha.1 does not start with this version.
- Tax rates by class and day: new type `TaxRate`, view "Tax rates", operation `taxRate`. The head of accounting enters
  the rates; none are included. A journal line can carry its own VAT (`taxCategory`, `taxRate`,
  `exemptionReason`), which `invoiceData` takes before that of the revenue account
  ([decision 0028](docs/decisions/0028-tax-rates-by-class-and-day.md)).
- Payments booked up to a day: accounts marked with `payment` (bank, cash box), operation `confirmPayments` with a
  button in the view "Payments", and `paymentsBooked` for modules that write reminders
  ([decision 0029](docs/decisions/0029-payments-booked-up-to-a-day.md)).

**Changes in 0.9.0.** No data changes.

- An entry can wait for its invoice: with `invoiceState` `pending` it stays a draft
  (`accounting.invoice_pending`) until an invoicing module sets `issued`
  ([decision 0026](docs/decisions/0026-an-entry-can-wait-for-its-invoice.md)).
- Modules can book with their own account at a desk of their own: new profile `accounting:booking`. Such
  entries name in `issuedBy` who caused them, or finalizing fails with `accounting.missing_issuer`; this
  also holds for desks that already belong to such an account
  ([decision 0027](docs/decisions/0027-modules-book-at-a-desk.md)).

**Changes in 0.8.0.** No data changes.

- A reversing entry names the entry it takes back (`JournalEntry.reverses`). Finalizing it settles the
  open items in the same order; the clearings carry the kind `reversal`, and the open
  item is marked `reversed`, which tells a reversed invoice from a paid one. What was paid on it stays as credit. The operation `reverse` writes such an entry
  ([decision 0024](docs/decisions/0024-a-reversing-entry-names-what-it-reverses.md)).
- **Fixed:** two clearings at the same moment could use the same credit line twice, so a payment settled
  more than its amount. Orders that use one line now run one after the other.
- `invoiceData` sends VAT as booked, in `totals.taxes`, if it differs by a cent from the computed VAT, as
  with prices that include VAT ([decision
  0025](docs/decisions/0025-vat-is-invoiced-as-booked.md)).

**Changes in 0.7.0.** No data changes.

- A debtor can be a company: `accounting:Debtor` attaches to a `base:Company` as well as to a
  `base:Person` ([decision 0022](docs/decisions/0022-a-company-can-be-a-debtor.md)). Without a `name` of
  its own, the debtor appears on invoices under the company's name. A path, filter or grouping rule at
  `accounting:Debtor` can no longer name attributes of the person, such as `lastName`;
  the same holds for types of other modules that require `Debtor`.
- New at the debtor: `contactName`, the contact person; `invoiceData` answers it as `buyer.contact`.
- `clear` needs read only on the open item and the credit line; a clerk settles an open item with a
  payment of their own desk also when the invoice was booked elsewhere ([decision
  0023](docs/decisions/0023-clear-reads-as-the-module.md)).

## Documentation

The reference documentation is in [docs/](docs/README.md):

- [Architecture](docs/architecture.md) and [decisions](docs/decisions/README.md)
- [Types and filters](docs/developer/types.md), [operations, hooks and errors](docs/developer/operations.md),
  [interfaces and invoice data](docs/developer/interfaces.md), [views](docs/developer/views.md)
- [Operating the module](docs/operator/README.md): build, package, installation, upgrades
- [Setting up a tenant](docs/tenant-admin/README.md): activation, profiles, first steps

## Layout

- `i3cm/module.ts` — module manifest
- `i3cm/types/` — types
- `i3cm/aspects/` — aspects
- `i3cm/i18n/{de,en}.ftl` — texts
- `i3cm/ui/<namespace>.html` — UI templates and pages
- `i3cm/ui/icons/` — icons of the types
- `ops/` — module code: `logic/` (testable without the kernel), `component/` (WebAssembly component), `wit/`
- `docs/` — reference documentation

## License

Apache License 2.0, see [LICENSE](LICENSE).
