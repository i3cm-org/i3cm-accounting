import type { ProfileDef, FilterDef } from "@i3cm/lib";

export const module = { name: "accounting", requires: ["base"] };
export const rooms: string[] = ["accounting"];
export const profiles: ProfileDef[] = [
  /** Reads the chart of accounts. */
  { name: "reader", rights: [
    { sign: "+", art: ["read"], types: ["accounting:Account", "accounting:FiscalYear"], room: "accounting" } ] },
  /** A clerk creates entries and changes their own drafts until they are finalized. */
  { name: "clerk", includes: ["accounting:reader"],
    selfService: "writing status can only end the clerk's own access (finalizing); enteredBy and lines can only be set on entries the clerk may already write, and a hook sets enteredBy to the caller",
    rights: [
    { sign: "+", art: ["create"], types: ["accounting:JournalEntry", "accounting:JournalLine"], room: "accounting" },
    { sign: "+", art: ["read", "write", "delete"], types: ["accounting:JournalEntry"], room: "accounting",
      when: "enteredBy = %me and status != 'finalized'" },
    { sign: "+", art: ["read", "write", "delete"], types: ["accounting:JournalLine"], room: "accounting",
      when: "entry.enteredBy = %me and entry.status != 'finalized'" } ] },
  /** Head of accounting: everything, including chart of accounts, fiscal years and mandates. */
  { name: "chief", includes: ["accounting:clerk"],
    selfService: "the head of accounting administers mandates; tax advisors do not get this profile",
    rights: [
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:Account", "accounting:FiscalYear", "accounting:Mandate", "accounting:JournalEntry", "accounting:JournalLine"], room: "accounting" },
    { sign: "+", art: ["read"], types: ["base:Carrier"], room: "root" },
    { sign: "+", art: ["place", "remove"], types: ["*"], room: "accounting" } ] },
  /** A tax advisor reads the fiscal years of their mandates with their entries. */
  { name: "advisor", includes: ["accounting:reader"], rights: [
    { sign: "+", art: ["read"], types: ["accounting:Mandate"], room: "accounting", when: "advisor = %me" },
    { sign: "+", art: ["read"], types: ["accounting:JournalEntry"], room: "accounting", when: "fiscalYear.mandates.advisor = %me" },
    { sign: "+", art: ["read"], types: ["accounting:JournalLine"], room: "accounting", when: "fiscalYear.mandates.advisor = %me" } ] },
];
export const filters: Record<string, FilterDef> = {
  draft: { type: "accounting:JournalEntry", where: "status = 'draft'" },
  finalized: { type: "accounting:JournalEntry", where: "status = 'finalized'" },
};
