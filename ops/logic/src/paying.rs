//! Paying what we owe: blocks on payables, their release, and instructions. Blocks and releases are
//! written only as `ledger`, by the operations here, since each block belongs to the account that set
//! it. An instruction is a type its holder of `create` attaches; the hook `check` keeps it right however
//! it was attached.

use serde_json::{Map, Value, json};

use crate::items::{hook_only, is_payable, open_of};
use crate::money::{self, parse_money};
use crate::payments::{bad_date, is_day};
use crate::{
    ACCOUNT, Host, LINE, OPEN_ITEM, PAYMENT_BLOCK, PAYMENT_INSTRUCTED, PAYMENT_RELEASED,
    PAYMENT_WITHDRAWN, changed, end_of, error, first_end, param, part,
};

fn missing(what: &str) -> String {
    error(
        "accounting.missing_param",
        400,
        &format!("the operation needs `{what}`"),
        "See the documentation of the operation.",
        json!({ "param": what }),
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

fn not_payable(item: &str, reason: &str) -> String {
    error(
        "accounting.not_payable",
        422,
        &format!("the open item is not to be paid: {reason}"),
        "Pass an open item with the direction `payable` that is not settled.",
        json!({ "item": item }),
    )
}

fn instructed(item: &str) -> String {
    error(
        "accounting.payment_instructed",
        409,
        "the payment of the open item is already instructed",
        "Withdraw the instruction first, if the bank has not carried it out.",
        json!({ "item": item }),
    )
}

fn blocked(item: &str, blocks: usize) -> String {
    error(
        "accounting.payment_blocked",
        409,
        "the open item is blocked for payment",
        "Each block is released by who set it, or by the head of accounting.",
        json!({ "item": item, "blocks": blocks }),
    )
}

fn not_allowed(item: &str) -> String {
    error(
        "accounting.not_allowed",
        422,
        "you may not do this with payments",
        "Ask the head of accounting.",
        json!({ "item": item }),
    )
}

/// The open item the caller names and reads, held and read again as `ledger`: a payable not settled.
fn held(host: &dyn Host, sys: &dyn Host, params: &Value) -> Result<(String, Value), String> {
    let item = param(params, "item").ok_or_else(|| missing("item"))?;
    let seen = host.get(item).map_err(|_| not_an_item(item))?;
    part(&seen, OPEN_ITEM).ok_or_else(|| not_an_item(item))?;
    sys.order(&json!([{ "op": "hold", "id": item }]))?;
    let view = sys.get(item)?;
    let i = part(&view, OPEN_ITEM).ok_or_else(|| not_an_item(item))?;
    if !is_payable(i) {
        return Err(not_payable(item, "a customer owes it to us"));
    }
    Ok((item.to_string(), view))
}

fn is_settled(view: &Value) -> bool {
    part(view, OPEN_ITEM).is_some_and(|i| i.get("status") == Some(&json!("cleared")))
}

fn blocks_of(view: &Value) -> Vec<Value> {
    part(view, PAYMENT_BLOCK)
        .and_then(|b| b.get("blocks")?.as_array().cloned())
        .unwrap_or_default()
}

/// No text, or only spaces?
fn blank(v: &Value) -> bool {
    v.as_str().is_none_or(|s| s.trim().is_empty())
}

fn text<'a>(params: &'a Value, key: &str) -> Option<&'a str> {
    param(params, key).filter(|s| !s.trim().is_empty())
}

/// Take an earlier release off, its link first: detaching a type leaves its links, and the kernel
/// refuses an end that has lost its type.
fn not_released(item: &str, view: &Value) -> Vec<Value> {
    if part(view, PAYMENT_RELEASED).is_none() {
        return vec![];
    }
    vec![
        json!({ "op": "unlink", "id": item, "end": "by" }),
        json!({ "op": "detach", "id": item, "type": PAYMENT_RELEASED }),
    ]
}

