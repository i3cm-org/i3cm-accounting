//! What must not be deleted. The kernel's freeze keeps finalized entries and clearings from being
//! changed; that they are not deleted either is a rule of the books, so the module checks it itself
//! and does not rely on what the kernel allows for frozen objects and for what they point to.

use serde_json::{Value, json};

use crate::items::hook_only;
use crate::{
    ACCOUNT, CLEARING, CREDITOR, DEBTOR, ENTRY, Host, OPEN_ITEM, YEAR, error, is_finalized, param,
    part,
};

/// Hook `before` on `delete` (also `detach`) of entries, clearings, open items, accounts, fiscal
/// years debtors and creditors, reading as the module's account `ledger`: a finalized entry, a clearing and an open item
/// are never deleted, an account not while a line is booked on it, a fiscal year not while it has an
/// entry, a debtor or creditor not once a finalized entry names it. Drafts may go. An object `ledger` cannot read is not let through. A caller who cannot read
/// the object gets the kernel's error, not the reason.
pub fn guard_delete(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "guardDelete")?;
    let Some(id) = param(params, "id") else {
        return Ok(json!({}));
    };
    let ledger = host.ledger()?;
    let Ok(view) = ledger.get(id) else {
        host.get(id)?;
        return Err(error(
            "accounting.not_checkable",
            409,
            "the module cannot read the object to check whether it may be deleted",
            "Place it where the module's account reads it (a debtor or creditor anywhere below the root room, all else in a room of the module), then delete it.",
            json!({ "id": id, "type": params["type"] }),
        ));
    };
    let used = |end: &str| ledger.ends(id, end, 0, 1).map(|e| !e.is_empty());
    let (reason, hint) = match param(params, "type").unwrap_or_default() {
        ENTRY if part(&view, ENTRY).is_some_and(is_finalized) => (
            "the journal entry is finalized",
            "Correct it with a reversing entry.",
        ),
        CLEARING => (
            "clearings are never deleted",
            "Take it back with a clearing of the negative amount on the same open item and line.",
        ),
        OPEN_ITEM => (
            "open items are written only by the module",
            "Settle it with a clearing.",
        ),
        ACCOUNT if used("lines")? => (
            "journal lines are booked on the account",
            "Delete the drafts that use it first; with finalized entries, set `active` to false instead.",
        ),
        YEAR if used("entries")? => (
            "the fiscal year has journal entries",
            "Delete its drafts first; a year with finalized entries stays.",
        ),
        DEBTOR if booked(ledger.as_ref(), id, "entries")? => (
            "a finalized entry names the debtor",
            "Keep the person or company; the books and their invoices need its data.",
        ),
        CREDITOR if booked(ledger.as_ref(), id, "supplierEntries")? => (
            "a finalized entry names the creditor",
            "Keep the person or company; the books need its data.",
        ),
        _ => return Ok(json!({})),
    };
    host.get(id)?;
    Err(error(
        "accounting.not_deletable",
        409,
        &format!("the object cannot be deleted: {reason}"),
        hint,
        json!({ "id": id, "type": params["type"] }),
    ))
}

/// Does a finalized entry name the party, at its end `end`? Drafts do not count.
fn booked(ledger: &dyn Host, id: &str, end: &str) -> Result<bool, String> {
    let mut offset = 0;
    loop {
        let page = ledger.ends(id, end, offset, 100)?;
        for entry in &page {
            if let Ok(view) = ledger.get(entry)
                && part(&view, ENTRY).is_some_and(is_finalized)
            {
                return Ok(true);
            }
        }
        if page.len() < 100 {
            return Ok(false);
        }
        offset += 100;
    }
}
