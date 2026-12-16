# 0017 — Administration pages, icons and colours (kernel 0.12)

- Status: accepted
- Date: 2026-12-08
- Note (2026-12-16): checked against kernel 0.12.6, which brings pages, icons on views, icon
  weights and the colour start. The server lists the pages, but its browser frame does not place
  pages by level yet, and the kernel offers no way to show a view inside a page. A view has no icon
  of its own in the kernel, so the module ships only icons of types. The frame publishes no signal
  class names yet.

## Context

Kernels after 0.12.0 let a module declare pages per level, let views name an icon per type with a weight on
the type, and give every module a start number on the tenant's colour circle. The module's work is
already done in its views. Two things are set up rather than worked in: who reaches what through
mandates and desks, and the chart of accounts, fiscal years and issuer. The kernel's planned generic page
of profiles offers only profiles assigned to persons, not `advisor`, `advisor-base` and `desk`,
which the module assigns from mandates and desks.

## Decision

1. No `work` page: the work stays in the views.
2. A page `access` at the level `useradmin`, for holders of `chief`: mandates and desks. It is the
   counterpart of the generic page of profiles for the profiles the module assigns from data.
3. A page `setup` at the level `moduleadmin`, for holders of `reader`: chart of accounts, fiscal
   years, issuer. Readers see it; only the head of accounting changes anything.
4. Icon weight 50 for every type, 10 for the debtor, which is a part of a person and stands behind
   the person's icon.
5. Colour start number 11. States are to be marked only with the colour scheme's signal classes,
   once it names them; the module ships no fixed colours and no CSS.

## Alternatives considered

- **`access` at the level `moduleadmin`:** mandates and desks would sit with the chart of accounts.
  Not chosen: they decide who reaches which data, which is user administration.
- **`setup` only for the head of accounting:** clerks and readers would lose the overview of
  accounts and years in the administration. Not chosen: reading them is already their right.

## Consequences

- A tenant sees the module's administration in two places, beside the kernel's generic pages.
- The weights may change once the kernel's own types carry weights and the order of icons is
  settled; the rule (parts of a person behind the person) stays.
- Until the frame can embed a view in a page, the pages explain and point to the views.
