//! Freezing. A finalized journal entry is frozen with its lines at the end of the order that
//! finalizes it; a clearing is frozen when it is created (`@autoFreeze`). From then on the kernel
//! refuses every change with `object.frozen`. The module's carrier freezes; no profile for people
//! carries the right `freeze`. A module upgrade freezes what was finalized or cleared before.

use serde_json::{Value, json};

use crate::items::hook_only;
use crate::money::Balance;
use crate::{CLEARING, ENTRY, Host, amounts, error, is_finalized, param, part};

fn is_frozen(view: &Value) -> bool {
    view.get("frozen").and_then(Value::as_bool) == Some(true)
}

/// Filter hook on entering `@finalized`: mark the entry to be frozen with its lines at the end of
/// the order, as the carrier. The caller who finalized stays the one who changed the entry.
pub fn seal(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "seal")?;
    let Some(id) = param(params, "id") else {
        return Ok(json!({}));
    };
    let sys = host.system()?;
    let Ok(view) = sys.get(id) else {
        return Ok(json!({}));
    };
    if !part(&view, ENTRY).is_some_and(is_finalized) || is_frozen(&view) {
        return Ok(json!({ "id": id, "sealed": false }));
    }
    sys.order(&json!([{ "op": "freeze", "id": id }]))?;
    Ok(json!({ "id": id, "sealed": true }))
}

/// Commit hook on freezing an entry: only a finalized entry is frozen, whoever freezes it.
pub(crate) fn check_freeze(host: &dyn Host, id: &str) -> Result<(), String> {
    let sys = host.system()?;
    let Ok(view) = sys.get(id) else {
        return Ok(());
    };
    match part(&view, ENTRY) {
        Some(e) if !is_finalized(e) => Err(error(
            "accounting.not_finalized",
            409,
            "only a finalized journal entry is frozen",
            "Finalize the entry; finalizing freezes it.",
            json!({ "entry": id }),
        )),
        _ => Ok(()),
    }
}

/// All objects of a type matching `filter`, page by page.
fn all(host: &dyn Host, t: &str, filter: &str) -> Result<Vec<String>, String> {
    let mut out = vec![];
    let mut after: Option<String> = None;
    loop {
        let mut q = json!({ "where": filter, "limit": 500 });
        if let Some(a) = &after {
            q["after"] = json!(a);
        }
        let page = host.query(t, &q)?;
        out.extend(
            page["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|i| i["id"].as_str().map(String::from)),
        );
        match page["next"].as_str() {
            Some(n) if Some(n) != after.as_deref() => after = Some(n.to_string()),
            _ => return Ok(out),
        }
    }
}

/// Does a finalized entry balance? A line without valid amount counts as not balanced.
fn balances(host: &dyn Host, entry: &str) -> bool {
    let Ok(view) = host.get(entry) else {
        return true;
    };
    match amounts(host, entry, &view) {
        Ok(lines) => lines.len() >= 2 && Balance::of(&lines).unbalanced().is_empty(),
        Err(_) => false,
    }
}

/// Freeze the objects, at most 500 operations per order call, all in the open order.
fn freeze_all(host: &dyn Host, ids: &[String]) -> Result<(), String> {
    for chunk in ids.chunks(500) {
        let ops: Vec<Value> = chunk
            .iter()
            .map(|id| json!({ "op": "freeze", "id": id }))
            .collect();
        host.order(&Value::Array(ops))?;
    }
    Ok(())
}

/// Lifecycle hook on `activate` and `upgrade`, as the carrier and in one go: freeze every finalized
/// entry not frozen yet, then every clearing not frozen yet. An entry that does not balance is
/// frozen as well and named in `unbalanced`; it was final before and is corrected with a reversing
/// entry like any other. A second run finds nothing and writes nothing.
pub fn upgrade(host: &dyn Host, params: &Value) -> Result<Value, String> {
    if params.get("on").and_then(Value::as_str).is_none() {
        return Err(error(
            "accounting.hook_only",
            400,
            "this operation runs only as a hook of the module",
            "Use the module's operations instead.",
            json!({ "op": "upgrade" }),
        ));
    }
    let entries = all(host, ENTRY, "status = 'finalized' and _frozen = false")?;
    let unbalanced: Vec<&String> = entries.iter().filter(|e| !balances(host, e)).collect();
    freeze_all(host, &entries)?;
    let clearings = all(host, CLEARING, "_frozen = false")?;
    freeze_all(host, &clearings)?;
    Ok(json!({
        "frozenEntries": entries.len(),
        "frozenClearings": clearings.len(),
        "unbalanced": unbalanced,
    }))
}
