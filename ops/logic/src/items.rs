//! Open items and clearings. A finalized entry's debit lines on accounts with `openItems` (receivables)
//! and its credit lines on accounts with `payables` become open items, if their amount is positive;
//! clearings with lines of the other side, frozen when created, settle them. Only the
//! module's carrier writes open items, so nobody can invent one or change what it still claims. The
//! hooks read as the carrier too, so what the caller cannot see is never silently left out.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use crate::cached::Cached;
use crate::money::{self, CENT, money, parse_money};
use crate::{
    ACCOUNT, CLEARING, ENTRY, Host, LINE, OPEN_ITEM, PAYMENT_INSTRUCTED, changed, end_of, error,
    first_end, is_finalized, param, part,
};

pub(crate) fn bad_clearing(reason: &str, params: Value) -> String {
    error(
        "accounting.bad_clearing",
        422,
        &format!("the clearing does not fit its open item: {reason}"),
        "Clear an open item with a line of a finalized entry on the same account, in the same currency and on the other side: a receivable with a credit line, a payable with a debit line.",
        params,
    )
}

fn not_an_item(id: &str) -> String {
    error(
        "accounting.not_an_item",
        404,
        "the object is not an open item",
        "Pass the ID of an accounting:OpenItem.",
        json!({ "id": id }),
    )
}

fn not_readable(what: &str, id: &str) -> String {
    error(
        "accounting.not_readable",
        404,
        &format!("the {what} cannot be read"),
        "Ask someone who may read it.",
        json!({ "part": what, "id": id }),
    )
}

pub(crate) fn too_large() -> String {
    error(
        "accounting.too_large",
        422,
        "the amounts are too large",
        "Split the amounts over several entries.",
        json!({}),
    )
}

/// Hooks are also operations; called directly, without the kernel's `phase`, they refuse.
pub(crate) fn hook_only(params: &Value, op: &str) -> Result<(), String> {
    if params.get("phase").and_then(Value::as_str).is_some() {
        return Ok(());
    }
    Err(error(
        "accounting.hook_only",
        400,
        "this operation runs only as a hook of the module",
        "Use the module's operations instead.",
        json!({ "op": op }),
    ))
}

fn checked_sum(a: i128, b: i128) -> Result<i128, String> {
    a.checked_add(b).ok_or_else(too_large)
}

/// The accounts whose lines become open items. Queries, not `get` per account (see `closed_years`).
#[derive(Default)]
struct ItemAccounts {
    receivables: Vec<String>,
    payables: Vec<String>,
    /// Bank accounts and cash boxes.
    payment: Vec<String>,
}

impl ItemAccounts {
    fn read(sys: &dyn Host) -> Result<Self, String> {
        Ok(Self {
            payables: crate::freeze::all(sys, ACCOUNT, "payables = true")?,
            payment: crate::freeze::all(sys, ACCOUNT, "payment = true")?,
            ..Self::receivables(sys)?
        })
    }

    fn receivables(sys: &dyn Host) -> Result<Self, String> {
        Ok(Self {
            receivables: crate::freeze::all(sys, ACCOUNT, "openItems = true")?,
            ..Default::default()
        })
    }
}

/// Is the open item something we owe?
pub(crate) fn is_payable(item: &Map<String, Value>) -> bool {
    item.get("direction").and_then(Value::as_str) == Some("payable")
}

