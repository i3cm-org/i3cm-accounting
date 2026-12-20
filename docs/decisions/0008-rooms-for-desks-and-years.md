# 0008 — Rooms for desks and fiscal years

- Status: accepted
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
- A clerk needs both the profile `accounting:clerk` at the room `accounting` and the desk's profile at
  the desk's room. Drafts of the head of accounting live in the room `accounting`.
- Deleting a desk ends only the assignment; its room and entries stay.
- An operation moves drafts between desks; drafts from before the switch are moved by the head of
  accounting.
- The tax advisor gets rights at the rooms of fiscal years, not per mandate, because a fiscal year can
  belong to several mandates and a room has one parent; the advisor no longer reads the mandate itself.
- Decided: one desk per clerk.

Note (2026-12-07): until the desks exist, [0016](0016-profiles-without-conditions-before-rooms.md)
accepts one shared room for a while.
Note (2026-12-07): the operation that moves drafts between desks is dropped; drafts from before the
switch stay in the room `accounting`, where the head of accounting works on them.
Note (2026-12-07, later): accepted and built with version 0.4.0. The module creates the rooms of
desks and fiscal years with hooks and keeps the assignments in step; the upgrade creates the rooms
of existing fiscal years but no desks. The interim of
[0016](0016-profiles-without-conditions-before-rooms.md) ends with this version.

Note (2026-12-16): shipped with version 0.5.0, not 0.4.0. Version 0.4.0 brought only the freezing of
finalized entries and clearings; rooms, desks and assignments came with 0.5.0.

Note (2026-12-20): `accounting:clerk` and `accounting:chief` are assigned without a room, so that
their rights on debtors and carriers in the root room act; assigned at the room `accounting`, every
right acts only there.
