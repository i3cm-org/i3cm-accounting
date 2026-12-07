# 0004 — Clearings are never changed; a negative clearing reverses one

- Status: accepted
- Date: 2026-11-28
- Note (2026-12-07): clearings are now frozen when they are created, and the kernel refuses every
  change; the guard hook is gone. See [0009](0009-freeze-finalized-entries.md).

## Context

A clearing records that a payment or credit settled an open item. Changing or deleting it later
would rewrite the history of payments.

## Decision

1. A clearing links one open item and one credit line with an amount. It is never updated, deleted
   or unlinked.
2. A wrong clearing is taken back by another clearing with the negative amount on the same open item
   and line.
3. The clearings of a line never exceed its amount, and the clearings between one open item and one
   line never sum below zero.
4. On an open item in whole cents, clearings are in whole cents too.

## Alternatives considered

- **Editable clearings:** simpler for users, but the open amount of past dates could no longer be
  reconstructed.

## Consequences

- The history of payments is complete.
- Correcting a clearing takes a second clearing.