/// Does one of the lines book money coming in? Then a supplier may have paid back: what the entry owes
/// starts blocked, so that a module that pays does not send the money back.
fn receives(sys: &dyn Host, lines: &[String], payment: &[String]) -> Result<bool, String> {
    for line in lines {
        let view = sys.get(line)?;
        if part(&view, LINE).is_some_and(|l| l.get("side") == Some(&json!("debit")))
            && first_end(&view, "account").is_some_and(|a| payment.contains(&a))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The open items a finalized entry is missing on one of `accounts`, created as the carrier. A
/// payment block of the entry belongs to the account that created the entry: a module's own, also when a
/// person called the module, whose identity this hook then has. Returns how many.
fn open_items_for(sys: &dyn Host, entry: &str, accounts: &ItemAccounts) -> Result<usize, String> {
    let Ok(view) = sys.get(entry) else {
        return Ok(0);
    };
    let Some(e) = part(&view, ENTRY) else {
        return Ok(0);
    };
    if !is_finalized(e) {
        return Ok(0);
    }
    let set = |k: &str| {
        e.get(k)
            .filter(|v| v.as_str().is_some_and(|s| !s.is_empty()))
            .cloned()
    };
    let due = set("dueDate")
        .or_else(|| set("documentDate"))
        .unwrap_or(Value::Null);
    let room = crate::rooms::module_room(sys, crate::rooms::MAIN_ROOM)?;
    let author = view["created_by"].as_str().map(String::from);
    let by = author.unwrap_or_else(|| sys.me());
    let mut ops = vec![];
    let lines = end_of(sys, &view, entry, "lines")?;
    let received = !accounts.payables.is_empty() && receives(sys, &lines, &accounts.payment)?;
    for line in lines {
        let lview = sys.get(&line)?;
        let Some(l) = part(&lview, LINE) else {
            continue;
        };
        if first_end(&lview, "openItem").is_some() {
            continue;
        }
        let (with_items, direction, party, reference) = match l.get("side").and_then(Value::as_str)
        {
            Some("debit") => (
                &accounts.receivables,
                "receivable",
                "debtor",
                "accounting:OpenItem.debtor",
            ),
            Some("credit") => (
                &accounts.payables,
                "payable",
                "creditor",
                "accounting:OpenItem.creditor",
            ),
            _ => continue,
        };
        // a line of zero or less claims nothing and could never be cleared
        let amount = l.get("amount").cloned().unwrap_or(Value::Null);
        let Some((value, currency)) = parse_money(&amount).ok().filter(|(v, _)| *v > 0) else {
            continue;
        };
        let Some(account) = first_end(&lview, "account") else {
            continue;
        };
        if !with_items.contains(&account) {
            continue;
        }
        // a name from the line: two entries finalized in one order each run this hook
        let r = crate::rooms::local_name("item", &line);
        let mut types = json!({ OPEN_ITEM: { "dueDate": due, "amount": amount, "openAmount": money(value, &currency),
            "status": "open", "direction": direction } });
        if direction == "payable" {
            crate::paying::from_entry(sys, e, &by, received, &mut types)?;
        }
        ops.push(json!({ "op": "create", "ref": r, "room": room, "types": types }));
        ops.push(
            json!({ "op": "link", "reference": "accounting:OpenItem.line", "from": r, "to": line }),
        );
        if let Some(p) = first_end(&view, party) {
            ops.push(json!({ "op": "link", "reference": reference, "from": r, "to": p }));
        }
    }
    let created = ops.iter().filter(|o| o["op"] == "create").count();
    if created > 0 {
        sys.order(&Value::Array(ops))?;
    }
    Ok(created)
}

/// Hook on entering `@finalized`: one open item per debit line on an account with `openItems` and
/// per credit line on one with `payables` that has none yet. An entry that reverses another one gets none; it settles that entry instead.
pub fn open_items(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "openItems")?;
    let Some(entry) = param(params, "id") else {
        return Ok(json!({ "created": 0 }));
    };
    let sys = host.ledger()?;
    // a reversing entry claims nothing: it settles what the reversed entry left behind
    if let Ok(view) = sys.get(entry)
        && part(&view, ENTRY).is_some_and(is_finalized)
        && crate::reversal::settle(sys.as_ref(), entry, &view)?
    {
        return Ok(json!({ "created": 0 }));
    }
    let created = open_items_for(sys.as_ref(), entry, &ItemAccounts::read(sys.as_ref())?)?;
    // the reversing entry may have been finalized first, in the same order
    if created > 0
        && let Some(rev) = crate::reversal::reversed_by(sys.as_ref(), &sys.get(entry)?)?
    {
        crate::reversal::settle(sys.as_ref(), &rev, &sys.get(&rev)?)?;
    }
    Ok(json!({ "created": created }))
}

/// Operation `backfillOpenItems` (`{after?, limit?}`): receivables for entries finalized before the
/// module made them. Payables are not made up: what was owed before is booked as an opening entry. For whoever may change the chart of accounts; at most `limit` (default 100, at
/// most 500) finalized entries per call, continue with `next`.
pub fn backfill(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let accounts = host.query(ACCOUNT, &json!({ "where": "openItems = true", "limit": 1 }))?;
    let Some(account) = accounts["items"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|i| i["id"].as_str())
        .map(String::from)
    else {
        return Ok(json!({ "created": 0, "entries": 0, "next": null }));
    };
    if !host.may(&account, &format!("write@{ACCOUNT}"))? {
        return Err(error(
            "accounting.not_allowed",
            422,
            "only who may change the chart of accounts makes the missing open items",
            "Ask the head of accounting.",
            json!({}),
        ));
    }
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(100)
        .clamp(1, 500);
    let mut q = json!({ "where": "status = 'finalized'", "limit": limit });
    if let Some(after) = param(params, "after") {
        q["after"] = json!(after);
    }
    let sys = host.ledger()?;
    let page = sys.query(ENTRY, &q)?;
    let with_items = ItemAccounts::receivables(sys.as_ref())?;
    let mut created = 0;
    let mut entries = 0;
    for id in page["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i["id"].as_str())
    {
        entries += 1;
        let view = sys.get(id)?;
        if first_end(&view, "reverses").is_some() {
            continue;
        }
        let made = open_items_for(sys.as_ref(), id, &with_items)?;
        created += made;
        // the entry was reversed before it had open items: settle them now
        if made > 0
            && let Some(rev) = crate::reversal::reversed_by(sys.as_ref(), &view)?
        {
            crate::reversal::settle(sys.as_ref(), &rev, &sys.get(&rev)?)?;
        }
    }
    Ok(json!({ "created": created, "entries": entries, "next": page["next"] }))
}

/// One clearing as `(amount, line)`.
pub(crate) fn clearing_of(
    r: &dyn Host,
    c: &str,
    currency: &str,
) -> Result<Option<(i128, Option<String>)>, String> {
    let cview = r.get(c).map_err(|_| not_readable("clearing", c))?;
    let Some(cl) = part(&cview, CLEARING) else {
        return Ok(None);
    };
    let (v, cur) = parse_money(cl.get("amount").unwrap_or(&Value::Null)).map_err(|reason| {
        bad_clearing(
            "a clearing has no valid amount",
            json!({ "clearing": c, "reason": reason }),
        )
    })?;
    if cur != currency {
        return Err(bad_clearing(
            "other currency",
            json!({ "clearing": c, "currency": cur, "expected": currency }),
        ));
    }
    Ok(Some((v, first_end(&cview, "by"))))
}

/// What an open item still claims: `(amount, open, currency, status)`.
pub fn open_of(r: &dyn Host, item: &str) -> Result<(i128, i128, String, &'static str), String> {
    let view = r.get(item).map_err(|_| not_an_item(item))?;
    let i = part(&view, OPEN_ITEM).ok_or_else(|| not_an_item(item))?;
    let (amount, currency) =
        parse_money(i.get("amount").unwrap_or(&Value::Null)).map_err(|reason| {
            bad_clearing(
                "the open item has no valid amount",
                json!({ "item": item, "reason": reason }),
            )
        })?;
    let mut cleared = 0i128;
    for c in end_of(r, &view, item, "clearings")? {
        if let Some((v, _)) = clearing_of(r, &c, &currency)? {
            cleared = checked_sum(cleared, v)?;
        }
    }
    let open = amount - cleared;
    if open < 0 || open > amount {
        return Err(error(
            "accounting.overcleared",
            409,
            "the clearings of the open item exceed its amount, or reverse more than was cleared",
            "Clear at most the open amount; reverse at most what was cleared.",
            json!({ "item": item, "amount": money::format_decimal(amount), "cleared": money::format_decimal(cleared) }),
        ));
    }
    let status = if open == 0 {
        "cleared"
    } else if open == amount {
        "open"
    } else {
        "partial"
    };
    Ok((amount, open, currency, status))
}

/// What the clearings between one open item and one credit line settle together.
pub(crate) fn pair_net(
    r: &dyn Host,
    item: &str,
    line: &str,
    currency: &str,
) -> Result<i128, String> {
    let view = r.get(item).map_err(|_| not_an_item(item))?;
    let mut net = 0i128;
    for c in end_of(r, &view, item, "clearings")? {
        if let Some((v, Some(by))) = clearing_of(r, &c, currency)?
            && by == line
        {
            net = checked_sum(net, v)?;
        }
    }
    Ok(net)
}

/// Hook after a clearing is linked to its open item: keep `openAmount` and `status`, read and
/// written as the carrier. Writes only when they change.
pub fn sync_item(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "syncItem")?;
    let sys = host.ledger()?;
    let mut item = None;
    for key in ["other", "id"] {
        if let Some(id) = param(params, key)
            && sys
                .get(id)
                .ok()
                .is_some_and(|v| part(&v, OPEN_ITEM).is_some())
        {
            item = Some(id.to_string());
            break;
        }
    }
    let Some(item) = item else {
        return Ok(json!({}));
    };
    let (_, open, currency, status) = open_of(sys.as_ref(), &item)?;
    let view = sys.get(&item)?;
    let i = part(&view, OPEN_ITEM).ok_or_else(|| not_an_item(&item))?;
    // value and currency: a right number in the wrong currency is rewritten as well
    let current = i.get("openAmount").and_then(|m| parse_money(m).ok());
    if current.as_ref() == Some(&(open, currency.clone()))
        && i.get("status").and_then(Value::as_str) == Some(status)
    {
        return Ok(json!({ "id": item, "status": status }));
    }
    let mut ops = vec![json!({ "op": "update", "id": item, "types": { OPEN_ITEM: {
        "openAmount": money(open, &currency), "status": status } } })];
    // what is settled is not paid again
    if open == 0 && part(&view, PAYMENT_INSTRUCTED).is_some() {
        ops.push(json!({ "op": "detach", "id": item, "type": PAYMENT_INSTRUCTED }));
    }
    sys.order(&Value::Array(ops))?;
    Ok(json!({ "id": item, "status": status }))
}

/// Does `line` fit as the settling side of a clearing of `item`: on the same account, on the other side?
fn check_fit(r: &dyn Host, item: &str, line: &str) -> Result<(), String> {
    let p = json!({ "item": item, "line": line });
    let iview = r.get(item).map_err(|_| not_an_item(item))?;
    let i = part(&iview, OPEN_ITEM).ok_or_else(|| not_an_item(item))?;
    let (_, currency) = parse_money(i.get("amount").unwrap_or(&Value::Null))
        .map_err(|_| bad_clearing("the open item has no valid amount", p.clone()))?;
    let item_line = first_end(&iview, "line")
        .ok_or_else(|| bad_clearing("the open item has no line", p.clone()))?;
    let item_view = r
        .get(&item_line)
        .map_err(|_| not_readable("line of the open item", &item_line))?;
    let item_account = first_end(&item_view, "account");
    let item_side = part(&item_view, LINE).and_then(|l| l.get("side"));
    let lview = r.get(line).map_err(|_| not_readable("credit line", line))?;
    let l = part(&lview, LINE).ok_or_else(|| bad_clearing("not a journal line", p.clone()))?;
    let sides = (
        item_side.and_then(Value::as_str),
        l.get("side").and_then(Value::as_str),
    );
    if !matches!(
        sides,
        (Some("debit"), Some("credit")) | (Some("credit"), Some("debit"))
    ) {
        return Err(bad_clearing(
            "the line is not on the other side of the account",
            p,
        ));
    }
    // a line that became an open item itself settles no other one
    if first_end(&lview, "openItem").is_some() {
        return Err(bad_clearing("the line is an open item itself", p));
    }
    if item_account.is_none() || first_end(&lview, "account") != item_account {
        return Err(bad_clearing("other account", p));
    }
    let entry = first_end(&lview, "entry")
        .ok_or_else(|| bad_clearing("the line has no entry", p.clone()))?;
    let eview = r
        .get(&entry)
        .map_err(|_| not_readable("entry of the credit line", &entry))?;
    if !part(&eview, ENTRY).is_some_and(is_finalized) {
        return Err(bad_clearing("the entry of the line is not finalized", p));
    }
    let (_, cur) = parse_money(l.get("amount").unwrap_or(&Value::Null))
        .map_err(|_| bad_clearing("the line has no valid amount", p.clone()))?;
    if cur != currency {
        return Err(bad_clearing("other currency", p));
    }
    Ok(())
}

/// The amount of a credit line and what its clearings already settle.
fn line_use(r: &dyn Host, line: &str) -> Result<(i128, i128), String> {
    let view = r.get(line).map_err(|_| not_readable("credit line", line))?;
    let (amount, currency) = parse_money(
        part(&view, LINE)
            .and_then(|l| l.get("amount"))
            .unwrap_or(&Value::Null),
    )
    .map_err(|_| bad_clearing("the line has no valid amount", json!({ "line": line })))?;
    let mut used = 0i128;
    for c in end_of(r, &view, line, "clearings")? {
        if let Some((v, _)) = clearing_of(r, &c, &currency)? {
            used = checked_sum(used, v)?;
        }
    }
    Ok((amount, used))
}

fn line_exhausted(line: &str, amount: i128, used: i128) -> String {
    error(
        "accounting.line_exhausted",
        409,
        "the clearings of the credit line exceed its amount",
        "Clear at most what the payment line has left; split a payment over several open items with several clearings.",
        json!({ "line": line, "amount": money::format_decimal(amount), "cleared": money::format_decimal(used) }),
    )
}

fn pair_reversed(item: &str, line: &str) -> String {
    error(
        "accounting.overcleared",
        409,
        "the clearings between the open item and the line would reverse more than they cleared",
        "Reverse at most what this line cleared on this open item.",
        json!({ "item": item, "line": line }),
    )
}

/// Hook on a clearing, after it is linked to its credit line and again when it enters `@anyClearing`,
/// at the end of the order or of the explicit transaction, before the checks: hold the line, as
/// `ledger`, until that ends. Nothing writes a line when it is used, so without this two orders, or the
/// ends of two transactions, would each find it unused; now the second one waits and `checkClearing`
/// counts the first one's clearings.
pub fn hold_line(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "holdLine")?;
    let sys = host.ledger()?;
    let is_line = |id: &str| sys.get(id).is_ok_and(|v| part(&v, LINE).is_some());
    let linked = ["other", "id"]
        .into_iter()
        .filter_map(|key| param(params, key))
        .find(|id| is_line(id))
        .map(String::from);
    // the filter names the clearing; one without a line is refused by `checkClearing`
    let line = match linked {
        None => param(params, "id")
            .and_then(|id| sys.get(id).ok())
            .and_then(|view| first_end(&view, "by")),
        line => line,
    };
    if let Some(id) = line {
        sys.order(&json!([{ "op": "hold", "id": id }]))?;
    }
    Ok(json!({}))
}

