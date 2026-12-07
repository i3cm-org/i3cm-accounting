import type { ProfileDef, FilterDef, OperationDef, HookDef, CarrierDef } from "@i3cm/lib";

export const module = { name: "accounting", requires: ["base"] };
export const rooms: string[] = ["accounting"];
export const profiles: ProfileDef[] = [
  /** Reads the chart of accounts and the fiscal years. */
  { name: "reader", rights: [
    { sign: "+", art: ["read"], types: ["accounting:Account", "accounting:FiscalYear", "accounting:Issuer"], room: "accounting" } ] },
  /**
   * A clerk creates entries and changes them until they are finalized. Lines are read and written
   * with the rights on their entry. The module's hooks keep finalized entries and their lines
   * unchanged for everyone. Until entries are kept in a room per clerk, every clerk reaches every
   * entry in the accounting room.
   */
  { name: "clerk", includes: ["accounting:reader"], rights: [
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:JournalEntry"], room: "accounting" },
    { sign: "+", art: ["create", "delete"], types: ["accounting:JournalLine"], room: "accounting" },
    /* open items are written only by the module; clerks read them and settle them with clearings, which nobody changes */
    { sign: "+", art: ["read"], types: ["accounting:OpenItem", "accounting:Clearing"], room: "accounting" },
    { sign: "+", art: ["create"], types: ["accounting:Clearing"], room: "accounting" },
    /* debtors are parts of persons, which live in rooms of other modules; the head of accounting keeps them */
    { sign: "+", art: ["read"], types: ["accounting:Debtor"], room: "root" } ] },
  /**
   * Head of accounting: chart of accounts, fiscal years and mandates; reads all entries and changes
   * drafts.
   */
  { name: "chief", includes: ["accounting:clerk"], rights: [
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:Account", "accounting:FiscalYear", "accounting:Mandate", "accounting:Issuer"], room: "accounting" },
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:JournalEntry", "accounting:JournalLine"], room: "accounting" },
    { sign: "+", art: ["read", "create", "write"], types: ["accounting:Debtor"], room: "root" },
    /* the advisor of a mandate is a carrier; linking it needs read on the carrier */
    { sign: "+", art: ["read"], types: ["base:Carrier"], room: "root" } ] },
  /** A tax advisor reads the chart of accounts. Reading the fiscal years of their mandates with
   *  their finalized entries comes with a room per fiscal year; until then this profile reaches
   *  no entry. */
  { name: "advisor", rights: [
    { sign: "+", art: ["read"], types: ["accounting:Account"], room: "accounting" } ] },
  /** Only for the module's account: creates open items and keeps their open amount. */
  { name: "keeper",
    selfService: "the module's account writes open items from finalized entries and their clearings",
    rights: [
    { sign: "+", art: ["read"], types: ["accounting:Account", "accounting:JournalEntry", "accounting:JournalLine", "accounting:Clearing", "accounting:Issuer"], room: "accounting" },
    { sign: "+", art: ["read", "create", "write"], types: ["accounting:OpenItem"], room: "accounting" },
    { sign: "+", art: ["read"], types: ["accounting:Debtor"], room: "root" } ] },
];
/** The module's own account: writes open items. */
export const carriers: CarrierDef[] = [ { name: "system", profiles: ["keeper"] } ];
export const filters: Record<string, FilterDef> = {
  draft: { type: "accounting:JournalEntry", where: "status = 'draft'" },
  finalized: { type: "accounting:JournalEntry", where: "status = 'finalized'" },
  unpaid: { type: "accounting:OpenItem", where: "status != 'cleared'" },
};
export const operations: OperationDef[] = [
  { name: "finalize" },
  { name: "guardFinalized" },
  { name: "guardLink" },
  { name: "checkEntry" },
  { name: "clear" },
  { name: "invoiceData" },
  { name: "openItems", impersonates: ["system"] },
  { name: "syncItem", impersonates: ["system"] },
  { name: "checkClearing", impersonates: ["system"] },
  { name: "guardClearing" },
  { name: "checkItem", impersonates: ["system"] },
  { name: "checkIssuer", impersonates: ["system"] },
  { name: "backfillOpenItems", impersonates: ["system"] },
];
export const hooks: HookDef[] = [
  { type: "accounting:JournalEntry", on: "update", phase: "before", op: "guardFinalized" },
  { type: "accounting:JournalEntry", on: "delete", phase: "before", op: "guardFinalized" },
  { type: "accounting:JournalEntry", on: "content", phase: "before", op: "guardFinalized" },
  { type: "accounting:JournalLine", on: "update", phase: "before", op: "guardFinalized" },
  { type: "accounting:JournalLine", on: "delete", phase: "before", op: "guardFinalized" },
  { type: "accounting:JournalLine", on: "link", end: "entry", phase: "before", op: "guardLink" },
  { type: "accounting:JournalLine", on: "unlink", end: "entry", phase: "before", op: "guardLink" },
  { type: "accounting:JournalLine", on: "link", end: "account", phase: "before", op: "guardLink" },
  { type: "accounting:JournalLine", on: "unlink", end: "account", phase: "before", op: "guardLink" },
  { type: "accounting:JournalEntry", on: "create", phase: "commit", op: "checkEntry" },
  { type: "accounting:JournalEntry", on: "update", phase: "commit", op: "checkEntry" },
  { type: "accounting:JournalLine", on: "create", phase: "commit", op: "checkEntry" },
  { type: "accounting:JournalLine", on: "update", phase: "commit", op: "checkEntry" },
  { type: "accounting:JournalLine", on: "link", end: "entry", phase: "commit", op: "checkEntry" },
  { type: "accounting:JournalLine", on: "unlink", end: "entry", phase: "commit", op: "checkEntry" },
  { filter: "@finalized", on: "enter", op: "openItems" },
  { type: "accounting:Clearing", on: "link", end: "item", phase: "after", op: "syncItem" },
  { type: "accounting:Clearing", on: "create", phase: "commit", op: "checkClearing" },
  { type: "accounting:Clearing", on: "update", phase: "before", op: "guardClearing" },
  { type: "accounting:Clearing", on: "delete", phase: "before", op: "guardClearing" },
  { type: "accounting:Clearing", on: "unlink", end: "item", phase: "before", op: "guardClearing" },
  { type: "accounting:Clearing", on: "unlink", end: "by", phase: "before", op: "guardClearing" },
  { type: "accounting:JournalEntry", on: "link", end: "debtor", phase: "before", op: "guardLink" },
  { type: "accounting:JournalEntry", on: "unlink", end: "debtor", phase: "before", op: "guardLink" },
  { type: "accounting:JournalEntry", on: "link", end: "fiscalYear", phase: "before", op: "guardLink" },
  { type: "accounting:JournalEntry", on: "unlink", end: "fiscalYear", phase: "before", op: "guardLink" },
  { type: "accounting:OpenItem", on: "create", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "update", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "link", end: "debtor", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "unlink", end: "debtor", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "link", end: "line", phase: "commit", op: "checkItem" },
  { type: "accounting:OpenItem", on: "unlink", end: "line", phase: "commit", op: "checkItem" },
  { type: "accounting:Issuer", on: "create", phase: "commit", op: "checkIssuer" },
];
