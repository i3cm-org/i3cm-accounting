//! Copies made by the kernel's order operation `clone`. It takes the values and links of the source over
//! and runs the hooks of a create, but none for the links.

use serde_json::{Value, json};

use crate::items::hook_only;
use crate::{ENTRY, Host, error, first_end, is_finalized, param, part};

/// Hook `after` on `create` of entries: the copy of an entry is a draft of its own. It is not
/// booked, no invoice issued, and reverses nothing, whatever its source is.
pub fn draft_copy(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "draftCopy")?;
    let (Some(id), Some(_)) = (param(params, "id"), param(params, "clonedFrom")) else {
        return Ok(json!({}));
    };
    let view = host.ledger()?.get(id)?;
    let Some(e) = part(&view, ENTRY) else {
        return Ok(json!({}));
    };
    let mut values = json!({});
    if is_finalized(e) {
        values["status"] = json!("draft");
    }
    if e.get("invoiceState") == Some(&json!("issued")) {
        values["invoiceState"] = Value::Null;
    }
    let mut ops = vec![];
    if values.as_object().is_some_and(|v| !v.is_empty()) {
        ops.push(json!({ "op": "update", "id": id, "types": { ENTRY: values } }));
    }
    if first_end(&view, "reverses").is_some() {
        ops.push(json!({ "op": "unlink", "id": id, "end": "reverses" }));
    }
    if !ops.is_empty() {
        host.order(&Value::Array(ops))?;
    }
    Ok(json!({ "id": id }))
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
