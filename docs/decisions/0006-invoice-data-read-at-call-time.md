# 0006 — Invoice data is read at the time of the call

- Status: accepted
- Date: 2026-11-29

## Context

An e-invoice needs data of the seller, the buyer and the lines with their VAT. A templates module
makes the document; accounting knows the data. The two should not depend on each other's code.

## Decision

1. The operation `invoiceData` answers the data of an invoice for an open item, in the invoice form
   of the templates module (`tpl`), with the caller's rights.
2. It reads issuer, debtor and revenue accounts at the time of the call. Nothing of the invoice is
   stored at the open item.
3. Before it answers, it computes the total from the revenue lines and their VAT and refuses when it
   does not match the open item.

## Alternatives considered

- **Storing the invoice data at finalizing:** more types and data, before freezing was available in
  the kernel.

## Consequences

- A later change of issuer, debtor or VAT rate changes the invoice data of entries booked before;
  a new VAT rate therefore means a new revenue account.
- Whether the data should be taken from the state at finalizing is open for the version on kernel
  0.12.

Note (2026-12-07): decided for kernel 0.12: the debtor is read in its state at finalizing, as soon
as module code can read the links of a frozen entry in that state. A new record will replace this
one then.
