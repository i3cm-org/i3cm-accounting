# 0022 — A company can be a debtor

- Status: accepted
- Date: 2026-12-25

## Context

Invoices go to companies as well as to persons. Until now a debtor was a part of a person
([0010](0010-debtor-is-a-part-of-the-person.md)), so a company had to be kept as a person with the
company's name typed into the debtor.

## Decision

1. `accounting:Debtor` attaches to a `base:Person` or a `base:Company` (`@requires(Person, Company)`,
   one of them). The debtor still is the object it is attached to.
2. The name on invoices is the debtor's own `name`, else the company's name, else the person's first
   and last name.
3. The debtor has an optional `contactName` (text), answered by `invoiceData` as `buyer.contact`.

## Alternatives considered

- **A type of its own for companies as debtors:** entries, open items and other modules would have to
  know two types.
- **A reference to the contact person:** an invoice needs only the name; a reference would need rights
  on that person and a rule for what happens when the person is deleted.

## Consequences

- Existing debtors stay as they are; entries, open items and modules that attach to a debtor or find
  it at a person need no change.
- With two possible hosts, a path, filter or grouping rule at `accounting:Debtor` cannot name
  attributes of the host, such as `lastName`.
- The kernel's type check warns that the debtor's `name` hides the company's (`name.shadows_host`).
  With two possible hosts the warning has no effect: a rule at the debtor reads the debtor's own name.
- `invoiceData` reads as the caller, so the name of the company or person needs read on it. The
  module's profiles do not grant that; a debtor with a `name` of its own needs nothing more.
- An object that is both a person and a company appears under the company's name.
