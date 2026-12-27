//! Freezing. A finalized journal entry is frozen with its lines at the end of the order that
//! finalizes it; a clearing is frozen when it is created (`@autoFreeze`). From then on the kernel
//! refuses every change with `object.frozen`. The module's carrier freezes; no profile for people
//! carries the right `freeze`. A module upgrade freezes what was finalized or cleared before.

use serde_json::{Value, json};

use crate::items::hook_only;
use crate::{CLEARING, ENTRY, Host, ISSUER, error, is_finalized, param, part};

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
    let sys = host.ledger()?;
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

/// Only a finalized entry is frozen, whoever freezes it.
pub(crate) fn check_freeze(view: &Value, id: &str) -> Result<(), String> {
    match part(view, ENTRY) {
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
pub(crate) fn all(host: &dyn Host, t: &str, filter: &str) -> Result<Vec<String>, String> {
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

/// How many objects a section of the upgrade freezes; an entry brings its lines along.
/// Small, because a database without statistics takes long for each line.
const SECTION: usize = 20;

/// The steps of the lifecycle hook, in this order.
const STEPS: [&str; 5] = ["entries", "clearings", "years", "advisors", "issuers"];

/// Since this version whatever is finalized or cleared is frozen in the same order, and the upgrade to it
/// froze what was there before.
const FROZEN_SINCE: [u64; 3] = [0, 5, 1];

/// Does an upgrade from this version find nothing to freeze? Looking for it reads every entry.
fn nothing_unfrozen(from: Option<&str>) -> bool {
    let numbers = from
        .unwrap_or_default()
        .split(['-', '+'])
        .next()
        .unwrap_or_default()
        .split('.')
        .map(str::parse)
        .collect::<Result<Vec<u64>, _>>();
    numbers.is_ok_and(|v| v.len() == 3 && v.as_slice() >= FROZEN_SINCE.as_slice())
}

/// Freeze the next objects that match, and say how many: fewer than `SECTION` are the last ones. `last` is
/// the first one of the section before: found again, it did not become frozen, and the hook would not end.
fn freeze_some(host: &dyn Host, t: &str, filter: &str, last: &mut Value) -> Result<usize, String> {
    let page = host.query(t, &json!({ "where": filter, "limit": SECTION }))?;
    let ids = crate::rooms::ids_of(&page);
    if let Some(id) = ids.first() {
        if last == id.as_str() {
            return Err(error(
                "accounting.not_frozen",
                409,
                "an object was frozen in the upgrade and is not frozen",
                "Look for a hook of another module that keeps it from being frozen.",
                json!({ "id": id }),
            ));
        }
        *last = json!(id);
        let ops = ids.iter().map(|id| json!({ "op": "freeze", "id": id }));
        host.order(&Value::Array(ops.collect()))?;
    }
    Ok(ids.len())
}

/// Lifecycle hook on `activate` and `upgrade`, as the carrier. First it freezes every finalized entry not
/// frozen yet, then every clearing; balance is not checked again, every finalized entry was checked
/// when it was finalized. Then it creates a room for every fiscal year without one and assigns the
/// advisors from their mandates (see `rooms`). Last it looks at the issuer, which is the module's
/// configuration: a tenant has at most one. Data from before that rule may hold several; it deletes
/// none and names them under `issuers` (empty when there is at most one), so the head of accounting
/// keeps one by hand. A second run finds nothing and writes nothing.
///
/// Coming from 0.5.1 or later it does not look for anything to freeze: there is none, and to find that out
/// takes a search through all entries.
///
/// It works in sections, each an order of its own with the kernel's full time limit: every step of an
/// upgrade is one, and each `SECTION` objects frozen. An activation stays in one order as long as
/// there is nothing to freeze. `state` carries the step and the counts; a section may run twice.
pub fn upgrade(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let Some(on) = params.get("on").and_then(Value::as_str) else {
        return Err(error(
            "accounting.hook_only",
            400,
            "this operation runs only as a hook of the module",
            "Use the module's operations instead.",
            json!({ "op": "upgrade" }),
        ));
    };
    let mut done = match params.get("state") {
        Some(state) if state.is_object() => state.clone(),
        _ => json!({ "step": STEPS[0], "frozenEntries": 0, "frozenClearings": 0,
            "yearRooms": 0, "assigned": 0, "ended": 0 }),
    };
    let mut first = STEPS.iter().position(|s| done["step"] == *s).unwrap_or(0);
    if on == "upgrade" && nothing_unfrozen(param(params, "from")) {
        first = first.max(2);
    }
    let mut last = done["last"].take();
    for (i, step) in STEPS.iter().enumerate().skip(first) {
        let frozen = match *step {
            "entries" => {
                let filter = "status = 'finalized' and _frozen = false";
                Some((
                    "frozenEntries",
                    freeze_some(host, ENTRY, filter, &mut last)?,
                ))
            }
            "clearings" => Some((
                "frozenClearings",
                freeze_some(host, CLEARING, "_frozen = false", &mut last)?,
            )),
            "years" => {
                done["yearRooms"] = json!(crate::rooms::upgrade_years(host)?);
                None
            }
            "advisors" => {
                let changes = crate::rooms::upgrade_advisors(host)?;
                done["assigned"] = json!(changes.assigned.len());
                done["ended"] = json!(changes.ended.len());
                None
            }
            _ => {
                let mut issuers = all(host, ISSUER, "name.exists()")?;
                if issuers.len() < 2 {
                    issuers.clear();
                }
                done["issuers"] = json!(issuers);
                None
            }
        };
        let mut next = i + 1;
        let mut wrote = false;
        if let Some((count, n)) = frozen {
            done[count] = json!(done[count].as_u64().unwrap_or(0) + n as u64);
            wrote = n > 0;
            if n == SECTION {
                next = i;
            }
        }
        if let Some(step) = STEPS.get(next)
            && (wrote || on == "upgrade")
        {
            done["step"] = json!(step);
            done["last"] = last;
            return Ok(json!({ "more": true, "state": done }));
        }
    }
    if let Some(d) = done.as_object_mut() {
        d.remove("step");
        d.remove("last");
    }
    Ok(done)
}
