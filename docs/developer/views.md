# Views and UI templates

Source: `i3cm/aspects/accounting.ts` and `i3cm/ui/accounting.html`. Labels are in `i3cm/i18n/{de,en}.ftl`.

| View | Shows |
|---|---|
| `journal` ("Journal") | fiscal years with year, status and number of entries; below each its entries in a folder |
| `drafts` ("Drafts") | entries matching `@draft`, grouped by month of posting |
| `accounts` ("Chart of accounts") | accounts grouped by kind, with number, name, kind and active flag |
| `mandates` ("Mandates") | mandates with start and end date; advisor and fiscal years in tabs |
| `openItems` ("Open items") | open items matching `@unpaid`, grouped by month due, with due date, amount, open amount and status; their clearings (date, amount) in a tab |

Every view shows what the caller reads: a clerk sees the entries of their own desk, the head of
accounting all entries, and a tax advisor the fiscal years of their mandates with their finalized
entries.

An entry shows document number, document date, posting date, text, status and number of
lines, its lines (side, amount) in a tab and the receipt as a file.

UI snippets (`i3cm/ui/accounting.html`): an entry in `journal` shows status, posting
date and number of lines; an entry in `drafts` shows posting date, number of lines and
the button "Finalize", which runs `finalize` for that entry.

Texts are available in English and German.

## Planned

**Planned:** pages per level as the kernel's frame offers them, and icons and colours for the views
and types.
