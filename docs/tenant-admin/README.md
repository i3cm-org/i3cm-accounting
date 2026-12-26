# Setting up the accounting module in a tenant

## Activation

```sh
curl -X POST -H "Authorization: Bearer $TOKEN" $SERVER/v1/modules/accounting/activate
```

Activating needs the right to grant rights at the root room. It creates the rooms `accounting`,
`accounting/desks` and `accounting/years`, the module's profiles and its own accounts `system` and
`ledger` (see below). This version needs kernel 0.13.0 or later; an earlier kernel refuses to
install the package (`module.kernel_too_old`).

## Rooms in short

Rights act at a room and every room below it. Each desk and each fiscal year has a room of its own,
which the module creates under `accounting/desks` and `accounting/years`. Drafts lie in the room of
the desk they were made at; a finalized entry lies also in the room of its fiscal year. The head of
accounting works at the room `accounting` and so reaches all of them; a clerk reaches only their
desk's room, and a tax advisor only the rooms of the years of their mandates.

## Profiles

Profiles you assign (people). Assign them without a room (at the root, `profileRooms`): each right
then acts at the room the profile names, the room `accounting` or the root room. An assignment at
the room `accounting` makes every right of the profile act only there; the rights on debtors and
carriers in the root room would then reach nothing, and the head of accounting could not link a
desk's clerk or a mandate's advisor (`object.not_found`). If `accounting:clerk` or `accounting:chief`
(or a profile that includes them, such as a treasurer) is assigned at the room `accounting`, remove
that assignment and assign the profile again without a room.

- `accounting:reader` reads the chart of accounts, the fiscal years and the issuer (with the
  colour scheme chosen for the module, which belongs to `base:ModuleConfig`).
- `accounting:clerk` (includes `reader`), assigned without a room: reads open items and
  clearings and creates clearings, and reads debtors (`accounting:Debtor` in the root room). It
  carries no right on journal entries: **a clerk books at a desk.** Clerk and desk belong
  together: assign `accounting:clerk`, and have the head of accounting create a desk for the
  person. The same holds for every profile that includes `accounting:clerk`, for example a
  customizing module's treasurer.
- `accounting:chief` (includes `clerk`), the head of accounting, assigned without a room: reads,
  writes, creates and deletes accounts, fiscal years, desks, mandates, the issuer, and all journal
  entries and lines in every desk and year room. Finalized entries are frozen for a chief too, so a
  chief changes drafts only. A chief holds the right `history` (earlier versions) on entries, lines,
  open items and clearings; no other profile does. The kernel asks for it when earlier versions are
  read; the version in which an entry was frozen is read without it. To link the clerk of a desk and
  the advisor of a mandate, the profile reads carriers (`base:Carrier` in the root room). The head
  of accounting keeps debtors and creditors: the profile reads, creates and writes both in the
  root room. It blocks payments, and with a reason takes any block off and withdraws
  instructions.

Profiles the module assigns from its data (`assign: "data"`; the kernel's page of profiles does not
offer them, and you do not assign them by hand):

- `accounting:desk` at the room of a desk, to the desk's clerk: reads, writes, creates and deletes
  the entries and lines there, and reads the desk. Finalized entries with their lines are frozen:
  nobody changes them any more (`object.frozen`).
- `accounting:advisor` at the room of each fiscal year a tax advisor's mandates cover: reads the
  year and its finalized entries with their lines. An advisor reaches no draft and no desk, and does
  not read the mandate itself.
- `accounting:advisor-base` at the room `accounting`, to every advisor with a mandate: reads the
  chart of accounts.

`accounting:reader` also reads the tax rates and the days up to which payments are booked, `accounting:clerk`
confirms these days, and `accounting:chief` keeps the tax rates and marks the payment accounts.

`accounting:booking` is for modules that book: the profile of the other module's account includes it. It
reads accounts, fiscal years, the issuer, debtors, open items and clearings and creates clearings; do not
assign it to people. `accounting:paying` (includes `booking`) is for modules that pay: their account also
blocks payables, takes its own block off, instructs payments and withdraws them. Do not
assign it to people, and give nobody else `delete` on `PaymentInstructed`: whoever holds it can take an instruction
off directly, without a reason.

The module's own profiles, each for one of its own accounts:

