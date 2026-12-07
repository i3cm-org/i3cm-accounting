# Operating the accounting module

## Requirements

- An i3cm instance (kernel 0.12) with the module `base`.
- No settings, no secrets and no services of its own. The module's code runs inside the kernel as a
  WebAssembly component.
- Optional: the templates module (`tpl`) to make invoice documents from `invoiceData`.

## Building

The code is a Cargo workspace in `ops/` with two crates:

| Crate | Content |
|---|---|
| `accounting-logic` | the operations and hooks in plain Rust, written against a small `Host` trait and tested without the kernel |
| `accounting-ops` | the component for the kernel's WIT world `i3cm:module` (`ops/wit/module.wit`); it dispatches by operation name to the logic crate |

```sh
cd ops
cargo test -p accounting-logic
cargo build --release --target wasm32-wasip2 -p accounting-ops
```

The build needs Rust with the target `wasm32-wasip2`. The repository's CI runs formatting, clippy,
the tests, the WebAssembly build and the type check against the kernel on every push, from the
shared workflows of i3cm-org.

`ops/wit/module.wit` is a copy of the kernel's interface file at the kernel version named in its
first line; it is not edited here.

## Package

```sh
KERNEL=<checkout of i3cm-base>
node $KERNEL/tools/typecat/typecat.mjs check $KERNEL/types --module .
node $KERNEL/tools/typecat/pack.mjs $KERNEL/types . \
     --wasm ops/target/wasm32-wasip2/release/accounting_ops.wasm --version <version> --out dist \
     [--key <signing key>]
```

On a tag `v<version>` the CI packs the module the same way, and the shared release workflow signs
it with the organisation's key and publishes it.

## Installing

```sh
docker compose -f deploy/compose.yaml run --rm server module install accounting-<version>.tar.gz
```

The installer checks the signature against the instance's trusted keys. See the kernel's
[operator documentation](https://github.com/i3cm-org/i3cm-base/blob/main/docs/operator/README.md)
for trusted keys, development instances, module sync and upgrades. A tenant administrator then
activates the module per tenant ([../tenant-admin/README.md](../tenant-admin/README.md)).

## Upgrades

Upgrading from a version before 0.3.0, which had no open items: entries finalized before do not
have open items yet. The head of accounting creates them with the operation `backfillOpenItems`,
page by page (see [../developer/operations.md](../developer/operations.md#open-items)).

**Planned** with kernel 0.12 (details may change; open question: whether it runs at once or in
repeatable steps): an upgrade hook creates the rooms of existing fiscal years, rebuilds
the tax advisors' rights from their mandates, and freezes the entries finalized before. It is
repeatable and reports finalized entries that do not balance, and more than one issuer (it deletes
none; the head of accounting cleans up by hand), instead of failing. Drafts from before stay in the
room `accounting`, where the head of accounting reaches them and moves them to desks.

When a tenant moves to kernel 0.12, the kernel does not carry over assignments of
`accounting:clerk`, `accounting:chief` and `accounting:advisor`; the tenant administrator assigns
`accounting:clerk` and `accounting:chief` again and leaves `accounting:advisor` unassigned for now
([../tenant-admin/README.md](../tenant-admin/README.md#moving-a-tenant-to-kernel-012)).
