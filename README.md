# i3cm-accounting

The accounting module of i3cm, namespace `accounting:`. Package version 0.2.0. It
provides double-entry bookkeeping: a chart of accounts, fiscal years, and journal entries with
their debit and credit lines. An entry is a draft until it is finalized; a draft may be
unbalanced, a finalized entry must balance debit and credit in every currency and is
never changed again. A tax advisor reads only the fiscal years covered by their
mandate.

This repository holds the declarative part of the module (types, views, texts) and its
code (`ops/`, a WebAssembly component).

## Dependencies

Requires `base`. The advisor of a mandate is a `base:Carrier`.

## Types

All objects live in the room `accounting`.

| Type | Attributes | References (opposite end) |
|---|---|---|
| `accounting:Account` | `number` (string, unique, indexed), `name` (string, indexed), `kind` (`asset`, `liability`, `equity`, `expense`, `revenue`; indexed), `active` (boolean, indexed) | — |
| `accounting:FiscalYear` | `year` (Int, unique, indexed), `startDate` (LocalDate), `endDate` (LocalDate), `status` (`open`, `closed`; indexed) | — |
| `accounting:JournalEntry` | `documentDate` (LocalDate, indexed), `postingDate` (LocalDate, indexed), `documentNumber` (string, indexed), `text?` (string), `status` (`draft`, `finalized`; indexed) | `fiscalYear` → `FiscalYear` (`entries`) |
| `accounting:JournalLine` | `side` (`debit`, `credit`), `amount` (Money) | `entry` → `JournalEntry` (`lines`, 1..n), `account` → `Account` (`lines`) |
| `accounting:Mandate` | `startDate` (LocalDate, indexed), `endDate?` (LocalDate, indexed) | `advisor` → `base:Carrier` (`mandates`), `fiscalYears` → `FiscalYear[]` (`mandates`) |

- `JournalEntry` has content: the receipt.
- A `JournalLine` is a part of its entry and is read and written with the rights on
  that entry.
- The dates of a `Mandate` document its period; they do not end access by themselves.
  A mandate ends by unlinking its fiscal years or deleting it.

Named filters: `@draft` (`status = 'draft'`) and `@finalized` (`status = 'finalized'`),
both on `JournalEntry`.

## Profiles

- `accounting:reader` reads the chart of accounts and the fiscal years.
- `accounting:clerk` (includes `reader`) creates journal entries, and reads, writes and
  deletes the entries the account created (`_createdBy = %me`). It creates and deletes
  lines; lines are read and written with the rights on their entry, so a clerk reaches
  only the lines of their own entries. Two blocks apply to every holder: no write,
  delete or remove on a finalized entry (`@finalized`), nor on a line of a finalized
  entry (`entry.status = 'finalized'`).
- `accounting:chief` (includes `clerk`), the head of accounting: reads, writes, creates,
  deletes, places and removes accounts, fiscal years, mandates, and all journal entries
  and lines. The blocks of `clerk` apply here too, so a chief changes drafts only.
  Mandates are administered with this profile; tax advisors do not get it. To link the
  advisor of a mandate, the profile also reads carriers (`base:Carrier` in the root room).
- `accounting:advisor`, a tax advisor: reads the chart of accounts, the mandates whose
  advisor the account is (`advisor = %me`), the fiscal years of those mandates
  (`mandates.advisor = %me`), and the finalized entries of those fiscal years
  (`fiscalYear.mandates.advisor = %me and @finalized`) with their lines.

## Operations and hooks

### Finalizing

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

### Finalized entries stay unchanged

From finalizing on nobody changes the entry or its lines: the profiles block it for
their holders, and hooks refuse it for every identity, administrators included, with
`accounting.finalized` (409). Corrections are made by a reversing entry.

- `guardFinalized` runs before `update`, `delete` and new content of an entry, and
  before `update` and `delete` of a line. It refuses when the entry concerned is
  finalized before the change.
- `guardLink` runs before a link at the ends `entry` or `account` of a line is made or
  ended. It refuses when a finalized entry is involved: no line is added to or taken
  from a finalized entry, and the account of its lines stays.

An entry the caller cannot read is left to the rights check.

### Checks at the end of an order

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

### Errors

Errors of the module carry `error_id`, `description`, `hint`, `params` and an HTTP
`status`. An operation name the component does not know answers
`accounting.unknown_operation` (404).

## Views

| View | Shows |
|---|---|
| `journal` ("Journal") | fiscal years with year, status and number of entries; below each its entries in a folder |
| `drafts` ("Drafts") | entries matching `@draft`, grouped by month of posting |
| `accounts` ("Chart of accounts") | accounts grouped by kind, with number, name, kind and active flag |
| `mandates` ("Mandates") | mandates with start and end date; advisor and fiscal years in tabs |

An entry shows document number, document date, posting date, text, status and number of
lines, its lines (side, amount) in a tab and the receipt as a file.

UI snippets (`i3cm/ui/accounting.html`): an entry in `journal` shows status, posting
date and number of lines; an entry in `drafts` shows posting date, number of lines and
the button "Finalize", which runs `finalize` for that entry.

Texts are available in English and German.

## Build

```sh
cd ops && cargo test -p accounting-logic
cargo build --release --target wasm32-wasip2 -p accounting-ops
```

`accounting-logic` holds the operations and hooks in plain Rust, written against a small
`Host` trait and tested without the kernel. `accounting-ops` is the component for the
kernel's WIT world `i3cm:module` (`ops/wit/module.wit`); it dispatches by operation name
to the logic crate.

## Layout

- `i3cm/module.ts` — module manifest
- `i3cm/types/` — types
- `i3cm/aspects/` — aspects
- `i3cm/i18n/{de,en}.ftl` — texts
- `i3cm/ui/<namespace>.html` — UI templates
- `ops/` — module code: `logic/` (testable without the kernel), `component/` (WebAssembly component), `wit/`

## License

Apache License 2.0, see [LICENSE](LICENSE).
