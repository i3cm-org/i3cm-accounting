//! Open items and clearings. A finalized entry's debit lines on accounts with open items become open
//! items; clearings (credit lines, never changed) settle them. Only the module's carrier writes open
//! items, so nobody can invent one or change what it still claims.

use serde_json::{Value, json};

use crate::money::{self, money, parse_money};
use crate::{ACCOUNT, CLEARING, ENTRY, Host, LINE, OPEN_ITEM, end_of, error, first_end, is_finalized, param, part};

fn bad_clearing(reason: &str, params: Value) -> String {
    error(
        "accounting.bad_clearing",
        422,
        &format!("the clearing does not fit its open item: {reason}"),
        "Clear an open item with a credit line of a finalized entry on the same account and in the same currency.",
        params,
    )
}

fn not_an_item(id: &str) -> String {
    error("accounting.not_an_item", 404, "the object is not an open item", "Pass the ID of an accounting:OpenItem.", json!({ "id": id }))
}

/// Hook on entering `@finalized` (as the carrier): one open item per debit line on an account with
/// open items that has none yet.
pub fn open_items(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let Some(entry) = param(params, "id") else { return Ok(json!({ "created": 0 })) };
    let Ok(view) = host.get(entry) else { return Ok(json!({ "created": 0 })) };
    let Some(e) = part(&view, ENTRY) else { return Ok(json!({ "created": 0 })) };
    if !is_finalized(e) {
        return Ok(json!({ "created": 0 }));
    }
    let set = |k: &str| e.get(k).filter(|v| v.as_str().is_some_and(|s| !s.is_empty())).cloned();
    let due = set("dueDate").or_else(|| set("documentDate")).unwrap_or(Value::Null);
    let debtor = first_end(&view, "debtor");
    let room = view["room"].clone();
    let mut ops = vec![];
    for line in end_of(host, &view, entry, "lines")? {
        let lview = host.get(&line)?;
        let Some(l) = part(&lview, LINE) else { continue };
        if l.get("side").and_then(Value::as_str) != Some("debit") || first_end(&lview, "openItem").is_some() {
            continue;
        }
        let Some(account) = first_end(&lview, "account") else { continue };
        let aview = host.get(&account)?;
        if part(&aview, ACCOUNT).and_then(|a| a.get("openItems")).and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let amount = l.get("amount").cloned().unwrap_or(Value::Null);
        let r = format!("item{}", ops.len());
        ops.push(json!({ "op": "create", "ref": r, "room": room, "types": { OPEN_ITEM: {
            "dueDate": due, "amount": amount, "openAmount": amount, "status": "open" } } }));
        ops.push(json!({ "op": "link", "reference": "accounting:OpenItem.line", "from": r, "to": line }));
        if let Some(d) = &debtor {
            ops.push(json!({ "op": "link", "reference": "accounting:OpenItem.debtor", "from": r, "to": d }));
        }
    }
    let created = ops.iter().filter(|o| o["op"] == "create").count();
    if created > 0 {
        host.order_as_system(&Value::Array(ops))?;
    }
    Ok(json!({ "created": created }))
}

