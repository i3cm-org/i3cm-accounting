//! Operation `bookPayment`: a payment received or made as one finalized entry with the clearings of the
//! open items it pays, all or nothing, with the caller's rights. A cash discount gets lines of its own,
//! so that what was paid and what was deducted stay apart when the payment is reversed.

use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

use crate::items::{is_payable, open_of, pair_net};
use crate::money::{CENT, format_decimal, money, parse_money, parse_value, round_cents};
use crate::payments::{bad_date, is_day};
use crate::rooms::local_name;
use crate::{
    ACCOUNT, CLEARING, ENTRY, Host, LINE, OPEN_ITEM, PAYMENT_INSTRUCTED, end_of, error, first_end,
    param, part,
};

/// The kind of a clearing that settles by a cash discount.
pub const DISCOUNT: &str = "discount";
/// More would run into the kernel's time limit, first when the payment is reversed. An item with a
/// discount takes two.
const MOST_CLEARINGS: usize = 40;

fn bad(reason: &str, params: Value) -> String {
    error(
        "accounting.bad_payment",
        422,
        &format!("the payment cannot be booked: {reason}"),
        "See `bookPayment` in the documentation of the operations.",
        params,
    )
}

fn missing(what: &str) -> String {
    error(
        "accounting.missing_param",
        400,
        &format!("the operation needs `{what}`"),
        "See the documentation of the operation.",
        json!({ "param": what }),
    )
}

fn amount_of(v: &Value, what: &str) -> Result<i128, String> {
    let n = parse_value(v).map_err(|r| {
        bad(
            "an amount is not a decimal number",
            json!({ "param": what, "reason": r.to_string() }),
        )
    })?;
    if n < 0 {
        return Err(bad("an amount is negative", json!({ "param": what })));
    }
    Ok(n)
}

/// `part` of `whole`, of `value`, in whole cents.
fn share(value: i128, part: i128, whole: i128) -> Result<i128, String> {
    if whole == 0 {
        return Ok(0);
    }
    // cents are enough here and keep the product small
    let v = (value / CENT).checked_mul(part / CENT);
    v.and_then(|p| p.checked_mul(CENT))
        .map(|p| round_cents(p / (whole / CENT).max(1)))
        .ok_or_else(|| bad("the amounts are too large", json!({})))
}

/// One open item the payment settles.
struct Paid {
    item: String,
    account: String,
    open: i128,
    paid: i128,
    discount: i128,
    instructed: bool,
}

/// The discount the terms of the item still allow on `date`, for what is open of it.
pub(crate) fn discount_on(
    view: &Value,
    date: &str,
    open: i128,
    total: i128,
) -> Result<i128, String> {
    let best = part(view, OPEN_ITEM)
        .and_then(|i| i.get("discounts")?.as_array())
        .into_iter()
        .flatten()
        .filter(|d| d["until"].as_str().is_some_and(|u| date <= u))
        .filter_map(|d| parse_value(&d["amount"]).ok())
        .max();
    match best {
        Some(b) => share(b, open, total),
        None => Err(error(
            "accounting.no_discount",
            422,
            "the open item allows no discount on this day",
            "Pay all that is open, or pass the amount the supplier agreed to as `discount`.",
            json!({ "date": date }),
        )),
    }
}

