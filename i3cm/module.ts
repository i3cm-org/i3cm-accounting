import type { ProfileDef, FilterDef, OperationDef, HookDef, CarrierDef, PlacementDef, PageDef } from "@i3cm/lib";

export const module = { name: "accounting", requires: ["base"], version: "0.4.0" };
/** Start number of the module on the colour circle of the tenant's colour scheme. */
export const color = { start: 11 };
/** Under `accounting/desks` one room per desk, under `accounting/years` one room per fiscal year. */
export const rooms: string[] = ["accounting", "accounting/desks", "accounting/years"];
export const profiles: ProfileDef[] = [
  /** Reads the chart of accounts and the fiscal years. */
  { name: "reader", assign: "person", rights: [
    { sign: "+", art: ["read"], types: ["accounting:Account", "accounting:FiscalYear", "accounting:Issuer"], room: "accounting" } ] },
  /**
   * The base profile of a clerk at the room `accounting`: accounts, fiscal years, debtors, open
   * items and clearings. Entries are booked at a desk: a clerk also needs a desk, where the module
   * assigns the profile `desk`.
   */
  { name: "clerk", assign: "person", includes: ["accounting:reader"], rights: [
    /* open items are written only by the module; clerks read them and settle them with clearings, which are frozen when created */
    { sign: "+", art: ["read"], types: ["accounting:OpenItem", "accounting:Clearing"], room: "accounting" },
    { sign: "+", art: ["create"], types: ["accounting:Clearing"], room: "accounting" },
    /* debtors are parts of persons, which live in rooms of other modules; the head of accounting keeps them */
    { sign: "+", art: ["read"], types: ["accounting:Debtor"], room: "root" } ] },
  /**
   * The clerk's rights at their desk, assigned by the module at the desk's room: entries and their
   * lines made there, and the desk itself. Finalizing freezes an entry with its lines, so nobody
   * changes them afterwards.
   */
  { name: "desk", assign: "data", rights: [
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:JournalEntry", "accounting:JournalLine"] },
    { sign: "+", art: ["read"], types: ["accounting:Desk"] } ] },
  /**
   * Head of accounting: chart of accounts, fiscal years, desks and mandates; reads all entries in
   * every desk and year room and changes drafts; reads the earlier versions of entries, lines, open
   * items and clearings.
   */
  { name: "chief", assign: "person", includes: ["accounting:clerk"], rights: [
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:Account", "accounting:FiscalYear", "accounting:Desk", "accounting:Mandate", "accounting:Issuer"], room: "accounting" },
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:JournalEntry", "accounting:JournalLine"], room: "accounting" },
    { sign: "+", art: ["history"], types: ["accounting:JournalEntry", "accounting:JournalLine", "accounting:OpenItem", "accounting:Clearing"], room: "accounting" },
    { sign: "+", art: ["read", "create", "write"], types: ["accounting:Debtor"], room: "root" },
    /* the clerk of a desk and the advisor of a mandate are carriers; linking them needs read on the carrier */
    { sign: "+", art: ["read"], types: ["base:Carrier"], room: "root" } ] },
  /**
   * A tax advisor at the room of a fiscal year of their mandates, assigned by the module: the year
   * and its finalized entries. Lines are read with the right on their entry.
   */
  { name: "advisor", assign: "data", rights: [
    { sign: "+", art: ["read"], types: ["accounting:FiscalYear", "accounting:JournalEntry"] } ] },
  /** A tax advisor with at least one mandate, assigned by the module: the chart of accounts. */
  { name: "advisor-base", assign: "data", rights: [
    { sign: "+", art: ["read"], types: ["accounting:Account"], room: "accounting" } ] },
  /**
   * Only for the module's account: creates open items and keeps their open amount; freezes finalized
   * entries with their lines, and on upgrade the finalized entries and clearings made before. Creates
   * the rooms of desks and fiscal years and keeps the assignments of `desk`, `advisor` and
   * `advisor-base` in step with desks and mandates; it holds every right of these profiles itself.
   * No profile for people carries `freeze`, `place` or `remove`.
   */
  { name: "keeper", assign: "account",
    selfService: "the module's account writes open items from finalized entries and their clearings, freezes finalized entries, and assigns the profiles of desks and mandates from the data",
    rights: [
    { sign: "+", art: ["read"], types: ["accounting:Account", "accounting:Clearing", "accounting:Mandate"], room: "accounting" },
    /* write on the issuer: on upgrade the module links its end `module` if the kernel has not */
    { sign: "+", art: ["read", "write"], types: ["accounting:Issuer"], room: "accounting" },
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:JournalEntry", "accounting:JournalLine"], room: "accounting" },
    /* write on desks and fiscal years: the module links their end `room` */
    { sign: "+", art: ["read", "write"], types: ["accounting:Desk", "accounting:FiscalYear"], room: "accounting" },
    { sign: "+", art: ["freeze"], types: ["accounting:JournalEntry", "accounting:JournalLine", "accounting:Clearing"], room: "accounting" },
    { sign: "+", art: ["read", "create", "write"], types: ["accounting:OpenItem"], room: "accounting" },
    { sign: "+", art: ["read", "create"], types: ["base:Room"], room: "accounting" },
    { sign: "+", art: ["read", "grant"], types: ["base:Assignment"], room: "accounting" },
    { sign: "+", art: ["place", "remove"], types: ["accounting:JournalEntry", "accounting:JournalLine", "accounting:FiscalYear", "accounting:Desk"], room: "accounting" },
    /* profiles are found by name to assign them, the module's object to link the issuer; they lie outside the module's rooms */
    { sign: "+", art: ["read"], types: ["accounting:Debtor", "base:Carrier", "base:Profile", "base:Module"], room: "root" } ] },
];
/** The module's own account: writes open items, freezes finalized entries, keeps rooms and assignments. */
export const carriers: CarrierDef[] = [ { name: "system", profiles: ["keeper"] } ];
/**
 * A fiscal year and a desk lie in their room; a finalized entry lies also in the room of its fiscal
 * year. A draft lies where it was created: in the room of a desk, or, created by the head of
 * accounting, in the room `accounting`.
 */
