# Operating the accounting module

## Requirements

- An i3cm instance with kernel 0.13.0 or later (also its pre-releases, from 0.13.0-beta.1) and the
  module `base`. This version uses hooks of phase `transaction`,
  assignments as objects (`base:Assignment`), placement rules (`placements`), `assign` on profiles,
  rights without a room in profiles, pages per level, the module configuration type
  `base:ModuleConfig` (with the error `config.exists` and `GET /v1/modules/accounting/config`),
  default views and icon weights on types, icons on views and the colour start number. An earlier
  kernel refuses to install the package (`module.kernel_too_old`).
- **Upgrade the kernel first, then the module.** An earlier kernel refuses to install the package
  (`module.kernel_too_old`).
- No settings, no secrets and no services of its own. Its one configuration object in a tenant is
  the issuer of invoices, kept by the head of accounting. The module's code runs inside the kernel as a
  WebAssembly component.
- Optional: the templates module (`tpl`) to make invoice documents from `invoiceData`.

## Building

The code is a Cargo workspace in `ops/` with two crates:

| Crate | Content |
|---|---|
| `accounting-logic` | the operations and hooks in plain Rust, written against a small `Host` trait and tested without the kernel |
| `accounting-ops` | the component for the kernel's WIT world `i3cm:module@0.13.0` (`ops/wit/module.wit`); it dispatches by operation name to the logic crate |

```sh
cd ops
cargo test -p accounting-logic
cargo build --release --target wasm32-wasip2 -p accounting-ops
```

The build needs Rust with the target `wasm32-wasip2`. The repository's CI runs formatting, clippy,
the tests, the WebAssembly build and the type check against the kernel on every push, from the
shared workflows of i3cm-org.

`ops/wit/module.wit` is a copy of the kernel's interface file at the kernel version named in its
first line (`i3cm:module@0.13.0`, kernel 0.13.0-beta.1). The CI's lint step (`.github/check-wit.sh`) fails unless the workflow's
`kernel-ref` is `v<minKernel>` or a pre-release of it, the kernel checkout is at that tag, the copy's header comment names
that tag, and the copy from its `package` line on equals `wit/module.wit` of the kernel at that tag.
When `minKernel` rises, update the copy, its header comment and `kernel-ref` together.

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

`pack.mjs` checks the icons in `i3cm/ui/icons/` and puts them into the package under
`ui/accounting/icons/`; an icon it refuses stops the packing. Use the `typecat` and `pack.mjs` of
kernel 0.13.0-beta.1 or later.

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

**Upgrading to 0.5.0 freezes old data and sets up rooms.** The module has a hook that runs when it
is activated in a tenant and when a newer version is brought into the tenant (version 0.4.0 is the
first with it, and froze old data only; 0.5.0 adds rooms and assignments, so a tenant on 0.4.0 runs
the hook again). In each tenant, as the module's own account `system`, it freezes every
journal entry finalized before, with its lines and receipt, and then every clearing. From then on
nobody can change them, administrators included. Then it creates the room of every fiscal year that
has none and assigns the tax advisors from their mandates; it also syncs every holder of an
advisor's assignment the module made, so it ends those of holders without a mandate and the extra
`advisor-base` assignments 0.5.0 made (coming from 0.3.0 or 0.4.0 there are none). A second run
changes nothing. Drafts are not touched and no desks are created: drafts from before stay in the
room `accounting`, where the head of accounting reaches them and works on them. The hook sees what
the module's own account reads: the objects in the rooms of the module. The kernel runs it after
carrying over the tenant's assignments and before applying the placement rules, which then place
finalized entries in the rooms of their fiscal years. An upgrade works in sections, each an order of its own with the
kernel's 10 seconds: one per step, and one per 20 objects frozen (up to 0.13.0 the whole run had
10 seconds). Coming from 0.5.1 or later there is nothing to freeze, and since 0.13.1 the hook does not look for it.
An entry finalized before 0.5.1 outside the rooms of the module and brought there later is no longer frozen by an upgrade;
an identity with the right `freeze` on entries freezes it by hand. At most about 200,000 objects can be frozen this way (10,000 sections). Without database statistics
the search for them gets slow after a few thousand entries: if the upgrade ends with `module.timeout`, run `ANALYZE` on the
database and sync again; it goes on where it stopped. **Before upgrading from
0.5.0 or earlier, or activating the module where there are finalized entries not frozen yet, complete the tasks at old
entries and clearings:** an open one stops the section with `object.no_freeze`, and the module stays held in that tenant. The kernel then
refuses to complete the task (`module.upgrade_pending`); the way out is to unlink the `assignees` of the task, detach
`tasks:Task` from the entry and sync again. After any other failure (`module.timeout`) what earlier sections did stays as
well, and the next sync goes on there; do not activate again. **After restoring a database from a dump run `ANALYZE`
before the first start of the kernel:** without statistics PostgreSQL searches slowly, and the upgrade to 0.13.0 failed on
a restored tenant with 3,000 entries. If it did, run `ANALYZE` and start the kernel again. Without statistics a change of the clerk of a
desk or the advisor of a mandate can end with `module.timeout` as well, if many entries point at that user account.
Until the hook has run for the installed version, the kernel answers the module's operations
in that tenant with `module.upgrade_pending` (409). Callers that matched on `accounting.finalized`
or `accounting.clearing_fixed` must match on the kernel's `object.frozen` instead.

The hook also looks for issuers: the issuer is the module's configuration, of which a tenant has
one, but data from before 0.3.0 may hold several. It deletes none and does not stop; it names them
in its result under `issuers`, and the head of accounting deletes all but one. The hook writes
nothing for the issuer. The kernel does not enforce one issuer in such a tenant: the server starts
and warns at every start, naming the tenant and the type, until all but one are deleted.

From 0.5.1 to 0.5.2, 0.5.3, 0.6.0, 0.6.1, 0.7.0, 0.8.0, 0.9.0, 0.10.0, 0.11.0, 0.12.0, 0.13.0 or 0.13.1 the hook finds everything in place and writes nothing.

When a tenant moves to kernel 0.12, the kernel does not carry over assignments of
`accounting:clerk`, `accounting:chief` and `accounting:advisor`. The upgrade rebuilds
`accounting:advisor` from the mandates; the tenant administrator assigns `accounting:clerk` and
`accounting:chief` again, and the head of accounting creates a desk for each clerk
([../tenant-admin/README.md](../tenant-admin/README.md#moving-a-tenant-to-kernel-012-and-accounting-050)).
