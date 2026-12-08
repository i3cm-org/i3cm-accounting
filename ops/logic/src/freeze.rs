//! Freezing. A finalized journal entry is frozen with its lines at the end of the order that
//! finalizes it; a clearing is frozen when it is created (`@autoFreeze`). From then on the kernel
//! refuses every change with `object.frozen`. The module's carrier freezes; no profile for people
//! carries the right `freeze`. A module upgrade freezes what was finalized or cleared before.

use serde_json::{Value, json};

use crate::items::hook_only;
use crate::{CLEARING, ENTRY, Host, ISSUER, error, first_end, is_finalized, param, part};

/// The kernel's type of a module's object in the tenant.
const MODULE: &str = "base:Module";
/// The kernel's supertype of a module's configuration.
const CONFIG: &str = "base:ModuleConfig";

fn is_frozen(view: &Value) -> bool {
    view.get("frozen").and_then(Value::as_bool) == Some(true)
}

/// Filter hook on entering `@finalized`: mark the entry to be frozen with its lines at the end of
/// the order, as the carrier. The caller who finalized stays the one who changed the entry. An
/// entry the carrier cannot read is not left unfrozen: the order is refused.
pub fn seal(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "seal")?;
    let Some(id) = param(params, "id") else {
        return Ok(json!({}));
    };
    let sys = host.system()?;
    let view = sys.get(id).map_err(|_| {
        error(
            "accounting.not_sealable",
            409,
            "the module cannot read the finalized entry to freeze it",
            "Finalize entries in the rooms of the module, where the module's account reads them.",
            json!({ "entry": id }),
        )
    })?;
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

/// Lifecycle hook on `activate` and `upgrade`, as the carrier and in one go. Part B freezes every
/// finalized entry not frozen yet, then every clearing not frozen yet; balance is not checked again,
/// every finalized entry was checked when it was finalized. Part A then creates a room for every
/// fiscal year without one and assigns the advisors from their mandates (see `rooms`). Part C looks
/// at the issuer, which is the module's configuration: a tenant has at most one. Data from before
/// that rule may hold several; part C deletes none and names them under `issuers` (empty when there
/// is at most one), so the head of accounting keeps one by hand. A single issuer without `module`
/// is linked to the module's object, in case the kernel has not done so (`moduleLinked`), if the
/// kernel says beforehand that the link may be written; else it is skipped (`moduleLinkSkipped`).
/// A second run finds nothing and writes nothing.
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
    freeze_all(host, &entries)?;
    let clearings = all(host, CLEARING, "_frozen = false")?;
    freeze_all(host, &clearings)?;
    let rooms = crate::rooms::upgrade_rooms(host)?;
    let mut issuers = all(host, ISSUER, "name.exists()")?;
    let (module_linked, module_link_skipped) = match issuers.as_slice() {
        [one] => link_module(host, one)?,
        [] => (false, Some("no_issuer")),
        _ => (false, Some("several_issuers")),
    };
    if issuers.len() < 2 {
        issuers.clear();
    }
    Ok(json!({
        "frozenEntries": entries.len(),
        "frozenClearings": clearings.len(),
        "yearRooms": rooms["yearRooms"],
        "assigned": rooms["assigned"],
        "ended": rooms["ended"],
        "issuers": issuers,
        "moduleLinked": module_linked,
        "moduleLinkSkipped": module_link_skipped,
    }))
}

/// The module's object (`base:Module` named `accounting`), if the module's account can read it.
fn module_object(host: &dyn Host) -> Result<Option<String>, String> {
    let found = host.query(MODULE, &json!({ "equals": { "name": "accounting" } }))?;
    // `equals` answers a plain array; a paged answer carries `items`
    let items = found.as_array().or_else(|| found["items"].as_array());
    Ok(items
        .and_then(|i| i.first())
        .and_then(|i| i["id"].as_str())
        .map(String::from))
}

/// Link the issuer's `module` to the module's object, only when it is empty. A failed write would
/// abort the whole upgrade, even if caught, so the hook asks first and sends no order when the
/// answer is no: write on the configuration type at the issuer (false or an error also when the
/// kernel does not know the type) and read on the module's object. Answers whether it linked, or
/// why it skipped.
fn link_module(host: &dyn Host, issuer: &str) -> Result<(bool, Option<&'static str>), String> {
    let Ok(view) = host.get(issuer) else {
        return Ok((false, Some("issuer_not_readable")));
    };
    if part(&view, ISSUER).is_none() {
        return Ok((false, Some("issuer_not_readable")));
    }
    if first_end(&view, "module").is_some() {
        return Ok((false, Some("linked_already")));
    }
    let Some(module) = module_object(host)? else {
        return Ok((false, Some("no_module_object")));
    };
    let may = |id: &str, art: &str| host.may(id, art).unwrap_or(false);
    if !may(issuer, &format!("write@{CONFIG}")) || !may(&module, &format!("read@{MODULE}")) {
        return Ok((false, Some("not_permitted")));
    }
    host.order(&json!([
        { "op": "link", "reference": "base:ModuleConfig.module", "from": issuer, "to": module }
    ]))?;
    Ok((true, None))
}
