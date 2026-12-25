//! Operations and hooks of the accounting module, written against a small `Host` trait so that
//! they can be tested without the kernel. The component (`accounting-ops`) implements `Host` on the
//! kernel's connection.
//!
//! A journal entry is a draft until it is finalized. Finalizing freezes it with its lines at the end
//! of the order (`freeze`), and from then on the kernel refuses every change. When an order ends,
//! every entry it touched must lie in an open fiscal year, and a finalized entry must balance debit
//! and credit per currency.
//!
//! Drafts are made at desks, each with a room of its own; finalized entries lie also in the room of
//! their fiscal year. The module creates these rooms and keeps the assignments of the clerks at
//! their desks and of the tax advisors at the years of their mandates in step with the data
//! (`rooms`).

pub mod booking;
mod cached;
pub mod copying;
pub mod freeze;
pub mod guard;
pub mod invoice;
pub mod items;
pub mod money;
pub mod paying;
pub mod payments;
pub mod reversal;
pub mod rooms;
pub mod suggesting;
pub mod tax;

use serde_json::{Map, Value, json};

pub use money::{Amount, Balance};

pub const ENTRY: &str = "accounting:JournalEntry";
pub const LINE: &str = "accounting:JournalLine";
pub const YEAR: &str = "accounting:FiscalYear";
pub const ACCOUNT: &str = "accounting:Account";
pub const OPEN_ITEM: &str = "accounting:OpenItem";
pub const PAYMENT_BLOCK: &str = "accounting:PaymentBlock";
pub const PAYMENT_RELEASED: &str = "accounting:PaymentReleased";
pub const PAYMENT_INSTRUCTED: &str = "accounting:PaymentInstructed";
pub const PAYMENT_WITHDRAWN: &str = "accounting:PaymentWithdrawn";
pub const CLEARING: &str = "accounting:Clearing";
pub const DEBTOR: &str = "accounting:Debtor";
pub const CREDITOR: &str = "accounting:Creditor";
pub const ISSUER: &str = "accounting:Issuer";
pub const TAX_RATE: &str = "accounting:TaxRate";
pub const PAYMENTS_BOOKED: &str = "accounting:PaymentsBooked";
pub const PERSON: &str = "base:Person";
pub const COMPANY: &str = "base:Company";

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
    /// May the identity do `art` on the object now? `create@ns:Type` on a room: may an object of
    /// the type be created in it, also when the identity cannot read the room (kernel interface
    /// 0.10 or later; built against an earlier one, the answer is `false` for such a room).
    fn may(&self, id: &str, art: &str) -> Result<bool, String>;
    /// `{"where"?, "after"?, "limit"?}` on a type; answers `{"items": [...], "next": id | null}`.
    /// `{"equals": {…}}` answers an array.
    fn query(&self, t: &str, filter: &Value) -> Result<Value, String>;
    /// The rooms of this module in the tenant as `{name: id}`.
    fn rooms(&self) -> Result<Value, String>;
    /// The account the handle acts as.
    fn me(&self) -> String;
    /// Today in the tenant's time zone, as `YYYY-MM-DD`.
    fn today(&self) -> Result<String, String>;
    /// A handle on the open order acting as the module's carrier `system` (profile `keeper`): it
    /// creates the rooms of desks and fiscal years and keeps the module's assignments.
    fn system(&self) -> Result<Box<dyn Host + '_>, String>;
    /// A handle on the open order acting as the module's carrier `ledger` (profile `ledger`, which
    /// grants nothing): it reads what the checks must see regardless of the caller's rights, writes
    /// open items and freezes finalized entries.
    fn ledger(&self) -> Result<Box<dyn Host + '_>, String>;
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

/// The objects a hook of phase `transaction` is told of, each with its kinds of change, without those
/// the order deleted.
pub(crate) fn changed(params: &Value) -> impl Iterator<Item = (&str, Vec<&str>)> {
    params["changed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["deleted"] != true)
        .filter_map(|c| {
            let kinds = c["kinds"].as_array()?.iter().filter_map(Value::as_str);
            Some((c["id"].as_str()?, kinds.collect()))
        })
}

pub(crate) fn param<'a>(params: &'a Value, key: &str) -> Option<&'a str> {
    params[key].as_str().filter(|s| !s.is_empty())
}

