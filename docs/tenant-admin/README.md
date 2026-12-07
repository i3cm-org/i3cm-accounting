# Setting up the accounting module in a tenant

## Activation

```sh
curl -X POST -H "Authorization: Bearer $TOKEN" $SERVER/v1/modules/accounting/activate
```

Activating needs the right to grant rights at the root room. It creates the room `accounting`, the
module's profiles and its own account `system` (see below).

## Profiles

- `accounting:reader` reads the chart of accounts, the fiscal years and the issuer.
- `accounting:clerk` (includes `reader`) reads, writes, creates and deletes journal
  entries in the room `accounting`. It creates and deletes lines; lines are read and
  written with the rights on their entry. A clerk reads open items and clearings and
  creates clearings. A clerk also reads debtors (`accounting:Debtor` in the root room).
  On kernel 0.12 rights carry no conditions, so for now every clerk reaches every entry in
  the room `accounting`, not only the entries they created. Rooms per desk will narrow
  this again. The same holds for every profile that includes `accounting:clerk`, for
  example a customizing module's. The module's hooks keep finalized entries and their
  lines unchanged for everyone (`accounting.finalized`).
- `accounting:chief` (includes `clerk`), the head of accounting: reads, writes, creates
  and deletes accounts, fiscal years, mandates, the issuer, and all journal entries and
  lines. The hooks keep finalized entries unchanged here too, so a chief changes drafts only.
  Mandates are administered with this profile; tax advisors do not get it. To link the
  advisor of a mandate, the profile also reads carriers (`base:Carrier` in the root room).
  The head of accounting keeps the debtors: the profile reads, creates and writes
  `accounting:Debtor` in the root room.
- `accounting:advisor`, a tax advisor: reads the chart of accounts, nothing else yet. Do not
  assign it yet. Reading the fiscal years of a mandate with their finalized entries comes
  with a room per fiscal year, which the module will give to the advisors of its mandates.
  These rooms will lie below the room `accounting`; do not assign `accounting:advisor` at the
  room `accounting` by hand, or the advisor would reach every fiscal year once the profile
  grants more.
- `accounting:keeper` is only for the module's own account. It reads accounts, journal
  entries, lines, clearings and the issuer, reads, creates and writes open items, and
  reads debtors (`accounting:Debtor` in the root room).

No profile of the module places objects in rooms or removes them; on kernel 0.12 only the
module's own account may do that.

The module has one account of its own, `system`, with the profile `accounting:keeper`.
The hooks `openItems`, `syncItem`, `checkClearing`, `checkItem` and `checkIssuer` read
as this account, so their checks do not depend on what the caller can read; `openItems`
and `syncItem` also write open items as it, and so does the operation
`backfillOpenItems`. No other profile of the module may create or write open items.

These five hooks are not operations for callers: called directly, without the kernel's
`phase`, they refuse with `accounting.hook_only` (400).

Suggested groups: "Accounting" with `accounting:clerk`, "Head of accounting" with
`accounting:chief`. A tax advisor gets a mandate per engagement, but no profile yet.

### Moving a tenant to kernel 0.12

The kernel does not carry over assignments of profiles that had a condition, directly or
through `includes`. For this module:

- Not carried over: `accounting:clerk`, `accounting:chief` (it includes `clerk`) and
  `accounting:advisor`. After the switch, assign `accounting:clerk` and `accounting:chief`
  again. Do not assign `accounting:advisor` yet.
- Carried over: `accounting:reader`.

## First steps

1. Activate the module and create the groups above. Groups and the assignment of profiles go through
   the kernel's API; see the kernel's
   [tenant administration](https://github.com/i3cm-org/i3cm-base/blob/main/docs/tenant-admin/README.md).
2. As the head of accounting: create the chart of accounts (`accounting:Account`). Mark the
   receivables account with `openItems` if open items are wanted, and give revenue accounts a
   `vatCategory` (and `vatRate`, `exemptionReason` where needed) if invoices are to be made. Which
   VAT category applies is the tenant's decision, with its tax advisor.
3. Create a fiscal year (`accounting:FiscalYear`, status `open`) for each year that is booked.
4. If invoices are made: create the one issuer (`accounting:Issuer`) and add the part
   `accounting:Debtor` to the persons who receive invoices (`country` is required).
5. For a tax advisor: create a mandate with the advisor's account and the fiscal years it covers.
   For now a mandate grants no access; reading the finalized entries of its years comes with
   a room per fiscal year.
6. Clerks create draft entries, attach the receipt as content and finalize them with the button
   "Finalize". A fiscal year is closed by setting its status to `closed`; after that no entry of the
   year can be created or changed, drafts included.

## Planned

**Planned:** each fiscal year gets a room of its own, and each desk (a place where a clerk books)
gets a room for its drafts. A clerk then needs both `accounting:clerk` at the room `accounting` and
the desk's profile at the desk's room, and a tax advisor through the mandate, at the rooms of the
covered fiscal years; the module keeps these assignments in step with desks and mandates. The issuer
becomes the module's configuration object, of which the kernel allows one per tenant. Once entries
are frozen, the accounts, fiscal years and debtors they reference, and settled open items with their
clearings, can no longer be deleted. Open questions: a desk per clerk or one shared draft room;
whether the head of accounting sees the history of entries.
