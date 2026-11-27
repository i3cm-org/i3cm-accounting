# i3cm-accounting

The accounting module of i3cm, namespace `accounting:`. It provides accounts,
journal entries with their lines, and fiscal years. Debit and credit of an entry
must balance. Entries can be finalized; until then their author may change them.
A tax advisor reads only the fiscal years covered by their mandate.

This repository will hold the declarative part of the module (types, aspects, views,
texts) and, later, its code (`ops/`, a WebAssembly component).

## Layout

- `i3cm/module.ts` — module manifest
- `i3cm/types/` — types
- `i3cm/aspects/` — aspects
- `i3cm/i18n/{de,en}.ftl` — texts
- `i3cm/ui/<namespace>.html` — UI templates
- `ops/` — module code (later)

## License

Apache License 2.0, see [LICENSE](LICENSE).
