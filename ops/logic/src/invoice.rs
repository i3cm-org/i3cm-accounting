//! Operation `invoiceData`: the data of an invoice for an open item, in the fixed invoice form of
//! the templates module (`invoice`, `seller`, `buyer`, `payment`, `lines`). It only reads, with the
//! caller's rights. Amounts are left for the template engine to compute; before answering, the
//! operation computes them the same way and refuses an invoice whose total differs from the item.
//! VAT booked up to a cent apart per rate (taken out of prices that include it) is sent as booked.

use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

use crate::money::{self, CENT, format_decimal, parse_money, parse_value, round_cents};
use crate::{
    ACCOUNT, COMPANY, DEBTOR, ENTRY, Host, ISSUER, LINE, OPEN_ITEM, PERSON, end_of, error,
    first_end, param, part,
};

/// Categories that carry no VAT and need a reason.
const EXEMPT: [&str; 4] = ["E", "AE", "G", "O"];

fn not_readable(what: &str, id: &str) -> String {
    error(
        "accounting.not_readable",
        404,
        &format!("the {what} of the invoice cannot be read"),
        "Ask someone who may read the open item, its entry, the accounts, the issuer and the debtor.",
        json!({ "part": what, "id": id }),
    )
}

fn unprocessable(id: &str, description: &str, hint: &str, params: Value) -> String {
    error(id, 422, description, hint, params)
}

fn too_large(entry: &str) -> String {
    unprocessable(
        "accounting.too_large",
        "the amounts of the invoice are too large",
        "Split the invoice.",
        json!({ "entry": entry }),
    )
}

fn total(net: i128, taxes: &[i128]) -> Option<i128> {
    taxes.iter().try_fold(net, |sum, t| sum.checked_add(*t))
}

/// The VAT as booked, for each of the rates: the sum of one account each, at most a cent from the
/// VAT `computed` for the rate. `None` if the accounts do not tell which rate they belong to.
fn booked_taxes(
    rates: &[i128],
    computed: &[i128],
    booked: &BTreeMap<String, i128>,
) -> Option<Vec<i128>> {
    let taxed = rates.iter().filter(|r| **r > 0).count();
    if taxed != booked.len() {
        return None;
    }
    let near = |tax: i128| {
        booked
            .iter()
            .filter(move |(_, b)| (**b - tax).abs() <= CENT)
            .collect::<Vec<_>>()
    };
    let mut out = vec![];
    let mut taken = vec![];
    for (rate, tax) in rates.iter().zip(computed) {
        if *rate == 0 {
            out.push(0);
            continue;
        }
        match near(*tax).as_slice() {
            [(account, one)] if *one % CENT == 0 && !taken.contains(account) => {
                taken.push(*account);
                out.push(**one);
            }
            _ => return None,
        }
    }
    Some(out)
}

/// The open item an ID names: the item itself, or the only open item of an entry.
fn item_of(host: &dyn Host, id: &str) -> Result<String, String> {
    let view = host.get(id).map_err(|_| not_readable("open item", id))?;
    if part(&view, OPEN_ITEM).is_some() {
        return Ok(id.to_string());
    }
    if part(&view, ENTRY).is_some() {
        let mut items = vec![];
        for line in end_of(host, &view, id, "lines")? {
            if let Ok(lview) = host.get(&line)
                && let Some(item) = first_end(&lview, "openItem")
            {
                items.push(item);
            }
        }
        if items.len() == 1 {
            return Ok(items.remove(0));
        }
        return Err(error(
            "accounting.not_an_item",
            404,
            "the entry does not have exactly one open item",
            "Pass the ID of the open item.",
            json!({ "id": id, "openItems": items }),
        ));
    }
    Err(error(
        "accounting.not_an_item",
        404,
        "the object is not an open item",
        "Pass the ID of an accounting:OpenItem.",
        json!({ "id": id }),
    ))
}

/// Copy the non-blank text attributes `keys` of `from` into `to`, renamed by `(from, to)`.
fn copy(to: &mut Map<String, Value>, from: &Map<String, Value>, keys: &[(&str, &str)]) {
    for (k, name) in keys {
        if let Some(v) = from
            .get(*k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            to.insert((*name).to_string(), json!(v));
        }
    }
}