/// Transaction hook on new clearings, on the end state and as `ledger`: each names an open item
/// and a fitting credit line, the line's clearings stay within its amount, and no pair of item and
/// line reverses more than it cleared. The rules of reversals are in `reversal`.
pub fn check_clearing(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "checkClearing")?;
    let sys = host.ledger()?;
    // the use of a line is one sum on the end state, however many of its clearings are new
    let sys = Cached::new(sys.as_ref());
    let mut lines = BTreeSet::new();
    for (id, _) in changed(params) {
        clearing_fits(&sys, id, &mut lines)?;
    }
    Ok(json!({}))
}

fn clearing_fits(sys: &dyn Host, id: &str, lines: &mut BTreeSet<String>) -> Result<(), String> {
    let view = sys.get(id).map_err(|_| not_readable("clearing", id))?;
    if part(&view, CLEARING).is_none() {
        return Ok(());
    }
    crate::copying::no_copy(id, &view)?;
    let (Some(item), Some(line)) = (first_end(&view, "item"), first_end(&view, "by")) else {
        return Err(bad_clearing(
            "it needs an open item and a credit line",
            json!({ "clearing": id }),
        ));
    };
    check_fit(sys, &item, &line)?;
    if lines.insert(line.clone()) {
        let (amount, used) = line_use(sys, &line)?;
        if used > amount || used < 0 {
            return Err(line_exhausted(&line, amount, used));
        }
        crate::booking::one_kind(sys, &line)?;
    }
    let (total, _, currency, _) = open_of(sys, &item)?;
    if pair_net(sys, &item, &line, &currency)? < 0 {
        return Err(pair_reversed(&item, &line));
    }
    let Some((v, _)) = clearing_of(sys, id, &currency)? else {
        return Ok(());
    };
    if total % CENT == 0 && v % CENT != 0 {
        return Err(bad_clearing(
            "the amount has more decimal places than the open item",
            json!({ "clearing": id }),
        ));
    }
    let kind = part(&view, CLEARING)
        .and_then(|c| c.get("kind"))
        .and_then(Value::as_str);
    crate::reversal::check_clearing(sys, &item, &line, v, kind)
}