export const placements: PlacementDef[] = [
  { name: "yearInRoom", type: "accounting:FiscalYear", on: "room",
    action: "place", target: "room" },
  { name: "deskInRoom", type: "accounting:Desk", on: "room",
    action: "place", target: "room" },
  { name: "finalizedInYear", type: "accounting:JournalEntry", on: "status", is: ["finalized"],
    action: "place", target: "fiscalYear.room", fallback: "@accounting" },
];
export const filters: Record<string, FilterDef> = {
  draft: { type: "accounting:JournalEntry", where: "status = 'draft'" },
  finalized: { type: "accounting:JournalEntry", where: "status = 'finalized'" },
  unpaid: { type: "accounting:OpenItem", where: "status != 'cleared'" },
  /* every desk, mandate and fiscal year: deleting one leaves the filter, which a hook sees with the old state */
  anyDesk: { type: "accounting:Desk", where: "name.exists()" },
  anyMandate: { type: "accounting:Mandate", where: "startDate.exists()" },
  anyYear: { type: "accounting:FiscalYear", where: "year.exists()" },
};
export const operations: OperationDef[] = [
  { name: "finalize" },
  { name: "checkEntry", impersonates: ["system"] },
  { name: "seal", impersonates: ["system"], hookOnly: true },
  { name: "upgrade", hookOnly: true },
  { name: "yearRoom", impersonates: ["system"], hookOnly: true },
  { name: "syncDesk", impersonates: ["system"], hookOnly: true },
  { name: "syncMandate", impersonates: ["system"], hookOnly: true },
  { name: "clear" },
  { name: "invoiceData", dataSource: true },
  { name: "openItems", impersonates: ["system"] },
  { name: "syncItem", impersonates: ["system"] },
  { name: "checkClearing", impersonates: ["system"] },
  { name: "checkItem", impersonates: ["system"] },
  { name: "backfillOpenItems", impersonates: ["system"] },
];
export const hooks: HookDef[] = [
  { type: "accounting:JournalEntry", on: "create", phase: "commit", op: "checkEntry" },
  { type: "accounting:JournalEntry", on: "update", phase: "commit", op: "checkEntry" },
  { type: "accounting:JournalLine", on: "create", phase: "commit", op: "checkEntry" },
  { type: "accounting:JournalLine", on: "update", phase: "commit", op: "checkEntry" },
  { type: "accounting:JournalLine", on: "link", end: "entry", phase: "commit", op: "checkEntry" },
  { type: "accounting:JournalLine", on: "unlink", end: "entry", phase: "commit", op: "checkEntry" },
  { type: "accounting:JournalEntry", on: "freeze", phase: "commit", op: "checkEntry" },
  { filter: "@finalized", on: "enter", op: "openItems" },
  { filter: "@finalized", on: "enter", op: "seal" },
  { type: "accounting:FiscalYear", on: "create", phase: "after", op: "yearRoom" },
  { filter: "@anyYear", on: "leave", op: "yearRoom" },
  { type: "accounting:Desk", on: "create", phase: "after", op: "syncDesk" },
  { type: "accounting:Desk", on: "link", end: "clerk", phase: "after", op: "syncDesk" },
  { type: "accounting:Desk", on: "unlink", end: "clerk", phase: "after", op: "syncDesk" },
  { filter: "@anyDesk", on: "leave", op: "syncDesk" },
  { type: "accounting:Mandate", on: "create", phase: "after", op: "syncMandate" },
  { type: "accounting:Mandate", on: "link", end: "advisor", phase: "after", op: "syncMandate" },
  { type: "accounting:Mandate", on: "unlink", end: "advisor", phase: "after", op: "syncMandate" },
  { type: "accounting:Mandate", on: "link", end: "fiscalYears", phase: "after", op: "syncMandate" },
  { type: "accounting:Mandate", on: "unlink", end: "fiscalYears", phase: "after", op: "syncMandate" },
  { filter: "@anyMandate", on: "leave", op: "syncMandate" },
  { type: "accounting:Clearing", on: "link", end: "item", phase: "after", op: "syncItem" },
  { type: "accounting:Clearing", on: "create", phase: "commit", op: "checkClearing" },
  { type: "accounting:OpenItem", on: "create", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "update", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "link", end: "debtor", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "unlink", end: "debtor", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "link", end: "line", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "unlink", end: "line", phase: "commit", op: "checkItem" },
  { on: "activate", op: "upgrade" },
  { on: "upgrade", op: "upgrade" },
];
/**
 * Administration pages; the work itself stays in the views. `access`: who advises on which fiscal
 * years (mandates) and who books at which desk, which is where the profiles `advisor` and `desk`
 * come from. `setup`: chart of accounts, fiscal years and the issuer of invoices; every reader sees
 * it, only the head of accounting changes anything there.
 */
export const pages: PageDef[] = [
  { name: "access", level: "useradmin", title: "Mandates and desks", titleKey: "accounting-page-access",
    requires: { profiles: ["chief"] } },
  { name: "setup", level: "moduleadmin", title: "Accounts, years and issuer", titleKey: "accounting-page-setup",
    requires: { profiles: ["reader"] } },
];
