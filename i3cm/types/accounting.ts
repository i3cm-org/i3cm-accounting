import { ns, defaultView, partOf, autoFreeze, indexed, searchable, unique, hasContent, requires, iconWeight, noClone, notClonable, Ref, Enum, LocalDate, Money, Int, Decimal, Formatted, Struct } from "@i3cm/lib";
import { Carrier, Company, ModuleConfig, Person, Room } from "@i3cm/base";

/** A ledger account of the chart of accounts. */
@ns("accounting") @defaultView({ icon: "account.svg", views: ["accounting:accounts"] }) @iconWeight(50)
export class Account {
  @unique @indexed @searchable number!: string;
  @indexed @searchable name!: string;
  @indexed kind!: Enum<"asset" | "liability" | "equity" | "expense" | "revenue">;
  @indexed active!: boolean;
  /** Debit lines on this account become open items when their entry is finalized (receivables). */
  openItems?: boolean;
  /** Credit lines on this account become open items when their entry is finalized (payables). Not with `openItems`. */
  payables?: boolean;
  /** A bank account or the cash box: payments are booked here (see `PaymentsBooked`). */
  @indexed payment?: boolean;
  /** VAT category of revenue booked here, as in EN 16931: S, Z, E, AE, G or O. */
  vatCategory?: Enum<"S" | "Z" | "E" | "AE" | "G" | "O">;
  /** VAT rate in percent of revenue booked here. */
  vatRate?: Decimal<5, 2>;
  /** Why revenue booked here carries no VAT (for E, AE, G and O). */
  exemptionReason?: string;
}

/**
 * A fiscal year. Entries belong to one; a tax advisor's mandate covers some. The year has a room of
 * its own, created by the module: finalized entries of the year lie there too, and the advisors of
 * the year's mandates read them there.
 */
@ns("accounting") @notClonable @defaultView({ icon: "fiscal-year.svg", views: ["accounting:journal"] }) @iconWeight(50)
export class FiscalYear {
  @unique @indexed year!: Int;
  startDate!: LocalDate;
  endDate!: LocalDate;
  @indexed status!: Enum<"open" | "closed">;
  /** The year's room; linked only by the module. */
  room!: Ref<Room, "fiscalYear", "0..1">;
}

/**
 * A desk: where a clerk books. The desk has a room of its own, created by the module; drafts made at
 * the desk lie there, and only the desk's clerk and the head of accounting reach them. The module
 * assigns the profile `desk` at the room to the clerk and keeps it in step when the clerk changes.
 * Only the head of accounting creates, changes and deletes desks. Deleting a desk ends the clerk's
 * assignment; the room stays with its entries.
 */
@ns("accounting") @notClonable @defaultView({ icon: "desk.svg", views: ["accounting:desks"] }) @iconWeight(50)
export class Desk {
  @indexed @searchable name!: string;
  /** Who books at this desk: a person, or the account of a module that books. */
  clerk!: Ref<Carrier, "desks">;
  /** The desk's room; linked only by the module. */
  room!: Ref<Room, "desk", "0..1">;
}

/**
 * A journal entry (double-entry booking record) with its lines. A draft may be unbalanced; when it is
 * finalized, debit and credit must balance per currency, and the module freezes it with its lines at
 * the end of that order: from then on nobody changes it. Corrections are made by a reversing entry.
 * The receipt is the entry's content. A draft lies where it was created: in the room of a desk, or
 * in the room `accounting`. A finalized entry lies also in the room of its fiscal year.
 */
@ns("accounting") @hasContent() @defaultView({ icon: "journal-entry.svg", views: ["accounting:drafts"] }) @iconWeight(50)
export class JournalEntry {
  @indexed documentDate!: LocalDate;
  @indexed postingDate!: LocalDate;
  @indexed @searchable documentNumber!: string;
  @searchable text?: string;
  @indexed status!: Enum<"draft" | "finalized">;
  fiscalYear!: Ref<FiscalYear, "entries">;
  /** When the open items of the entry are due; the document date if empty. */
  @indexed dueDate?: LocalDate;
  /** `pending`: waits for its invoice and is not finalized before; `issued`: the invoice is out. */
  @indexed invoiceState?: Enum<"pending" | "issued">;
  /** The period of the service invoiced, for invoices. */
  serviceStart?: LocalDate;
  serviceEnd?: LocalDate;
  /** Whom the entry invoices; its open items name the same debtor. */
  debtor?: Ref<Debtor, "entries">;
  /** The supplier whose invoice or credit note the entry books. An entry names a debtor or a creditor, not both. */
  creditor?: Ref<Creditor, "supplierEntries">;
  /** Why the payable of this entry must not be paid yet: its open item starts with a `PaymentBlock`. */
  paymentBlock?: string;
  /** Cash discounts of the supplier: paid until the day (`YYYY-MM-DD`), the amount may be deducted. */
  discounts?: Struct<{ until: string; amount: string }>[];
  /** Of a payment: its key, so that it is not booked twice; `bookPayment` puts the account in front. */
  @unique @indexed paymentKey?: string;
  /** Who caused the entry, when a module books it with its own account at a desk of its own. */
  issuedBy?: Ref<Carrier, "issuedEntries">;
  /** The finalized entry this one takes back, in full; an entry is reversed at most once. */
  reverses?: Ref<JournalEntry, "reversedBy", "0..1">;
}

