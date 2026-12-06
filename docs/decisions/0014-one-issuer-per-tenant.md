# 0014 — One issuer per tenant

- Status: accepted (kernel 0.11); the form for kernel 0.12 is proposed
- Date: 2026-11-30

## Context

Invoices of a tenant name one seller. Two issuers would make the seller of an invoice ambiguous.

## Decision

1. There is one `accounting:Issuer` per tenant; a check refuses a second one.
2. **Proposed for kernel 0.12:** the issuer becomes the module's configuration object, of which the
   kernel itself allows one. The upgrade deletes no issuer: if there are several, it reports them
   and the head of accounting removes the extra ones.

## Consequences

- `invoiceData` refuses when the caller can read more than one issuer.
