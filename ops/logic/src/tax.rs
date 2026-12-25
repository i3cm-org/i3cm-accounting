//! Tax rates: which rate and VAT category a tax class has from a day on. The rows are kept by the head
//! of accounting. A row changes only before its first day; a wrong one is replaced by a new row.

use serde_json::{Map, Value, json};

use crate::items::hook_only;
use crate::money::{SCALE, format_decimal, parse_value};
use crate::rooms::all_of;
use crate::{Host, TAX_RATE, changed, error, first_end, param, part};

fn text<'a>(m: &'a Map<String, Value>, key: &str) -> &'a str {
    m.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// EN 16931: a standard rate is above 0 (and at most 100), every other category has rate 0.
pub(crate) fn fits(category: &str, rate: i128) -> bool {
    (category == "S") == (rate > 0) && (0..=100 * 10i128.pow(SCALE)).contains(&rate)
}

/// Why the category and rate of a journal line do not fit; `None` if they do or the line has neither.
pub(crate) fn line_fault(l: &Map<String, Value>) -> Option<&'static str> {
    let rate = l.get("taxRate").filter(|v| !v.is_null());
    let category = text(l, "taxCategory");
    if category.is_empty() {
        return rate.map(|_| "taxRate without taxCategory");
    }
    let rate = match rate {
        None if category == "S" => return Some("taxCategory S without taxRate"),
        None => 0,
        Some(v) => match parse_value(v) {
            Ok(v) => v,
            Err(_) => return Some("taxRate is not a number"),
        },
    };
    (!fits(category, rate))
        .then_some("category S needs a taxRate above 0 and at most 100, the others 0")
}

/// Tax class and reason of a row.
fn kind(r: &Map<String, Value>) -> (&str, &str) {
    (text(r, "taxClass"), text(r, "reason"))
}

fn check_kind(class: &str, reason: &str) -> Result<(), String> {
    match (class, reason) {
        ("standard" | "reduced", "") | ("none", "exempt" | "outside") => Ok(()),
        _ => Err(error(
            "accounting.bad_tax_class",
            422,
            "the reason does not fit the tax class",
            "The classes are standard, reduced and none; none needs the reason exempt or outside, the others take none.",
            json!({ "taxClass": class, "reason": reason }),
        )),
    }
}

/// A row: its id and its attributes.
type Row = (String, Map<String, Value>);

/// The rows of a class and reason that no other row replaces, with their views.
fn rows(host: &dyn Host, of: (&str, &str)) -> Result<Vec<Row>, String> {
    let mut out = vec![];
    for id in all_of(host, TAX_RATE)? {
        let view = host.get(&id)?;
        if let Some(r) = part(&view, TAX_RATE)
            && kind(r) == of
            && first_end(&view, "replacedBy").is_none()
        {
            out.push((id, r.clone()));
        }
    }
    Ok(out)
}

fn in_force(id: &str, valid_from: &str) -> String {
    error(
        "accounting.tax_rate_in_force",
        409,
        "the tax rate, or the one it replaced, is in force and stays as it is",
        "Create a new tax rate that names this one in `replaces` and says why in `correction`.",
        json!({ "id": id, "validFrom": valid_from }),
    )
}

/// Hook `before` on `update` and `delete` of a tax rate and on unlinking `replaces`: from its first day
/// on a row stays as it is, and so does a row that replaced one in force, from the start: otherwise
/// the replaced one could be switched off and on again.
pub fn guard_tax_rate(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "guardTaxRate")?;
    let Some(id) = param(params, "id") else {
        return Ok(json!({}));
    };
    let ledger = host.ledger()?;
    let mut view = ledger.get(id)?;
    let today = host.today()?;
    // bounded, in case rows to come replace each other in a circle
    for _ in 0..100 {
        let from = part(&view, TAX_RATE).map_or("", |r| text(r, "validFrom"));
        if !from.is_empty() && from <= today.as_str() {
            // the reason only for a caller who can read the row
            host.get(id)?;
            return Err(in_force(id, from));
        }
        match first_end(&view, "replaces") {
            Some(old) => view = ledger.get(&old)?,
            None => break,
        }
    }
    if param(params, "on") == Some("delete") {
        check_comes_back(ledger.as_ref(), id)?;
    }
    Ok(json!({}))
}

/// Deleting a row lets the one it replaced count again: not beside another of the same day.
fn check_comes_back(ledger: &dyn Host, id: &str) -> Result<(), String> {
    let Some(old) = first_end(&ledger.get(id)?, "replaces") else {
        return Ok(());
    };
    let view = ledger.get(&old)?;
    let Some(r) = part(&view, TAX_RATE) else {
        return Ok(());
    };
    match other_of_day(ledger, &old, r)?.filter(|other| other != id) {
        Some(other) => Err(exists(&old, &other, text(r, "validFrom"))),
        None => Ok(()),
    }
}

