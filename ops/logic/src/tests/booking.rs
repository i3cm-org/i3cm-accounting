use super::payables::{enter, entry, eur, owed};
use super::*;
use crate::booking::book_payment;

/// Invoice of 595.00 with 95.00 VAT, 2 % discount until 2026-12-20, and the accounts a discount needs.
fn supplied(open: &str, status: &str, clearings: &[(&str, &str, &str)]) -> Fake {
    let mut f = owed(open, status, clearings);
    f.objects.get_mut("bank").unwrap()["parts"][0]["attributes"]["payment"] = json!(true);
    let account = f.objects["cost"].clone();
    f.objects.insert("vat".into(), account.clone());
    f.objects.insert("gain".into(), account);
    let y = &mut f.objects.get_mut("y").unwrap()["parts"][0]["attributes"];
    y["startDate"] = json!("2026-01-01");
    y["endDate"] = json!("2026-12-31");
    entry(
        &mut f,
        "inv",
        json!({ "creditor": ["k"] }),
        &[
            ("i1", "credit", "595.00", "owed"),
            ("i2", "debit", "500.00", "cost"),
            ("i3", "debit", "95.00", "vat"),
        ],
    );
    f.objects.get_mut("i1").unwrap()["references"]["openItem"] = json!(["oi"]);
    let i = &mut f.objects.get_mut("oi").unwrap()["parts"][0]["attributes"];
    i["amount"] = eur("595.00");
    i["discounts"] = json!([{ "until": "2026-12-10", "amount": "17.85" }, { "until": "2026-12-20", "amount": "11.90" }]);
    f
}

fn pay(f: &Fake, more: Value) -> Result<Value, String> {
    let mut p = json!({ "account": "bank", "date": "2026-12-15", "documentNumber": "B-1", "items": [{ "item": "oi" }],
        "discountAccount": "gain", "taxAccounts": ["vat"] });
    for (k, v) in more.as_object().unwrap() {
        p[k] = v.clone();
    }
    book_payment(f, &p)
}

type Row = (String, String, String);

/// The lines of the entry as (side, account, amount), and the clearings as (amount, kind).
fn booked(f: &Fake) -> (Vec<Row>, Vec<(String, Value)>) {
    let orders = f.orders.borrow();
    let ops = orders[0].as_array().unwrap();
    let text = |v: &Value| v.as_str().unwrap().to_string();
    let lines = ops
        .iter()
        .filter(|o| o["types"][LINE].is_object())
        .map(|o| {
            let to = ops
                .iter()
                .find(|l| {
                    l["from"] == o["ref"] && l["reference"] == "accounting:JournalLine.account"
                })
                .unwrap();
            let l = &o["types"][LINE];
            (
                text(&l["side"]),
                text(&to["to"]),
                text(&l["amount"]["amount"]),
            )
        });
    let clearings = ops
        .iter()
        .filter(|o| o["types"][CLEARING].is_object())
        .map(|o| {
            let c = &o["types"][CLEARING];
            (text(&c["amount"]["amount"]), c["kind"].clone())
        });
    (lines.collect(), clearings.collect())
}

fn row(side: &str, account: &str, amount: &str) -> Row {
    (side.into(), account.into(), amount.into())
}

fn fails(r: Result<Value, String>, id: &str) {
    assert_eq!(error_id(&r.unwrap_err()), id);
}

#[test]
fn a_payment_made_settles_its_payable_in_one_order() {
    let f = supplied("595.00", "open", &[]);
    let out = pay(&f, json!({ "key": "TX1" })).unwrap();
    assert_eq!(
        (&out["amount"], &out["existing"]),
        (&eur("595.00"), &json!(false))
    );
    assert_eq!(f.orders.borrow().len(), 1);
    let (lines, clearings) = booked(&f);
    assert_eq!(
        lines,
        [
            row("credit", "bank", "595.00"),
            row("debit", "owed", "595.00")
        ]
    );
    assert_eq!(clearings, [("595.00".to_string(), Value::Null)]);
    let e = &f.orders.borrow()[0][0]["types"][ENTRY];
    assert_eq!(
        (&e["status"], &e["paymentKey"]),
        (&json!("finalized"), &json!("bank:TX1"))
    );
}

#[test]
fn a_discount_has_lines_of_its_own_and_its_share_of_vat() {
    let f = supplied("595.00", "open", &[]);
    let out = pay(&f, json!({ "items": [{ "item": "oi", "discount": true }] })).unwrap();
    assert_eq!(out["amount"], eur("583.10"));
    let (lines, clearings) = booked(&f);
    assert_eq!(
        lines,
        [
            row("credit", "bank", "583.10"),
            row("credit", "gain", "10.00"),
            row("credit", "vat", "1.90"),
            row("debit", "owed", "583.10"),
            row("debit", "owed", "11.90"),
        ]
    );
    assert_eq!(
        clearings,
        [
            ("583.10".to_string(), Value::Null),
            ("11.90".to_string(), json!("discount"))
        ]
    );
    // the better terms hold until their day, none after the last
    let f = supplied("595.00", "open", &[]);
    let terms = json!({ "items": [{ "item": "oi", "discount": true }], "date": "2026-12-10" });
    assert_eq!(pay(&f, terms).unwrap()["amount"], eur("577.15"));
    let late = json!({ "items": [{ "item": "oi", "discount": true }], "date": "2026-12-21" });
    fails(pay(&f, late), "accounting.no_discount");
    let no_account =
        json!({ "items": [{ "item": "oi", "discount": "5.00" }], "discountAccount": null });
    fails(pay(&f, no_account), "accounting.missing_param");
}

