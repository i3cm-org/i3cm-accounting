use super::items::with_item;
use super::*;
use crate::invoice::invoice_data;

fn obj(t: &str, attrs: Value, refs: Value) -> Value {
    json!({ "room": "room-acc", "parts": [{ "type": t, "attributes": attrs }], "references": refs, "_version": 1 })
}

/// The invoice of `with_item` with an issuer and a debtor.
fn billed() -> Fake {
    let mut f = with_item(&[], "119.00", "open");
    f.objects.insert("iss".into(), obj(ISSUER, json!({ "name": "Agathe e.V.", "street": "Main St 1", "postcode": "12345", "city": "Springfield", "country": "DE",
        "taxNumber": "12/345/67890", "registration": "VR 1234", "iban": "DE52 0000 0000 0012 3456 78", "bic": "EXMPDEXX", "paymentTerms": "Within 14 days",
        "contactName": "Treasurer" }), json!({})));
    f.objects.insert("p".into(), json!({ "room": "room-members", "parts": [
        { "type": PERSON, "attributes": { "firstName": "Erika", "lastName": "Example" } },
        { "type": DEBTOR, "attributes": { "number": "M-001", "street": "Side St 2", "postcode": "12345", "city": "Springfield", "country": "DE" } } ],
        "references": {}, "_version": 1 }));
    f
}

fn attrs<'a>(f: &'a mut Fake, id: &str) -> &'a mut serde_json::Map<String, Value> {
    f.objects.get_mut(id).unwrap()["parts"][0]["attributes"]
        .as_object_mut()
        .unwrap()
}

#[test]
fn invoice_in_the_fixed_form() {
    let f = billed();
    let d = invoice_data(&f, &json!({ "id": "oi" })).unwrap();
    assert_eq!(d["invoice"]["number"], "R-1");
    assert_eq!(d["invoice"]["date"], "2026-11-29");
    assert_eq!(d["invoice"]["dueDate"], "2026-12-13");
    assert_eq!(d["invoice"]["currency"], "EUR");
    assert_eq!(d["invoice"]["type"], "380");
    assert_eq!(d["invoice"]["paymentTerms"], "Within 14 days");
    assert!(
        d["invoice"].get("note").is_none(),
        "the booking text is the line's name"
    );
    assert!(d["invoice"].get("period").is_none());
    assert!(d["invoice"].get("exemptionReasons").is_none());
    assert_eq!(d["seller"]["name"], "Agathe e.V.");
    assert_eq!(d["seller"]["registration"], "VR 1234");
    assert_eq!(d["seller"]["contact"]["name"], "Treasurer");
    assert_eq!(d["buyer"]["name"], "Erika Example");
    assert_eq!(d["buyer"]["number"], "M-001");
    assert_eq!(d["buyer"]["country"], "DE");
    assert_eq!(d["payment"]["means"], "58");
    assert_eq!(d["payment"]["bic"], "EXMPDEXX");
    let lines = d["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 1, "only credit lines on revenue accounts");
    assert_eq!(lines[0]["unitPrice"], "100.00");
    assert_eq!(lines[0]["quantity"], "1");
    assert_eq!(lines[0]["unit"], "C62");
    assert_eq!(lines[0]["vatCategory"], "S");
    assert_eq!(lines[0]["vatRate"], "19.00");
    assert_eq!(lines[0]["name"], "Workshop");
    assert_eq!(lines[0]["description"], "Revenue 19 %");
    assert!(d.get("totals").is_none() && lines[0].get("total").is_none());
    assert_eq!(d["accounting"]["openItem"], "oi");
    assert_eq!(d["accounting"]["status"], "open");
}

#[test]
fn a_company_as_debtor() {
    let mut f = billed();
    let company = |debtor: Value| {
        json!({ "room": "room-root", "parts": [
            { "type": COMPANY, "attributes": { "name": "Example Ltd" } },
            { "type": DEBTOR, "attributes": debtor } ], "references": {}, "_version": 1 })
    };
    f.objects.insert(
        "p".into(),
        company(json!({ "number": "C-7", "country": "DE", "contactName": " Erika Example " })),
    );
    let d = invoice_data(&f, &json!({ "id": "oi" })).unwrap();
    assert_eq!(d["buyer"]["name"], "Example Ltd");
    assert_eq!(d["buyer"]["number"], "C-7");
    assert_eq!(d["buyer"]["contact"], json!({ "name": "Erika Example" }));
    // both a person and a company: the company's name
    f.objects.get_mut("p").unwrap()["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": PERSON, "attributes": { "lastName": "Example" } }));
    let d = invoice_data(&f, &json!({ "id": "oi" })).unwrap();
    assert_eq!(d["buyer"]["name"], "Example Ltd");
    // the name on the debtor wins, and a blank contact is none
    f.objects.insert(
        "p".into(),
        company(json!({ "name": "Example Ltd, Branch", "country": "DE", "contactName": " " })),
    );
    let d = invoice_data(&f, &json!({ "id": "oi" })).unwrap();
    assert_eq!(d["buyer"]["name"], "Example Ltd, Branch");
    assert!(d["buyer"].get("contact").is_none());
}

