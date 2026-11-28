import type { ProfileDef, FilterDef } from "@i3cm/lib";

export const module = { name: "accounting", requires: ["base"] };
export const rooms: string[] = ["accounting"];
export const profiles: ProfileDef[] = [
  /** Reads the chart of accounts and the fiscal years. */
  { name: "reader", rights: [
    { sign: "+", art: ["read"], types: ["accounting:Account", "accounting:FiscalYear"], room: "accounting" } ] },
  /**
   * A clerk creates entries, reads their own entries and changes their own drafts until they are
   * finalized. Reading carriers is needed to link `enteredBy` to oneself; it goes away once a hook
   * sets `enteredBy`.
   */
  { name: "clerk", includes: ["accounting:reader"],
    selfService: "writing status can only end the clerk's own write access (finalizing); enteredBy and lines can only be set on entries the clerk may already write",
    rights: [
    { sign: "+", art: ["create"], types: ["accounting:JournalEntry", "accounting:JournalLine"], room: "accounting" },
    { sign: "+", art: ["read"], types: ["accounting:JournalEntry"], room: "accounting", when: "enteredBy = %me" },
    { sign: "+", art: ["read"], types: ["accounting:JournalLine"], room: "accounting", when: "entry.enteredBy = %me" },
    { sign: "+", art: ["write", "delete"], types: ["accounting:JournalEntry"], room: "accounting",
      when: "enteredBy = %me and status != 'finalized'" },
    { sign: "+", art: ["write", "delete"], types: ["accounting:JournalLine"], room: "accounting",
      when: "entry.enteredBy = %me and entry.status != 'finalized'" },
    { sign: "+", art: ["read"], types: ["base:Carrier"], room: "root" } ] },
  /**
   * Head of accounting: chart of accounts, fiscal years and mandates; reads all entries and changes
   * drafts. Finalized entries stay unchanged for everyone.
   */
  { name: "chief", includes: ["accounting:clerk"],
    selfService: "the head of accounting administers mandates; tax advisors do not get this profile",
    rights: [
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:Account", "accounting:FiscalYear", "accounting:Mandate"], room: "accounting" },
    { sign: "+", art: ["read"], types: ["accounting:JournalEntry", "accounting:JournalLine"], room: "accounting" },
    { sign: "+", art: ["write", "delete"], types: ["accounting:JournalEntry"], room: "accounting", when: "status != 'finalized'" },
    { sign: "+", art: ["write", "delete"], types: ["accounting:JournalLine"], room: "accounting", when: "entry.status != 'finalized'" },
    { sign: "+", art: ["place", "remove"], types: ["accounting:Account", "accounting:FiscalYear", "accounting:Mandate", "accounting:JournalEntry", "accounting:JournalLine"], room: "accounting" } ] },
  /** A tax advisor reads the chart of accounts and the fiscal years of their mandates with their finalized entries. */
  { name: "advisor", rights: [
    { sign: "+", art: ["read"], types: ["accounting:Account"], room: "accounting" },
    { sign: "+", art: ["read"], types: ["accounting:Mandate"], room: "accounting", when: "advisor = %me" },
    { sign: "+", art: ["read"], types: ["accounting:FiscalYear"], room: "accounting", when: "mandates.advisor = %me" },
    { sign: "+", art: ["read"], types: ["accounting:JournalEntry"], room: "accounting",
      when: "fiscalYear.mandates.advisor = %me and status = 'finalized'" },
    { sign: "+", art: ["read"], types: ["accounting:JournalLine"], room: "accounting",
      when: "fiscalYear.mandates.advisor = %me and entry.status = 'finalized'" } ] },
];
export const filters: Record<string, FilterDef> = {
  draft: { type: "accounting:JournalEntry", where: "status = 'draft'" },
  finalized: { type: "accounting:JournalEntry", where: "status = 'finalized'" },
};
