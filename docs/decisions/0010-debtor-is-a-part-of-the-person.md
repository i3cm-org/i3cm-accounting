# 0010 — A debtor is a part of the person

- Status: accepted; extended to companies by [0022](0022-a-company-can-be-a-debtor.md)
- Date: 2026-11-29

## Context

Invoices go to people and organisations that already exist in the tenant as persons, often also as
members. A debtor object of its own would duplicate them.

## Decision

1. `accounting:Debtor` is a part with `@requires(Person)`: the billing data sits on the person
   object itself, so the debtor is the person.
2. It holds what an invoice needs beyond the person: number at the issuer, name on invoices, address,
   e-mail, VAT id; `country` is required.
3. Debtors are maintained by the head of accounting.

## Alternatives considered

- **A debtor object referencing the person:** two objects to keep in step.

## Consequences

- Other modules (for example a fee run) find the debtor through the person.
- Debtors are not meant to be frozen; their data is personal data that may have to be blanked.
