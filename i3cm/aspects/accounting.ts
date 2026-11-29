import { aspect } from "@i3cm/lib";

const entryNode = {
  attributes: { documentNumber: "documentNumber", documentDate: "documentDate", postingDate: "postingDate",
    text: "text", status: "status", lineCount: "lines.count()" },
  tabs: { lines: { path: "lines", columns: { side: "side", amount: "amount" } } },
  files: { "{_content.filename}": "_content" },
};

/** Journal: fiscal years with their entries. */
export const journal = aspect("journal", {
  entry: { type: "accounting:FiscalYear" },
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
  nodes: { "accounting:JournalEntry": entryNode },
});

/** Chart of accounts, by kind. */
export const accounts = aspect("accounts", {
  entry: { type: "accounting:Account", groupBy: ["kind"] },
  nodes: {
    "accounting:Account": { attributes: { number: "number", name: "name", kind: "kind", active: "active" } },
  },
});

/** Mandates of tax advisors. */
export const mandates = aspect("mandates", {
  entry: { type: "accounting:Mandate" },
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
  nodes: {
    "accounting:OpenItem": {
      attributes: { dueDate: "dueDate", amount: "amount", openAmount: "openAmount", status: "status" },
      tabs: { clearings: { path: "clearings", columns: { date: "date", amount: "amount" } } },
    },
  },
});