/// Operation `blockPayment` (`{item, reason}`): the payable is not paid until the caller takes the block
/// off. For who may create `PaymentBlock` there. An account has one block at an item; a second call changes
/// its reason.
pub fn block(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let reason = text(params, "reason").ok_or_else(|| missing("reason"))?;
    let sys = host.ledger()?;
    let (item, view) = held(host, sys.as_ref(), params)?;
    // the kernel answers `create` with no while the item carries a block: take it off first, and attach
    // the new list below; a refusal undoes the whole order
    if part(&view, PAYMENT_BLOCK).is_some() {
        sys.order(&json!([{ "op": "detach", "id": item, "type": PAYMENT_BLOCK }]))?;
    }
    if !host.may(&item, &format!("create@{PAYMENT_BLOCK}"))? {
        return Err(not_allowed(&item));
    }
    if is_settled(&view) {
        return Err(not_payable(&item, "it is settled"));
    }
    if part(&view, PAYMENT_INSTRUCTED).is_some() {
        return Err(instructed(&item));
    }
    let me = host.me();
    let mut blocks = blocks_of(&view);
    blocks.retain(|b| b["by"] != me.as_str());
    blocks.push(json!({ "by": me, "reason": reason, "since": host.today()? }));
    let mut ops = not_released(&item, &view);
    ops.push(json!({ "op": "attach", "id": item, "type": PAYMENT_BLOCK, "values": { "blocks": blocks } }));
    sys.order(&Value::Array(ops))?;
    Ok(json!({ "item": item, "blocks": blocks.len() }))
}

/// Operation `releasePayment` (`{item, by?, reason?, releasedBy?}`): take a block off, the caller's own, or
/// with `by` that of another account; this only the head of accounting does (who may write the account
/// of the item), and says why. With the last block the item is free: `PaymentReleased` names the caller, or
/// `releasedBy`, an account the caller reads; only a module's account names another one.
pub fn release(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let sys = host.ledger()?;
    let (item, view) = held(host, sys.as_ref(), params)?;
    let me = host.me();
    let owner = param(params, "by").unwrap_or(&me);
    let reason = text(params, "reason");
    if owner != me {
        if !heads(host, sys.as_ref(), &item, &view)? {
            return Err(not_allowed(&item));
        }
        if reason.is_none() {
            return Err(missing("reason"));
        }
    }
    let mut blocks = blocks_of(&view);
    let before = blocks.len();
    blocks.retain(|b| b["by"] != owner);
    if blocks.len() == before {
        return Err(error(
            "accounting.no_block",
            409,
            "the account has no block at the open item",
            "Without `by` your own block is taken off; `blocks` of the item names the accounts.",
            json!({ "item": item, "by": owner }),
        ));
    }
    if !blocks.is_empty() {
        sys.order(&json!([{ "op": "update", "id": item, "types": { PAYMENT_BLOCK: { "blocks": blocks } } }]))?;
        return Ok(json!({ "item": item, "blocks": blocks.len() }));
    }
    let who = match param(params, "releasedBy") {
        // a module's account acts for people; a person answers for the release
        Some(w) if w != me => {
            if !sys.get(&me).is_ok_and(|v| crate::is_agent(&v)) {
                return Err(not_allowed(&item));
            }
            host.get(w)?;
            w
        }
        Some(w) => w,
        None => &me,
    };
    let mut values = json!({ "date": host.today()? });
    if let Some(r) = reason {
        values["reason"] = json!(r);
    }
    let mut ops = vec![json!({ "op": "detach", "id": item, "type": PAYMENT_BLOCK })];
    // an earlier release stays if the block was attached directly
    ops.extend(not_released(&item, &view));
    ops.push(json!({ "op": "attach", "id": item, "type": PAYMENT_RELEASED, "values": values }));
    ops.push(json!({ "op": "link", "reference": "accounting:PaymentReleased.by", "from": item, "to": who }));
    sys.order(&Value::Array(ops))?;
    Ok(json!({ "item": item, "blocks": 0 }))
}

