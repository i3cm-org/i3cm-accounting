# Operating the accounting module

## Requirements

- An i3cm instance (kernel 0.12) with the module `base`. This version needs kernel 0.12 with
  assignments as objects (`base:Assignment`), placement rules (`placements`), `assign` on profiles and
  rights without a room in profiles; kernel 0.12 candidates without them refuse the module. Pages per
  level, the module configuration type `base:ModuleConfig` (with the error `config.exists` and
  `GET /v1/modules/accounting/config`), icons on views, icon weights on types and the colour start number
  need a kernel later than 0.12.0: the type check of kernel 0.12.0 refuses these declarations, so this
  state is packed only against a kernel that has them.
- No settings, no secrets and no services of its own. Its one configuration object in a tenant is
  the issuer of invoices, kept by the head of accounting. The module's code runs inside the kernel as a
  WebAssembly component.
- Optional: the templates module (`tpl`) to make invoice documents from `invoiceData`.

## Building

The code is a Cargo workspace in `ops/` with two crates:

| Crate | Content |
|---|---|
| `accounting-logic` | the operations and hooks in plain Rust, written against a small `Host` trait and tested without the kernel |
| `accounting-ops` | the component for the kernel's WIT world `i3cm:module@0.8.0` (`ops/wit/module.wit`); it dispatches by operation name to the logic crate |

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

`<version>` is the module's version, the same as `module.version` in `i3cm/module.ts` and the
version of the Cargo workspace; the kernel runs the module's `upgrade` hook when it rises.

The icons in `i3cm/ui/icons/` belong in the package under `ui/icons/`. Two things of kernel 0.12.0
stand in the way: its type check refuses the icon declarations of the views (`icons`) and the icon
weights of the types, and its `pack.mjs` packs no icons, it would leave `i3cm/ui/icons/` out. Pack
this state with the `typecat` and `pack.mjs` of a kernel that knows both.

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

**Upgrading to 0.4.0 freezes old data and sets up rooms.** The module has a hook that runs when it is activated in a
tenant and when a newer version is brought into the tenant (version 0.4.0 is the first with it). In
one go per tenant, as the module's own account, it freezes every journal entry finalized before, with
its lines and receipt, and then every clearing. From then on nobody can change them, administrators
included. Then it creates the room of every fiscal year that has none and assigns the tax advisors
from their mandates; it syncs only advisors who hold a mandate and ends no leftover advisor
assignments of holders without one (coming from 0.3.0 there are none). A second run changes
nothing. Drafts are not touched and no desks are created:
drafts from before stay in the room `accounting`, where the head of accounting reaches them and
works on them. The hook sees what the module's own account reads: the objects in the rooms of the
module. The kernel runs it after carrying over the tenant's assignments and before applying the
placement rules, which then place finalized entries in the rooms of their fiscal years. It has the kernel's deadline for module code, 10 seconds for the whole run; a tenant with
very many finalized entries and clearings not yet frozen may need more, and then the upgrade fails
(`module.timeout`) and the module stays held in that tenant. Until the hook has run for the installed version, the kernel answers the
module's operations in that tenant with `module.upgrade_pending` (409). Callers that matched on
`accounting.finalized` or `accounting.clearing_fixed` must match on the kernel's `object.frozen`
instead.

The hook also looks for issuers: the issuer is the module's configuration, of which a tenant has
one, but data from before 0.3.0 may hold several. It deletes none and does not stop; it names them
in its result under `issuers`, and the head of accounting deletes all but one. A single issuer
whose `module` is still empty after the update is linked to the module's object by the hook; if
the kernel does not allow that link (the hook asks first and then sends nothing), the upgrade goes
on and says why under `moduleLinkSkipped`. If the kernel refuses
such a tenant's upgrade with `config.exists` instead, the head of accounting deletes the extra
issuers before the upgrade.

When a tenant moves to kernel 0.12, the kernel does not carry over assignments of
`accounting:clerk`, `accounting:chief` and `accounting:advisor`. The upgrade rebuilds
`accounting:advisor` from the mandates; the tenant administrator assigns `accounting:clerk` and
`accounting:chief` again, and the head of accounting creates a desk for each clerk
([../tenant-admin/README.md](../tenant-admin/README.md#moving-a-tenant-to-kernel-012-and-accounting-040)).
