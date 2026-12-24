//! What must not be deleted. The kernel's freeze keeps finalized entries and clearings from being
//! changed; that they are not deleted either is a rule of the books, so the module checks it itself
//! and does not rely on what the kernel allows for frozen objects and for what they point to.

use serde_json::{Value, json};

use crate::items::hook_only;
use crate::{ACCOUNT, CLEARING, ENTRY, Host, OPEN_ITEM, YEAR, error, is_finalized, param, part};

/// Hook `before` on `delete` (also `detach`) of entries, clearings, open items, accounts and fiscal
/// years, reading as the carrier: a finalized entry, a clearing and an open item are never deleted,
/// an account not while a line is booked on it, a fiscal year not while it has an entry. Drafts may
/// go. An object the carrier cannot read is not let through: the kernel's error refuses the order.
pub fn guard_delete(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "guardDelete")?;
    let Some(id) = param(params, "id") else {
        return Ok(json!({}));
    };
    let sys = host.ledger()?;
    let view = sys.get(id)?;
    let used = |end: &str| sys.ends(id, end, 0, 1).map(|e| !e.is_empty());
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
            "Set `active` to false; the account then stays for the entries it has.",
        ),
        YEAR if used("entries")? => (
            "the fiscal year has journal entries",
            "Delete its drafts first; a year with finalized entries stays.",
        ),
        _ => return Ok(json!({})),
    };
    Err(error(
        "accounting.not_deletable",
        409,
        &format!("the object cannot be deleted: {reason}"),
        hint,
        json!({ "id": id, "type": params["type"] }),
    ))
}