/** One debit or credit line of a journal entry, a part of it: read and written with the rights on
 *  its entry, frozen with it. */
@ns("accounting") @defaultView({ icon: "journal-line.svg" }) @iconWeight(50)
export class JournalLine {
  @partOf entry!: Ref<JournalEntry, "lines", "1..n">;
  account!: Ref<Account, "lines">;
  side!: Enum<"debit" | "credit">;
  amount!: Money;
  /** VAT category and rate in percent that held for this line; if empty, those of the revenue account. */
  taxCategory?: Enum<"S" | "Z" | "E" | "AE" | "G" | "O">;
  taxRate?: Decimal<5, 2>;
  /** Why the line carries no VAT, if it gives its own category (E, AE, G and O). */
  exemptionReason?: string;
}

/**
 * A tax advisor's mandate: which fiscal years the advisor may read. The module assigns the advisor
 * the profile `advisor` at the rooms of these years and `advisor-base` at the room `accounting`, and
 * keeps both in step with the mandates. The dates document the period; they do not end access by
 * themselves. A mandate ends by unlinking its fiscal years or deleting it. The advisor does not read
 * the mandate itself.
 */
@ns("accounting") @defaultView({ icon: "mandate.svg", views: ["accounting:mandates"] }) @iconWeight(50)
export class Mandate {
  advisor!: Ref<Carrier, "mandates">;
  fiscalYears!: Ref<FiscalYear, "mandates">[];
  @indexed startDate!: LocalDate;
  @indexed endDate?: LocalDate;
}

/**
 * Billing data of a person or a company that receives invoices: a part of that object itself, so the
 * debtor is the person or the company.
 */
@ns("accounting") @noClone @requires(Person, Company) @iconWeight(10)
export class Debtor {
  /** The debtor's number at the issuer, e.g. a customer or member number. */
  @indexed number?: string;
  /** Name on invoices, if not the person's first and last name or the company's name (e.g. a household). */
  name?: string;
  /** Contact person at the debtor, for the line "Attn." of an invoice. */
  contactName?: string;
  street?: string;
  postcode?: string;
  city?: string;
  /** ISO 3166 code, two capital letters. */
  country!: string;
  email?: Formatted<"email">;
  vatId?: string;
  /** The bank account the debtor pays from; helps to find what a payment is for. */
  @indexed iban?: Formatted<"iban">;
}

/**
 * Who issues the invoices: the module's configuration in the tenant, so a tenant has at most one;
 * the kernel refuses a second one with `config.exists`. It lies in the room `accounting`; readers
 * read it, the head of accounting writes, creates and deletes it.
 */
@ns("accounting") @iconWeight(50)
export class Issuer extends ModuleConfig {
  name!: string;
  street?: string;
  postcode?: string;
  city?: string;
  /** ISO 3166 code, two capital letters. */
  country!: string;
  vatId?: string;
  taxNumber?: string;
  /** Entry in a register, e.g. the register of associations. */
  registration?: string;
  /** Legal registration identifier of the seller, for invoices. */
  sellerId?: string;
  email?: Formatted<"email">;
  contactName?: string;
  contactPhone?: string;
  contactEmail?: Formatted<"email">;
  iban?: Formatted<"iban">;
  bic?: string;
  accountName?: string;
  paymentTerms?: string;
}

/**
 * A supplier in our books: a part of the person or company itself, as with `Debtor`. One object can be
 * both.
 */
@ns("accounting") @noClone @requires(Person, Company) @iconWeight(10)
export class Creditor {
  /** The number of the supplier in our books. */
  @indexed number?: string;
  /** Name on its invoices, if not the person's first and last name or the company's name. */
  name?: string;
  street?: string;
  postcode?: string;
  city?: string;
  /** ISO 3166 code, two capital letters. */
  country!: string;
  email?: Formatted<"email">;
  vatId?: string;
  /** The supplier's bank account; helps to find what a payment is for. Payments are not sent to it by this module. */
  @indexed iban?: Formatted<"iban">;
}