/// Operation `instructPayment` (`{item, key, amount?, discount?, date?}`): the payment is on its way; without
/// an amount all that is open less the discount, without a date today. Attached as the caller, who needs `create` on the type.
pub fn instruct(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let key = text(params, "key").ok_or_else(|| missing("key"))?;
    let date = match param(params, "date") {
        Some(d) if is_day(d) => d.to_string(),
        Some(d) => return Err(bad_date(d)),
        None => host.today()?,
    };
    let sys = host.ledger()?;
    let (item, view) = held(host, sys.as_ref(), params)?;
    if part(&view, PAYMENT_INSTRUCTED).is_some() {
        return Err(instructed(&item));
    }
    let (total, open, currency, _) = open_of(sys.as_ref(), &item)?;
    let decimal = |v| money::parse_value(v).map_err(|r| bad_amount(&item, &r.to_string(), open));
    let discount = match &params["discount"] {
        Value::Null | Value::Bool(false) => 0,
        Value::Bool(true) => crate::booking::discount_on(&view, &date, open, total)?,
        v => decimal(v)?,
    };
    let amount = match params.get("amount").filter(|v| !v.is_null()) {
        Some(v) => decimal(v)?,
        None => open - discount,
    };
    if params["discount"] == json!(true) && amount < open - discount {
        return Err(bad_amount(
            &item,
            "less than is open: the terms allow the discount for all of it; pass the discount of a part payment as an amount",
            open,
        ));
    }
    let mut values = json!({ "date": date, "amount": money::money(amount, &currency), "key": key });
    if discount != 0 {
        values["discount"] = money::money(discount, &currency);
    }
    payable_now(sys.as_ref(), &item, &view, values.as_object())?;
    host.order(
        &json!([{ "op": "attach", "id": item, "type": PAYMENT_INSTRUCTED, "values": values }]),
    )?;
    let mut out = values;
    out["item"] = json!(item);
    Ok(out)
}

/// May the caller write the account the item lies on, as the head of accounting does?
fn heads(host: &dyn Host, sys: &dyn Host, item: &str, view: &Value) -> Result<bool, String> {
    let line = first_end(view, "line").ok_or_else(|| not_an_item(item))?;
    let account = first_end(&sys.get(&line)?, "account").ok_or_else(|| not_an_item(item))?;
    host.may(&account, &format!("write@{ACCOUNT}"))
}

/// Operation `withdrawPayment` (`{item, key, reason?}`): the instruction does not hold any more. For who may
/// delete it, the modules that pay, and for the head of accounting. A person says why: the bank may have the
/// payment already. A reason given stays at the item, in `PaymentWithdrawn`.
pub fn withdraw(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let key = text(params, "key").ok_or_else(|| missing("key"))?;
    let reason = text(params, "reason");
    let sys = host.ledger()?;
    let (item, view) = held(host, sys.as_ref(), params)?;
    let gone = || {
        error(
            "accounting.not_instructed",
            409,
            "the open item has no instruction with this key",
            "It was withdrawn before, or the item is settled.",
            json!({ "item": item, "key": key }),
        )
    };
    // before the rights: the kernel answers `may` for a type the item carries
    let p = part(&view, PAYMENT_INSTRUCTED).ok_or_else(gone)?;
    let pays = host.may(&item, &format!("delete@{PAYMENT_INSTRUCTED}"))?;
    if !pays && !heads(host, sys.as_ref(), &item, &view)? {
        return Err(not_allowed(&item));
    }
    if p.get("key") != Some(&json!(key)) {
        return Err(gone());
    }
    let me = host.me();
    if reason.is_none() && !(pays && sys.get(&me).is_ok_and(|v| crate::is_agent(&v))) {
        return Err(missing("reason"));
    }
    let off = json!([{ "op": "detach", "id": item, "type": PAYMENT_INSTRUCTED }]);
    if pays {
        host.order(&off)?;
    } else {
        sys.order(&off)?;
    }
    if let Some(reason) = reason {
        let earlier = part(&view, PAYMENT_WITHDRAWN);
        let mut list = earlier
            .and_then(|w| w.get("withdrawals")?.as_array().cloned())
            .unwrap_or_default();
        let mut entry = json!({ "key": key, "by": me, "reason": reason, "date": host.today()? });
        for k in ["amount", "discount"] {
            if let Some((v, _)) = p.get(k).and_then(|v| parse_money(v).ok()) {
                entry[k] = json!(money::format_decimal(v));
            }
        }
        list.push(entry);
        let values = json!({ "withdrawals": list });
        sys.order(&if earlier.is_some() {
            json!([{ "op": "update", "id": item, "types": { PAYMENT_WITHDRAWN: values } }])
        } else {
            json!([{ "op": "attach", "id": item, "type": PAYMENT_WITHDRAWN, "values": values }])
        })?;
    }
    Ok(json!({ "item": item, "key": key }))
}

