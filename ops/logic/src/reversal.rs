//! Reversing. An entry that names another one in `reverses` takes it back in full: its lines are
//! the lines of that entry with the sides swapped. When it is finalized, the module settles what
//! the reversed entry left behind, as `ledger`: what its open items still claim is cleared with the
//! kind `reversal`, and what its other lines had cleared is taken back. What was already paid on a
//! reversed invoice stays unused on the credit line of the reversing entry: the customer's credit.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::cached::Cached;
use crate::items::{bad_clearing, clearing_of, open_of, too_large};
use crate::money::{money, parse_money};
use crate::{
    CLEARING, ENTRY, Host, LINE, OPEN_ITEM, YEAR, end_of, error, first_end, is_finalized, param,
    part,
};

/// The value of `Clearing.kind` for clearings made by a reversing entry.
pub const REVERSAL: &str = "reversal";

fn bad_reversal(reason: &str, params: Value) -> String {
    error(
        "accounting.bad_reversal",
        422,
        &format!("the entry does not reverse the other one: {reason}"),
        "Reverse a finalized entry in full: the same accounts and amounts with debit and credit swapped, and the same debtor or creditor. The operation `reverse` writes such an entry.",
        params,
    )
}

fn already_reversed(id: &str) -> String {
    error(
        "accounting.already_reversed",
        409,
        "another entry, perhaps still a draft, already reverses this one",
        "Finalize or delete that draft; a finalized reversal stays.",
        json!({ "id": id }),
    )
}

