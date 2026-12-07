# Documentation of the accounting module

The accounting module (namespace `accounting:`) provides double-entry bookkeeping: a chart of
accounts, fiscal years, journal entries with their lines, tax advisors' mandates, open items and
clearings, and the data of e-invoices for open items. Its code runs inside the kernel as a
WebAssembly component.

This documentation describes the state of `main` (last release v0.3.0; `main` builds against kernel
0.12: profiles without conditions, finalized entries and clearings frozen). Changes that are planned for kernel 0.12 are marked **Planned**;
they are proposals until the module's version for kernel 0.12 is released, and points not yet
settled are marked as open questions.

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