/// The answer for the payment booked before with the key, if it is the same payment and still holds.
fn booked_before(
    sys: &dyn Host,
    key: &str,
    account: &str,
    amount: Option<i128>,
) -> Result<Option<Value>, String> {
    let found = sys.query(ENTRY, &json!({ "equals": { "paymentKey": key } }))?;
    let Some(id) = found
        .as_array()
        .and_then(|a| a.first())
        .and_then(|o| o["id"].as_str().or(o.as_str()))
        .map(String::from)
    else {
        return Ok(None);
    };
    let view = sys.get(&id)?;
    let refuse = |reason: &str| {
        Err(error(
            "accounting.payment_key_used",
            409,
            &format!("the key belongs to another payment: {reason}"),
            "Give every payment a key of its own; a reversed payment keeps its key, so book it again with another one.",
            json!({ "payment": id }),
        ))
    };
    if first_end(&view, "reversedBy").is_some() {
        return refuse("it is reversed");
    }
    if !part(&view, ENTRY).is_some_and(crate::is_finalized) {
        return refuse("it is a draft, so nothing is booked yet");
    }
    let mut booked = None;
    for line in end_of(sys, &view, &id, "lines")? {
        let lview = sys.get(&line)?;
        if first_end(&lview, "account").as_deref() == Some(account)
            && let Some(l) = part(&lview, LINE)
            && let Ok((v, c)) = parse_money(l.get("amount").unwrap_or(&Value::Null))
        {
            booked = Some((booked.map_or(0, |(b, _)| b) + v, c));
        }
    }
    let Some((booked, currency)) = booked else {
        return refuse("it is not booked on this account");
    };
    if amount.is_some_and(|a| a != booked) {
        return refuse("the amount differs");
    }
    Ok(Some(
        json!({ "payment": id, "existing": true, "amount": money(booked, &currency) }),
    ))
}

/// Where the entry goes: the room named, else the caller's only desk, else the main room of the books.
fn room_for(host: &dyn Host, sys: &dyn Host, params: &Value) -> Result<String, String> {
    if let Some(room) = param(params, "room") {
        return Ok(room.to_string());
    }
    let me = host.me();
    let desks = match sys.get(&me) {
        Ok(view) => end_of(sys, &view, &me, "desks")?,
        Err(_) => vec![],
    };
    if let [desk] = &desks[..]
        && let Some(room) = first_end(&sys.get(desk)?, "room")
    {
        return Ok(room);
    }
    let main = crate::rooms::module_room(host, crate::rooms::MAIN_ROOM)?;
    if host.may(&main, &format!("create@{ENTRY}"))? {
        return Ok(main);
    }
    Err(missing("room"))
}

/// The items asked for, as `{"item", "amount"?, "discount"?}`: those listed, or the one instructed with
/// the key `instruction`, with the amount and the discount it was instructed with: the discount was
/// taken in time then, whenever the bank books.
fn asked(sys: &dyn Host, params: &Value, given: Option<i128>) -> Result<Vec<Value>, String> {
    let listed = params["items"].as_array().cloned().unwrap_or_default();
    let Some(key) = param(params, "instruction") else {
        return if listed.is_empty() {
            Err(missing("items"))
        } else {
            Ok(listed)
        };
    };
    if !listed.is_empty() {
        return Err(bad("pass `items` or `instruction`, not both", json!({})));
    }
    let found = sys.query(PAYMENT_INSTRUCTED, &json!({ "equals": { "key": key } }))?;
    let item = found
        .as_array()
        .and_then(|a| a.first())
        .and_then(|o| o["id"].as_str().or(o.as_str()))
        .ok_or_else(|| not_instructed(key))?;
    Ok(vec![as_instructed(sys, item, key, given)?])
}

fn not_instructed(key: &str) -> String {
    error(
        "accounting.not_instructed",
        409,
        "no payment is instructed with this key",
        "It was booked or withdrawn before, or the item is settled; name the open items in `items`.",
        json!({ "key": key }),
    )
}

/// The item as it is instructed now with the key `key`.
pub(crate) fn as_instructed(
    sys: &dyn Host,
    item: &str,
    key: &str,
    given: Option<i128>,
) -> Result<Value, String> {
    let view = sys.get(item)?;
    let p = part(&view, PAYMENT_INSTRUCTED)
        .filter(|p| p.get("key").and_then(Value::as_str) == Some(key))
        .ok_or_else(|| not_instructed(key))?;
    let of = |k: &str| {
        let m = p.get(k).and_then(|m| parse_money(m).ok());
        m.map_or(0, |(v, _)| v)
    };
    let amount = of("amount");
    if given.is_some_and(|g| g != amount) {
        return Err(bad(
            "the bank booked another amount than was instructed; look into it and name the open items in `items`",
            json!({ "instructed": format_decimal(amount) }),
        ));
    }
    Ok(
        json!({ "item": item, "amount": format_decimal(amount), "discount": format_decimal(of("discount")) }),
    )
}

