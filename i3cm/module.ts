import type { ProfileDef, FilterDef, OperationDef, HookDef, CarrierDef, PageDef } from "@i3cm/lib";

export const module = { name: "accounting", requires: ["base"], version: "0.13.0", minKernel: "0.13.0-beta.1" };
/** Start number of the module on the colour circle of the tenant's colour scheme. */
export const color = { start: 11 };
/** Under `accounting/desks` one room per desk, under `accounting/years` one room per fiscal year. */
export const rooms: string[] = ["accounting", "accounting/desks", "accounting/years"];
export const profiles: ProfileDef[] = [
  /** Reads the chart of accounts, the fiscal years, the tax rates and up to when payments are booked. */
  { name: "reader", assign: "person", rights: [
    /* the issuer is the module's configuration: a right names both types, `colorScheme` belongs to `base:ModuleConfig` */
    { sign: "+", art: ["read"], types: ["accounting:Account", "accounting:FiscalYear", "accounting:Issuer", "base:ModuleConfig", "accounting:TaxRate", "accounting:PaymentsBooked"], room: "accounting" } ] },
  /**
   * The base profile of a clerk, assigned without a room so each right acts at the room it names:
   * accounts, fiscal years, debtors, open items and clearings. Entries are booked at a desk: a
   * clerk also needs a desk, where the module assigns the profile `desk`.
   */
  { name: "clerk", assign: "person", includes: ["accounting:reader"], rights: [
    /* open items are written only by the module; clerks read them and settle them with clearings, which are frozen when created */
    { sign: "+", art: ["read"], types: ["accounting:OpenItem", "accounting:Clearing", "accounting:PaymentBlock", "accounting:PaymentReleased", "accounting:PaymentInstructed", "accounting:PaymentWithdrawn"], room: "accounting" },
    { sign: "+", art: ["create"], types: ["accounting:Clearing"], room: "accounting" },
    /* confirms up to when the payments are booked */
    { sign: "+", art: ["create", "write"], types: ["accounting:PaymentsBooked"], room: "accounting" },
    /* debtors are parts of persons and companies, which live in rooms of other modules; the head of accounting keeps them */
    { sign: "+", art: ["read"], types: ["accounting:Debtor", "accounting:Creditor"], room: "root" } ] },
  /**
   * The clerk's rights at their desk, assigned by the module at the desk's room: entries and their
   * lines made there, and the desk itself. Finalizing freezes an entry with its lines, so nobody
   * changes them afterwards.
   */
  { name: "desk", assign: "data", rights: [
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:JournalEntry", "accounting:JournalLine"] },
    { sign: "+", art: ["read"], types: ["accounting:Desk"] } ] },
  /**
   * For modules that book, included in the profile of the module's own account: what booking at a desk
   * needs besides `desk`. Such an account is the `clerk` of a desk of its own, where the module assigns
   * `desk`; it reads its own entries there and no others, and every open item.
   */
  { name: "booking", assign: "account",
    selfService: "the account of a module that books reads accounts, years, debtors and open items and settles open items with its own entries",
    includes: ["accounting:reader"], rights: [
    { sign: "+", art: ["read"], types: ["accounting:OpenItem", "accounting:Clearing", "accounting:PaymentBlock", "accounting:PaymentReleased", "accounting:PaymentInstructed", "accounting:PaymentWithdrawn"], room: "accounting" },
    { sign: "+", art: ["create"], types: ["accounting:Clearing"], room: "accounting" },
    { sign: "+", art: ["read"], types: ["accounting:Debtor", "accounting:Creditor"], room: "root" } ] },
  /**
   * For modules that pay, included in the profile of the module's own account: block payables, take the
   * own block off, instruct payments and withdraw instructions. Reads what `booking` reads.
   */
  { name: "paying", assign: "account",
    selfService: "the account of a module that pays blocks payables, instructs their payment and withdraws instructions",
    includes: ["accounting:booking"], rights: [
    { sign: "+", art: ["create"], types: ["accounting:PaymentBlock"], room: "accounting" },
    { sign: "+", art: ["create", "delete"], types: ["accounting:PaymentInstructed"], room: "accounting" } ] },
  /**
   * Head of accounting: chart of accounts, fiscal years, desks and mandates; reads all entries in
   * every desk and year room and changes drafts; reads the earlier versions of entries, lines, open
   * items and clearings.
   */
  { name: "chief", assign: "person", includes: ["accounting:clerk"], rights: [
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:Account", "accounting:FiscalYear", "accounting:Desk", "accounting:Mandate", "accounting:Issuer", "base:ModuleConfig", "accounting:TaxRate"], room: "accounting" },
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:JournalEntry", "accounting:JournalLine"], room: "accounting" },
    { sign: "+", art: ["history"], types: ["accounting:JournalEntry", "accounting:JournalLine", "accounting:OpenItem", "accounting:Clearing", "accounting:TaxRate", "accounting:PaymentsBooked"], room: "accounting" },
    { sign: "+", art: ["read", "create", "write"], types: ["accounting:Debtor", "accounting:Creditor"], room: "root" },
    /* blocks payables; an instruction is withdrawn through the operation, which asks for a reason */
    { sign: "+", art: ["create"], types: ["accounting:PaymentBlock"], room: "accounting" },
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
   * Only for the module's first account `system`: creates the rooms of desks and fiscal years and
   * keeps the assignments of `desk`, `advisor` and `advisor-base` in step with desks and mandates;
   * it holds every right of these profiles itself. The kernel places objects by the module's
   * placement rules and runs the lifecycle hooks as this account: on upgrade it freezes the
   * finalized entries and clearings made before. No profile for people carries `freeze`, `place`
   * or `remove`.
   */
  { name: "keeper", assign: "account",
    selfService: "the module's account creates the rooms of desks and fiscal years, places objects by the module's rules, freezes on upgrade, and assigns the profiles of desks and mandates from the data",
    rights: [
    /* read on accounts and every right on entries and lines: whoever assigns `desk`, `advisor` and
       `advisor-base` must hold their rights at the room */
    { sign: "+", art: ["read"], types: ["accounting:Account", "accounting:Clearing", "accounting:Issuer", "accounting:Mandate"], room: "accounting" },
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["accounting:JournalEntry", "accounting:JournalLine"], room: "accounting" },
    /* write on desks and fiscal years: the module links their end `room` */
    { sign: "+", art: ["read", "write"], types: ["accounting:Desk", "accounting:FiscalYear"], room: "accounting" },
    { sign: "+", art: ["freeze"], types: ["accounting:JournalEntry", "accounting:JournalLine", "accounting:Clearing"], room: "accounting" },
    { sign: "+", art: ["read", "create"], types: ["base:Room"], room: "accounting" },
    { sign: "+", art: ["read", "grant"], types: ["base:Assignment"], room: "accounting" },
    { sign: "+", art: ["remove"], types: ["accounting:JournalEntry", "accounting:JournalLine", "accounting:FiscalYear", "accounting:Desk"], room: "accounting" },
    /* of all types: a finalized entry goes to the room of its year with whatever other modules attached, such as a task */
    { sign: "+", art: ["place"], types: ["*"], room: "accounting" },
    /* a holder's assignments are found through its end `assignments` */
    { sign: "+", art: ["read"], types: ["base:Carrier"], room: "root" } ] },
  /**
   * Only for the module's second account `ledger`: creates open items from finalized entries and
   * keeps their open amount, settles what a reversed entry left behind, freezes finalized entries with
   * their lines, and reads what the checks
   * of entries, open items and clearings must see whatever the caller reads. It grants nothing, so
   * the operations that act as it may be started by anyone the operation lets in.
   */
  { name: "ledger", assign: "account",
    selfService: "the module's account writes open items from finalized entries and their clearings, clears what a reversing entry settles, and freezes finalized entries",
    rights: [
    { sign: "+", art: ["read"], types: ["accounting:Account", "accounting:FiscalYear", "accounting:JournalEntry", "accounting:JournalLine", "accounting:Clearing", "accounting:TaxRate", "accounting:PaymentsBooked"], room: "accounting" },
    /* only to hold a line while it is cleared: the kernel asks for write to hold an object. A used line is
       finalized and frozen, so nothing can be written there; the module never writes a draft's line */
    { sign: "+", art: ["write"], types: ["accounting:JournalLine"], room: "accounting" },
    /* the clearings of a reversing entry */
    { sign: "+", art: ["create"], types: ["accounting:Clearing"], room: "accounting" },
    { sign: "+", art: ["freeze"], types: ["accounting:JournalEntry", "accounting:JournalLine"], room: "accounting" },
    { sign: "+", art: ["read", "create", "write"], types: ["accounting:OpenItem"], room: "accounting" },
    { sign: "+", art: ["read", "create", "write", "delete"], types: ["accounting:PaymentBlock", "accounting:PaymentReleased"], room: "accounting" },
    /* why a person withdrew an instruction; it stays */
    { sign: "+", art: ["read", "create", "write"], types: ["accounting:PaymentWithdrawn"], room: "accounting" },
    /* an instruction goes when its item is cleared, or when the head of accounting withdraws it */
    { sign: "+", art: ["read", "delete"], types: ["accounting:PaymentInstructed"], room: "accounting" },
    { sign: "+", art: ["read"], types: ["accounting:Debtor", "accounting:Creditor"], room: "root" },
    /* whether the desk an entry was booked at belongs to a module's account */
    { sign: "+", art: ["read"], types: ["accounting:Desk", "base:Room"], room: "accounting" },
    { sign: "+", art: ["read"], types: ["base:Carrier"], room: "root" } ] },
];
/**
 * The module's own accounts. `system` comes first: the kernel runs the placement rules and the
 * lifecycle hooks as it. `ledger` grants nothing and serves the operations on entries, open items
 * and clearings.
 */
export const carriers: CarrierDef[] = [
  { name: "system", profiles: ["keeper"] },
  { name: "ledger", profiles: ["ledger"] },
];
/**
 * A fiscal year and a desk lie in their room; a finalized entry lies also in the room of its fiscal
 * year. A draft lies where it was created: in the room of a desk, or, created by the head of
 * accounting, in the room `accounting`. The rules need no fallback for years and desks: their end
 * `room` is required.
 */
export const placements = [
  { name: "yearInRoom", type: "accounting:FiscalYear", on: "room",
    action: "place", target: "room" },
  { name: "deskInRoom", type: "accounting:Desk", on: "room",
    action: "place", target: "room" },
  { name: "finalizedInYear", type: "accounting:JournalEntry", on: "status", is: ["finalized"],
    action: "place", target: "fiscalYear.room", fallback: "@accounting" },
];
export const filters: Record<string, FilterDef> = {
  /* every clearing, for `holdLine`; a condition on the amount or a link is not possible here */
  anyClearing: { type: "accounting:Clearing", where: "kind.exists() or kind.empty()" },
  draft: { type: "accounting:JournalEntry", where: "status = 'draft'" },
  finalized: { type: "accounting:JournalEntry", where: "status = 'finalized'" },
  paymentAccounts: { type: "accounting:Account", where: "payment = true" },
  /* receivables only, as before there were payables: callers write reminders from it */
  unpaid: { type: "accounting:OpenItem", where: "status != 'cleared' and (direction.empty() or direction = 'receivable')" },
  unpaidPayables: { type: "accounting:OpenItem", where: "status != 'cleared' and direction = 'payable'" },
  /* every desk, mandate and fiscal year: deleting one leaves the filter, which a hook sees with the old state */
  anyDesk: { type: "accounting:Desk", where: "name.exists()" },
  anyMandate: { type: "accounting:Mandate", where: "startDate.exists()" },
  anyYear: { type: "accounting:FiscalYear", where: "year.exists()" },
};
/**
 * Operations that act as `system` (it grants) run only as hooks; whoever writes desks, mandates and
 * fiscal years triggers them, and the kernel refuses the module to make assignments in the order of
 * an agent a person invited. The others act as `ledger`, which grants nothing.
 */
export const operations: OperationDef[] = [
  { name: "finalize" },
  { name: "checkEntry", impersonates: ["ledger"], hookOnly: true },
  { name: "draftCopy", impersonates: ["ledger"], hookOnly: true },
  { name: "seal", impersonates: ["ledger"], hookOnly: true },
  { name: "upgrade", hookOnly: true },
  { name: "yearRoom", impersonates: ["system"], hookOnly: true },
  { name: "syncDesk", impersonates: ["system"], hookOnly: true },
  { name: "syncMandate", impersonates: ["system"], hookOnly: true },
  { name: "reverse" },
  { name: "clear", impersonates: ["ledger"] },
  { name: "bookPayment", impersonates: ["ledger"] },
  { name: "suggestItems", impersonates: ["ledger"] },
  { name: "invoiceData", dataSource: true },
  { name: "taxRate" },
  { name: "guardTaxRate", impersonates: ["ledger"], hookOnly: true },
  { name: "checkTaxRate", impersonates: ["ledger"], hookOnly: true },
  { name: "confirmPayments" },
  { name: "paymentsBooked", impersonates: ["ledger"] },
  { name: "checkPayments", impersonates: ["ledger"], hookOnly: true },
  { name: "openItems", impersonates: ["ledger"], hookOnly: true },
  { name: "syncItem", impersonates: ["ledger"], hookOnly: true },
  { name: "holdLine", impersonates: ["ledger"], hookOnly: true },
  { name: "checkClearing", impersonates: ["ledger"], hookOnly: true },
  { name: "checkItem", impersonates: ["ledger"], hookOnly: true },
  { name: "checkAccount", impersonates: ["ledger"], hookOnly: true },
  { name: "blockPayment", impersonates: ["ledger"] },
  { name: "releasePayment", impersonates: ["ledger"] },
  { name: "instructPayment", impersonates: ["ledger"] },
  { name: "withdrawPayment", impersonates: ["ledger"] },
  { name: "guardBlock", impersonates: ["ledger"], hookOnly: true },
  { name: "checkPaying", impersonates: ["ledger"], hookOnly: true },
  { name: "backfillOpenItems", impersonates: ["ledger"] },
  { name: "guardDelete", impersonates: ["ledger"], hookOnly: true },
  { name: "guardYear", impersonates: ["ledger"], hookOnly: true },
];
export const hooks: HookDef[] = [
  /* the end state of every order; `part` stands for a change of the entry's lines */
  { type: "accounting:JournalEntry", phase: "transaction", on: ["create", "update", "content", "part", "freeze"], op: "checkEntry" },
  { type: "accounting:Clearing", phase: "transaction", on: "create", op: "checkClearing" },
  { type: "accounting:OpenItem", phase: "transaction", on: ["create", "update", "link", "unlink"], op: "checkItem" },
  { type: "accounting:Account", phase: "transaction", on: ["create", "update"], op: "checkAccount" },
  { type: "accounting:PaymentInstructed", phase: "transaction", on: ["create", "update", "attach"], op: "checkPaying" },
  { type: "accounting:PaymentBlock", phase: "transaction", on: ["create", "update", "attach"], op: "checkPaying" },
  /* a block belongs to who sets it */
  { type: "accounting:PaymentBlock", on: "create", phase: "before", op: "guardBlock" },
  { type: "accounting:TaxRate", phase: "transaction", on: ["create", "update", "attach", "link", "unlink"], op: "checkTaxRate" },
  { type: "accounting:PaymentsBooked", phase: "transaction", on: ["create", "update", "attach"], op: "checkPayments" },
  /* from its first day on a tax rate stays as it is */
  { type: "accounting:TaxRate", on: "update", phase: "before", op: "guardTaxRate" },
  { type: "accounting:TaxRate", on: "delete", phase: "before", op: "guardTaxRate" },
  { type: "accounting:TaxRate", on: "unlink", end: "replaces", phase: "before", op: "guardTaxRate" },
  /* a copy of a finalized entry must not be booked by copying */
  { type: "accounting:JournalEntry", on: "create", phase: "after", op: "draftCopy" },
  /* a link alone is no change of the entry for `checkEntry` */
  { type: "accounting:JournalEntry", on: "link", end: "fiscalYear", phase: "before", op: "guardYear" },
  { type: "accounting:JournalEntry", on: "unlink", end: "fiscalYear", phase: "before", op: "guardYear" },
  { type: "accounting:JournalEntry", on: "link", end: "debtor", phase: "before", op: "guardYear" },
  { type: "accounting:JournalEntry", on: "unlink", end: "debtor", phase: "before", op: "guardYear" },
  { type: "accounting:JournalEntry", on: "link", end: "creditor", phase: "before", op: "guardYear" },
  { type: "accounting:JournalEntry", on: "unlink", end: "creditor", phase: "before", op: "guardYear" },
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
  { type: "accounting:Clearing", on: "link", end: "by", phase: "after", op: "holdLine" },
  /* again at the end, before the checks: the hold above ends with its order, an explicit transaction later */
  { filter: "@anyClearing", on: "enter", op: "holdLine" },
  /* the books stay whole whatever the kernel allows for frozen objects */
  { type: "accounting:JournalEntry", on: "delete", phase: "before", op: "guardDelete" },
  { type: "accounting:Clearing", on: "delete", phase: "before", op: "guardDelete" },
  { type: "accounting:OpenItem", on: "delete", phase: "before", op: "guardDelete" },
  { type: "accounting:Account", on: "delete", phase: "before", op: "guardDelete" },
  { type: "accounting:FiscalYear", on: "delete", phase: "before", op: "guardDelete" },
  { type: "accounting:Debtor", on: "delete", phase: "before", op: "guardDelete" },
  { type: "accounting:Creditor", on: "delete", phase: "before", op: "guardDelete" },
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