fn text<'a>(m: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    m.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// The one issuer of the tenant.
fn issuer(host: &dyn Host) -> Result<Map<String, Value>, String> {
    let page = host.query(ISSUER, &json!({ "where": "name.exists()", "limit": 2 }))?;
    let ids: Vec<String> = page["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i["id"].as_str().map(String::from))
        .collect();
    match ids.as_slice() {
        [] => Err(unprocessable(
            "accounting.no_issuer",
            "there is no issuer of invoices",
            "Create the accounting:Issuer with the data of the seller.",
            json!({}),
        )),
        [id] => {
            let view = host.get(id).map_err(|_| not_readable("issuer", id))?;
            part(&view, ISSUER)
                .cloned()
                .ok_or_else(|| not_readable("issuer", id))
        }
        _ => Err(unprocessable(
            "accounting.issuer_ambiguous",
            "there is more than one issuer of invoices",
            "Keep exactly one accounting:Issuer.",
            json!({ "issuers": ids }),
        )),
    }
}

fn seller(i: &Map<String, Value>) -> Value {
    let mut s = Map::new();
    copy(
        &mut s,
        i,
        &[
            ("name", "name"),
            ("street", "street"),
            ("postcode", "postcode"),
            ("city", "city"),
            ("country", "country"),
            ("vatId", "vatId"),
            ("taxNumber", "taxNumber"),
            ("registration", "registration"),
            ("sellerId", "id"),
            ("email", "email"),
        ],
    );
    let mut contact = Map::new();
    copy(
        &mut contact,
        i,
        &[
            ("contactName", "name"),
            ("contactPhone", "phone"),
            ("contactEmail", "email"),
        ],
    );
    if !contact.is_empty() {
        s.insert("contact".into(), Value::Object(contact));
    }
    Value::Object(s)
}

fn buyer(host: &dyn Host, debtor: &str) -> Result<Value, String> {
    let view = host
        .get(debtor)
        .map_err(|_| not_readable("debtor", debtor))?;
    let d = part(&view, DEBTOR).ok_or_else(|| not_readable("debtor", debtor))?;
    let mut b = Map::new();
    let person = part(&view, PERSON).map(|p| {
        [text(p, "firstName"), text(p, "lastName")]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ")
    });
    let company = part(&view, COMPANY)
        .and_then(|c| text(c, "name"))
        .map(String::from);
    let name = text(d, "name")
        .map(String::from)
        .or(company)
        .or(person)
        .filter(|n| !n.is_empty())
        .ok_or_else(|| not_readable("name of the debtor", debtor))?;
    b.insert("name".into(), json!(name));
    copy(
        &mut b,
        d,
        &[
            ("street", "street"),
            ("postcode", "postcode"),
            ("city", "city"),
            ("country", "country"),
            ("vatId", "vatId"),
            ("number", "number"),
            ("email", "email"),
        ],
    );
    if let Some(contact) = text(d, "contactName") {
        b.insert("contact".into(), json!({ "name": contact }));
    }
    Ok(Value::Object(b))
}

/// One position of the invoice, from a credit line on a revenue account.
struct Position {
    value: i128,
    category: String,
    rate: i128,
    reason: Option<String>,
    name: String,
    account_name: String,
}

fn position(
    host: &dyn Host,
    line: &str,
    l: &Map<String, Value>,
    account: &str,
    entry_text: Option<&str>,
    currency: &str,
) -> Result<Option<Position>, String> {
    let aview = host
        .get(account)
        .map_err(|_| not_readable("account", account))?;
    let a = part(&aview, ACCOUNT).ok_or_else(|| not_readable("account", account))?;
    if a.get("kind").and_then(Value::as_str) != Some("revenue") {
        return Ok(None);
    }
    let (value, cur) = parse_money(l.get("amount").unwrap_or(&Value::Null)).map_err(|reason| {
        error(
            "accounting.bad_line",
            422,
            "a line has no valid amount",
            "Give every line an amount.",
            json!({ "line": line, "reason": reason }),
        )
    })?;
    if value <= 0 {
        return Err(error(
            "accounting.bad_line",
            422,
            "a revenue line is not positive; credit notes are not invoiced",
            "Invoice positive revenue; correct with a reversing entry.",
            json!({ "line": line }),
        ));
    }
    if value % 10i128.pow(money::SCALE - 6) != 0 {
        return Err(error(
            "accounting.bad_line",
            422,
            "a revenue line has more than 6 decimal places",
            "Invoice amounts with at most 6 decimal places.",
            json!({ "line": line }),
        ));
    }
    if cur != currency {
        return Err(unprocessable(
            "accounting.mixed_currencies",
            "the lines of the invoice are in another currency than the open item",
            "Invoice one currency per entry.",
            json!({ "line": line, "currency": cur, "expected": currency }),
        ));
    }
    let number = a.get("number").cloned().unwrap_or(Value::Null);
    let no_category = |what: &str| {
        unprocessable(
            "accounting.no_vat_category",
            &format!("the revenue account has no {what}"),
            "Set vatCategory and, for S, vatRate on the revenue account.",
            json!({ "account": account, "number": number }),
        )
    };
    // what the line says holds before what the account says
    let (own, of_account) = (text(l, "taxCategory"), text(a, "vatCategory"));
    let category = own
        .or(of_account)
        .ok_or_else(|| no_category("VAT category"))?
        .to_string();
    let rate = if own.is_some() {
        l.get("taxRate")
    } else {
        a.get("vatRate")
    };
    let rate = match rate.filter(|v| !v.is_null()) {
        Some(v) => parse_value(v).map_err(|_| no_category("valid VAT rate"))?,
        None if category == "S" => return Err(no_category("VAT rate")),
        None => 0,
    };
    if !crate::tax::fits(&category, rate) {
        return Err(unprocessable(
            "accounting.bad_vat_rate",
            "the VAT rate of the line or its revenue account does not fit the category",
            "Category S needs a rate above 0 and at most 100; Z, E, AE, G and O need rate 0.",
            json!({ "account": account, "number": number, "category": category }),
        ));
    }
    let account_name = text(a, "name").unwrap_or_default().to_string();
    Ok(Some(Position {
        value,
        // the account's reason is for the account's category only
        reason: text(l, "exemptionReason")
            .or_else(|| text(a, "exemptionReason").filter(|_| own.is_none() || own == of_account))
            .map(String::from),
        name: entry_text
            .map(String::from)
            .unwrap_or_else(|| account_name.clone()),
        account_name,
        category,
        rate,
    }))
}

/// Operation `invoiceData` (`{id}`: an open item, or an entry with exactly one open item).
pub fn invoice_data(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let Some(id) = param(params, "id") else {
        return Err(error(
            "accounting.missing_id",
            400,
            "the operation needs the open item's id",
            "Pass {\"id\": \"<open item>\"}.",
            json!({}),
        ));
    };
    let item = item_of(host, id)?;
    let iview = host
        .get(&item)
        .map_err(|_| not_readable("open item", &item))?;
    let it = part(&iview, OPEN_ITEM)
        .ok_or_else(|| not_readable("open item", &item))?
        .clone();
    if crate::items::is_payable(&it) {
        return Err(unprocessable(
            "accounting.not_a_receivable",
            "the open item is a payable; its invoice comes from the supplier",
            "Pass an open item of a customer.",
            json!({ "item": item }),
        ));
    }
    let (amount, currency) =
        parse_money(it.get("amount").unwrap_or(&Value::Null)).map_err(|reason| {
            error(
                "accounting.bad_line",
                422,
                "the open item has no valid amount",
                "Report this to the operator.",
                json!({ "item": item, "reason": reason }),
            )
        })?;
    let line = first_end(&iview, "line").ok_or_else(|| not_readable("line", &item))?;
    let lview = host.get(&line).map_err(|_| not_readable("line", &line))?;
    let entry = first_end(&lview, "entry").ok_or_else(|| not_readable("entry", &line))?;
    let eview = host
        .get(&entry)
        .map_err(|_| not_readable("entry", &entry))?;
    let e = part(&eview, ENTRY)
        .ok_or_else(|| not_readable("entry", &entry))?
        .clone();
    let number = text(&e, "documentNumber").ok_or_else(|| {
        unprocessable(
            "accounting.no_document_number",
            "the entry has no document number",
            "Give the entry a document number; it becomes the invoice number.",
            json!({ "entry": entry }),
        )
    })?;
    if number.contains('\n') {
        return Err(unprocessable(
            "accounting.no_document_number",
            "the document number spans several lines",
            "Use a document number on one line.",
            json!({ "entry": entry }),
        ));
    }
    let debtor = first_end(&iview, "debtor")
        .or_else(|| first_end(&eview, "debtor"))
        .ok_or_else(|| {
            unprocessable(
                "accounting.no_debtor",
                "the open item has no debtor",
                "Link the entry to the debtor (accounting:Debtor) before it is finalized.",
                json!({ "item": item }),
            )
        })?;
    let iss = issuer(host)?;

    let entry_text = text(&e, "text");
    let mut positions = vec![];
    // credit lines on other accounts, summed per account: the VAT as booked
    let mut booked: BTreeMap<String, i128> = BTreeMap::new();
    for l in end_of(host, &eview, &entry, "lines")? {
        let v = host.get(&l).map_err(|_| not_readable("line", &l))?;
        let Some(lp) = part(&v, LINE) else { continue };
        if lp.get("side").and_then(Value::as_str) != Some("credit") {
            continue;
        }
        let Some(account) = first_end(&v, "account") else {
            continue;
        };
        if let Some(p) = position(host, &l, lp, &account, entry_text, &currency)? {
            positions.push(p);
        } else if let Ok((v, cur)) = parse_money(lp.get("amount").unwrap_or(&Value::Null))
            && cur == currency
        {
            let sum = booked.entry(account).or_default();
            *sum = sum.checked_add(v).ok_or_else(|| too_large(&entry))?;
        }
    }
    if positions.is_empty() {
        return Err(unprocessable(
            "accounting.no_lines",
            "the entry has no credit line on a revenue account",
            "Book the revenue on accounts of the kind revenue.",
            json!({ "entry": entry }),
        ));
    }
    if positions.iter().any(|p| p.category == "O") && positions.iter().any(|p| p.category != "O") {
        return Err(unprocessable(
            "accounting.mixed_categories",
            "revenue not subject to VAT (O) cannot be invoiced together with other VAT categories",
            "Book revenue of category O in an entry of its own.",
            json!({ "entry": entry }),
        ));
    }

    // what the template engine will compute: line totals in cents, VAT per category and rate
    let mut groups: BTreeMap<(String, i128), i128> = BTreeMap::new();
    let mut reasons: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for p in &positions {
        let g = groups.entry((p.category.clone(), p.rate)).or_insert(0);
        *g = g
            .checked_add(round_cents(p.value))
            .ok_or_else(|| too_large(&entry))?;
        if EXEMPT.contains(&p.category.as_str()) {
            let r = reasons.entry(p.category.clone()).or_default();
            match &p.reason {
                Some(reason) if !r.contains(reason) => r.push(reason.clone()),
                Some(_) => {}
                None => {
                    return Err(unprocessable(
                        "accounting.no_exemption_reason",
                        "revenue without VAT has no reason for it",
                        "Set exemptionReason on the revenue account, or on the line if the line gives the category.",
                        json!({ "category": p.category }),
                    ));
                }
            }
        }
    }
    let mut taxes = vec![];
    let mut net = 0i128;
    for ((_, rate), base) in &groups {
        taxes.push(money::vat(*base, *rate).ok_or_else(|| too_large(&entry))?);
        net = net.checked_add(*base).ok_or_else(|| too_large(&entry))?;
    }
    let computed = total(net, &taxes).ok_or_else(|| too_large(&entry))?;
    let mut totals = None;
    if computed != amount {
        let rates: Vec<i128> = groups.keys().map(|(_, rate)| *rate).collect();
        let as_booked = booked_taxes(&rates, &taxes, &booked)
            .filter(|t| total(net, t) == Some(amount))
            .ok_or_else(|| {
                unprocessable(
                    "accounting.invoice_mismatch",
                    "net amounts and VAT of the revenue lines do not add up to the open item",
                    "Book the VAT so that net plus VAT equals the receivable, with the VAT of each rate on an account of its own and at most a cent from the VAT computed on the net of that rate.",
                    json!({ "item": item, "amount": format_decimal(amount), "computed": format_decimal(computed) }),
                )
            })?;
        let list: Vec<Value> = groups
            .iter()
            .zip(&as_booked)
            .map(|(((category, rate), base), tax)| {
                json!({ "category": category, "rate": format_decimal(*rate), "base": format_decimal(*base), "amount": format_decimal(*tax) })
            })
            .collect();
        totals = Some(json!({ "taxes": list }));
    }

    let buyer = buyer(host, &debtor)?;
    check_parties(&iss, &buyer, &groups)?;
    check_identifiers(&[("invoice.number", Some(number))])?;

    let mut invoice = json!({ "number": number, "date": e.get("documentDate"), "currency": currency, "type": "380", "dueDate": it.get("dueDate") });
    if let Some(terms) = text(&iss, "paymentTerms") {
        invoice["paymentTerms"] = json!(terms);
    }
    if let (Some(start), Some(end)) = (text(&e, "serviceStart"), text(&e, "serviceEnd")) {
        invoice["period"] = json!({ "start": start, "end": end });
    }
    if !reasons.is_empty() {
        invoice["exemptionReasons"] = Value::Object(
            reasons
                .into_iter()
                .map(|(c, r)| (c, json!(r.join("; "))))
                .collect(),
        );
    }
    let lines: Vec<Value> = positions
        .iter()
        .enumerate()
        .map(|(i, p)| {
            json!({ "id": (i + 1).to_string(), "name": p.name, "description": p.account_name, "quantity": "1", "unit": "C62",
                    "unitPrice": format_decimal(p.value), "vatCategory": p.category, "vatRate": format_decimal(p.rate) })
        })
        .collect();
    let mut out = json!({
        "invoice": invoice,
        "seller": seller(&iss),
        "buyer": buyer,
        "lines": lines,
        "accounting": { "openItem": item, "openAmount": it.get("openAmount"), "status": it.get("status"),
                        "reversed": it.get("reversed").and_then(Value::as_bool).unwrap_or(false) },
    });
    if let Some(totals) = totals {
        out["totals"] = totals;
    }
    if let Some(iban) = text(&iss, "iban") {
        let mut payment = json!({ "means": "58", "iban": iban });
        for (k, name) in [("bic", "bic"), ("accountName", "accountName")] {
            if let Some(v) = text(&iss, k) {
                payment[name] = json!(v);
            }
        }
        out["payment"] = payment;
    }
    Ok(out)
}

/// The rules of EN 16931 on the parties that the data decide, checked before a job is made.
fn check_parties(
    iss: &Map<String, Value>,
    buyer: &Value,
    groups: &BTreeMap<(String, i128), i128>,
) -> Result<(), String> {
    let has = |k: &str| text(iss, k).is_some();
    let incomplete = |rule: &str, what: &str| {
        unprocessable(
            "accounting.issuer_incomplete",
            &format!("the issuer lacks what the invoice needs ({rule}): {what}"),
            "Complete the accounting:Issuer.",
            json!({ "rule": rule }),
        )
    };
    let categories: Vec<&str> = groups.keys().map(|(c, _)| c.as_str()).collect();
    if categories.iter().any(|c| ["S", "Z", "E"].contains(c)) && !has("vatId") && !has("taxNumber")
    {
        return Err(incomplete(
            "BR-S-02, BR-Z-02, BR-E-02",
            "a VAT identifier or a tax number",
        ));
    }
    if categories.contains(&"AE") {
        if !has("vatId") && !has("taxNumber") {
            return Err(incomplete("BR-AE-02", "a VAT identifier or a tax number"));
        }
        if buyer["vatId"].as_str().is_none_or(|v| v.trim().is_empty()) {
            return Err(unprocessable(
                "accounting.debtor_incomplete",
                "reverse charge (AE) needs the buyer's VAT identifier (BR-AE-02)",
                "Set vatId on the debtor.",
                json!({ "rule": "BR-AE-02" }),
            ));
        }
    }
    if categories.contains(&"G") && !has("vatId") {
        return Err(incomplete("BR-G-02", "a VAT identifier"));
    }
    // with O the VAT identifier does not count
    let vat_counts = !categories.contains(&"O");
    if !has("sellerId") && !has("registration") && !(vat_counts && has("vatId")) {
        return Err(incomplete(
            "BR-CO-26",
            "a seller identifier, a registration or a VAT identifier",
        ));
    }
    let ids = [
        "vatId",
        "taxNumber",
        "registration",
        "sellerId",
        "bic",
        "accountName",
    ]
    .map(|k| (k, text(iss, k)));
    check_identifiers(&ids)?;
    check_identifiers(&[
        ("buyer.number", buyer["number"].as_str()),
        ("buyer.vatId", buyer["vatId"].as_str()),
    ])
}

/// Identifiers are written on one line and are at most 200 characters long.
fn check_identifiers(ids: &[(&str, Option<&str>)]) -> Result<(), String> {
    for (name, v) in ids {
        if let Some(v) = v
            && (v.contains(['\n', '\r']) || v.chars().count() > 200)
        {
            return Err(unprocessable(
                "accounting.bad_identifier",
                "an identifier of the invoice spans several lines or is longer than 200 characters",
                "Keep identifiers such as numbers, registrations and the BIC on one line.",
                json!({ "field": name }),
            ));
        }
    }
    Ok(())
}