/// The lines of an entry as amounts, debit positive and credit negative.
pub(crate) fn amounts(host: &dyn Host, entry: &str, view: &Value) -> Result<Vec<Amount>, String> {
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
        if let Some(reason) = tax::line_fault(l) {
            return Err(error(
                "accounting.bad_line",
                422,
                "tax category and rate of a line do not fit",
                "Give `taxCategory` and `taxRate` as the tax rate in force says, or neither.",
                json!({ "line": line, "reason": reason }),
            ));
        }
        out.push(amount);
    }
    Ok(out)
}

/// The closed fiscal years. A query, not `get` per year: reading a year or an account as a whole also
/// checks every object linked to it, up to 100 per end, each time.
fn closed_years(ledger: &dyn Host) -> Result<Vec<String>, String> {
    freeze::all(ledger, YEAR, "status = 'closed'")
}

fn not_checkable(entry: &str) -> String {
    error(
        "accounting.not_checkable",
        409,
        "the module cannot read a changed journal entry to check it",
        "Keep entries in the rooms of the module, where the module's account reads them, and not hidden.",
        json!({ "id": entry, "type": ENTRY }),
    )
}

fn year_closed(ledger: &dyn Host, entry: &str, year: &str) -> String {
    let number = ledger
        .get(year)
        .ok()
        .and_then(|v| part(&v, YEAR).and_then(|y| y.get("year").cloned()));
    error(
        "accounting.year_closed",
        409,
        "the fiscal year of the entry is closed",
        "Book into an open fiscal year.",
        json!({ "entry": entry, "fiscalYear": year, "year": number }),
    )
}

/// The room an object was put in itself, not by a placement rule: for an entry where it was booked.
pub(crate) fn own_room(view: &Value) -> Option<&str> {
    view["placements"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["origin"] == "own")
        .and_then(|p| p["room"].as_str())
}

/// Is the carrier the account of a module or an agent, not of a person?
pub(crate) fn is_agent(carrier: &Value) -> bool {
    carrier["types"].as_array().is_some_and(|t| {
        t.iter().any(|t| {
            matches!(
                t["type"].as_str(),
                Some("base:AgentAccount" | "base:DroneAccount")
            )
        })
    })
}

/// An entry booked at the desk of a module's account names who caused it (`issuedBy`): the entry
/// itself shows only the account. A desk of a person or a group needs no such name. The kernel names
/// the types an object carries, not their supertypes.
fn check_issuer(ledger: &dyn Host, entry: &str, view: &Value) -> Result<(), String> {
    if first_end(view, "issuedBy").is_some() {
        return Ok(());
    }
    let Some(room) = own_room(view) else {
        return Ok(());
    };
    for desk in ledger.ends(room, "desk", 0, 1)? {
        let Some(clerk) = first_end(&ledger.get(&desk)?, "clerk") else {
            continue;
        };
        let clerk = ledger.get(&clerk)?;
        if is_agent(&clerk) {
            return Err(error(
                "accounting.missing_issuer",
                422,
                "an entry booked at the desk of a module's account must name who caused it",
                "Link `accounting:JournalEntry.issuedBy` to the person's account, or to the module's own account if no person caused the entry.",
                json!({ "entry": entry, "desk": desk }),
            ));
        }
    }
    Ok(())
}

