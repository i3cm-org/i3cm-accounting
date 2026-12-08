# Documentation of the accounting module

The accounting module (namespace `accounting:`) provides double-entry bookkeeping: a chart of
accounts, fiscal years, desks, journal entries with their lines, tax advisors' mandates, open items and
clearings, and the data of e-invoices for open items. Its code runs inside the kernel as a
WebAssembly component.

This documentation describes version 0.4.0 (last release v0.3.0). This version needs kernel 0.12
with assignments as objects (`base:Assignment`), placement rules (`placements`), `assign` on
profiles and rights without a room in profiles; kernel 0.12 candidates without them refuse the
module. Pages per level, the module configuration type `base:ModuleConfig` (with the error
`config.exists` and `GET /v1/modules/accounting/config`), icons on views, icon weights on types and
the colour start number need a kernel later than 0.12.0: the type check of kernel 0.12.0 refuses
these declarations, so this state is packed only against a kernel that has them. What is not built yet is marked **Planned**.

| You want to | Read |
|---|---|
| Understand how the module is built | [architecture.md](architecture.md), then [decisions/](decisions/README.md) for why |
| Look up types, filters and views | [developer/types.md](developer/types.md), [developer/views.md](developer/views.md) |
| Look up operations, hooks and errors | [developer/operations.md](developer/operations.md) |
| Make invoices or use the module from another module | [developer/interfaces.md](developer/interfaces.md) |
| Build and install the package | [operator/README.md](operator/README.md) |
| Set up a tenant: activation, profiles, first steps | [tenant-admin/README.md](tenant-admin/README.md) |

Texts are available in English and German. The kernel's own documentation explains the concepts used
here (types, parts, rooms, profiles, filters, hooks, orders): see the
[i3cm-base documentation](https://github.com/i3cm-org/i3cm-base/tree/main/docs).
