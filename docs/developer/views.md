# Views and UI templates

Source: `i3cm/aspects/accounting.ts` and `i3cm/ui/accounting.html`. Labels are in `i3cm/i18n/{de,en}.ftl`.

| View | Shows |
|---|---|
| `journal` ("Journal") | fiscal years with year, status and number of entries; below each its entries in a folder |
| `drafts` ("Drafts") | entries matching `@draft`, grouped by month of posting |
| `accounts` ("Chart of accounts") | accounts grouped by kind, with number, name, kind and active flag |
| `mandates` ("Mandates") | mandates with start and end date; advisor and fiscal years in tabs |
| `openItems` ("Open items") | open items matching `@unpaid`, grouped by month due, with due date, amount, open amount and status; their clearings (date, amount) in a tab |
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

The module declares no `work` page: its work is done in the views. For now the pages hold a short
text that says where the data is kept and points to the views `mandates`, `desks`, `accounts` and
`journal`; they will show these views themselves once the frame can embed a view in a page. The
server lists the pages (`GET /v1/ui/pages`); the frame of kernel 0.12.0 does not read that list yet
and opens only a module's page `main`, so `access` and `setup` are not reachable in the frame yet.

## Icons and colours

Each view names one icon per type it shows (`icons`, files in `i3cm/ui/icons/`, packed under
`ui/icons/`). The type check of kernel 0.12.0 refuses `icons` and `@iconWeight`, and its packer
leaves the icons out; both need a later kernel.

| View | Icons |
|---|---|
| `journal` | `FiscalYear` `fiscal-year.svg`, `JournalEntry` `journal-entry.svg`, `JournalLine` `journal-line.svg` |
| `drafts` | `JournalEntry`, `JournalLine` as in `journal` |
| `accounts` | `Account` `account.svg` |
| `mandates` | `Mandate` `mandate.svg`, `FiscalYear` `fiscal-year.svg` |
| `openItems` | `OpenItem` `open-item.svg`, `Clearing` `clearing.svg` |
| `desks` | `Desk` `desk.svg` |

Each view also has an icon of its own, `<view>.svg` (for example `openItems.svg`). `debtor.svg` and
`issuer.svg` are ready for views that show debtors or the issuer; none of this module's views does
yet. The icons use only `currentColor` and `none`, so they follow the colour scheme, light or dark.
Each type carries an icon weight ([types.md](types.md)): an object with several types shows their
icons side by side, heaviest first.

The module's start number on the colour circle is 11 (`color` in `i3cm/module.ts`). The module
ships no fixed colours. **Planned:** states are to be marked with the colour scheme's signal classes: a draft entry, an open
item and an open year as in progress or open; a partly paid item as a notice; a finalized entry,
a cleared item and a closed year as done. The templates name these classes once the colour scheme
publishes their names.