/// What an open item still claims: amount minus its clearings, and the status that follows.
pub fn open_of(host: &dyn Host, item: &str) -> Result<(i128, i128, String, &'static str), String> {
    let view = host.get(item)?;
    let i = part(&view, OPEN_ITEM).ok_or_else(|| not_an_item(item))?;
    let (amount, currency) = parse_money(i.get("amount").unwrap_or(&Value::Null))
        .map_err(|r| bad_clearing("the open item has no valid amount", json!({ "item": item, "reason": r })))?;
    let mut cleared = 0i128;
    for c in end_of(host, &view, item, "clearings")? {
        let cview = host.get(&c)?;
        let Some(cl) = part(&cview, CLEARING) else { continue };
        let (v, cur) = parse_money(cl.get("amount").unwrap_or(&Value::Null))
            .map_err(|r| bad_clearing("a clearing has no valid amount", json!({ "clearing": c, "reason": r })))?;
        if cur != currency {
            return Err(bad_clearing("other currency", json!({ "item": item, "clearing": c, "currency": cur, "expected": currency })));
        }
        cleared += v;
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
    let status = if open == 0 { "cleared" } else if open == amount { "open" } else { "partial" };
    Ok((amount, open, currency, status))
}

/// Hook after a clearing is linked to its open item (as the carrier): keep `openAmount` and
/// `status`. Writes only when they change.
pub fn sync_item(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let mut item = None;
    for key in ["other", "id"] {
        if let Some(id) = param(params, key)
            && host.get(id).ok().is_some_and(|v| part(&v, OPEN_ITEM).is_some())
        {
            item = Some(id.to_string());
            break;
        }
    }
    let Some(item) = item else { return Ok(json!({})) };
    let (_, open, currency, status) = open_of(host, &item)?;
    let view = host.get(&item)?;
    let i = part(&view, OPEN_ITEM).ok_or_else(|| not_an_item(&item))?;
    let current = i.get("openAmount").and_then(|m| parse_money(m).ok()).map(|(v, _)| v);
    if current == Some(open) && i.get("status").and_then(Value::as_str) == Some(status) {
        return Ok(json!({ "id": item, "status": status }));
    }
    host.order_as_system(&json!([{ "op": "update", "id": item, "types": { OPEN_ITEM: {
        "openAmount": money(open, &currency), "status": status } } }]))?;
    Ok(json!({ "id": item, "status": status }))
}

/// Does `line` fit as the credit side of a clearing of `item`? Checked on the end state.
fn check_fit(host: &dyn Host, item: &str, line: &str) -> Result<(), String> {
    let p = json!({ "item": item, "line": line });
    let iview = host.get(item).map_err(|_| not_an_item(item))?;
    let i = part(&iview, OPEN_ITEM).ok_or_else(|| not_an_item(item))?;
    let (_, currency) = parse_money(i.get("amount").unwrap_or(&Value::Null)).map_err(|_| bad_clearing("the open item has no valid amount", p.clone()))?;
    let item_account = first_end(&iview, "line").and_then(|l| host.get(&l).ok()).and_then(|v| first_end(&v, "account"));
    let lview = host.get(line).map_err(|_| bad_clearing("the line cannot be read", p.clone()))?;
    let l = part(&lview, LINE).ok_or_else(|| bad_clearing("not a journal line", p.clone()))?;
    if l.get("side").and_then(Value::as_str) != Some("credit") {
        return Err(bad_clearing("not a credit line", p));
    }
    if first_end(&lview, "account") != item_account || item_account.is_none() {
        return Err(bad_clearing("other account", p));
    }
    let finalized = first_end(&lview, "entry").and_then(|e| host.get(&e).ok()).is_some_and(|v| part(&v, ENTRY).is_some_and(is_finalized));
    if !finalized {
        return Err(bad_clearing("the entry of the line is not finalized", p));
    }
    let (_, cur) = parse_money(l.get("amount").unwrap_or(&Value::Null)).map_err(|_| bad_clearing("the line has no valid amount", p.clone()))?;
    if cur != currency {
        return Err(bad_clearing("other currency", p));
    }
    Ok(())
}

/// The amount of a credit line and what its clearings already settle.
fn line_use(host: &dyn Host, line: &str) -> Result<(i128, i128), String> {
    let view = host.get(line)?;
    let (amount, _) = parse_money(part(&view, LINE).and_then(|l| l.get("amount")).unwrap_or(&Value::Null))
        .map_err(|_| bad_clearing("the line has no valid amount", json!({ "line": line })))?;
    let mut used = 0i128;
    for c in end_of(host, &view, line, "clearings")? {
        let cview = host.get(&c)?;
        if let Some(cl) = part(&cview, CLEARING)
            && let Ok((v, _)) = parse_money(cl.get("amount").unwrap_or(&Value::Null))
        {
            used += v;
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

/// Commit hook on a new clearing: it names an open item and a fitting credit line, and the line's
/// clearings stay within its amount.
pub fn check_clearing(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let Some(id) = param(params, "id") else { return Ok(json!({})) };
    let Ok(view) = host.get(id) else { return Ok(json!({})) };
    if part(&view, CLEARING).is_none() {
        return Ok(json!({}));
    }
    let (Some(item), Some(line)) = (first_end(&view, "item"), first_end(&view, "by")) else {
        return Err(bad_clearing("it needs an open item and a credit line", json!({ "clearing": id })));
    };
    check_fit(host, &item, &line)?;
    let (amount, used) = line_use(host, &line)?;
    if used > amount || used < 0 {
        return Err(line_exhausted(&line, amount, used));
    }
    Ok(json!({}))
}

/// Operation `clear` (`{item, line, amount?, date?}`): settle an open item with a credit line. Without
/// an amount, the smaller of what the item still claims and the line's amount.
pub fn clear(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let (Some(item), Some(line)) = (param(params, "item"), param(params, "line")) else {
        return Err(error("accounting.missing_id", 400, "the operation needs the open item and the line", "Pass {\"item\": \"<open item>\", \"line\": \"<credit line>\"}.", json!({})));
    };
    let (total, open, currency, _) = open_of(host, item)?;
    check_fit(host, item, line)?;
    let (line_amount, used) = line_use(host, line)?;
    let amount = match params.get("amount").filter(|v| !v.is_null()) {
        Some(v) => money::parse_value(v).map_err(|r| bad_clearing("the amount is not a decimal number", json!({ "amount": v, "reason": r })))?,
        None => open.min(line_amount - used),
    };
    if amount == 0 {
        return Err(bad_clearing("nothing to clear: the amount is zero, or the item or the line is settled", json!({ "item": item, "line": line })));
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
    if used + amount > line_amount || used + amount < 0 {
        return Err(line_exhausted(line, line_amount, used + amount));
    }
    let room = host.get(item)?["room"].clone();
    let mut values = json!({ "amount": money(amount, &currency) });
    if let Some(date) = param(params, "date") {
        values["date"] = json!(date);
    }
    let created = host.order(&json!([
        { "op": "create", "ref": "c", "room": room, "types": { CLEARING: values } },
        { "op": "link", "reference": "accounting:Clearing.item", "from": "c", "to": item },
        { "op": "link", "reference": "accounting:Clearing.by", "from": "c", "to": line },
    ]))?;
    Ok(json!({ "clearing": created.get("c").cloned().unwrap_or(Value::Null), "item": item, "amount": money(amount, &currency) }))
}

/// Hook before `update` and `delete` of a clearing and before `unlink` at its ends: clearings are
/// never changed, for every identity; a clearing with a negative amount reverses one.
pub fn guard_clearing(_host: &dyn Host, params: &Value) -> Result<Value, String> {
    Err(error(
        "accounting.clearing_fixed",
        409,
        "a clearing is never changed or deleted",
        "Reverse it with a clearing of the negative amount on the same open item and line.",
        json!({ "id": params.get("id") }),
    ))
}