/// Another row that counts for the class, reason and first day of `r`.
fn other_of_day(
    ledger: &dyn Host,
    id: &str,
    r: &Map<String, Value>,
) -> Result<Option<String>, String> {
    let rows = rows(ledger, kind(r))?;
    Ok(rows
        .into_iter()
        .find(|(o, other)| o != id && text(other, "validFrom") == text(r, "validFrom"))
        .map(|(o, _)| o))
}

fn exists(id: &str, other: &str, from: &str) -> String {
    error(
        "accounting.tax_rate_exists",
        409,
        "there is already a tax rate for this class, reason and day",
        "Change the other one, or replace it by naming it in `replaces`.",
        json!({ "id": id, "other": other, "validFrom": from }),
    )
}

/// Transaction hook on tax rates, on the end state: class, reason, category and rate fit, at most one
/// row per class, reason and day counts, and a row that replaces another says why.
pub fn check_tax_rate(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "checkTaxRate")?;
    let ledger = host.ledger()?;
    let ledger = ledger.as_ref();
    let today = host.today()?;
    let touched: Vec<&str> = changed(params).map(|(id, _)| id).collect();
    for (id, kinds) in changed(params) {
        let view = ledger.get(id)?;
        let Some(r) = part(&view, TAX_RATE) else {
            continue;
        };
        let (class, reason) = kind(r);
        check_kind(class, reason)?;
        let category = text(r, "category");
        let rate = r.get("rate").and_then(|v| parse_value(v).ok());
        let categories: &[&str] = match reason {
            "exempt" => &["E", "G"],
            "outside" => &["O"],
            _ => &["S", "Z"],
        };
        if !categories.contains(&category) || !rate.is_some_and(|r| fits(category, r)) {
            return Err(error(
                "accounting.bad_tax_rate",
                422,
                "category and rate do not fit the tax class",
                "standard and reduced take S with a rate above 0 and at most 100, or Z; exempt takes E or G, outside takes O; all but S have rate 0.",
                json!({ "id": id, "category": category, "categories": categories }),
            ));
        }
        let from = text(r, "validFrom");
        if first_end(&view, "replaces").is_some() {
            if text(r, "correction").trim().is_empty() {
                return Err(error(
                    "accounting.no_correction",
                    422,
                    "a tax rate that replaces another must say why",
                    "Give the reason in `correction`.",
                    json!({ "id": id }),
                ));
            }
            // linked later: a row in force takes no `replaces`; being replaced in this order is fine
            let replaced_now =
                first_end(&view, "replacedBy").is_some_and(|by| touched.contains(&by.as_str()));
            if kinds.contains(&"link")
                && !kinds.contains(&"create")
                && !replaced_now
                && from <= today.as_str()
            {
                return Err(in_force(id, from));
            }
        }
        if first_end(&view, "replacedBy").is_none()
            && let Some(other) = other_of_day(ledger, id, r)?
        {
            return Err(exists(id, &other, from));
        }
    }
    Ok(json!({}))
}

/// Operation `taxRate` (`{taxClass, reason?, date}`): the rate and VAT category in force on the day of
/// the supply, read with the caller's rights.
pub fn tax_rate(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let need = |key: &str| {
        param(params, key).ok_or_else(|| {
            error(
                "accounting.missing_param",
                400,
                "the operation needs `taxClass` and `date`",
                "Pass {\"taxClass\", \"reason\"?, \"date\"}; `date` is the day of the supply, or the last day of its period.",
                json!({ "param": key }),
            )
        })
    };
    let (class, date) = (need("taxClass")?, need("date")?);
    if !crate::payments::is_day(date) {
        return Err(crate::payments::bad_date(date));
    }
    let reason = param(params, "reason").unwrap_or_default();
    check_kind(class, reason)?;
    let mut rows = rows(host, (class, reason))?;
    rows.retain(|(_, r)| text(r, "validFrom") <= date);
    let last = rows
        .iter()
        .map(|(_, r)| text(r, "validFrom").to_string())
        .max()
        .unwrap_or_default();
    rows.retain(|(_, r)| text(r, "validFrom") == last);
    let what = json!({ "taxClass": class, "reason": param(params, "reason"), "date": date });
    match rows.as_slice() {
        [(id, r)] => Ok(
            json!({ "id": id, "taxClass": class, "reason": param(params, "reason"),
            "category": text(r, "category"), "validFrom": last,
            "rate": format_decimal(r.get("rate").and_then(|v| parse_value(v).ok()).unwrap_or(0)) }),
        ),
        [] => Err(error(
            "accounting.no_tax_rate",
            404,
            "no tax rate is in force for this class on this day",
            "The head of accounting enters the tax rates.",
            what,
        )),
        // two orders at the same moment
        _ => Err(error(
            "accounting.tax_rate_ambiguous",
            409,
            "two tax rates start on the same day",
            "The head of accounting deletes one of them before that day, or replaces one with a tax rate that starts the day after.",
            what,
        )),
    }
}
