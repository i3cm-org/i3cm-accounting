# i3cm-accounting

The accounting module of i3cm, namespace `accounting:`. It provides accounts,
journal entries with their lines, and fiscal years. Debit and credit of an entry
must balance. Entries can be finalized; until then their author may change them.
A tax advisor reads only the fiscal years covered by their mandate.

## Finalizing

The operation `finalize` (button "Finalize" on a draft) sets an entry's status to
`finalized`. From then on nobody changes the entry or its lines: the profiles block
it for their holders, and hooks refuse it for every identity, administrators
included (`accounting.finalized`). Corrections are made by a reversing entry. When
an order ends, every entry it touched must lie in an open fiscal year
(`accounting.year_closed`), and a finalized entry must have at least two lines whose
debit equals credit in every currency (`accounting.unbalanced`).

## Build

```sh
cd ops && cargo test -p accounting-logic
cargo build --release --target wasm32-wasip2 -p accounting-ops
```

## Layout

- `i3cm/module.ts` — module manifest
- `i3cm/types/` — types
- `i3cm/aspects/` — aspects
- `i3cm/i18n/{de,en}.ftl` — texts
- `i3cm/ui/<namespace>.html` — UI templates
- `ops/` — module code: `logic/` (testable without the kernel), `component/` (WebAssembly component), `wit/`

## License

Apache License 2.0, see [LICENSE](LICENSE).