/// The share of VAT in the discounts, per tax account: as much of the VAT the entry of the item booked
/// there as the discount is of the whole entry.
fn tax_shares(
    sys: &dyn Host,
    view: &Value,
    (discount, currency): (i128, &str),
    accounts: &BTreeSet<&str>,
    out: &mut BTreeMap<String, i128>,
) -> Result<i128, String> {
    let line = first_end(view, "line").unwrap_or_default();
    let entry = first_end(&sys.get(&line)?, "entry").unwrap_or_default();
    let side = part(&sys.get(&line)?, LINE).and_then(|l| l.get("side").cloned());
    let (mut whole, mut taxes) = (0, vec![]);
    for l in end_of(sys, &sys.get(&entry)?, &entry, "lines")? {
        let lview = sys.get(&l)?;
        let Some(p) = part(&lview, LINE) else {
            continue;
        };
        let (v, c) = parse_money(p.get("amount").unwrap_or(&Value::Null))
            .map_err(|r| bad(&r.to_string(), json!({ "line": l })))?;
        if c != currency {
            continue;
        }
        if p.get("side").cloned() == side {
            whole += v;
        } else if let Some(a) =
            first_end(&lview, "account").filter(|a| accounts.contains(a.as_str()))
        {
            taxes.push((a, v));
        }
    }
    let mut sum = 0;
    for (account, v) in taxes {
        // each share is rounded: together never more than the discount
        let s = share(v, discount, whole)?.min(discount - sum);
        *out.entry(account).or_default() += s;
        sum += s;
    }
    Ok(sum)
}