/**
 * An open item: what a debit line on an account with `openItems` still claims, or what we still owe
 * for a credit line on an account with `payables`. Created when its entry is finalized; only the
 * module changes it, from its clearings.
 */
@ns("accounting") @notClonable @defaultView({ icon: "open-item.svg", views: ["accounting:openItems", "accounting:payables"] }) @iconWeight(50)
export class OpenItem {
  @indexed dueDate!: LocalDate;
  amount!: Money;
  openAmount!: Money;
  @indexed status!: Enum<"open" | "partial" | "cleared">;
  /** `payable`: we owe it. Empty on items made before 0.11.0, which are all receivables. */
  @indexed direction?: Enum<"receivable" | "payable">;
  /** True if the entry behind the item is reversed: `cleared` then does not mean paid. */
  @indexed reversed?: boolean;
  line!: Ref<JournalLine, "openItem", "0..1">;
  debtor?: Ref<Debtor, "openItems">;
  creditor?: Ref<Creditor, "payables">;
  /** Of a payable: the cash discounts of its entry. */
  discounts?: Struct<{ until: string; amount: string }>[];
}

/**
 * A clearing: a line on the other side of the account (a payment, a credit) that settles an open item,
 * wholly or in part: a credit line for a receivable, a debit line for a payable.
 * A clearing is frozen when it is created and never changes; a negative amount reverses an earlier
 * one.
 */
@ns("accounting") @notClonable @autoFreeze @defaultView({ icon: "clearing.svg" }) @iconWeight(50)
export class Clearing {
  amount!: Money;
  @indexed date?: LocalDate;
  /** `reversal`: made by the module for a reversing entry; `discount`: a cash discount; empty for payments and credits. */
  @indexed kind?: Enum<"reversal" | "discount">;
  item!: Ref<OpenItem, "clearings">;
  by!: Ref<JournalLine, "clearings">;
}

/**
 * A payable that must not be paid yet. A part of the open item, written only by the module. Each block
 * belongs to the account that set it (`by`); the item is blocked as long as one is left.
 */
@ns("accounting") @requires(OpenItem) @iconWeight(10)
export class PaymentBlock {
  blocks!: Struct<{ by: string; reason: string; since: string }>[];
}

/** Who took the last block off a payable, and when. Written only by the module. */
@ns("accounting") @requires(OpenItem) @iconWeight(10)
export class PaymentReleased {
  @indexed date!: LocalDate;
  /** Why, if somebody else's block was taken off. */
  reason?: string;
  /** The account that did, by its ID: a link would keep the account from ever being deleted. */
  releasedBy?: string;
}

/**
 * The payment of a payable is instructed: it is not instructed again and not blocked. Goes when the item
 * is cleared or the instruction is withdrawn. The item is paid only once the payment is booked.
 */
@ns("accounting") @requires(OpenItem) @iconWeight(10)
export class PaymentInstructed {
  @indexed date!: LocalDate;
  amount!: Money;
  /** The cash discount taken with it: settled with the amount when the payment is booked. */
  discount?: Money;
  /** The key of the instruction, by which the bank's answer is matched; no two instructions have the same. */
  @unique @indexed key!: string;
}

/**
 * Instructions that were withdrawn with a reason, the latest last. Written only by the module; it stays when
 * the payment is instructed again.
 */
@ns("accounting") @requires(OpenItem) @iconWeight(10)
export class PaymentWithdrawn {
  withdrawals!: Struct<{ key: string; amount: string; discount?: string; by: string; reason: string; date: string }>[];
}

/**
 * Up to which day the payments of an account are booked. A part of the account itself; only for
 * accounts with `payment`.
 */
@ns("accounting") @noClone @requires(Account) @iconWeight(10)
export class PaymentsBooked {
  @indexed through!: LocalDate;
}

/**
 * The VAT rate of a tax class from a day on. Which row holds is decided by the day of the supply. A row
 * changes only before its first day; a wrong one is replaced by a new row, which says why.
 */
@ns("accounting") @defaultView({ icon: "tax-rate.svg", views: ["accounting:taxRates"] }) @iconWeight(50)
export class TaxRate {
  @indexed taxClass!: Enum<"standard" | "reduced" | "none">;
  /** Only for the class `none`: exempt from VAT, or outside its scope. */
  @indexed reason?: Enum<"exempt" | "outside">;
  /** In percent. */
  rate!: Decimal<5, 2>;
  /** VAT category as in EN 16931. */
  category!: Enum<"S" | "Z" | "E" | "G" | "O">;
  @indexed validFrom!: LocalDate;
  /** The wrong row this one takes the place of; that one no longer counts. */
  @noClone replaces?: Ref<TaxRate, "replacedBy", "0..1">;
  /** Why the other row was wrong. */
  correction?: string;
}
