# 0008 — Rooms for desks and fiscal years

- Status: proposed
- Date: 2026-12-05

## Context

Kernel 0.12 takes rights only from rooms; conditions such as "entries I created" or "entries of my
mandates" go away. Clerks still must reach only their own drafts, and tax advisors only the
finalized entries of their years.

## Decision

1. Each fiscal year gets a room of its own; a finalized entry is placed in the room of its year.
2. A new type, the desk, stands for a place where a clerk books; each desk gets a room, and drafts
   live in the room of the desk they were made at.
3. The module assigns the clerk's profile at the desk's room and the advisor's profile at the rooms
   of the fiscal years of their mandates, and keeps these assignments in step with desks and
   mandates.

## Alternatives considered

- **One shared room for all drafts:** every clerk would reach every draft.

## Consequences

- Rights follow desks and mandates without conditions.
- Drafts from before the switch must be moved to desks by the head of accounting.