#[test]
fn an_entry_with_one_item_stands_for_it() {
    let f = billed();
    assert_eq!(
        invoice_data(&f, &json!({ "id": "inv" })).unwrap()["accounting"]["openItem"],
        "oi"
    );
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "pay" })).unwrap_err()),
        "accounting.not_an_item"
    );
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "rev" })).unwrap_err()),
        "accounting.not_an_item"
    );
    assert_eq!(
        error_id(&invoice_data(&f, &json!({})).unwrap_err()),
        "accounting.missing_id"
    );
}

#[test]
fn period_and_seller_id_when_given_no_payment_without_iban() {
    let mut f = billed();
    attrs(&mut f, "inv").insert("serviceStart".into(), json!("2026-01-01"));
    attrs(&mut f, "inv").insert("serviceEnd".into(), json!("2026-12-31"));
    attrs(&mut f, "iss").insert("sellerId".into(), json!("4000001000005"));
    attrs(&mut f, "iss").remove("iban");
    let d = invoice_data(&f, &json!({ "id": "oi" })).unwrap();
    assert_eq!(
        d["invoice"]["period"],
        json!({ "start": "2026-01-01", "end": "2026-12-31" })
    );
    assert_eq!(d["seller"]["id"], "4000001000005");
    assert!(d.get("payment").is_none());
}

#[test]
fn two_rates_round_per_rate_on_the_summed_base() {
    // 1216.00 at 19 % gives 231.04; 10.00 at 7 % gives 0.70
    let mut f = billed();
    f.objects.insert("rev7".into(), obj(ACCOUNT, json!({ "number": "8300", "name": "Revenue 7 %", "kind": "revenue", "vatCategory": "S", "vatRate": "7" }), json!({})));
    attrs(&mut f, "i2").insert(
        "amount".into(),
        json!({ "amount": "1216.00", "currency": "EUR" }),
    );
    f.objects.insert(
        "i4".into(),
        obj(
            LINE,
            json!({ "side": "credit", "amount": { "amount": "10.00", "currency": "EUR" } }),
            json!({ "entry": ["inv"], "account": ["rev7"] }),
        ),
    );
    f.objects.get_mut("inv").unwrap()["references"]["lines"] = json!(["i1", "i2", "i3", "i4"]);
    attrs(&mut f, "oi").insert(
        "amount".into(),
        json!({ "amount": "1457.74", "currency": "EUR" }),
    );
    let d = invoice_data(&f, &json!({ "id": "oi" })).unwrap();
    assert_eq!(d["lines"].as_array().unwrap().len(), 2);
    attrs(&mut f, "oi").insert(
        "amount".into(),
        json!({ "amount": "1457.75", "currency": "EUR" }),
    );
    let e = invoice_data(&f, &json!({ "id": "oi" })).unwrap_err();
    assert_eq!(error_id(&e), "accounting.invoice_mismatch");
    assert!(e.contains("1457.74"), "{e}");
}

