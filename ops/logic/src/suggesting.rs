//! Which open items a payment may be meant for: by the document number in its text, the bank account it
//! comes from or goes to, and its amount. Only suggests; whoever books decides.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::items::is_payable;
use crate::money::{format_decimal, parse_money};
use crate::rooms::ids_of;
use crate::{CREDITOR, DEBTOR, ENTRY, Host, OPEN_ITEM, end_of, error, first_end, param, part};

/// How many texts are looked up as document numbers: each is a query.
const MOST_NUMBERS: usize = 60;
/// How many open items are looked at for each way to find them; as many as the kernel answers to `equals`.
const MOST_FOUND: usize = 200;

/// The texts a document number may stand for: words with a digit, and up to three words in a row, as banks
/// break lines anywhere. The longer ones say more, but each is looked up as it is.
fn numbers(text: &str) -> Vec<String> {
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':' | '(' | ')' | '"'))
        .map(|w| w.trim_matches(['.', '\'', '+', '?', '!']))
        .filter(|w| !w.is_empty())
        .collect();
    let mut out: Vec<String> = vec![];
    for n in 1..=3 {
        for w in words.windows(n) {
            for joined in [w.join(" "), w.concat()] {
                if joined.chars().any(|c| c.is_ascii_digit()) && !out.contains(&joined) {
                    out.push(joined);
                }
            }
        }
    }
    out.truncate(MOST_NUMBERS);
    out
}

/// The spellings of an amount: an item keeps that of its line until something is cleared.
fn spellings(v: i128) -> Vec<String> {
    let full = format_decimal(v);
    let short = full.trim_end_matches('0').trim_end_matches('.').to_string();
    let mut out = vec![full.clone()];
    for s in [short, full.strip_suffix('0').unwrap_or(&full).to_string()] {
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// An IBAN as stored: as written, without spaces, and in groups of four.
fn ibans(iban: &str) -> Vec<String> {
    let plain: String = iban.split_whitespace().collect::<String>().to_uppercase();
    let groups: Vec<String> = plain
        .chars()
        .collect::<Vec<_>>()
        .chunks(4)
        .map(|c| c.iter().collect())
        .collect();
    let mut out = vec![plain, groups.join(" ")];
    if !out.contains(&iban.trim().to_string()) {
        out.push(iban.trim().to_string());
    }
    out
}

/// Operation `suggestItems` (`{amount?, text?, iban?, direction?, limit?}`): the open items a payment may be
/// meant for, the likeliest first, with what speaks for each. Only items the caller reads.
pub fn suggest(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let bad = |reason: &str| {
        error(
            "accounting.bad_search",
            400,
            &format!("the search does not work: {reason}"),
            "Pass at least one of `amount` (as {amount, currency}), `text` and `iban`.",
            json!({}),
        )
    };
    let payable = match param(params, "direction") {
        None | Some("receivable") => false,
        Some("payable") => true,
        Some(_) => return Err(bad("`direction` is `receivable` or `payable`")),
    };
    let amount = match params.get("amount").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => match parse_money(v) {
            Ok((v, c)) if v > 0 => Some((v, c)),
            _ => return Err(bad("`amount` is not a positive amount with its currency")),
        },
    };
    let text = param(params, "text").filter(|t| !t.trim().is_empty());
    let iban = param(params, "iban").filter(|t| !t.trim().is_empty());
    if amount.is_none() && text.is_none() && iban.is_none() {
        return Err(bad("it names nothing to look for"));
    }
    let limit = params["limit"].as_u64().unwrap_or(20).clamp(1, 100) as usize;

    // the entries as `ledger`: a module's account reads the open items, but only its own entries
    let sys = host.ledger()?;
    let sys = sys.as_ref();
    let mut found: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    let mut more = false;
    let mut add = |items: Vec<String>, why: &'static str| {
        more |= items.len() >= MOST_FOUND;
        for item in items.into_iter().take(MOST_FOUND) {
            let whys = found.entry(item).or_default();
            if !whys.contains(&why) {
                whys.push(why);
            }
        }
    };
    if let Some(text) = text {
        let mut items = vec![];
        for number in numbers(text) {
            let hits = sys.query(ENTRY, &json!({ "equals": { "documentNumber": number } }))?;
            for entry in ids_of(&hits) {
                for line in end_of(sys, &sys.get(&entry)?, &entry, "lines")? {
                    if items.len() < MOST_FOUND {
                        items.extend(first_end(&sys.get(&line)?, "openItem"));
                    }
                }
            }
        }
        add(items, "documentNumber");
    }
    if let Some(iban) = iban {
        let (t, end) = if payable {
            (CREDITOR, "payables")
        } else {
            (DEBTOR, "openItems")
        };
        let mut items = vec![];
        for iban in ibans(iban) {
            // as the caller: whose bank account it is, only who reads the debtor learns
            let hits = host.query(t, &json!({ "equals": { "iban": iban } }))?;
            for who in ids_of(&hits) {
                items.extend(end_of(host, &host.get(&who)?, &who, end)?);
            }
        }
        // the latest: the older ones are mostly settled
        let old = items.len().saturating_sub(MOST_FOUND);
        add(items.split_off(old), "iban");
    }
    if let Some((v, currency)) = &amount {
        for spelling in spellings(*v) {
            for status in ["open", "partial"] {
                let mut q = json!({ "openAmount": { "amount": spelling, "currency": currency }, "status": status });
                // items made before there were payables have no direction
                if payable {
                    q["direction"] = json!("payable");
                }
                add(
                    ids_of(&host.query(OPEN_ITEM, &json!({ "equals": q }))?),
                    "amount",
                );
            }
        }
    }

    let mut out = vec![];
    for (item, by) in found {
        let Ok(view) = host.get(&item) else {
            continue;
        };
        let Some(i) = part(&view, OPEN_ITEM) else {
            continue;
        };
        if i.get("status") == Some(&json!("cleared")) || is_payable(i) != payable {
            continue;
        }
        let score: u8 = by
            .iter()
            .map(|b| match *b {
                "documentNumber" => 4,
                "iban" => 2,
                _ => 1,
            })
            .sum();
        let due = i.get("dueDate").and_then(Value::as_str).unwrap_or_default();
        out.push((
            std::cmp::Reverse(score),
            due.to_string(),
            json!({ "item": item, "openAmount": i.get("openAmount"), "dueDate": i.get("dueDate"), "by": by }),
        ));
    }
    // the oldest first among equals, as a payment without a purpose settles the oldest debt
    out.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    more |= out.len() > limit;
    out.truncate(limit);
    Ok(json!({ "items": out.into_iter().map(|(_, _, v)| v).collect::<Vec<_>>(), "more": more }))
}
