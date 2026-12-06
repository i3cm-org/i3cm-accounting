# 0007 — The module recommends no VAT category

- Status: accepted
- Date: 2026-11-30

## Context

Whether revenue is taxable, exempt or outside the scope of VAT depends on the country, the facts and
the advice of a tax advisor. A default in the module would be a tax decision made by software.

## Decision

1. The VAT category of revenue (as in EN 16931) is set per revenue account by the tenant; there is
   no default.
2. The module supports the categories `S`, `Z`, `E`, `AE`, `G` and `O`, checks that rate, exemption
   reason, issuer and debtor fit the category, and leaves the choice to the tenant.

## Alternatives considered

- **A default category for associations:** wrong for many of them.

## Consequences

- Invoices can only be made once the tenant has set the categories of its revenue accounts.
