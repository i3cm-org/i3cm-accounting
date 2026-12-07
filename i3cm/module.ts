import type { ProfileDef, FilterDef, OperationDef, HookDef, CarrierDef } from "@i3cm/lib";

export const module = { name: "accounting", requires: ["base"], version: "0.4.0" };
export const rooms: string[] = ["accounting"];
export const profiles: ProfileDef[] = [
  /** Reads the chart of accounts and the fiscal years. */
  { name: "reader", rights: [
    { sign: "+", art: ["read"], types: ["accounting:Account", "accounting:FiscalYear", "accounting:Issuer"], room: "accounting" } ] },
  /**
   * A clerk creates entries and changes them until they are finalized. Lines are parts of their
   * entry and take its rights. Finalizing freezes an entry with its lines, so nobody changes them
   * afterwards. Until entries are kept in rooms per desk, every clerk reaches every entry in the
   * accounting room.
   */
  { name: "clerk", includes: ["accounting:reader"], rights: [
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:JournalEntry"], room: "accounting" },
    { sign: "+", art: ["create", "delete"], types: ["accounting:JournalLine"], room: "accounting" },
    /* open items are written only by the module; clerks read them and settle them with clearings, which are frozen when created */
    { sign: "+", art: ["read"], types: ["accounting:OpenItem", "accounting:Clearing"], room: "accounting" },
    { sign: "+", art: ["create"], types: ["accounting:Clearing"], room: "accounting" },
    /* debtors are parts of persons, which live in rooms of other modules; the head of accounting keeps them */
    { sign: "+", art: ["read"], types: ["accounting:Debtor"], room: "root" } ] },
  /**
   * Head of accounting: chart of accounts, fiscal years and mandates; reads all entries and changes
   * drafts; reads the earlier versions of entries, lines, open items and clearings.
   */
  { name: "chief", includes: ["accounting:clerk"], rights: [
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:Account", "accounting:FiscalYear", "accounting:Mandate", "accounting:Issuer"], room: "accounting" },
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:JournalEntry", "accounting:JournalLine"], room: "accounting" },
    { sign: "+", art: ["history"], types: ["accounting:JournalEntry", "accounting:JournalLine", "accounting:OpenItem", "accounting:Clearing"], room: "accounting" },
    { sign: "+", art: ["read", "create", "write"], types: ["accounting:Debtor"], room: "root" },
    /* the advisor of a mandate is a carrier; linking it needs read on the carrier */
    { sign: "+", art: ["read"], types: ["base:Carrier"], room: "root" } ] },
  /** A tax advisor reads the chart of accounts. Reading the fiscal years of their mandates with
   *  their finalized entries comes with a room per fiscal year; until then this profile reaches
   *  no entry. */
  { name: "advisor", rights: [
    { sign: "+", art: ["read"], types: ["accounting:Account"], room: "accounting" } ] },
  /**
   * Only for the module's account: creates open items and keeps their open amount; freezes finalized
   * entries with their lines, and on upgrade the finalized entries and clearings made before. No
   * profile for people carries `freeze`.
   */
  { name: "keeper",
    selfService: "the module's account writes open items from finalized entries and their clearings and freezes finalized entries",
    rights: [
    { sign: "+", art: ["read"], types: ["accounting:Account", "accounting:JournalEntry", "accounting:JournalLine", "accounting:Clearing", "accounting:Issuer"], room: "accounting" },
    { sign: "+", art: ["freeze"], types: ["accounting:JournalEntry", "accounting:JournalLine", "accounting:Clearing"], room: "accounting" },
    { sign: "+", art: ["read", "create", "write"], types: ["accounting:OpenItem"], room: "accounting" },
    { sign: "+", art: ["read"], types: ["accounting:Debtor"], room: "root" } ] },
];
/** The module's own account: writes open items and freezes finalized entries. */
export const carriers: CarrierDef[] = [ { name: "system", profiles: ["keeper"] } ];
export const filters: Record<string, FilterDef> = {
  draft: { type: "accounting:JournalEntry", where: "status = 'draft'" },
  finalized: { type: "accounting:JournalEntry", where: "status = 'finalized'" },
  unpaid: { type: "accounting:OpenItem", where: "status != 'cleared'" },
};
export const operations: OperationDef[] = [
  { name: "finalize" },
  { name: "checkEntry", impersonates: ["system"] },
  { name: "seal", impersonates: ["system"], hookOnly: true },
  { name: "upgrade", hookOnly: true },
  { name: "clear" },
  { name: "invoiceData", dataSource: true },
  { name: "openItems", impersonates: ["system"] },
  { name: "syncItem", impersonates: ["system"] },
  { name: "checkClearing", impersonates: ["system"] },
  { name: "checkItem", impersonates: ["system"] },
  { name: "checkIssuer", impersonates: ["system"] },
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
  { type: "accounting:Clearing", on: "link", end: "item", phase: "after", op: "syncItem" },
  { type: "accounting:Clearing", on: "create", phase: "commit", op: "checkClearing" },
  { type: "accounting:OpenItem", on: "create", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "update", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "link", end: "debtor", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "unlink", end: "debtor", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "link", end: "line", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "unlink", end: "line", phase: "commit", op: "checkItem" },
  { type: "accounting:Issuer", on: "create", phase: "commit", op: "checkIssuer" },
  { on: "activate", op: "upgrade" },
  { on: "upgrade", op: "upgrade" },
];