#[test]
fn what_is_paid_beyond_the_items_stays_on_the_line() {
    let f = supplied("595.00", "open", &[]);
    assert_eq!(
        pay(&f, json!({ "amount": "600.00" })).unwrap()["left"],
        eur("5.00")
    );
    assert_eq!(booked(&f).0[1], row("debit", "owed", "600.00"));
    fails(
        pay(&f, json!({ "amount": "500.00" })),
        "accounting.bad_payment",
    );
    fails(
        pay(
            &f,
            json!({ "items": [{ "item": "oi", "amount": "595.01" }] }),
        ),
        "accounting.overcleared",
    );
    fails(
        pay(&f, json!({ "items": [{ "item": "oi" }, { "item": "oi" }] })),
        "accounting.bad_payment",
    );
    fails(
        pay(&f, json!({ "account": "cost" })),
        "accounting.bad_payment",
    );
    fails(
        pay(&f, json!({ "items": vec![json!({ "item": "oi" }); 41] })),
        "accounting.bad_payment",
    );
}

#[test]
fn a_payment_received_books_the_other_way() {
    let mut f = supplied("595.00", "open", &[]);
    f.objects.get_mut("oi").unwrap()["parts"][0]["attributes"]["direction"] = Value::Null;
    pay(&f, json!({})).unwrap();
    assert_eq!(
        booked(&f).0,
        [
            row("debit", "bank", "595.00"),
            row("credit", "owed", "595.00")
        ]
    );
}

#[test]
fn a_key_is_booked_once() {
    let mut f = supplied("595.00", "open", &[]);
    f.objects.get_mut("pay").unwrap()["parts"][0]["attributes"]["paymentKey"] = json!("bank:TX1");
    let again = json!({ "key": "TX1", "amount": "50.00" });
    let out = pay(&f, again.clone()).unwrap();
    assert_eq!(
        out,
        json!({ "payment": "pay", "existing": true, "amount": eur("50.00") })
    );
    assert!(f.orders.borrow().is_empty());
    fails(
        pay(&f, json!({ "key": "TX1", "amount": "51.00" })),
        "accounting.payment_key_used",
    );
    fails(pay(&f, json!({ "key": " " })), "accounting.missing_param");
    let status = |f: &mut Fake, s: &str| {
        f.objects.get_mut("pay").unwrap()["parts"][0]["attributes"]["status"] = json!(s)
    };
    status(&mut f, "draft");
    fails(pay(&f, again.clone()), "accounting.payment_key_used");
    status(&mut f, "finalized");
    f.objects.get_mut("pay").unwrap()["references"]["reversedBy"] = json!(["s"]);
    fails(pay(&f, again), "accounting.payment_key_used");
    f.may_write = false;
    fails(pay(&f, json!({ "key": "TX1" })), "accounting.missing_param");
    fails(
        pay(&f, json!({ "key": "TX1", "room": "r" })),
        "accounting.not_allowed",
    );
}

fn instructed(attrs: Value) -> Fake {
    let mut f = supplied("595.00", "open", &[]);
    let p = json!({ "type": PAYMENT_INSTRUCTED, "attributes": attrs });
    f.objects.get_mut("oi").unwrap()["parts"]
        .as_array_mut()
        .unwrap()
        .push(p);
    f
}

#[test]
fn a_part_instructed_is_booked_and_its_instruction_goes() {
    let f = instructed(json!({ "date": "2026-12-14", "amount": eur("100.00"), "key": "K1" }));
    let by =
        |key: &str, amount: Value| json!({ "items": null, "instruction": key, "amount": amount });
    assert_eq!(
        pay(&f, by("K1", Value::Null)).unwrap()["amount"],
        eur("100.00")
    );
    let last = f.system_orders.borrow().last().unwrap().clone();
    assert_eq!(
        last,
        json!([{ "op": "detach", "id": "oi", "type": PAYMENT_INSTRUCTED }])
    );
    fails(pay(&f, by("K2", Value::Null)), "accounting.not_instructed");
    fails(pay(&f, by("K1", json!("99.00"))), "accounting.bad_payment");
}