/// One line of an entry.
struct Line {
    id: String,
    account: Option<String>,
    debit: bool,
    value: i128,
    currency: String,
    item: Option<String>,
    /// `taxCategory`, `taxRate` and `exemptionReason`, as far as the line has them.
    tax: Vec<(&'static str, Value)>,
}

fn lines_of(r: &dyn Host, entry: &str, view: &Value) -> Result<Vec<Line>, String> {
    let mut out = vec![];
    for id in end_of(r, view, entry, "lines")? {
        let lview = r.get(&id)?;
        let Some(l) = part(&lview, LINE) else {
            continue;
        };
        let (value, currency) =
            parse_money(l.get("amount").unwrap_or(&Value::Null)).map_err(|reason| {
                bad_reversal(
                    "a line has no valid amount",
                    json!({ "line": id, "reason": reason }),
                )
            })?;
        out.push(Line {
            account: first_end(&lview, "account"),
            debit: l.get("side").and_then(Value::as_str) == Some("debit"),
            value,
            currency,
            item: first_end(&lview, "openItem"),
            tax: ["taxCategory", "taxRate", "exemptionReason"]
                .into_iter()
                .filter_map(|k| Some((k, l.get(k).filter(|v| !v.is_null())?.clone())))
                .collect(),
            id,
        });
    }
    Ok(out)
}

/// The entry `view` reverses, with its view.
fn original(r: &dyn Host, view: &Value) -> Result<Option<(String, Value)>, String> {
    let Some(id) = first_end(view, "reverses") else {
        return Ok(None);
    };
    let oview = r.get(&id).map_err(|_| {
        bad_reversal(
            "the module cannot read the entry to reverse",
            json!({ "reverses": id }),
        )
    })?;
    Ok(Some((id, oview)))
}

/// The finalized entry that reverses the entry `view`, if there is one. A draft reverses nothing yet.
pub(crate) fn reversed_by(r: &dyn Host, view: &Value) -> Result<Option<String>, String> {
    // more than one only within an order the kernel is about to refuse
    for id in view["references"]["reversedBy"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if part(&r.get(id)?, ENTRY).is_some_and(is_finalized) {
            return Ok(Some(id.to_string()));
        }
    }
    Ok(None)
}

/// Pairs each line of the reversed entry with the line that takes it back.
fn pairs(
    r: &dyn Host,
    entry: &str,
    view: &Value,
    old: &str,
    oview: &Value,
) -> Result<Vec<(Line, Line)>, String> {
    let p = json!({ "entry": entry, "reverses": old });
    let Some(o) = part(oview, ENTRY).filter(|_| old != entry) else {
        return Err(bad_reversal("there is no other entry to reverse", p));
    };
    if !is_finalized(o) {
        return Err(bad_reversal(
            "the entry to reverse is a draft; change or delete it instead",
            p,
        ));
    }
    if first_end(oview, "reverses").is_some() {
        return Err(bad_reversal(
            "the entry to reverse is itself a reversal; book again instead",
            p,
        ));
    }
    if ["debtor", "creditor"]
        .iter()
        .any(|end| first_end(view, end) != first_end(oview, end))
    {
        return Err(bad_reversal("it names another debtor or creditor", p));
    }
    let mut rest = lines_of(r, entry, view)?;
    let mut out = vec![];
    for l in lines_of(r, old, oview)? {
        let found = rest.iter().position(|n| {
            n.debit != l.debit
                && n.account == l.account
                && n.value == l.value
                && n.currency == l.currency
        });
        let Some(i) = found else {
            return Err(bad_reversal("a line is not taken back", p));
        };
        out.push((l, rest.remove(i)));
    }
    if !rest.is_empty() {
        return Err(bad_reversal("it has a line that takes nothing back", p));
    }
    Ok(out)
}

/// What the clearings of a line settle, per open item.
fn cleared_by(r: &dyn Host, line: &Line) -> Result<BTreeMap<String, i128>, String> {
    let view = r.get(&line.id)?;
    let mut out: BTreeMap<String, i128> = BTreeMap::new();
    for c in end_of(r, &view, &line.id, "clearings")? {
        let Some((v, _)) = clearing_of(r, &c, &line.currency)? else {
            continue;
        };
        let Some(item) = first_end(&r.get(&c)?, "item") else {
            continue;
        };
        let sum = out.entry(item).or_default();
        *sum = sum.checked_add(v).ok_or_else(too_large)?;
    }
    Ok(out)
}

/// What a credit line has left after its clearings.
fn left_of(r: &dyn Host, line: &Line) -> Result<i128, String> {
    let used: i128 = cleared_by(r, line)?.values().sum();
    Ok(line.value - used)
}

/// Is the open item marked as reversed?
fn is_marked(r: &dyn Host, item: &str) -> Result<bool, String> {
    Ok(part(&r.get(item)?, OPEN_ITEM)
        .and_then(|i| i.get("reversed"))
        .and_then(Value::as_bool)
        == Some(true))
}

/// The account of the line behind an open item.
fn item_account(r: &dyn Host, item: &str) -> Result<Option<String>, String> {
    match first_end(&r.get(item)?, "line") {
        Some(line) => Ok(first_end(&r.get(&line)?, "account")),
        None => Ok(None),
    }
}

/// Does the entry of `line` reverse the entry behind `item`?
pub(crate) fn takes_back(r: &dyn Host, item: &str, line: &str) -> Result<bool, String> {
    let Some(by) = first_end(&r.get(line)?, "entry") else {
        return Ok(false);
    };
    let of_item = entry_of_item(r, item)?.map(|(e, _)| e);
    Ok(of_item.is_some() && first_end(&r.get(&by)?, "reverses") == of_item)
}

/// The entry behind an open item, with its view.
fn entry_of_item(r: &dyn Host, item: &str) -> Result<Option<(String, Value)>, String> {
    let Some(line) = first_end(&r.get(item)?, "line") else {
        return Ok(None);
    };
    let Some(entry) = first_end(&r.get(&line)?, "entry") else {
        return Ok(None);
    };
    let view = r.get(&entry)?;
    Ok(Some((entry, view)))
}

/// Clearings to be made, with what they leave open and unused, so several can follow one another
/// in one order.
#[derive(Default)]
struct Clearings {
    /// The reversing entry; part of the local names, since one order may settle several.
    entry: String,
    ops: Vec<Value>,
    open: BTreeMap<String, i128>,
    left: BTreeMap<String, i128>,
    made: usize,
}

impl Clearings {
    fn add(
        &mut self,
        room: &str,
        item: &str,
        line: &str,
        amount: i128,
        currency: &str,
        date: &Value,
    ) {
        let r = crate::rooms::local_name(
            "reversal",
            &format!("{}:{item}:{line}:{}", self.entry, self.made),
        );
        self.made += 1;
        let mut values = json!({ "amount": money(amount, currency), "kind": REVERSAL });
        if date.is_string() {
            values["date"] = date.clone();
        }
        self.ops.extend([
            json!({ "op": "create", "ref": r, "room": room, "types": { CLEARING: values } }),
            json!({ "op": "link", "reference": "accounting:Clearing.by", "from": r, "to": line }),
            json!({ "op": "link", "reference": "accounting:Clearing.item", "from": r, "to": item }),
        ]);
    }