fn bad_amount(item: &str, reason: &str, open: i128) -> String {
    error(
        "accounting.bad_instruction",
        422,
        &format!("the amount cannot be instructed: {reason}"),
        "Instruct at most what is open, in the currency of the open item.",
        json!({ "item": item, "open": money::format_decimal(open) }),
    )
}

/// Is the item payable and free of blocks, and the amount and discount of `instruction`, if given, at most
/// what is open?
fn payable_now(
    sys: &dyn Host,
    item: &str,
    view: &Value,
    instruction: Option<&Map<String, Value>>,
) -> Result<(), String> {
    if !part(view, OPEN_ITEM).is_some_and(is_payable) {
        return Err(not_payable(item, "a customer owes it to us"));
    }
    let blocks = blocks_of(view);
    if part(view, PAYMENT_BLOCK).is_some() {
        return Err(blocked(item, blocks.len()));
    }
    let Some(p) = instruction else {
        return Ok(());
    };
    let (_, open, currency, _) = open_of(sys, item)?;
    if open == 0 {
        return Err(not_payable(item, "it is settled"));
    }
    let of = |v: &Value| match parse_money(v) {
        Ok((v, c)) if c == currency && (v % money::CENT == 0 || open % money::CENT != 0) => Ok(v),
        Ok(_) => Err(bad_amount(
            item,
            "not in whole cents, or another currency",
            open,
        )),
        Err(r) => Err(bad_amount(item, &r.to_string(), open)),
    };
    let amount = of(p.get("amount").unwrap_or(&Value::Null))?;
    let discount = p.get("discount").filter(|d| !d.is_null());
    let discount = discount.map_or(Ok(0), of)?;
    if amount <= 0 || discount < 0 || discount > open || amount > open - discount {
        return Err(bad_amount(
            item,
            "with the discount more than is open, or not positive",
            open,
        ));
    }
    Ok(())
}

/// Hook `before` on a block being attached: it names the account that sets it, so nobody blocks in the
/// name of another one, who then could not take it off.
pub fn guard_block(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "guardBlock")?;
    let me = host.me();
    if me == host.ledger()?.me() {
        return Ok(json!({}));
    }
    let blocks = &params["op"]["types"][PAYMENT_BLOCK]["blocks"];
    let own = blocks
        .as_array()
        .is_some_and(|b| b.len() == 1 && b[0]["by"] == me.as_str() && !blank(&b[0]["reason"]));
    if own {
        return Ok(json!({}));
    }
    Err(error(
        "accounting.bad_block",
        422,
        "a block names the account that sets it, and a reason",
        "Use the operation `blockPayment`.",
        json!({}),
    ))
}

/// Did the order attach the type `t` to the object?
pub(crate) fn attached(params: &Value, id: &str, t: &str) -> bool {
    params["changed"].as_array().into_iter().flatten().any(|c| {
        c["id"] == id
            && (c["kinds"]
                .as_array()
                .is_some_and(|k| k.contains(&json!("create")))
                || c["attached"]
                    .as_array()
                    .is_some_and(|a| a.contains(&json!(t))))
    })
}

/// Transaction hook on blocks and instructions, on the end state and as `ledger`: both only at
/// payables and never together, and a new instruction at most over what is open. The kernel keeps the key
/// unique.
pub fn check(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "checkPaying")?;
    let sys = host.ledger()?;
    let sys = sys.as_ref();
    for (id, _) in changed(params) {
        let view = sys.get(id)?;
        if part(&view, PAYMENT_BLOCK).is_some() && !part(&view, OPEN_ITEM).is_some_and(is_payable) {
            return Err(not_payable(id, "a customer owes it to us"));
        }
        let Some(p) = part(&view, PAYMENT_INSTRUCTED) else {
            continue;
        };
        // later clearings lower what is open: the amount counts only when instructed, not when another
        // type is attached to the item
        let new = attached(params, id, PAYMENT_INSTRUCTED);
        if blank(p.get("key").unwrap_or(&Value::Null)) {
            return Err(missing("key"));
        }
        payable_now(sys, id, &view, new.then_some(p))?;
    }
    Ok(json!({}))
}

