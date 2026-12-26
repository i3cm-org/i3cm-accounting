//! Which open items a payment may be meant for: by the document number in its text, the bank account it
//! comes from or goes to, and its amount. Only suggests; whoever books decides.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::items::is_payable;
use crate::money::{format_decimal, parse_money};
use crate::rooms::ids_of;
use crate::{CREDITOR, DEBTOR, ENTRY, Host, OPEN_ITEM, end_of, error, first_end, param, part};

/// How many texts are looked up as document numbers: each is a query.
const MOST_NUMBERS: usize = 60;
/// How many objects the kernel answers to `equals`: with as many there may be more.
const MOST_FOUND: usize = 200;
/// How many entries and lines are read for the document numbers, and how many open items for the answer: the
/// kernel gives an order 10 seconds.
const MOST_READ: usize = 300;

/// The texts a document number may stand for: words with a digit, and up to three words in a row, as banks
/// break lines anywhere; also in capitals, single words first. A short number alone, a day or the number
/// of a statement, stands for too much.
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
                let short = joined.len() < 4 && joined.chars().all(|c| c.is_ascii_digit());
                if short || !joined.chars().any(|c| c.is_ascii_digit()) {
                    continue;
                }
                for number in [joined.to_uppercase(), joined] {
                    if !out.contains(&number) {
                        out.push(number);
                    }
                }
            }
        }
    }
    out
}

/// The spellings of an amount: an item made before 0.13.0 keeps that of its line until something is cleared.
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

/// The open items of the entries whose document number stands in the text, and whether all were looked at.
/// Each with how many entries have its number. Read as `ledger`: a module's account reads the open items, but only its own entries.
fn by_number(sys: &dyn Host, text: &str) -> Result<(Vec<(String, usize)>, bool), String> {
    let numbers = numbers(text);
    let mut all = numbers.len() <= MOST_NUMBERS;
    let mut hits = vec![];
    for number in numbers.iter().take(MOST_NUMBERS) {
        let entries =
            ids_of(&sys.query(ENTRY, &json!({ "equals": { "documentNumber": number } }))?);
        all &= entries.len() < MOST_FOUND;
        hits.push(entries);
    }
    // the rarest number says the most: a year or a statement's number may stand at hundreds of entries
    hits.sort_by_key(Vec::len);
    let (mut items, mut seen, mut read) = (vec![], BTreeSet::new(), 0);
    for entries in hits {
        let common = entries.len();
        for entry in entries {
            if !seen.insert(entry.clone()) {
                continue;
            }
            if read >= MOST_READ {
                return Ok((items, false));
            }
            read += 1;
            for line in end_of(sys, &sys.get(&entry)?, &entry, "lines")? {
                if read >= MOST_READ {
                    return Ok((items, false));
                }
                read += 1;
                items.extend(first_end(&sys.get(&line)?, "openItem").map(|i| (i, common)));
            }
        }
    }
    Ok((items, all))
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
    for key in ["text", "iban"] {
        if !params[key].is_null() && !params[key].is_string() {
            return Err(bad(&format!("`{key}` is not a text")));
        }
    }
    let payable = match &params["direction"] {
        Value::Null => false,
        Value::String(d) if d == "receivable" => false,
        Value::String(d) if d == "payable" => true,
        _ => return Err(bad("`direction` is `receivable` or `payable`")),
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
    let limit = match &params["limit"] {
        Value::Null => 20,
        l => match l.as_u64() {
            Some(l) if l > 0 => l.min(100) as usize,
            _ => return Err(bad("`limit` is not a positive whole number")),
        },
    };

    // nothing is looked up for who reads no open item
    if ids_of(&host.query(OPEN_ITEM, &json!({ "limit": 1 }))?).is_empty() {
        return Ok(json!({ "items": [], "more": false }));
    }

    let mut found: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    // how many entries share the number an item was found by
    let mut common: BTreeMap<String, usize> = BTreeMap::new();
    let mut more = false;
    let mut add = |items: Vec<String>, why: &'static str| {
        for item in items {
            let whys = found.entry(item).or_default();
            if !whys.contains(&why) {
                whys.push(why);
            }
        }
    };
    if let Some(text) = text {
        let (items, all) = by_number(host.ledger()?.as_ref(), text)?;
        more |= !all;
        // the rarest number comes first and counts
        for (item, n) in &items {
            common.entry(item.clone()).or_insert(*n);
        }
        add(
            items.into_iter().map(|(i, _)| i).collect(),
            "documentNumber",
        );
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
        // the latest, in the order they were made: the older ones are mostly settled
        let old = items.len().saturating_sub(MOST_FOUND);
        more |= old > 0;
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
                let hits = ids_of(&host.query(OPEN_ITEM, &json!({ "equals": q }))?);
                more |= hits.len() >= MOST_FOUND;
                add(hits, "amount");
            }
        }
    }

    // the likeliest are read first, in case not all can be
    let mut ranked: Vec<(u8, usize, String, Vec<&str>)> = found
        .into_iter()
        .map(|(item, by)| {
            let weight = |b: &&str| match *b {
                "documentNumber" => 4,
                "iban" => 2,
                _ => 1,
            };
            let common = common.get(&item).copied().unwrap_or(0);
            (by.iter().map(weight).sum(), common, item, by)
        })
        .collect();
    ranked.sort_by_key(|r| (std::cmp::Reverse(r.0), r.1));
    more |= ranked.len() > MOST_READ;
    let mut out = vec![];
    for (score, common, item, by) in ranked.into_iter().take(MOST_READ) {
        let Ok(view) = host.get(&item) else {
            continue;
        };
        let Some(i) = part(&view, OPEN_ITEM) else {
            continue;
        };
        if i.get("status") == Some(&json!("cleared")) || is_payable(i) != payable {
            continue;
        }
        let due = i.get("dueDate").and_then(Value::as_str).unwrap_or_default();
        out.push((
            (std::cmp::Reverse(score), common),
            due.to_string(),
            json!({ "item": item, "openAmount": i.get("openAmount"), "dueDate": i.get("dueDate"), "by": by }),
        ));
    }
    // a rare number before a common one, then the oldest first, as a payment without a purpose settles the oldest debt
    out.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    more |= out.len() > limit;
    out.truncate(limit);
    Ok(json!({ "items": out.into_iter().map(|(_, _, v)| v).collect::<Vec<_>>(), "more": more }))
}
