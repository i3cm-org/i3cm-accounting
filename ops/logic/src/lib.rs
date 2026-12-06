//! Operations and hooks of the accounting module, written against a small `Host` trait so that
//! they can be tested without the kernel. The component (`accounting-ops`) implements `Host` on the
//! kernel's connection.
//!
//! A journal entry is a draft until it is finalized. From then on nobody changes it or its lines:
//! the profiles block it for their holders, and the hooks here refuse it for every identity. When
//! an order ends, every entry it touched must lie in an open fiscal year, and a finalized entry must
//! balance debit and credit per currency.

pub mod invoice;
pub mod items;
pub mod money;

use serde_json::{Map, Value, json};

pub use money::{Amount, Balance};

pub const ENTRY: &str = "accounting:JournalEntry";
pub const LINE: &str = "accounting:JournalLine";
pub const YEAR: &str = "accounting:FiscalYear";
pub const ACCOUNT: &str = "accounting:Account";
pub const OPEN_ITEM: &str = "accounting:OpenItem";
pub const CLEARING: &str = "accounting:Clearing";
pub const DEBTOR: &str = "accounting:Debtor";
pub const ISSUER: &str = "accounting:Issuer";
pub const PERSON: &str = "base:Person";

/// What the code needs from the kernel. Every call is checked against the rights of the handle's
/// identity.
pub trait Host {
    /// One object as the kernel's object view: `parts` with attributes per type, `references`
    /// (`{end: [id, …]}`, at most 100 per end), `referencesTruncated` and `_version`.
    fn get(&self, id: &str) -> Result<Value, String>;
    /// IDs at a reference end, from `offset`, at most `limit`.
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String>;
    /// Apply operations in the open order (`[ops]` or `{"ops", "expectVersions"}`).
    fn order(&self, ops: &Value) -> Result<Value, String>;
    /// May the identity do `art` on the object now?
    fn may(&self, id: &str, art: &str) -> Result<bool, String>;
    /// `{"where", "after"?, "limit"?}` on a type; answers `{"items": [...], "next": id | null}`.
    fn query(&self, t: &str, filter: &Value) -> Result<Value, String>;
    /// A handle on the open order acting as the module's carrier `system` (profile `keeper`): it
    /// reads what the hooks must see regardless of the caller's rights, and writes open items.
    fn system(&self) -> Result<Box<dyn Host + '_>, String>;
}

/// A module error as the kernel expects it.
pub fn error(id: &str, status: u16, description: &str, hint: &str, params: Value) -> String {
    json!({ "error_id": id, "status": status, "description": description, "hint": hint, "params": params }).to_string()
}

pub(crate) fn part<'a>(view: &'a Value, t: &str) -> Option<&'a Map<String, Value>> {
    view["parts"].as_array()?.iter().find(|p| p["type"] == t)?["attributes"].as_object()
}

pub(crate) fn first_end(view: &Value, end: &str) -> Option<String> {
    view["references"][end]
        .as_array()?
        .first()?
        .as_str()
        .map(String::from)
}

pub(crate) fn all_ends(host: &dyn Host, id: &str, end: &str) -> Result<Vec<String>, String> {
    let mut out = vec![];
    loop {
        let page = host.ends(id, end, out.len() as u32, 500)?;
        let n = page.len();
        out.extend(page);
        if n < 500 {
            return Ok(out);
        }
    }
}

pub(crate) fn end_of(
    host: &dyn Host,
    view: &Value,
    id: &str,
    end: &str,
) -> Result<Vec<String>, String> {
    let truncated = view["referencesTruncated"]
        .as_array()
        .is_some_and(|a| a.iter().any(|e| e == end));
    if truncated {
        return all_ends(host, id, end);
    }
    Ok(view["references"][end]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default())
}

pub(crate) fn is_finalized(entry: &Map<String, Value>) -> bool {
    entry.get("status").and_then(Value::as_str) == Some("finalized")
}

fn finalized_error(entry: &str) -> String {
    error(
        "accounting.finalized",
        409,
        "the journal entry is finalized; nobody changes it or its lines",
        "Correct a finalized entry with a reversing entry.",
        json!({ "entry": entry }),
    )
}

/// The journal entry an object belongs to: the object itself, or the entry of a line. `None` when
/// the object is neither, or cannot be read.
fn entry_of(host: &dyn Host, id: &str) -> Option<String> {
    let view = host.get(id).ok()?;
    if part(&view, ENTRY).is_some() {
        return Some(id.to_string());
    }
    if part(&view, LINE).is_some() {
        return first_end(&view, "entry");
    }
    None
}

/// Refuse when the entry is finalized. An entry the identity cannot read is left to the kernel's
/// rights check.
fn refuse_if_finalized(host: &dyn Host, entry: &str) -> Result<(), String> {
    let Ok(view) = host.get(entry) else {
        return Ok(());
    };
    match part(&view, ENTRY) {
        Some(e) if is_finalized(e) => Err(finalized_error(entry)),
        _ => Ok(()),
    }
}

pub(crate) fn param<'a>(params: &'a Value, key: &str) -> Option<&'a str> {
    params[key].as_str().filter(|s| !s.is_empty())
}