/// Operation `clear` (`{item, line, amount?, date?}`): settle an open item with a credit line. Without
/// an amount, the smaller of what the item still claims and what the line has left. The caller must
/// read the item and the credit line; everything else is read as `ledger`, because the entry behind
/// the item often lies where the clerk does not read. The clearing is made as the caller.
pub fn clear(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let (Some(item), Some(line)) = (param(params, "item"), param(params, "line")) else {
        return Err(error(
            "accounting.missing_id",
            400,
            "the operation needs the open item and the line",
            "Pass {\"item\": \"<open item>\", \"line\": \"<credit line>\"}.",
            json!({}),
        ));
    };
    // reading an object answers as soon as one of its parts is readable, so ask for the part itself
    let iview = host.get(item).map_err(|_| not_an_item(item))?;
    part(&iview, OPEN_ITEM).ok_or_else(|| not_an_item(item))?;
    let lview = host
        .get(line)
        .map_err(|_| not_readable("credit line", line))?;
    part(&lview, LINE).ok_or_else(|| not_readable("credit line", line))?;
    let sys = host.ledger()?;
    let sys = sys.as_ref();
    // hold both before reading what is left: linking first and holding then (`hold_line`) makes two
    // orders on one line wait for each other
    sys.order(&json!([{ "op": "hold", "id": line }, { "op": "hold", "id": item }]))?;
    let (total, open, currency, _) = open_of(sys, item)?;
    check_fit(sys, item, line)?;
    let (line_amount, used) = line_use(sys, line)?;
    let amount = match params.get("amount").filter(|v| !v.is_null()) {
        Some(v) => money::parse_value(v).map_err(|r| {
            bad_clearing(
                "the amount is not a decimal number",
                json!({ "amount": v, "reason": r }),
            )
        })?,
        None => open.min(line_amount - used),
    };
    if amount == 0 {
        return Err(bad_clearing(
            "nothing to clear: the amount is zero, or the item or the line is settled",
            json!({ "item": item, "line": line }),
        ));
    }
    if total % CENT == 0 && amount % CENT != 0 {
        return Err(bad_clearing(
            "the amount has more decimal places than the open item",
            json!({ "item": item, "amount": money::format_decimal(amount) }),
        ));
    }
    // a positive amount settles at most what is open; a negative one reverses at most what was cleared
    if open - amount < 0 || open - amount > total {
        return Err(error(
            "accounting.overcleared",
            409,
            "the clearing exceeds what the open item still claims, or reverses more than was cleared",
            "Clear at most the open amount; reverse at most what was cleared.",
            json!({ "item": item, "open": money::format_decimal(open), "amount": money::format_decimal(amount) }),
        ));
    }
    if pair_net(sys, item, line, &currency)? + amount < 0 {
        return Err(pair_reversed(item, line));
    }
    let after = checked_sum(used, amount)?;
    if after > line_amount || after < 0 {
        return Err(line_exhausted(line, line_amount, after));
    }
    let room = crate::rooms::module_room(host, crate::rooms::MAIN_ROOM)?;
    let mut values = json!({ "amount": money(amount, &currency) });
    if let Some(date) = param(params, "date") {
        values["date"] = json!(date);
    }
    // the credit kept on a reversing entry, back on the item it reversed
    if crate::reversal::takes_back(sys, item, line)? {
        values["kind"] = json!(crate::reversal::REVERSAL);
    } else if crate::booking::is_discount(sys, line)? {
        values["kind"] = json!(crate::booking::DISCOUNT);
    }
    // a name from item, line and the number of the item's clearings so far: the local names of an
    // order are shared with what else it calls, and one order may clear the same pair twice (a
    // part and the rest, or a reversal); the clearing made first is already at the item then.
    let view = sys.get(item).map_err(|_| not_an_item(item))?;
    let n = end_of(sys, &view, item, "clearings")?.len();
    let c = crate::rooms::local_name("clearing", &format!("{item}:{line}:{n}"));
    let created = host.order(&json!([
        { "op": "create", "ref": c, "room": room, "types": { CLEARING: values } },
        // the line first: every order takes the line, then the item (see `hold_line`)
        { "op": "link", "reference": "accounting:Clearing.by", "from": c, "to": line },
        { "op": "link", "reference": "accounting:Clearing.item", "from": c, "to": item },
    ]))?;
    Ok(
        json!({ "clearing": created.get(&c).cloned().unwrap_or(Value::Null), "item": item, "amount": money(amount, &currency) }),
    )
}