- `accounting:keeper`, for the account `system`. It reads accounts, fiscal years, desks, mandates,
  journal entries, lines, clearings and the issuer; writes desks and fiscal years (to link their
  rooms); reads, writes, creates and deletes entries and lines; reads carriers in the root room
  (to find their assignments); freezes journal entries, lines and clearings; creates rooms and
  assigns the profiles above; places and removes entries, lines, fiscal years and desks. The kernel
  runs the module's placement rules and its `activate` and `upgrade` hook as this account.
- `accounting:ledger`, for the account `ledger`. It grants nothing: it reads accounts, fiscal years,
  entries, lines and clearings, creates clearings for reversing entries, may write lines (only to
  hold them while they are cleared), reads desks and their rooms, reads debtors and carriers in the root room, reads, creates and writes open
  items, and freezes journal entries and lines.

No other profile of the module carries `freeze`, `place` or `remove`; do not give them to people.
Freezing an entry that is not finalized is refused (`accounting.not_finalized`).

Whoever may finalize entries at a desk may also reverse the finalized entries they read; the module then
settles the open items itself, without the right to create clearings.

A clerk clears any open item with a payment booked at their own desk; for a payment they cannot
read, `clear` answers `accounting.not_readable`. The head of accounting clears across desks.

The hooks `openItems`, `syncItem`, `checkClearing` and `checkItem`, and `checkEntry` when an entry
is frozen, read as the account `ledger`, so their checks do not depend on what the caller can read;
the operation `clear` reads as it too, once it knows that the caller reads the open item and the
payment line. `openItems` and `syncItem` also write open items as it, and so does the operation
`backfillOpenItems`. No other profile of the module may create or write open items. The hook `seal`
freezes finalized entries as `ledger`. Only `yearRoom`, `syncDesk` and `syncMandate` act as
`system`: they create rooms and keep the assignments. The module's `activate` and `upgrade` hook
freezes existing finalized entries and clearings and sets up the rooms of fiscal years and the
advisors' assignments as `system`.

These hooks are not operations for callers: called directly, they refuse with
`accounting.hook_only` (400), or the kernel refuses them with `module.hook_only` (400).

Suggested groups: "Accounting" with `accounting:clerk`, "Head of accounting" with
`accounting:chief`, both assigned without a room. A tax advisor gets a mandate per engagement and
no profile by hand.

### Desks

- The head of accounting creates one desk (`accounting:Desk`) per clerk, with a name and the clerk's
  account as `clerk`. The module creates the desk's room and assigns `accounting:desk` there to the
  clerk, in the same order.
- A module that books with its own account gets a desk in the same way, with the module's account as
  `clerk`. Its entries name in `issuedBy` who caused them. If an account named there is deleted, a
  finalized entry still shows it as it was to those who may read accounts.
- Before an account is deleted, give its desk another clerk or delete the desk, end its mandates, and finalize or
  delete the drafts that name it in `issuedBy`; until then the kernel refuses (`object.referenced`).
- Changing the clerk of a desk moves the assignment to the new clerk; the drafts stay at the desk.
- Deleting a desk ends the clerk's assignment. The room stays with its entries, and the head of
  accounting reaches them there.
- The desk's room is linked by the module only. Linking or unlinking `room` of a desk or a fiscal
  year by hand is refused with `placement.end_reserved` (409), also for administrators.
- The module keeps only the assignments it made (origin `module:accounting`). If you assign
  `accounting:desk` or `accounting:advisor` by hand, the module neither counts nor ends it.

### Agents

- An agent a person invited gets a copy of that person's rights, but never a profile meant for
  people (`assign: "person"`): `accounting:reader`, `accounting:clerk` and `accounting:chief` are
  not copied, nor the assignments the module makes (`desk`, `advisor`, `advisor-base`). Such an
  agent normally reaches nothing in accounting and gets `object.not_found`, `room.unknown` or `rights.denied`.
- The kernel refuses to assign such a profile to an agent a person invited by hand (`grant.reserved`, 404), and to let
  module code create or end an assignment in the agent's order. A person does it.
- Agent accounts that no person invited, with assignments you made, are not affected: they work
  like any other account.

### Moving a tenant to kernel 0.12 and accounting 0.5.0