#[test]
fn exempt_revenue_needs_its_reason_and_o_stays_alone() {
    let mut f = billed();
    attrs(&mut f, "rev").insert("vatCategory".into(), json!("O"));
    attrs(&mut f, "rev").remove("vatRate");
    attrs(&mut f, "oi").insert(
        "amount".into(),
        json!({ "amount": "100.00", "currency": "EUR" }),
    );
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.no_exemption_reason"
    );
    attrs(&mut f, "rev").insert(
        "exemptionReason".into(),
        json!("Membership fee, not subject to VAT"),
    );
    let d = invoice_data(&f, &json!({ "id": "oi" })).unwrap();
    assert_eq!(
        d["invoice"]["exemptionReasons"]["O"],
        "Membership fee, not subject to VAT"
    );
    assert_eq!(d["lines"][0]["vatRate"], "0.00");

    f.objects.insert("rev19".into(), obj(ACCOUNT, json!({ "number": "8400", "name": "Revenue", "kind": "revenue", "vatCategory": "S", "vatRate": "19" }), json!({})));
    f.objects.insert(
        "i4".into(),
        obj(
            LINE,
            json!({ "side": "credit", "amount": { "amount": "1.00", "currency": "EUR" } }),
            json!({ "entry": ["inv"], "account": ["rev19"] }),
        ),
    );
    f.objects.get_mut("inv").unwrap()["references"]["lines"] = json!(["i1", "i2", "i3", "i4"]);
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.mixed_categories"
    );
}

#[test]
fn missing_parts_are_errors_not_empty_fields() {
    let mut f = billed();
    attrs(&mut f, "rev").remove("vatCategory");
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.no_vat_category"
    );

    let mut f = billed();
    attrs(&mut f, "rev").remove("vatRate");
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.no_vat_category"
    );

    let mut f = billed();
    f.objects.remove("iss");
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.no_issuer"
    );

    let mut f = billed();
    f.objects.insert(
        "iss2".into(),
        obj(
            ISSUER,
            json!({ "name": "Other", "country": "DE" }),
            json!({}),
        ),
    );
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.issuer_ambiguous"
    );

    let mut f = billed();
    f.objects.get_mut("oi").unwrap()["references"]["debtor"] = json!([]);
    f.objects.get_mut("inv").unwrap()["references"]["debtor"] = json!([]);
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.no_debtor"
    );

    let mut f = billed();
    f.hidden.push("p".into());
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.not_readable"
    );

    let mut f = billed();
    f.hidden.push("rev".into());
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.not_readable"
    );

    let mut f = billed();
    attrs(&mut f, "inv").insert("documentNumber".into(), json!(" "));
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.no_document_number"
    );

    let mut f = billed();
    attrs(&mut f, "i2").insert(
        "amount".into(),
        json!({ "amount": "100.00", "currency": "USD" }),
    );
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.mixed_currencies"
    );

    let mut f = billed();
    f.objects.get_mut("rev").unwrap()["parts"][0]["attributes"]["kind"] = json!("asset");
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.no_lines"
    );
}

#[test]
fn vat_rounds_half_away_from_zero() {
    let c = |s: &str| money::parse_decimal(s).unwrap();
    assert_eq!(money::vat(c("1216.00"), c("19")), Some(c("231.04")));
    assert_eq!(money::vat(c("0.50"), c("1")), Some(c("0.01")));
    assert_eq!(money::vat(c("-0.50"), c("1")), Some(c("-0.01")));
    assert_eq!(money::round_cents(c("0.999999")), c("1.00"));
    assert_eq!(money::round_cents(c("0.004")), 0);
}

#[test]
fn the_buyer_name_is_the_debtors_own_or_the_persons() {
    let mut f = billed();
    f.objects.get_mut("p").unwrap()["parts"][1]["attributes"]["name"] = json!("Example household");
    assert_eq!(
        invoice_data(&f, &json!({ "id": "oi" })).unwrap()["buyer"]["name"],
        "Example household"
    );
    // without a name of its own and without the person part readable, the name is missing: an error
    let mut f = billed();
    f.objects.get_mut("p").unwrap()["parts"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.not_readable"
    );
}

#[test]
fn more_than_six_decimals_and_too_large_amounts_are_refused() {
    let mut f = billed();
    attrs(&mut f, "i2").insert(
        "amount".into(),
        json!({ "amount": "100.0000001", "currency": "EUR" }),
    );
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.bad_line"
    );
    let mut f = billed();
    attrs(&mut f, "i2").insert(
        "amount".into(),
        json!({ "amount": "900000000000000000000000", "currency": "EUR" }),
    );
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.too_large"
    );
}