#[test]
fn a_discount_instructed_in_time_holds_when_the_bank_books_later() {
    let f = supplied("595.00", "open", &[]);
    let p = |date: &str| json!({ "item": "oi", "key": "K1", "date": date, "discount": true });
    let out = crate::paying::instruct(&f, &p("2026-12-20")).unwrap();
    assert_eq!(
        (&out["amount"], &out["discount"]),
        (&eur("583.10"), &eur("11.90"))
    );
    fails(
        crate::paying::instruct(&f, &p("2026-12-21")),
        "accounting.no_discount",
    );
    let mut too_much = p("2026-12-20");
    too_much["amount"] = json!("590.00");
    fails(
        crate::paying::instruct(&f, &too_much),
        "accounting.bad_instruction",
    );
    let f = instructed(
        json!({ "date": "2026-12-20", "amount": eur("583.10"), "discount": eur("11.90"), "key": "K1" }),
    );
    let out = pay(
        &f,
        json!({ "items": null, "instruction": "K1", "date": "2026-12-22" }),
    )
    .unwrap();
    assert_eq!(out["items"][0]["openAmount"], eur("0.00"));
    assert_eq!(booked(&f).1[1], ("11.90".to_string(), json!("discount")));
}

#[test]
fn an_invoice_paid_with_a_discount_is_not_reversed_before_its_payment() {
    let mut f = supplied("0.00", "cleared", &[("c", "p1", "595.00")]);
    f.objects.get_mut("p1").unwrap()["parts"][0]["attributes"]["amount"] = eur("595.00");
    f.objects.get_mut("c").unwrap()["parts"][0]["attributes"]["kind"] = json!("discount");
    entry(
        &mut f,
        "s",
        json!({ "reverses": ["inv"], "creditor": ["k"] }),
        &[
            ("s1", "debit", "595.00", "owed"),
            ("s2", "credit", "500.00", "cost"),
            ("s3", "credit", "95.00", "vat"),
        ],
    );
    f.objects.get_mut("inv").unwrap()["references"]["reversedBy"] = json!(["s"]);
    fails(enter(&f, "s"), "accounting.discount_taken");
}

#[test]
fn a_discount_is_not_booked_where_it_would_be_owed_again() {
    let mut f = supplied("595.00", "open", &[]);
    let with =
        json!({ "items": [{ "item": "oi", "discount": "5.00" }], "discountAccount": "owed" });
    fails(pay(&f, with), "accounting.bad_payment");
    // all the other side named as VAT: the shares are the discount, no line is left for the rest
    let all =
        json!({ "items": [{ "item": "oi", "discount": "0.03" }], "taxAccounts": ["vat", "cost"] });
    pay(&f, all).unwrap();
    let lines = booked(&f).0;
    let sum = |side: &str| {
        lines
            .iter()
            .filter(|l| l.0 == side)
            .map(|l| money::parse_decimal(&l.2).unwrap())
            .sum::<i128>()
    };
    assert_eq!(sum("debit"), sum("credit"));
    // a line that books a discount clears nothing as money
    f = supplied("545.00", "partial", &[("c", "p1", "50.00")]);
    f.objects.get_mut("c").unwrap()["parts"][0]["attributes"]["kind"] = json!("discount");
    assert!(crate::booking::is_discount(&f, "p1").unwrap());
    crate::booking::one_kind(&f, "p1").unwrap();
    let mut other = f.objects["c"].clone();
    other["parts"][0]["attributes"]["kind"] = Value::Null;
    f.objects.insert("c2".into(), other);
    f.objects.get_mut("p1").unwrap()["references"]["clearings"] = json!(["c", "c2"]);
    let e = crate::booking::one_kind(&f, "p1").unwrap_err();
    assert_eq!(error_id(&e), "accounting.bad_clearing");
}

#[test]
fn fractions_of_a_cent_only_where_the_item_has_them() {
    let f = supplied("595.00", "open", &[]);
    fails(
        pay(
            &f,
            json!({ "items": [{ "item": "oi", "amount": "10.005" }] }),
        ),
        "accounting.bad_payment",
    );
    fails(
        pay(&f, json!({ "amount": "595.005" })),
        "accounting.bad_payment",
    );
}

#[test]
fn terms_give_their_discount_only_for_all_that_is_open() {
    let f = supplied("595.00", "open", &[]);
    let part = |d: Value| json!({ "items": [{ "item": "oi", "amount": "100.00", "discount": d }] });
    fails(pay(&f, part(json!(true))), "accounting.bad_payment");
    pay(&f, part(json!("2.00"))).unwrap();
    let whole = json!({ "items": [{ "item": "oi", "amount": "583.10", "discount": true }] });
    pay(&f, whole).unwrap();
    let p = json!({ "item": "oi", "key": "K1", "date": "2026-12-15", "discount": true, "amount": "100.00" });
    fails(
        crate::paying::instruct(&f, &p),
        "accounting.bad_instruction",
    );
}

#[test]
fn an_instruction_is_read_again_once_the_item_is_held() {
    let f = instructed(json!({ "date": "2026-12-14", "amount": eur("100.00"), "key": "K1" }));
    let now = |key: &str| crate::booking::as_instructed(&f, "oi", key, None);
    assert_eq!(now("K1").unwrap()["amount"], "100.00");
    fails(now("K0"), "accounting.not_instructed");
}