/// Transaction hook on open items (created, updated, linked or unlinked), on the end state and as
/// `ledger`: each belongs to one line of a finalized entry, on the side its
/// direction says, names the same debtor or creditor as that entry, carries the amount of that line, and its open amount and status follow its
/// clearings. So nobody moves an open item to another debtor or line or writes its amounts by hand.
pub fn check_item(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "checkItem")?;
    let sys = host.ledger()?;
    let sys = Cached::new(sys.as_ref());
    for (id, _) in changed(params) {
        item_consistent(&sys, id)?;
    }
    Ok(json!({}))
}

fn item_consistent(sys: &dyn Host, item: &str) -> Result<(), String> {
    let fixed = |reason: &str| {
        error(
            "accounting.item_fixed",
            409,
            &format!("an open item follows its line, its entry and its clearings: {reason}"),
            "Open items are written only by the module: correct the debtor or creditor before the entry is finalized, a finalized entry with a reversing entry, and what an item still claims with a clearing.",
            json!({ "item": item }),
        )
    };
    let view = sys.get(item).map_err(|_| not_readable("open item", item))?;
    let line = first_end(&view, "line").ok_or_else(|| fixed("it has no line"))?;
    let lview = sys.get(&line)?;
    let entry = first_end(&lview, "entry").ok_or_else(|| fixed("its line has no entry"))?;
    let eview = sys.get(&entry)?;
    if !part(&eview, ENTRY).is_some_and(is_finalized) {
        return Err(fixed("its entry is not finalized"));
    }
    let i = part(&view, OPEN_ITEM).ok_or_else(|| not_an_item(item))?;
    let side = part(&lview, LINE).and_then(|l| l.get("side")?.as_str());
    let payable = is_payable(i);
    if side != Some(if payable { "credit" } else { "debit" }) {
        return Err(fixed("its direction differs from the side of its line"));
    }
    let (own, other) = if payable {
        ("creditor", "debtor")
    } else {
        ("debtor", "creditor")
    };
    if first_end(&view, own) != first_end(&eview, own) || first_end(&view, other).is_some() {
        return Err(fixed(
            "its debtor or creditor differs from that of its entry",
        ));
    }
    let reversed = crate::reversal::reversed_by(sys, &eview)?.is_some();
    let marked = part(&view, OPEN_ITEM).and_then(|i| i.get("reversed"));
    if (marked == Some(&json!(true))) != reversed {
        return Err(fixed("`reversed` says whether its entry is reversed"));
    }
    // the amounts follow the line and the clearings, so a hand-written change by any identity is refused
    // value and currency both count; a missing or unreadable amount never matches
    let money_of = |v: Option<&Value>| v.and_then(|m| parse_money(m).ok());
    let line_amount = money_of(part(&lview, LINE).and_then(|l| l.get("amount")));
    if line_amount.is_none() || money_of(i.get("amount")) != line_amount {
        return Err(fixed("its amount differs from the amount of its line"));
    }
    let (_, open, currency, status) = open_of(sys, item)?;
    if money_of(i.get("openAmount")) != Some((open, currency))
        || i.get("status").and_then(Value::as_str) != Some(status)
    {
        return Err(fixed("its open amount and status follow its clearings"));
    }
    Ok(())
}

/// Transaction hook on accounts: the lines of one side become open items, not those of both; else a
/// payment would claim something itself.
pub fn check_account(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "checkAccount")?;
    let sys = host.ledger()?;
    for (id, _) in changed(params) {
        let view = sys.get(id).map_err(|_| not_readable("account", id))?;
        let set = |k: &str| part(&view, ACCOUNT).and_then(|a| a.get(k)) == Some(&json!(true));
        if set("openItems") && set("payables") {
            return Err(error(
                "accounting.bad_account",
                422,
                "an account keeps receivables or payables, not both",
                "Set `openItems` or `payables`, and use a second account for the other.",
                json!({ "id": id }),
            ));
        }
    }
    Ok(json!({}))
}
