import { aspect } from "@i3cm/lib";

/*
 * Icons: each view names one icon per type it shows (files under `ui/icons/`); an object with
 * several types shows their icons side by side, ordered by the types' `@iconWeight`. A view itself
 * has no icon of its own: the kernel offers no place for one.
 */
const entryIcons = {
  "accounting:JournalEntry": "journal-entry.svg",
  "accounting:JournalLine": "journal-line.svg",
};

const entryNode = {
  attributes: { documentNumber: "documentNumber", documentDate: "documentDate", postingDate: "postingDate",
    text: "text", status: "status", invoiceState: "invoiceState", lineCount: "lines.count()" },
  tabs: { lines: { path: "lines", columns: { side: "side", amount: "amount", taxCategory: "taxCategory", taxRate: "taxRate" } }, issuedBy: { path: "issuedBy" } },
  files: { "{_content.filename}": "_content" },
};

/** Journal: fiscal years with their entries. */
export const journal = aspect("journal", {
  entry: { type: "accounting:FiscalYear" },
  icons: { "accounting:FiscalYear": "fiscal-year.svg", ...entryIcons },
  nodes: {
    "accounting:FiscalYear": {
      attributes: { year: "year", status: "status", entryCount: "entries.count()" },
      subNodes: { entries: { path: "entries", folder: true } },
    },
    "accounting:JournalEntry": entryNode,
  },
});

/** Drafts not yet finalized, by month of posting. */
export const drafts = aspect("drafts", {
  entry: { type: "accounting:JournalEntry", groupBy: ["postingDate.toString().substring(0, 7)"], where: "@draft" },
  icons: entryIcons,
  nodes: { "accounting:JournalEntry": entryNode },
});

/** Chart of accounts, by kind. */
export const accounts = aspect("accounts", {
  entry: { type: "accounting:Account", groupBy: ["kind"] },
  icons: { "accounting:Account": "account.svg" },
  nodes: {
    "accounting:Account": { attributes: { number: "number", name: "name", kind: "kind", active: "active", payment: "payment", openItems: "openItems", payables: "payables" } },
  },
});

/** Mandates of tax advisors. */
export const mandates = aspect("mandates", {
  entry: { type: "accounting:Mandate" },
  icons: { "accounting:Mandate": "mandate.svg", "accounting:FiscalYear": "fiscal-year.svg" },
  nodes: {
    "accounting:Mandate": {
      attributes: { startDate: "startDate", endDate: "endDate" },
      tabs: { advisor: { path: "advisor" }, fiscalYears: { path: "fiscalYears", columns: { year: "year" } } },
    },
  },
});

/** Open items not yet cleared, by month due. */
export const openItems = aspect("openItems", {
  entry: { type: "accounting:OpenItem", groupBy: ["dueDate.toString().substring(0, 7)"], where: "@unpaid" },
  icons: { "accounting:OpenItem": "open-item.svg", "accounting:Clearing": "clearing.svg" },
  nodes: {
    "accounting:OpenItem": {
      attributes: { dueDate: "dueDate", amount: "amount", openAmount: "openAmount", status: "status", reversed: "reversed" },
      tabs: { clearings: { path: "clearings", columns: { date: "date", amount: "amount", kind: "kind" } } },
    },
  },
});

/** What we still owe, by month due. */
export const payables = aspect("payables", {
  entry: { type: "accounting:OpenItem", groupBy: ["dueDate.toString().substring(0, 7)"], where: "@unpaidPayables" },
  icons: { "accounting:OpenItem": "open-item.svg", "accounting:Clearing": "clearing.svg" },
  nodes: {
    "accounting:OpenItem": {
      attributes: { dueDate: "dueDate", amount: "amount", openAmount: "openAmount", status: "status", reversed: "reversed" },
      tabs: {
        creditor: { path: "creditor" },
        clearings: { path: "clearings", columns: { date: "date", amount: "amount", kind: "kind" } },
      },
    },
  },
});

/** Payables that must not be paid yet. */
export const blockedPayments = aspect("blockedPayments", {
  entry: { type: "accounting:PaymentBlock", where: "status != 'cleared'" },
  icons: { "accounting:PaymentBlock": "open-item.svg", "accounting:OpenItem": "open-item.svg" },
  nodes: {
    "accounting:PaymentBlock": { attributes: { dueDate: "dueDate", openAmount: "openAmount", blocks: "blocks.reason" } },
  },
});

/** Payables whose payment is instructed and not booked yet, by day. */
export const instructedPayments = aspect("instructedPayments", {
  entry: { type: "accounting:PaymentInstructed", groupBy: ["date"] },
  icons: { "accounting:PaymentInstructed": "open-item.svg", "accounting:OpenItem": "open-item.svg" },
  nodes: {
    "accounting:PaymentInstructed": { attributes: { date: "date", amount: "amount", key: "key", openAmount: "openAmount" } },
  },
});

/** Desks: where each clerk books. */
export const desks = aspect("desks", {
  entry: { type: "accounting:Desk" },
  icons: { "accounting:Desk": "desk.svg" },
  nodes: {
    "accounting:Desk": {
      attributes: { name: "name" },
      tabs: { clerk: { path: "clerk" } },
    },
  },
});

/** Bank accounts and cash boxes, with the button that says payments are booked up to today. */
export const payments = aspect("payments", {
  entry: { type: "accounting:Account", where: "@paymentAccounts" },
  icons: { "accounting:Account": "account.svg" },
  nodes: {
    "accounting:Account": { attributes: { number: "number", name: "name", active: "active" } },
  },
});

/** Up to which day the payments of each payment account are booked. An account nobody confirmed yet is missing here;
 *  it is in `payments`. The day is a type of its own, which a view of accounts cannot show. */
export const paymentDays = aspect("paymentDays", {
  entry: { type: "accounting:PaymentsBooked", where: "payment = true" },
  icons: { "accounting:PaymentsBooked": "account.svg", "accounting:Account": "account.svg" },
  nodes: {
    "accounting:PaymentsBooked": { attributes: { number: "number", name: "name", through: "through", active: "active" } },
  },
});

/** Tax rates by class; rows replaced by another are shown with it. */
export const taxRates = aspect("taxRates", {
  entry: { type: "accounting:TaxRate", groupBy: ["taxClass"] },
  icons: { "accounting:TaxRate": "tax-rate.svg" },
  nodes: {
    "accounting:TaxRate": {
      attributes: { validFrom: "validFrom", rate: "rate", category: "category", reason: "reason", correction: "correction" },
      tabs: { replacedBy: { path: "replacedBy" } },
    },
  },
});