/// Hook `before` on `update`, `delete` and `content` of an entry and on `update` and `delete` of a
/// line: refuse when the entry is finalized before the change.
pub fn guard_finalized(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let Some(id) = param(params, "id") else {
        return Ok(json!({}));
    };
    if let Some(entry) = entry_of(host, id) {
        refuse_if_finalized(host, &entry)?;
    }
    Ok(json!({}))
}

/// Hook `before` on `link` and `unlink` of a line at `entry` or `account`: refuse when a finalized
/// entry is involved, as the object at the end, at the other end, or as the line's entry.
pub fn guard_link(host: &dyn Host, params: &Value) -> Result<Value, String> {
    for key in ["id", "other"] {
        if let Some(id) = param(params, key)
            && let Some(entry) = entry_of(host, id)
        {
            refuse_if_finalized(host, &entry)?;
        }
    }
    Ok(json!({}))
}

/// The lines of an entry as amounts, debit positive and credit negative.
fn amounts(host: &dyn Host, entry: &str, view: &Value) -> Result<Vec<Amount>, String> {
    let mut out = vec![];
    for line in end_of(host, view, entry, "lines")? {
        let lview = host.get(&line)?;
        let Some(l) = part(&lview, LINE) else {
            continue;
        };
        let amount = Amount::from_line(l).map_err(|reason| {
            error(
                "accounting.bad_line",
                422,
                "a line has no valid side or amount",
                "Give every line a side and an amount.",
                json!({ "line": line, "reason": reason }),
            )
        })?;
        out.push(amount);
    }
    Ok(out)
}

/// Check one entry on the end state of the order.
pub fn check_one(host: &dyn Host, entry: &str) -> Result<(), String> {
    let Ok(view) = host.get(entry) else {
        return Ok(());
    };
    let Some(e) = part(&view, ENTRY) else {
        return Ok(());
    };
    if let Some(year) = first_end(&view, "fiscalYear")
        && let Ok(yview) = host.get(&year)
        && let Some(y) = part(&yview, YEAR)
        && y.get("status").and_then(Value::as_str) == Some("closed")
    {
        return Err(error(
            "accounting.year_closed",
            409,
            "the fiscal year of the entry is closed",
            "Book into an open fiscal year.",
            json!({ "entry": entry, "fiscalYear": year, "year": y.get("year") }),
        ));
    }
    if !is_finalized(e) {
        return Ok(());
    }
    let lines = amounts(host, entry, &view)?;
    if lines.len() < 2 {
        return Err(error(
            "accounting.unbalanced",
            422,
            "a finalized entry needs at least two lines",
            "Add the lines before finalizing.",
            json!({ "entry": entry, "lines": lines.len() }),
        ));
    }
    let balance = Balance::of(&lines);
    let off = balance.unbalanced();
    if !off.is_empty() {
        let diff: Map<String, Value> = off.into_iter().map(|(c, d)| (c, json!(d))).collect();
        return Err(error(
            "accounting.unbalanced",
            422,
            "debit and credit of the entry differ",
            "Correct the lines so that debit equals credit in every currency, then finalize again.",
            json!({ "entry": entry, "difference": diff }),
        ));
    }
    Ok(())
}

/// Hook `commit` on entries and lines: the entries the event concerns, checked on the end state.
pub fn check_entry(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let mut entries: Vec<String> = vec![];
    for key in ["id", "other"] {
        if let Some(id) = param(params, key)
            && let Some(entry) = entry_of(host, id)
            && !entries.contains(&entry)
        {
            entries.push(entry);
        }
    }
    for entry in &entries {
        check_one(host, entry)?;
    }
    Ok(json!({}))
}

/// Operation `finalize` (`{"id"}`): set the entry's status to finalized, if nobody changed it since
/// it was read. The commit hook checks the balance.
pub fn finalize(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let Some(id) = param(params, "id") else {
        return Err(error(
            "accounting.missing_id",
            400,
            "the operation needs the entry's id",
            "Pass {\"id\": \"<journal entry>\"}.",
            json!({}),
        ));
    };
    let view = host.get(id)?;
    let Some(e) = part(&view, ENTRY) else {
        return Err(error(
            "accounting.not_an_entry",
            404,
            "the object is not a journal entry",
            "Pass the ID of an accounting:JournalEntry.",
            json!({ "id": id }),
        ));
    };
    if is_finalized(e) {
        return Err(error(
            "accounting.already_finalized",
            409,
            "the journal entry is already finalized",
            "Nothing to do.",
            json!({ "id": id }),
        ));
    }
    if !host.may(id, &format!("write@{ENTRY}"))? {
        return Err(error(
            "accounting.not_allowed",
            422,
            "you may not change this journal entry",
            "Clerks finalize the entries they created; the head of accounting finalizes any draft.",
            json!({ "id": id }),
        ));
    }
    host.order(&json!({
        "ops": [{ "op": "update", "id": id, "types": { ENTRY: { "status": "finalized" } } }],
        "expectVersions": { id: view["_version"] }
    }))?;
    Ok(json!({ "id": id, "status": "finalized" }))
}

#[cfg(test)]
mod tests;