    /// Clear what `item` still claims with what the reversing credit line has left.
    fn settle(
        &mut self,
        r: &dyn Host,
        room: &str,
        item: &str,
        by: &Line,
        date: &Value,
    ) -> Result<(), String> {
        let open = match self.open.get(item) {
            Some(o) => *o,
            None => open_of(r, item)?.1,
        };
        let left = match self.left.get(&by.id) {
            Some(l) => *l,
            None => left_of(r, by)?,
        };
        let amount = open.min(left);
        if amount > 0 {
            self.add(room, item, &by.id, amount, &by.currency, date);
            self.open.insert(item.to_string(), open - amount);
            self.left.insert(by.id.clone(), left - amount);
        }
        Ok(())
    }
}

/// Hold objects until the order ends, in the order of their ids.
fn hold(sys: &dyn Host, ids: impl IntoIterator<Item = String>) -> Result<(), String> {
    let ids: BTreeSet<String> = ids.into_iter().collect();
    if ids.is_empty() {
        return Ok(());
    }
    let ops = ids.iter().map(|id| json!({ "op": "hold", "id": id }));
    sys.order(&Value::Array(ops.collect())).map(|_| ())
}

/// Settle what the entry reversed by `entry` left behind. Does nothing for an entry that reverses
/// none; answers whether it reverses one. A second run finds nothing to do.
pub(crate) fn settle(sys: &dyn Host, entry: &str, view: &Value) -> Result<bool, String> {
    let Some((old, oview)) = original(sys, view)? else {
        return Ok(false);
    };
    let pairs = pairs(sys, entry, view, &old, &oview)?;
    // hold the lines, then the items they cleared or belong to, before reading what is open: an
    // order that clears or reverses the other side at the same time waits, and then sees this one
    // a line that is no open item may have settled some, on either side: a payment received, or one made
    // (also one that became an item later, when its account was switched to the other direction)
    let mut settling: Vec<&Line> = vec![];
    for (l, _) in &pairs {
        if l.item.is_none() || !cleared_by(sys, l)?.is_empty() {
            settling.push(l);
        }
    }
    hold(sys, settling.iter().map(|l| l.id.clone()))?;
    let mut items: BTreeSet<String> = pairs.iter().filter_map(|(l, _)| l.item.clone()).collect();
    for l in &settling {
        items.extend(cleared_by(sys, l)?.into_keys());
    }
    // the credit kept when the entry of such an item was reversed before: lines again before items
    let mut kept = BTreeSet::new();
    for item in &items {
        if is_marked(sys, item)?
            && let Some((_, iview)) = entry_of_item(sys, item)?
            && let Some(rev) = reversed_by(sys, &iview)?.filter(|r| r != entry)
        {
            let lines = lines_of(sys, &rev, &sys.get(&rev)?)?;
            let account = item_account(sys, item)?;
            kept.extend(
                lines
                    .into_iter()
                    .filter(|l| l.account == account)
                    .map(|l| l.id),
            );
        }
    }
    hold(sys, kept)?;
    hold(sys, items)?;
    let sys = &Cached::new(sys);
    let date = part(view, ENTRY)
        .and_then(|e| e.get("postingDate").cloned())
        .unwrap_or(Value::Null);
    let room = crate::rooms::module_room(sys, crate::rooms::MAIN_ROOM)?;
    let mut c = Clearings {
        entry: entry.to_string(),
        ..Default::default()
    };
    // first what the reversed lines had cleared: those items claim it again
    for (l, _) in &pairs {
        for (item, net) in cleared_by(sys, l)?.into_iter().filter(|(_, n)| *n > 0) {
            let open = match c.open.get(&item) {
                Some(o) => *o,
                None => open_of(sys, &item)?.1,
            };
            c.add(&room, &item, &l.id, -net, &l.currency, &date);
            c.open.insert(item, open + net);
        }
    }
    // an item that claims again although its own entry was reversed before: the credit kept there
    for item in c.open.keys().cloned().collect::<Vec<_>>() {
        let Some((ientry, iview)) = entry_of_item(sys, &item)? else {
            continue;
        };
        let account = item_account(sys, &item)?;
        let currency = open_of(sys, &item)?.2;
        let Some(rev) = reversed_by(sys, &iview)?.filter(|r| r != entry) else {
            continue;
        };
        // any line of that reversal that took an item back on the account, so equal lines need no fixed order
        for (l, by) in self::pairs(sys, &rev, &sys.get(&rev)?, &ientry, &iview)? {
            if l.item.is_some() && l.account == account && l.currency == currency {
                c.settle(sys, &room, &item, &by, &date)?;
            }
        }
    }
    // then the items of the reversed entry itself
    for (l, n) in &pairs {
        if let Some(item) = &l.item {
            crate::paying::not_instructed(sys, item)?;
            crate::booking::no_discount(sys, item)?;
            c.settle(sys, &room, item, n, &date)?;
            if !is_marked(sys, item)? {
                c.ops.push(json!({ "op": "update", "id": item, "types": { OPEN_ITEM: { "reversed": true } } }));
            }
        }
    }
    if !c.ops.is_empty() {
        sys.order(&Value::Array(c.ops))?;
    }
    Ok(true)
}

/// The end state of a finalized entry that reverses another one: it mirrors that entry, claims
/// nothing itself, and left nothing behind. So `reverses` cannot be linked after the settling, in
/// the order that finalizes the entry.
pub(crate) fn check(sys: &dyn Host, entry: &str, view: &Value) -> Result<(), String> {
    let Some((old, oview)) = original(sys, view)? else {
        return Ok(());
    };
    // the kernel counts `reversedBy` as well, drafts included, but does not say what is in the way; two reversals would leave the customer a credit twice
    for other in end_of(sys, &oview, &old, "reversedBy")? {
        if other != entry {
            return Err(already_reversed(&old));
        }
    }
    let unsettled = || {
        bad_reversal(
            "what the reversed entry left behind is not settled; name the entry to reverse before finalizing",
            json!({ "entry": entry, "reverses": old }),
        )
    };
    for (l, n) in pairs(sys, entry, view, &old, &oview)? {
        if n.item.is_some() {
            return Err(unsettled());
        }
        if cleared_by(sys, &l)?.values().any(|net| *net > 0) {
            return Err(unsettled());
        }
        // the credit line is new: only this order could have used it for something else
        if let Some(item) = &l.item
            && open_of(sys, item)?.1 > 0
        {
            return Err(unsettled());
        }
    }
    Ok(())
}

/// The rules of reversals for one clearing of `amount` between `item` and `line`: the credit line of
/// a reversed entry settles nothing more, a reversal is not taken back, and the kind says
/// `reversal` for the clearings of a reversal and for no other.
pub(crate) fn check_clearing(
    r: &dyn Host,
    item: &str,
    line: &str,
    amount: i128,
    kind: Option<&str>,
) -> Result<(), String> {
    let refuse = |reason: &str| bad_clearing(reason, json!({ "item": item, "line": line }));
    let Some(by) = first_end(&r.get(line)?, "entry") else {
        return Ok(());
    };
    let own = takes_back(r, item, line)?;
    let reversed = reversed_by(r, &r.get(&by)?)?.is_some();
    if amount > 0 && reversed {
        return Err(refuse("the entry of the line is reversed"));
    }
    if amount < 0 && own {
        return Err(refuse("a reversal is not taken back; book again instead"));
    }
    if (own || reversed) != (kind == Some(REVERSAL)) {
        return Err(refuse(
            "the kind `reversal` marks the clearings of a reversing entry and no others",
        ));
    }
    Ok(())
}

fn missing(what: &str) -> String {
    error(
        "accounting.missing_param",
        400,
        &format!("the operation needs `{what}`"),
        "Pass {\"id\": \"<finalized entry>\", \"postingDate\": \"<date>\", \"documentNumber\": \"<number>\", \"reason\": \"<why>\"}.",
        json!({ "param": what }),
    )
}

/// The open fiscal year that covers `date`, as the caller reads it.
pub(crate) fn open_year(host: &dyn Host, date: &str) -> Result<String, String> {
    let mut found = vec![];
    for id in crate::freeze::all(host, YEAR, "status = 'open'")? {
        let view = host.get(&id)?;
        let covers = part(&view, YEAR).is_some_and(|y| {
            let day = |k: &str| y.get(k).and_then(Value::as_str);
            day("startDate").is_some_and(|s| s <= date) && day("endDate").is_some_and(|e| date <= e)
        });
        if covers {
            found.push(id);
        }
    }
    if found.len() == 1 {
        return Ok(found.remove(0));
    }
    Err(error(
        "accounting.no_open_year",
        422,
        "there is not exactly one open fiscal year for the posting date",
        "Pass a posting date in an open fiscal year, or name the year in `fiscalYear`.",
        json!({ "postingDate": date, "years": found }),
    ))
}

/// Operation `reverse` (`{id, postingDate, documentNumber, reason, documentDate?, fiscalYear?,
/// room?}`): write the reversing entry of a finalized entry and finalize it, with the caller's
/// rights. It lies in the room of the reversed entry unless `room` names another one.
pub fn reverse(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let need = |k: &'static str| param(params, k).ok_or_else(|| missing(k));
    let (id, date) = (need("id")?, need("postingDate")?);
    let (number, reason) = (need("documentNumber")?, need("reason")?);
    let not_an_entry = || {
        error(
            "accounting.not_an_entry",
            404,
            "the object is not a journal entry",
            "Pass the ID of an accounting:JournalEntry.",
            json!({ "id": id }),
        )
    };
    let view = host.get(id).map_err(|_| not_an_entry())?;
    let e = part(&view, ENTRY).ok_or_else(not_an_entry)?;
    if !is_finalized(e) {
        return Err(error(
            "accounting.not_finalized",
            409,
            "only a finalized journal entry is reversed",
            "Change or delete the draft instead.",
            json!({ "entry": id }),
        ));
    }
    if first_end(&view, "reversedBy").is_some() {
        return Err(already_reversed(id));
    }
    let year = match param(params, "fiscalYear") {
        Some(y) => y.to_string(),
        None => open_year(host, date)?,
    };
    // where the entry was booked, not the room of its fiscal year
    let own_room = crate::own_room(&view);
    // who reads the entry but not its room, as the head of accounting, books in the main room
    let main = crate::rooms::module_room(host, crate::rooms::MAIN_ROOM)?;
    let room = param(params, "room").or(own_room).unwrap_or(&main);
    let new = crate::rooms::local_name("reversing", id);
    let mut ops = vec![
        json!({ "op": "create", "ref": new, "room": room, "types": { ENTRY: {
            "documentDate": param(params, "documentDate").unwrap_or(date), "postingDate": date,
            "documentNumber": number, "text": reason, "status": "draft" } } }),
        json!({ "op": "link", "reference": "accounting:JournalEntry.fiscalYear", "from": new, "to": year }),
        json!({ "op": "link", "reference": "accounting:JournalEntry.reverses", "from": new, "to": id }),
    ];
    for end in ["debtor", "creditor"] {
        if let Some(p) = first_end(&view, end) {
            ops.push(json!({ "op": "link", "reference": format!("accounting:JournalEntry.{end}"), "from": new, "to": p }));
        }
    }
    if let Some(by) = param(params, "issuedBy") {
        ops.push(json!({ "op": "link", "reference": "accounting:JournalEntry.issuedBy", "from": new, "to": by }));
    }
    for l in lines_of(host, id, &view)? {
        let r = crate::rooms::local_name("reversing", &l.id);
        let side = if l.debit { "credit" } else { "debit" };
        let mut attrs = json!({ "side": side, "amount": money(l.value, &l.currency) });
        for (key, value) in l.tax {
            attrs[key] = value;
        }
        ops.push(json!({ "op": "create", "ref": r, "room": room, "types": { LINE: attrs } }));
        ops.push(json!({ "op": "link", "reference": "accounting:JournalLine.entry", "from": r, "to": new }));
        if let Some(a) = l.account {
            ops.push(json!({ "op": "link", "reference": "accounting:JournalLine.account", "from": r, "to": a }));
        }
    }
    let created = host.order(&Value::Array(ops))?;
    let reversal = created[new.as_str()].as_str().unwrap_or(&new).to_string();
    // a second order: the lines are there when the entry is finalized and the hooks read them
    host.order(&json!([
        { "op": "update", "id": reversal, "types": { ENTRY: { "status": "finalized" } } }
    ]))?;
    Ok(json!({ "id": id, "reversal": reversal, "status": "finalized" }))
}
