# 0019 — Types bring a default view with their icon

- Status: accepted
- Date: 2026-12-16

## Context

Decision [0017](0017-administration-pages-and-icons.md) let the views name the icons and gave the
types only an icon weight. Kernel 0.12.6 lets a type declare a default view (`@defaultView`): its
icon, a description and the views it opens in. Search hits and mixed lists show objects by their
default view, and the search leaves out types without one unless the caller asks for all types. A
default view may name only a view whose entry is the type. An icon a view names for a type replaces
the type's own one inside that view. The kernel has no icon for a view's node.

## Decision

1. Every type that a view of the module shows declares a default view with its icon:
   `Account` (opens in `accounts`), `FiscalYear` (`journal`), `Desk` (`desks`), `JournalEntry`
   (`drafts`), `Mandate` (`mandates`), `OpenItem` (`openItems`); `JournalLine` and `Clearing`
   only with their icon, since no view starts at them.
2. `Debtor` and `Issuer` get no default view: no view of the module shows them.
3. The views keep their `icons`; inside a view they replace the type's icon.
4. Icon weights stay: 50, and 10 for `Debtor`. The icon files for views' nodes are dropped.

## Alternatives considered

- **Icons only on the views (as in 0017):** the module's objects would not be found by the search
  unless the caller asks for all types, and would show without an icon in lists.
- **Default views for the debtor and the issuer too:** they would be found, but would offer no view
  to open; left until a view shows them.

## Consequences

- 0017 put the icons on the views only; the types now carry their icon too.
- Each type with a default view needs the text `accounting-<Type>--view-description` in every
  language that names the type.
- A finalized entry and a cleared open item offer no view to open: `drafts` and `openItems` show
  only drafts and unpaid items.
- The module needs kernel 0.12.6 or later.
