# 0014 — One issuer per tenant

- Status: accepted (kernel 0.11); the form for kernel 0.12 is built (see the note)
- Date: 2026-11-30
- Note (2026-12-08): point 2 is built in version 0.4.0: `accounting:Issuer` is a subtype of
  `base:ModuleConfig`, the module's check of a second issuer is gone, and the kernel answers
  `config.exists` (409). The upgrade names several issuers under `issuers` and deletes none; it writes nothing for the
  issuer and reports `moduleUnset` when the kernel has not linked `module`.
- Note (2026-12-16): checked against kernel 0.12.6. `base:ModuleConfig` has no end `module`, so the
  upgrade no longer reports `moduleUnset`. A right on the issuer names both `accounting:Issuer` and
  `base:ModuleConfig`. Where a tenant already holds several issuers, the kernel does not enforce one
  and warns at every server start; the upgrade still deletes none.

## Context

Invoices of a tenant name one seller. Two issuers would make the seller of an invoice ambiguous.

## Decision

1. There is one `accounting:Issuer` per tenant; a check refuses a second one.
2. **Proposed for kernel 0.12:** the issuer becomes the module's configuration object, of which the
   kernel itself allows one. The upgrade deletes no issuer: if there are several, it reports them
   and the head of accounting removes the extra ones.

## Consequences

- `invoiceData` refuses when the caller can read more than one issuer.
