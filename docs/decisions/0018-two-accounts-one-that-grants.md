# 0018 — Two accounts of the module: one that grants, one that does not

- Status: accepted
- Date: 2026-12-16

## Context

The module acts as an account of its own in many hooks: to check entries, open items and clearings
whatever the caller reads, to write open items, to freeze finalized entries, and to create the rooms
of desks and fiscal years and the assignments that follow from desks and mandates. Only the last
needs the right `grant`. The kernel's type check warns about every operation that acts as an
account which may grant and is not `humanOnly`, because an agent a person invited could start it.
An operation run by hooks cannot be `humanOnly`. Assignments are objects that name their profile and
carry the origin the kernel gives them; one made by module code has the origin `module:accounting`.

## Decision

1. The module has two accounts. `system` (profile `keeper`) comes first, so the kernel runs the
   placement rules and the `activate` and `upgrade` hook as it; it creates rooms, places objects
   and assigns profiles. `ledger` (profile `ledger`) grants nothing; the hooks on entries, open
   items and clearings and the operation `backfillOpenItems` act as it.
2. Only the hooks `yearRoom`, `syncDesk` and `syncMandate` act as `system`. They stay hooks and keep
   the kernel's warning: they only write what the data of desks, mandates and fiscal years implies,
   and the kernel never lets module code create an assignment in the order of an agent a person invited.
3. Every handler of a hook is marked `hookOnly`.
4. The hooks keep only the assignments the module made (origin `module:accounting`) in step; an
   assignment of the same profile made by hand is neither counted nor ended.

## Alternatives considered

- **One account for everything:** simpler, but every operation acting as it could hand out rights,
  and the type check warns about ten operations instead of three.
- **Operations instead of hooks for desks and mandates, marked `humanOnly`:** the head of
  accounting would have to run an extra step after each change, and a desk without its assignment
  would be a normal state. Not chosen: the data stays the single source of the assignments.

## Consequences

- An agent a person invited holds no profile of the module meant for people, since those are never
  copied to it (`rights.denied`). If a tenant administrator assigned one to it by hand, its order
  that would create a desk with its clerk, link a clerk or change a mandate's advisor or years fails
  with `grant.reserved`. A person does it.
- A tenant administrator may still assign `desk` or `advisor` by hand; the module leaves such an
  assignment alone, and it stays until the administrator ends it.
- If another module attaches a type of its own to journal entries, the account `ledger` needs
  `freeze` on that type.

Note (2026-12-25): the kernel now answers such an agent with `object.not_found` or `room.unknown`, and refuses to assign
it a profile meant for people by hand (`grant.reserved`).
