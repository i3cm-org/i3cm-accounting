//! Copies made by the kernel's order operation `clone`. It takes the values and links of the source over
//! and runs the hooks of a create, but none for the links.

use serde_json::{Value, json};

use crate::items::hook_only;
use crate::{ENTRY, Host, closed_years, error, first_end, is_finalized, param, part};

/// Hook `after` on `create` of entries: the copy of an entry is a draft of its own. It is not
/// booked, waits for no invoice number, names nobody who issued it and reverses nothing, whatever its
/// source is. The copy of an entry of a closed year is dated today and lies in the year open today.
pub fn draft_copy(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "draftCopy")?;
    let (Some(id), Some(_)) = (param(params, "id"), param(params, "clonedFrom")) else {
        return Ok(json!({}));
    };
    let ledger = host.ledger()?;
    let view = ledger.get(id)?;
    let Some(e) = part(&view, ENTRY) else {
        return Ok(json!({}));
    };
    let mut values = json!({ "status": "draft" });
    if e.get("invoiceState").is_some_and(|s| !s.is_null()) {
        values["invoiceState"] = Value::Null;
    }
    let mut links = vec![];
    for end in ["reverses", "issuedBy"] {
        if first_end(&view, end).is_some() {
            links.push(json!({ "op": "unlink", "id": id, "end": end }));
        }
    }
    if let Some(year) = first_end(&view, "fiscalYear")
        && closed_years(ledger.as_ref())?.contains(&year)
    {
        let today = host.today()?;
        let open = crate::reversal::open_year(ledger.as_ref(), &today)?;
        values["documentDate"] = json!(today);
        values["postingDate"] = json!(today);
        links.push(json!({ "op": "unlink", "id": id, "end": "fiscalYear" }));
        links.push(json!({ "op": "link", "reference": "accounting:JournalEntry.fiscalYear", "from": id, "to": open }));
    }
    // the draft first: only as a draft it may leave a closed year
    let mut ops = vec![json!({ "op": "update", "id": id, "types": { ENTRY: values } })];
    ops.extend(links);
    host.order(&Value::Array(ops))?;
    Ok(json!({ "id": id }))
}

/// Is the entry a draft made as a copy? It took its fiscal year over without a hook.
pub(crate) fn is_draft_copy(view: &Value) -> bool {
    first_end(view, "clonedFrom").is_some() && part(view, ENTRY).is_some_and(|e| !is_finalized(e))
}

/// Refuse the copy of a clearing: no hook of its links has run, so the open item would not follow.
pub(crate) fn no_copy(id: &str, view: &Value) -> Result<(), String> {
    if first_end(view, "clonedFrom").is_none() {
        return Ok(());
    }
    Err(error(
        "accounting.not_clonable",
        409,
        "a clearing cannot be copied",
        "Use the operation `clear` for a further clearing.",
        json!({ "id": id }),
    ))
}