/// Refuse to reverse an invoice whose payment is on its way.
pub(crate) fn not_instructed(sys: &dyn Host, item: &str) -> Result<(), String> {
    match part(&sys.get(item)?, PAYMENT_INSTRUCTED) {
        Some(_) => Err(instructed(item)),
        None => Ok(()),
    }
}

/// What a payable takes over from its entry: the block, which belongs to `by`, and the discounts. With
/// money coming in (`received`) the module blocks it itself.
pub(crate) fn from_entry(
    sys: &dyn Host,
    e: &Map<String, Value>,
    by: &str,
    received: bool,
    types: &mut Value,
) -> Result<(), String> {
    let mut blocks = vec![];
    if let Some(reason) = e.get("paymentBlock").and_then(Value::as_str) {
        blocks.push(json!({ "by": by, "reason": reason, "since": sys.today()? }));
    }
    if received {
        blocks.push(json!({ "by": sys.me(), "reason": "Money came in: a refund is cleared, not paid", "since": sys.today()? }));
    }
    if !blocks.is_empty() {
        types[PAYMENT_BLOCK] = json!({ "blocks": blocks });
    }
    if let Some(d) = e.get("discounts").filter(|d| !d.is_null()) {
        types[OPEN_ITEM]["discounts"] = d.clone();
    }
    Ok(())
}

/// A finalized entry with a block or discounts has a payable they are meant for: a credit line on an
/// account with `payables`. Discounts are days and amounts below that of the one payable.
pub(crate) fn check_entry(
    sys: &dyn Host,
    entry: &str,
    view: &Value,
    e: &Map<String, Value>,
) -> Result<(), String> {
    let block = e.get("paymentBlock").and_then(Value::as_str);
    let none = vec![];
    let discounts = e
        .get("discounts")
        .and_then(Value::as_array)
        .unwrap_or(&none);
    if block.is_none() && discounts.is_empty() {
        return Ok(());
    }
    let refuse = |reason: &str| {
        error(
            "accounting.bad_terms",
            422,
            &format!("the terms of payment do not fit the entry: {reason}"),
            "`paymentBlock` and `discounts` belong to a supplier's invoice; a discount is a day and an amount below that of the invoice.",
            json!({ "entry": entry }),
        )
    };
    if block.is_some_and(|b| b.trim().is_empty()) {
        return Err(refuse("the block has no reason"));
    }
    let mut owed = vec![];
    for line in end_of(sys, view, entry, "lines")? {
        let lview = sys.get(&line)?;
        let (Some(l), Some(account)) = (part(&lview, LINE), first_end(&lview, "account")) else {
            continue;
        };
        let aview = sys.get(&account)?;
        let set = |k: &str| part(&aview, ACCOUNT).and_then(|a| a.get(k)) == Some(&json!(true));
        match l.get("side").and_then(Value::as_str) {
            Some("credit") if set("payables") => owed
                .push(parse_money(l.get("amount").unwrap_or(&Value::Null)).map_or(0, |(v, _)| v)),
            _ => {}
        }
    }
    if owed.is_empty() || first_end(view, "reverses").is_some() {
        return Err(refuse("it owes nothing"));
    }
    if discounts.is_empty() {
        return Ok(());
    }
    let [amount] = owed[..] else {
        return Err(refuse("discounts need exactly one payable"));
    };
    for d in discounts {
        let day = d["until"].as_str().is_some_and(is_day);
        let fits = money::parse_value(&d["amount"]).is_ok_and(|v| v > 0 && v < amount);
        if !day || !fits {
            return Err(refuse("a discount has no valid day or amount"));
        }
    }
    Ok(())
}