/// Operation `bookPayment` (`{account, date, documentNumber, items | instruction, amount?, key?, text?,
/// discountAccount?, taxAccounts?, room?, fiscalYear?, issuedBy?}`).
pub fn book_payment(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let need = |k: &'static str| param(params, k).ok_or_else(|| missing(k));
    let (account, date) = (need("account")?, need("date")?);
    if !is_day(date) {
        return Err(bad_date(date));
    }
    let sys = host.ledger()?;
    let sys = sys.as_ref();
    let aview = host.get(account).unwrap_or(Value::Null);
    let a = part(&aview, ACCOUNT);
    if a.and_then(|a| a.get("payment")) != Some(&json!(true)) {
        return Err(bad(
            "the account is not marked as a payment account",
            json!({ "account": account }),
        ));
    }
    let room = room_for(host, sys, params)?;
    if !host.may(&room, &format!("create@{ENTRY}"))? {
        return Err(error(
            "accounting.not_allowed",
            422,
            "you may not book in this room",
            "Book at a desk of your own.",
            json!({ "room": room }),
        ));
    }
    let given = match params.get("amount").filter(|v| !v.is_null()) {
        Some(v) => Some(amount_of(v, "amount")?),
        None => None,
    };
    let key = match params.get("key").filter(|v| !v.is_null()) {
        Some(k) if k.as_str().is_none_or(|k| k.trim().is_empty()) => return Err(missing("key")),
        Some(k) => Some(format!("{account}:{}", k.as_str().unwrap_or_default())),
        None => None,
    };
    if let Some(key) = &key
        && let Some(before) = booked_before(sys, key, account, given)?
    {
        return Ok(before);
    }
    let number = need("documentNumber")?;
    let mut asked = asked(sys, params, given)?;
    let too_many = |n: usize| {
        bad(
            "it settles too many open items at once; an item with a discount counts twice",
            json!({ "items": n, "most": MOST_CLEARINGS }),
        )
    };
    if asked.len() > MOST_CLEARINGS {
        return Err(too_many(asked.len()));
    }

    // what is open is read after holding every item, always in the same order
    let mut ids = BTreeSet::new();
    for i in &asked {
        let id = param(i, "item").ok_or_else(|| missing("item"))?.to_string();
        let id = id.as_str();
        if host
            .get(id)
            .ok()
            .is_none_or(|v| part(&v, OPEN_ITEM).is_none())
        {
            return Err(bad("an open item cannot be read", json!({ "item": id })));
        }
        if !ids.insert(id.to_string()) {
            return Err(bad("an open item is named twice", json!({ "item": id })));
        }
    }
    let holds = ids.iter().map(|id| json!({ "op": "hold", "id": id }));
    sys.order(&Value::Array(holds.collect()))?;
    // another order may have booked or withdrawn the instruction before this one held the item
    if let Some(key) = param(params, "instruction") {
        for i in &mut asked {
            *i = as_instructed(sys, param(i, "item").unwrap_or_default(), key, given)?;
        }
    }

    let tax_accounts: BTreeSet<&str> = params["taxAccounts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut paid: Vec<Paid> = vec![];
    let mut taxes = BTreeMap::new();
    let (mut tax_sum, mut out, mut currency) = (0, None, None);
    let mut parties = BTreeSet::new();
    let mut seed = String::new();
    for i in &asked {
        let id = param(i, "item").unwrap_or_default();
        let view = sys.get(id)?;
        let payable = part(&view, OPEN_ITEM).is_some_and(is_payable);
        let (total, open, c, _) = open_of(sys, id)?;
        if *out.get_or_insert(payable) != payable {
            return Err(bad(
                "it pays receivables and payables at once",
                json!({ "item": id }),
            ));
        }
        if ids.first().is_some_and(|f| f == id) {
            // two payments in one order never see the same number of clearings at the same item
            seed = format!("{id}:{}", end_of(sys, &view, id, "clearings")?.len());
        }
        if *currency.get_or_insert(c.clone()) != c {
            return Err(bad(
                "the open items have different currencies",
                json!({ "item": id }),
            ));
        }
        let discount = match &i["discount"] {
            Value::Null | Value::Bool(false) => 0,
            Value::Bool(true) => discount_on(&view, date, open, total)?,
            v => amount_of(v, "discount")?,
        };
        let amount = match &i["amount"] {
            Value::Null => open - discount,
            v => amount_of(v, "amount")?,
        };
        if i["discount"] == json!(true) && amount + discount < open {
            return Err(bad(
                "the terms allow the discount for all that is open, not for a part; pass the discount of a part payment as an amount",
                json!({ "item": id, "open": format_decimal(open), "discount": format_decimal(discount) }),
            ));
        }
        if open % CENT == 0 && (amount % CENT != 0 || discount % CENT != 0) {
            return Err(bad(
                "an amount is not in whole cents",
                json!({ "item": id }),
            ));
        }
        if amount < 0 || amount + discount == 0 || amount + discount > open {
            return Err(error(
                "accounting.overcleared",
                409,
                "the payment exceeds what an open item still claims, or nothing is open",
                "Clear at most the open amount; `amount` of the payment itself may be higher, and the rest stays on its line.",
                json!({ "item": id, "open": format_decimal(open), "amount": format_decimal(amount), "discount": format_decimal(discount) }),
            ));
        }
        if discount > 0 {
            tax_sum += tax_shares(sys, &view, (discount, &c), &tax_accounts, &mut taxes)?;
        }
        let line = first_end(&view, "line").unwrap_or_default();
        parties.insert(first_end(
            &view,
            if payable { "creditor" } else { "debtor" },
        ));
        paid.push(Paid {
            item: id.to_string(),
            account: first_end(&sys.get(&line)?, "account").unwrap_or_default(),
            open,
            paid: amount,
            discount,
            instructed: part(&view, PAYMENT_INSTRUCTED).is_some(),
        });
    }
    let (out, currency) = (out.unwrap_or_default(), currency.unwrap_or_default());
    let settled: i128 = paid.iter().map(|p| p.paid).sum();
    let discounts: i128 = paid.iter().map(|p| p.discount).sum();
    let amount = given.unwrap_or(settled);
    let clearings: usize = paid
        .iter()
        .map(|p| usize::from(p.paid > 0) + usize::from(p.discount > 0))
        .sum();
    if clearings > MOST_CLEARINGS {
        return Err(too_many(clearings));
    }
    if settled % CENT == 0 && amount % CENT != 0 {
        return Err(bad("the amount is not in whole cents", json!({})));
    }
    if amount < settled || amount == 0 {
        return Err(bad(
            "the open items take more than the payment has",
            json!({ "amount": format_decimal(amount), "items": format_decimal(settled) }),
        ));
    }
    let accounts: BTreeSet<&str> = paid.iter().map(|p| p.account.as_str()).collect();
    if amount > settled && (accounts.len() > 1 || parties.len() > 1) {
        return Err(bad(
            "nobody can tell whose the rest is: the open items have several accounts or parties",
            json!({ "left": format_decimal(amount - settled) }),
        ));
    }
    let discount_account = match param(params, "discountAccount") {
        _ if discounts == 0 => None,
        Some(a) => Some(a),
        None => return Err(missing("discountAccount")),
    };
    if let Some(d) = discount_account {
        for id in tax_accounts.iter().copied().chain([d]) {
            let view = sys.get(id).unwrap_or(Value::Null);
            let plain = part(&view, ACCOUNT).is_some_and(|a| {
                ["openItems", "payables", "payment"]
                    .iter()
                    .all(|k| a.get(*k) != Some(&json!(true)))
            });
            if !plain {
                return Err(bad(
                    "discounts and their VAT are booked on accounts without open items that are no payment accounts",
                    json!({ "account": id }),
                ));
            }
        }
    }

    let year = match param(params, "fiscalYear") {
        Some(y) => y.to_string(),
        None => crate::reversal::open_year(host, date)?,
    };
    let entry = local_name("payment", &seed);
    let mut types = json!({ ENTRY: { "documentDate": date, "postingDate": date, "documentNumber": number, "status": "finalized" } });
    if let Some(t) = param(params, "text") {
        types[ENTRY]["text"] = json!(t);
    }
    if let Some(k) = &key {
        types[ENTRY]["paymentKey"] = json!(k);
    }
    let mut ops = vec![
        json!({ "op": "create", "ref": entry, "room": room, "types": types }),
        json!({ "op": "link", "reference": "accounting:JournalEntry.fiscalYear", "from": entry, "to": year }),
    ];
    if parties.len() == 1
        && let Some(Some(p)) = parties.pop_first()
    {
        let end = if out { "creditor" } else { "debtor" };
        ops.push(json!({ "op": "link", "reference": format!("accounting:JournalEntry.{end}"), "from": entry, "to": p }));
    }
    if let Some(by) = param(params, "issuedBy") {
        ops.push(json!({ "op": "link", "reference": "accounting:JournalEntry.issuedBy", "from": entry, "to": by }));
    }
    let mut n = 0;
    let mut line = |ops: &mut Vec<Value>, account: &str, debit: bool, v: i128| {
        n += 1;
        let r = local_name("payment-line", &format!("{seed}:{n}"));
        let side = if debit { "debit" } else { "credit" };
        ops.push(json!({ "op": "create", "ref": r, "room": room, "types": { LINE: { "side": side, "amount": money(v, &currency) } } }));
        ops.push(json!({ "op": "link", "reference": "accounting:JournalLine.entry", "from": r, "to": entry }));
        ops.push(json!({ "op": "link", "reference": "accounting:JournalLine.account", "from": r, "to": account }));
        r
    };
    line(&mut ops, account, !out, amount);
    if let Some(a) = discount_account {
        if discounts > tax_sum {
            line(&mut ops, a, !out, discounts - tax_sum);
        }
        for (a, v) in taxes.iter().filter(|(_, v)| **v > 0) {
            line(&mut ops, a, !out, *v);
        }
    }
    // per account of the items one line for what is paid and one for what is deducted
    let mut rest = amount - settled;
    let mut clearings = vec![];
    for a in accounts {
        let of = || paid.iter().filter(|p| p.account == a);
        let sum: i128 = of().map(|p| p.paid).sum::<i128>() + std::mem::take(&mut rest);
        if sum > 0 {
            let l = line(&mut ops, a, out, sum);
            clearings.extend(of().map(|p| (l.clone(), p, p.paid, None)));
        }
        let sum: i128 = of().map(|p| p.discount).sum();
        if sum > 0 {
            let l = line(&mut ops, a, out, sum);
            clearings.extend(of().map(|p| (l.clone(), p, p.discount, Some(DISCOUNT))));
        }
    }
    let main = crate::rooms::module_room(host, crate::rooms::MAIN_ROOM)?;
    for (l, p, v, kind) in clearings.iter().filter(|(_, _, v, _)| *v > 0) {
        let r = local_name("clearing", &format!("{l}:{}", p.item));
        let mut values = json!({ "amount": money(*v, &currency), "date": date });
        if let Some(k) = kind {
            values["kind"] = json!(k);
        }
        ops.push(json!({ "op": "create", "ref": r, "room": main, "types": { CLEARING: values } }));
        ops.push(
            json!({ "op": "link", "reference": "accounting:Clearing.by", "from": r, "to": l }),
        );
        ops.push(json!({ "op": "link", "reference": "accounting:Clearing.item", "from": r, "to": p.item }));
    }
    let made = host.order(&Value::Array(ops))?;
    // the bank carried the instruction out; for an item settled in full `syncItem` took it off already
    if param(params, "instruction").is_some() {
        for p in paid
            .iter()
            .filter(|p| p.instructed && p.paid + p.discount < p.open)
        {
            sys.order(&json!([{ "op": "detach", "id": p.item, "type": PAYMENT_INSTRUCTED }]))?;
        }
    }
    let items: Vec<Value> = paid
        .iter()
        .map(|p| {
            json!({ "item": p.item, "amount": money(p.paid, &currency), "discount": money(p.discount, &currency),
                "openAmount": money(p.open - p.paid - p.discount, &currency) })
        })
        .collect();
    Ok(json!({
        "payment": made[entry.as_str()].as_str().unwrap_or(&entry), "existing": false,
        "amount": money(amount, &currency), "left": money(amount - settled, &currency), "items": items,
    }))
}

/// Refuse to reverse an invoice settled in part by a discount: the credit would count the discount as
/// money paid. Reversing the payment takes the discount back first.
pub(crate) fn no_discount(sys: &dyn Host, item: &str) -> Result<(), String> {
    let (_, _, currency, _) = open_of(sys, item)?;
    for c in end_of(sys, &sys.get(item)?, item, "clearings")? {
        let view = sys.get(&c)?;
        if part(&view, CLEARING).and_then(|c| c.get("kind")) != Some(&json!(DISCOUNT)) {
            continue;
        }
        let Some(line) = first_end(&view, "by") else {
            continue;
        };
        if pair_net(sys, item, &line, &currency)? > 0 {
            return Err(error(
                "accounting.discount_taken",
                409,
                "the invoice was paid with a discount",
                "Reverse the payment first, then the invoice, and book the payment again without the discount.",
                json!({ "item": item, "payment": first_end(&sys.get(&line)?, "entry") }),
            ));
        }
    }
    Ok(())
}

/// Does the line book a discount? Then all it clears is one, whichever item it is moved to.
pub(crate) fn is_discount(sys: &dyn Host, line: &str) -> Result<bool, String> {
    Ok(kinds_of(sys, line)?.iter().any(|k| k == DISCOUNT))
}

/// Refuse a line that settles by a discount and by money: reversing could not tell them apart.
pub(crate) fn one_kind(sys: &dyn Host, line: &str) -> Result<(), String> {
    let kinds = kinds_of(sys, line)?;
    if kinds.iter().any(|k| k == DISCOUNT) && kinds.iter().any(|k| k.is_empty()) {
        return Err(crate::items::bad_clearing(
            "the line books a discount, so its clearings have the kind `discount`",
            json!({ "line": line }),
        ));
    }
    Ok(())
}

fn kinds_of(sys: &dyn Host, line: &str) -> Result<BTreeSet<String>, String> {
    let mut out = BTreeSet::new();
    for c in end_of(sys, &sys.get(line)?, line, "clearings")? {
        let view = sys.get(&c)?;
        let kind = part(&view, CLEARING).and_then(|c| c.get("kind")?.as_str().map(String::from));
        out.insert(kind.unwrap_or_default());
    }
    Ok(out)
}
