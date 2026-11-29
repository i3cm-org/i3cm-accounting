import { ns, partOf, inheritsRights, indexed, unique, hasContent, Ref, Enum, LocalDate, Money, Int } from "@i3cm/lib";
import { Carrier } from "@i3cm/base";

/** A ledger account of the chart of accounts. */
@ns("accounting")
export class Account {
  @unique @indexed number!: string;
  @indexed name!: string;
  @indexed kind!: Enum<"asset" | "liability" | "equity" | "expense" | "revenue">;
  @indexed active!: boolean;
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
 * finalized, debit and credit must balance per currency, and from then on nobody changes it.
 * Corrections are made by a reversing entry. The receipt is the entry's content. A clerk reads the
 * entries they created and changes their own drafts.
 */
@ns("accounting") @hasContent()
export class JournalEntry {
  @indexed documentDate!: LocalDate;
  @indexed postingDate!: LocalDate;
  @indexed documentNumber!: string;
  text?: string;
  @indexed status!: Enum<"draft" | "finalized">;
  fiscalYear!: Ref<FiscalYear, "entries">;
}

/** One debit or credit line of a journal entry. It is read and written with the rights on its entry. */
@ns("accounting")
export class JournalLine {
  @partOf @inheritsRights entry!: Ref<JournalEntry, "lines", "1..n">;
  account!: Ref<Account, "lines">;
  side!: Enum<"debit" | "credit">;
  amount!: Money;
}

/**
 * A tax advisor's mandate: which fiscal years the advisor may read. The dates document the period;
 * they do not end access by themselves. A mandate ends by unlinking its fiscal years or deleting it.
 */
@ns("accounting")
export class Mandate {
  advisor!: Ref<Carrier, "mandates">;
  fiscalYears!: Ref<FiscalYear, "mandates">[];
  @indexed startDate!: LocalDate;
  @indexed endDate?: LocalDate;
}