The kernel does not carry over assignments of profiles that had a condition, directly or
through `includes`. For this module:

- Not carried over: `accounting:clerk`, `accounting:chief` (it includes `clerk`) and
  `accounting:advisor`. After the switch, assign `accounting:clerk` and `accounting:chief`
  again, without a room; the same for a customizing module's profile that includes
  `accounting:clerk`, such as a treasurer.
- Rebuilt from the data: the module's upgrade gives every fiscal year its room and assigns
  `accounting:advisor` and `accounting:advisor-base` from the mandates. Do not assign them by hand.
- Carried over: `accounting:reader`.
- Then the head of accounting creates a desk for each clerk (and for the treasurer). The upgrade
  creates no desks. Drafts from before stay in the room `accounting`, where only the head of
  accounting reaches them; the head of accounting finalizes or deletes them there.
- If the upgrade's result names several `issuers` (data from before 0.3.0), the head of
  accounting deletes all but one; until then `invoiceData` answers `accounting.issuer_ambiguous`,
  and the server warns about the tenant at every start. The upgrade writes nothing for the issuer.

## First steps

1. Activate the module and create the groups above, with their profiles assigned without a room.
   Groups and the assignment of profiles go through the kernel's API; see the kernel's
   [tenant administration](https://github.com/i3cm-org/i3cm-base/blob/main/docs/tenant-admin/README.md).
2. As the head of accounting: create the chart of accounts (`accounting:Account`). Mark the
   receivables account with `openItems` if open items are wanted, and give revenue accounts a
   `vatCategory` (and `vatRate`, `exemptionReason` where needed) if invoices are to be made. Which
   VAT category applies is the tenant's decision, with its tax advisor.
3. Create a fiscal year (`accounting:FiscalYear`, status `open`) for each year that is booked. The
   module creates its room.
4. If invoices are made: create the one issuer (`accounting:Issuer`, the module's configuration;
   a second one is refused with `config.exists`) and add the part
   `accounting:Debtor` to the persons and companies that receive invoices (`country` is required).
   Without a `name` at the debtor, whoever calls `invoiceData` needs read on the person or company
   (`base:Person`, `base:Company`), which the module's profiles do not grant.
   Set `payment` on the bank accounts and the cash box, and enter the VAT rates in the view "Tax rates" if a module
   asks for them.
5. Create a desk (`accounting:Desk`) for each clerk, with the clerk's account as `clerk`.
6. For a tax advisor: create a mandate with the advisor's account and the fiscal years it covers.
   The advisor then reads these years and their finalized entries, and the chart of accounts.
   Unlinking a year or deleting the mandate ends that access; a year covered by another mandate of
   the same advisor stays readable.
7. Clerks create draft entries in the room of their desk, attach the receipt as content and
   finalize them with the button
   "Finalize". A fiscal year is closed by setting its status to `closed`; after that no entry of the
   year can be created or changed, drafts included.

A finalized entry is never deleted, nor are open items, clearings, and accounts and fiscal years with
entries (`accounting.not_deletable`); set an account that is no longer used to inactive. Activating the module, and every upgrade of
it, freezes the entries finalized before and all clearings (see
[../operator/README.md](../operator/README.md#upgrades)).

## Pages

The module declares two administration pages. Each holds a short text that says where the data is
kept and points to the views (the kernel offers no way to show a view inside a page):

- `access` "Mandates and desks" (user administration), for holders of `accounting:chief`: points
  to the views `mandates` and `desks`. The module assigns `accounting:advisor`,
  `accounting:advisor-base` and `accounting:desk` from mandates and desks, so this is where these
  profiles are given.
- `setup` "Accounts, years and issuer" (module administration), for holders of
  `accounting:reader` (clerks and the head of accounting included): points to the chart of
  accounts, the fiscal years and the issuer. Only the head of accounting changes them.

The server lists the pages a caller may see (`GET /v1/ui/pages`), and the kernel's frame places them
by level: both pages appear under **Administration** in the tree, `access` for the head of
accounting and `setup` for every reader (tenant administrators see both). A page is only shown;
every change is still checked against the caller's rights. The kernel's generic page "Profiles of a
module" is not listed yet; it is meant to offer only `accounting:reader`, `accounting:clerk` and
`accounting:chief`.
