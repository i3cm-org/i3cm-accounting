import { ns, partOf, autoFreeze, indexed, unique, hasContent, requires, Ref, Enum, LocalDate, Money, Int, Decimal, Formatted } from "@i3cm/lib";
import { Carrier, Person } from "@i3cm/base";

/** A ledger account of the chart of accounts. */
@ns("accounting")
export class Account {
  @unique @indexed number!: string;
  @indexed name!: string;
  @indexed kind!: Enum<"asset" | "liability" | "equity" | "expense" | "revenue">;
  @indexed active!: boolean;
  /** Debit lines on this account become open items when their entry is finalized (receivables). */
  openItems?: boolean;
  /** VAT category of revenue booked here, as in EN 16931: S, Z, E, AE, G or O. */
  vatCategory?: Enum<"S" | "Z" | "E" | "AE" | "G" | "O">;
  /** VAT rate in percent of revenue booked here. */
  vatRate?: Decimal<5, 2>;
  /** Why revenue booked here carries no VAT (for E, AE, G and O). */
  exemptionReason?: string;
}

/** A fiscal year. Entries belong to one; a tax advisor's mandate covers some. */
@ns("accounting")
export class FiscalYear {
  @unique @indexed year!: Int;
  startDate!: LocalDate;
  endDate!: LocalDate;
  @indexed status!: Enum<"open" | "closed">;
}

/**
 * A journal entry (double-entry booking record) with its lines. A draft may be unbalanced; when it is
 * finalized, debit and credit must balance per currency, and the module freezes it with its lines at
 * the end of that order: from then on nobody changes it. Corrections are made by a reversing entry.
 * The receipt is the entry's content. A clerk reads the entries in the room `accounting` and changes
 * drafts there.
 */
@ns("accounting") @hasContent()
export class JournalEntry {
  @indexed documentDate!: LocalDate;
  @indexed postingDate!: LocalDate;
  @indexed documentNumber!: string;
  text?: string;
  @indexed status!: Enum<"draft" | "finalized">;
  fiscalYear!: Ref<FiscalYear, "entries">;
  /** When the open items of the entry are due; the document date if empty. */
  @indexed dueDate?: LocalDate;
  /** The period of the service invoiced, for invoices. */
  serviceStart?: LocalDate;
  serviceEnd?: LocalDate;
  /** Whom the entry invoices; its open items name the same debtor. */
  debtor?: Ref<Debtor, "entries">;
}

/** One debit or credit line of a journal entry, a part of it: read and written with the rights on
 *  its entry, frozen with it. */
@ns("accounting")
export class JournalLine {
  @partOf entry!: Ref<JournalEntry, "lines", "1..n">;
  account!: Ref<Account, "lines">;
  side!: Enum<"debit" | "credit">;
  amount!: Money;
}

/**
 * A tax advisor's mandate: which fiscal years the advisor may read. The dates document the period;
 * they do not end access by themselves. A mandate ends by unlinking its fiscal years or deleting it.
 * For now a mandate grants no access.
 */
@ns("accounting")
export class Mandate {
  advisor!: Ref<Carrier, "mandates">;
  fiscalYears!: Ref<FiscalYear, "mandates">[];
  @indexed startDate!: LocalDate;
  @indexed endDate?: LocalDate;
}

/**
 * Billing data of a person who receives invoices: a part of the person object itself, so the debtor
 * is the person.
 */
@ns("accounting") @requires(Person)
export class Debtor {
  /** The debtor's number at the issuer, e.g. a customer or member number. */
  @indexed number?: string;
  /** Name on invoices, if not the person's first and last name (e.g. a household or a firm). */
  name?: string;
  street?: string;
  postcode?: string;
  city?: string;
  /** ISO 3166 code, two capital letters. */
  country!: string;
  email?: Formatted<"email">;
  vatId?: string;
}

/** Who issues the invoices: one per tenant. */
@ns("accounting")
export class Issuer {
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
 * An open item: what a debit line on an account with open items still claims. Created when its entry
 * is finalized; only the module changes it, from its clearings.
 */
@ns("accounting")
export class OpenItem {
  @indexed dueDate!: LocalDate;
  amount!: Money;
  openAmount!: Money;
  @indexed status!: Enum<"open" | "partial" | "cleared">;
  line!: Ref<JournalLine, "openItem", "0..1">;
  debtor?: Ref<Debtor, "openItems">;
}

/**
 * A clearing: a credit line (a payment, a credit) that settles an open item, wholly or in part.
 * A clearing is frozen when it is created and never changes; a negative amount reverses an earlier
 * one.
 */
@ns("accounting") @autoFreeze
export class Clearing {
  amount!: Money;
  @indexed date?: LocalDate;
  item!: Ref<OpenItem, "clearings">;
  by!: Ref<JournalLine, "clearings">;
}