#[test]
fn en16931_rules_on_the_parties_are_checked_first() {
    // S needs a VAT identifier or a tax number
    let mut f = billed();
    attrs(&mut f, "iss").remove("taxNumber");
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.issuer_incomplete"
    );
    // BR-CO-26: a seller identifier, a registration or a VAT identifier
    let mut f = billed();
    attrs(&mut f, "iss").remove("registration");
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.issuer_incomplete"
    );
    attrs(&mut f, "iss").insert("vatId".into(), json!("DE123456789"));
    invoice_data(&f, &json!({ "id": "oi" })).unwrap();
    // AE needs the buyer's VAT identifier
    let mut f = billed();
    attrs(&mut f, "rev").insert("vatCategory".into(), json!("AE"));
    attrs(&mut f, "rev").insert("vatRate".into(), json!("0"));
    attrs(&mut f, "rev").insert("exemptionReason".into(), json!("Reverse charge"));
    attrs(&mut f, "oi").insert(
        "amount".into(),
        json!({ "amount": "100.00", "currency": "EUR" }),
    );
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.debtor_incomplete"
    );
}

#[test]
fn rate_must_fit_the_category_and_lines_be_positive() {
    let mut f = billed();
    attrs(&mut f, "rev").insert("vatRate".into(), json!("0"));
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.bad_vat_rate"
    );
    let mut f = billed();
    attrs(&mut f, "rev").insert("vatCategory".into(), json!("E"));
    attrs(&mut f, "rev").insert("exemptionReason".into(), json!("Exempt"));
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.bad_vat_rate"
    );
    let mut f = billed();
    attrs(&mut f, "i2").insert(
        "amount".into(),
        json!({ "amount": "-100.00", "currency": "EUR" }),
    );
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.bad_line"
    );
}

#[test]
fn identifiers_stay_on_one_line() {
    let mut f = billed();
    attrs(&mut f, "iss").insert("registration".into(), json!("VR 1234\nsecond line"));
    assert_eq!(
        error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
        "accounting.bad_identifier"
    );
}

#[test]
fn exempt_revenue_e_is_invoiced_like_o_with_its_reason() {
    let mut f = billed();
    attrs(&mut f, "rev").insert("vatCategory".into(), json!("E"));
    attrs(&mut f, "rev").insert("vatRate".into(), json!("0"));
    attrs(&mut f, "rev").insert("exemptionReason".into(), json!("Exempt from VAT"));
    attrs(&mut f, "oi").insert(
        "amount".into(),
        json!({ "amount": "100.00", "currency": "EUR" }),
    );
    let d = invoice_data(&f, &json!({ "id": "oi" })).unwrap();
    assert_eq!(d["lines"][0]["vatCategory"], "E");
    assert_eq!(d["lines"][0]["vatRate"], "0.00");
    assert_eq!(
        d["invoice"]["exemptionReasons"],
        json!({ "E": "Exempt from VAT" })
    );
    // E, unlike O, may stand beside a standard-rate line in one invoice
    f.objects.insert("rev19".into(), obj(ACCOUNT, json!({ "number": "8401", "name": "Revenue", "kind": "revenue", "vatCategory": "S", "vatRate": "19" }), json!({})));
    f.objects.insert(
        "i4".into(),
        obj(
            LINE,
            json!({ "side": "credit", "amount": { "amount": "10.00", "currency": "EUR" } }),
            json!({ "entry": ["inv"], "account": ["rev19"] }),
        ),
    );
    f.objects.get_mut("inv").unwrap()["references"]["lines"] = json!(["i1", "i2", "i3", "i4"]);
    attrs(&mut f, "oi").insert(
        "amount".into(),
        json!({ "amount": "111.90", "currency": "EUR" }),
    );
    let d = invoice_data(&f, &json!({ "id": "oi" })).unwrap();
    assert_eq!(d["lines"].as_array().unwrap().len(), 2);
}

/// The invoice with one revenue line and its VAT, claiming `gross`.
fn booked_as(net: &str, vat: &str, gross: &str) -> Fake {
    let mut f = billed();
    let eur = |a: &str| json!({ "amount": a, "currency": "EUR" });
    attrs(&mut f, "i1").insert("amount".into(), eur(gross));
    attrs(&mut f, "i2").insert("amount".into(), eur(net));
    attrs(&mut f, "i3").insert("amount".into(), eur(vat));
    attrs(&mut f, "oi").insert("amount".into(), eur(gross));
    f
}

