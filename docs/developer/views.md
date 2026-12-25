# Views and UI templates

Source: `i3cm/aspects/accounting.ts` and `i3cm/ui/accounting.html`. Labels are in `i3cm/i18n/{de,en}.ftl`.

| View | Shows |
|---|---|
| `journal` ("Journal") | fiscal years with year, status and number of entries; below each its entries in a folder |
| `drafts` ("Drafts") | entries matching `@draft`, grouped by month of posting |
| `accounts` ("Chart of accounts") | accounts grouped by kind, with number, name, kind, active flag and whether it is a payment account |
| `payments` ("Payments") | payment accounts, and the button that says all payments are booked up to today |
| `paymentDays` ("Payments booked through") | the day of each payment account that has one, with the same button |
| `taxRates` ("Tax rates") | tax rates by class, with the row that replaced them |
| `mandates` ("Mandates") | mandates with start and end date; advisor and fiscal years in tabs |
| `openItems` ("Open items") | open items matching `@unpaid`, grouped by month due, with due date, amount, open amount and status; their clearings (date, amount) in a tab |
| `payables` ("Payables") | the same for what we owe (`@unpaidPayables`), with the supplier in a tab |
| `blockedPayments` ("Blocked payments") | payables that must not be paid yet, with due date, open amount and reasons |
| `instructedPayments` ("Instructed payments") | payables whose payment is instructed, by day, with amount and key |
| `desks` ("Desks") | desks with their name; the clerk in a tab |

Every view shows what the caller reads: a clerk sees the entries of their own desk, the head of
accounting all entries, and a tax advisor the fiscal years of their mandates with their finalized
entries.

An entry shows document number, document date, posting date, text, status and number of
lines, its lines (side, amount) in a tab and the receipt as a file.

UI snippets (`i3cm/ui/accounting.html`): an entry in `journal` shows status, posting
date and number of lines; an entry in `drafts` shows posting date, number of lines and
the button "Finalize", which runs `finalize` for that entry.

Texts are available in English and German.

## Pages

Declared in `i3cm/module.ts` (`pages`), each with a template
`<template data-page="accounting" data-name="<name>">` in `i3cm/ui/accounting.html` and its title
under `accounting-page-<name>` in the texts:

| Page | Level | `requires` | Content |
|---|---|---|---|
| `access` ("Mandates and desks") | `useradmin` | profile `chief` | mandates and desks: where the profiles `advisor`, `advisor-base` and `desk` come from |
| `setup` ("Accounts, years and issuer") | `moduleadmin` | profile `reader` | chart of accounts, fiscal years, issuer; only `chief` writes |

The module declares no `work` page: its work is done in the views. The pages hold a short text that
says where the data is kept and points to the views `mandates`, `desks`, `accounts` and `journal`:
the kernel offers no way to show a view inside a page. The server lists the pages
(`GET /v1/ui/pages`), and the kernel's frame places them by level: both under **Administration**
in the tree, `access` for the head of accounting and `setup` for every reader.

## Icons and colours

Each view names one icon per type it shows (`icons`, files in `i3cm/ui/icons/`; the packer checks
them and puts them into the package under `ui/accounting/icons/`).

| View | Icons |
|---|---|
| `journal` | `FiscalYear` `fiscal-year.svg`, `JournalEntry` `journal-entry.svg`, `JournalLine` `journal-line.svg` |
| `drafts` | `JournalEntry`, `JournalLine` as in `journal` |
| `accounts` | `Account` `account.svg` |
| `payments`, `paymentDays` | `Account` and its `PaymentsBooked` `account.svg` |
| `taxRates` | `TaxRate` `tax-rate.svg` |
| `mandates` | `Mandate` `mandate.svg`, `FiscalYear` `fiscal-year.svg` |
| `openItems`, `payables` | `OpenItem` `open-item.svg`, `Clearing` `clearing.svg` |
| `blockedPayments`, `instructedPayments` | `OpenItem` and its parts `open-item.svg` |
| `desks` | `Desk` `desk.svg` |

A view has no icon of its own: the kernel offers no place for one. `debtor.svg` and `issuer.svg`
are ready for views that show debtors or the issuer; none of this module's views does yet. The icons use only `currentColor` and `none`, so they follow the colour scheme, light or dark.
The types bring the same icons in their default views, which the search and mixed lists show, and
name the view an object opens in ([types.md](types.md)). Each type carries an icon weight: an object with several types shows their
icons side by side, heaviest first.

The module's colour start number is 11 (`color` in `i3cm/module.ts`). The module ships no fixed
colours. **Planned:** classes for states: a draft entry, an open item and an open year as in
progress or open; a partly paid item as a notice; a finalized entry, a cleared item and a closed
year as done. The templates name these classes once the colour scheme names them.