/// Check one entry, given as read on the end state of the order.
fn check_view(host: &dyn Host, entry: &str, view: &Value, closed: &[String]) -> Result<(), String> {
    let Some(e) = part(view, ENTRY) else {
        return Ok(());
    };
    if let Some(year) = first_end(view, "fiscalYear")
        && closed.contains(&year)
    {
        return Err(year_closed(host, entry, &year));
    }
    if !is_finalized(e) {
        return Ok(());
    }
    if e.get("invoiceState").and_then(Value::as_str) == Some("pending") {
        return Err(error(
            "accounting.invoice_pending",
            409,
            "the entry waits for its invoice and cannot be finalized yet",
            "Issue the invoice, which sets `invoiceState` to `issued`; to book without an invoice, remove `invoiceState` from the draft first.",
            json!({ "entry": entry }),
        ));
    }
    if first_end(view, "debtor").is_some() && first_end(view, "creditor").is_some() {
        return Err(error(
            "accounting.two_parties",
            422,
            "the entry names a debtor and a creditor",
            "Name the customer or the supplier; book two entries for both.",
            json!({ "entry": entry }),
        ));
    }
    if e.get("paymentKey")
        .is_some_and(|k| k.as_str().is_some_and(|k| k.trim().is_empty()))
    {
        return Err(error(
            "accounting.missing_param",
            400,
            "the key of the payment is empty",
            "Leave `paymentKey` out, or give the payment a key of its own.",
            json!({ "param": "paymentKey", "entry": entry }),
        ));
    }
    paying::check_entry(host, entry, view, e)?;
    check_issuer(host, entry, view)?;
    let lines = amounts(host, entry, view)?;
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
    reversal::check(host, entry, view)
}

/// Transaction hook on entries (`create`, `update`, `content`, `freeze`, and `part` for a change of
/// their lines): each entry is checked once on the end state, reading as the module's account
/// `ledger`. An entry the order only froze must be finalized, nothing else
/// (`accounting.not_finalized`). An entry `ledger` cannot read is refused, not left out.
pub fn check_entry(host: &dyn Host, params: &Value) -> Result<Value, String> {
    items::hook_only(params, "checkEntry")?;
    let ledger = host.ledger()?;
    let ledger = cached::Cached::new(ledger.as_ref());
    let mut closed: Option<Vec<String>> = None;
    for (id, kinds) in changed(params) {
        let Ok(view) = ledger.get(id) else {
            return Err(not_checkable(id));
        };
        if kinds.contains(&"freeze") {
            freeze::check_freeze(&view, id)?;
        }
        // the kernel names every kind of change, also those the hook does not ask for
        if !kinds
            .iter()
            .any(|k| matches!(*k, "create" | "update" | "content" | "part"))
        {
            continue;
        }
        let closed = match &mut closed {
            Some(c) => c,
            none => none.insert(closed_years(&ledger)?),
        };
        check_view(&ledger, id, &view, closed)?;
    }
    Ok(json!({}))
}

/// Hook `before` on linking or unlinking an entry's fiscal year, debtor or creditor: a closed year takes no
/// entry, gives none away and keeps the parties of its entries, drafts included. An entry `ledger`
/// cannot read takes and gives no party: its year is unknown.
pub fn guard_year(host: &dyn Host, params: &Value) -> Result<Value, String> {
    items::hook_only(params, "guardYear")?;
    let (Some(entry), Some(other)) = (param(params, "id"), param(params, "other")) else {
        return Ok(json!({}));
    };
    let ledger = host.ledger()?;
    let year = if matches!(param(params, "end"), Some("debtor" | "creditor")) {
        let Ok(view) = ledger.get(entry) else {
            // a caller who cannot read the entry either gets the kernel's error
            host.get(entry)?;
            return Err(not_checkable(entry));
        };
        first_end(&view, "fiscalYear")
    } else {
        Some(other.to_string())
    };
    match year {
        Some(y) if closed_years(ledger.as_ref())?.contains(&y) => {
            // a copy taken from a closed year leaves it again
            if param(params, "end") == Some("fiscalYear")
                && ledger.get(entry).is_ok_and(|v| {
                    copying::is_draft_copy(&v) && first_end(&v, "fiscalYear").as_ref() == Some(&y)
                })
            {
                return Ok(json!({}));
            }
            // the reason only for a caller who can read the entry
            host.get(entry)?;
            Err(year_closed(ledger.as_ref(), entry, &y))
        }
        _ => Ok(json!({})),
    }
}

/// Operation `finalize` (`{"id"}`): set the entry's status to finalized, if nobody changed it since
/// it was read. The transaction hook checks the balance.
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
            "Ask someone who may change this entry.",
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