#[test]
fn vat_taken_out_of_a_price_is_sent_as_booked() {
    // 19 % on 12.61 is 2.40; taken out of 15.00 it is 2.39
    let f = booked_as("12.61", "2.39", "15.00");
    let d = invoice_data(&f, &json!({ "id": "oi" })).unwrap();
    assert_eq!(
        d["totals"],
        json!({ "taxes": [{ "category": "S", "rate": "19.00", "base": "12.61", "amount": "2.39" }] })
    );
    // the computed VAT needs no totals
    let f = booked_as("12.61", "2.40", "15.01");
    assert!(
        invoice_data(&f, &json!({ "id": "oi" }))
            .unwrap()
            .get("totals")
            .is_none()
    );
    // two cents apart, or an item that claims something else than net and VAT
    for (net, vat, gross) in [("12.61", "2.38", "14.99"), ("12.61", "2.39", "14.00")] {
        let f = booked_as(net, vat, gross);
        assert_eq!(
            error_id(&invoice_data(&f, &json!({ "id": "oi" })).unwrap_err()),
            "accounting.invoice_mismatch"
        );
    }
}

#[test]
fn booked_vat_of_two_rates_needs_an_account_each() {
    // 15.00 with 19 % (12.61 and 2.39) and 10.00 with 7 % (9.35 and 0.65)
    let two = |account: &str, second: &str| {
        let mut f = booked_as("12.61", "2.39", "25.00");
        f.objects.insert("rev7".into(), obj(ACCOUNT, json!({ "number": "8300", "name": "Revenue 7 %", "kind": "revenue", "vatCategory": "S", "vatRate": "7" }), json!({})));
        f.objects.insert(
            "tax7".into(),
            obj(
                ACCOUNT,
                json!({ "number": "1771", "name": "VAT 7 %", "kind": "liability" }),
                json!({}),
            ),
        );
        for (id, amount, on) in [("i4", "9.35", "rev7"), ("i5", second, account)] {
            f.objects.insert(
                id.into(),
                obj(
                    LINE,
                    json!({ "side": "credit", "amount": { "amount": amount, "currency": "EUR" } }),
                    json!({ "entry": ["inv"], "account": [on] }),
                ),
            );
        }
        f.objects.get_mut("inv").unwrap()["references"]["lines"] =
            json!(["i1", "i2", "i3", "i4", "i5"]);
        f
    };
    let d = invoice_data(&two("tax7", "0.65"), &json!({ "id": "oi" })).unwrap();
    assert_eq!(
        d["totals"]["taxes"],
        json!([
            { "category": "S", "rate": "7.00", "base": "9.35", "amount": "0.65" },
            { "category": "S", "rate": "19.00", "base": "12.61", "amount": "2.39" }
        ])
    );
    // both on one account: which rate the cent belongs to cannot be told
    assert_eq!(
        error_id(&invoice_data(&two("tax", "0.65"), &json!({ "id": "oi" })).unwrap_err()),
        "accounting.invoice_mismatch"
    );
}

#[test]
fn the_vat_of_a_line_holds_before_the_account() {
    let set = |f: &mut Fake, tax: Value| {
        let a = attrs(f, "i2");
        a.extend(tax.as_object().unwrap().clone());
    };
    let mut f = billed();
    attrs(&mut f, "rev").insert("vatRate".into(), json!("7"));
    set(&mut f, json!({ "taxCategory": "S", "taxRate": "19" }));
    let d = invoice_data(&f, &json!({ "id": "oi" })).unwrap();
    assert_eq!(d["lines"][0]["vatRate"], "19.00");
    // a category of its own needs a reason of its own: the account's is for the account's category
    let mut f = billed();
    attrs(&mut f, "rev").insert("exemptionReason".into(), json!("for another category"));
    set(&mut f, json!({ "taxCategory": "AE" }));
    let e = invoice_data(&f, &json!({ "id": "oi" })).unwrap_err();
    assert_eq!(error_id(&e), "accounting.no_exemption_reason");
}
