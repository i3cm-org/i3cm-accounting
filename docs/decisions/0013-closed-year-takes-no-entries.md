# 0013 — A closed fiscal year takes no entries, drafts included

- Status: accepted
- Date: 2026-11-28

## Context

Closing a year ends its bookkeeping. Drafts left in a closed year could still be finalized later.

## Decision

1. At the end of every order, each entry touched must lie in a fiscal year with status `open`; this
   holds for drafts too.

## Consequences

- Drafts must be finished or moved before a year is closed.
