use super::items::{obj, with_item};
use super::*;
use crate::items::{check_clearing, open_items};
use crate::reversal::reverse;

fn eur(a: &str) -> Value {
    json!({ "amount": a, "currency": "EUR" })
}

fn line_of(f: &mut Fake, id: &str, entry: &str, side: &str, amount: &str, account: &str) {
    f.objects.insert(
        id.into(),
        obj(
            LINE,
            json!({ "side": side, "amount": eur(amount) }),
            json!({ "entry": [entry], "account": [account] }),
        ),
    );
}

/// `new` reverses `old`: a finalized entry with the given lines (id, side, amount, account).
fn reversing(f: &mut Fake, new: &str, old: &str, lines: &[(&str, &str, &str, &str)]) {
    let ids: Vec<&str> = lines.iter().map(|l| l.0).collect();
    let mut refs = json!({ "fiscalYear": ["y"], "lines": ids, "reverses": [old] });
    let debtor = f.objects[old]["references"]["debtor"].clone();
    if !debtor.is_null() {
        refs["debtor"] = debtor;
    }
    f.objects.insert(
        new.into(),
        obj(
            ENTRY,
            json!({ "status": "finalized", "postingDate": "2026-12-20" }),
            refs,
        ),
    );
    for (id, side, amount, account) in lines {
        line_of(f, id, new, side, amount, account);
    }
    f.objects.get_mut(old).unwrap()["references"]["reversedBy"] = json!([new]);
}

const INVOICE: [(&str, &str, &str, &str); 3] = [
    ("s1", "credit", "119.00", "recv"),
    ("s2", "debit", "100.00", "rev"),
    ("s3", "debit", "19.00", "tax"),
];
const PAYMENT: [(&str, &str, &str, &str); 2] = [
    ("t1", "credit", "50.00", "bank"),
    ("t2", "debit", "50.00", "recv"),
];

/// A clearing in the fake, linked at both ends.
fn add_clearing(f: &mut Fake, id: &str, line: &str, amount: &str, kind: Option<&str>) {
    let mut attrs = json!({ "amount": eur(amount) });
    if let Some(k) = kind {
        attrs["kind"] = json!(k);
    }
    f.objects.insert(
        id.into(),
        obj(CLEARING, attrs, json!({ "item": ["oi"], "by": [line] })),
    );
    for o in ["oi", line] {
        let refs = &mut f.objects.get_mut(o).unwrap()["references"];
        if refs["clearings"].is_null() {
            refs["clearings"] = json!([]);
        }
        refs["clearings"].as_array_mut().unwrap().push(json!(id));
    }
}

/// The open item `oi` with 50 paid by `p2`.
fn paid() -> Fake {
    let mut f = with_item(&[], "69.00", "partial");
    add_clearing(&mut f, "c1", "p2", "50.00", None);
    f
}

fn enter(f: &Fake, id: &str) -> Result<Value, String> {
    open_items(
        f,
        &json!({ "phase": "after", "on": "enter", "filter": "@finalized", "id": id }),
    )
}

/// The clearings the module made: (item, line, amount, kind).
fn made(f: &Fake) -> Vec<(String, String, String, String)> {
    let orders = f.system_orders.borrow();
    let ops: Vec<Value> = orders
        .iter()
        .flat_map(|o| o.as_array().unwrap().clone())
        .collect();
    let to = |r: &Value, reference: &str| {
        ops.iter()
            .find(|o| o["op"] == "link" && &o["from"] == r && o["reference"] == reference)
            .unwrap()["to"]
            .as_str()
            .unwrap()
            .to_string()
    };
    ops.iter()
        .filter(|o| o["op"] == "create")
        .map(|o| {
            let c = &o["types"][CLEARING];
            assert_eq!(c["date"], "2026-12-20");
            let (v, _) = crate::money::parse_money(&c["amount"]).unwrap();
            (
                to(&o["ref"], "accounting:Clearing.item"),
                to(&o["ref"], "accounting:Clearing.by"),
                crate::money::format_decimal(v),
                c["kind"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn clearing(item: &str, line: &str, amount: &str) -> (String, String, String, String) {
    let (v, _) = crate::money::parse_money(&eur(amount)).unwrap();
    (
        item.into(),
        line.into(),
        crate::money::format_decimal(v),
        "reversal".into(),
    )
}

fn check(f: &Fake, id: &str) -> Result<Value, String> {
    check_entry(
        f,
        &json!({ "phase": "transaction", "changed": [{ "id": id, "kinds": ["update"] }] }),
    )
}

fn check_one_clearing(f: &Fake, id: &str) -> Result<Value, String> {
    check_clearing(
        f,
        &json!({ "phase": "transaction", "changed": [{ "id": id, "kinds": ["create"] }] }),
    )
}

#[test]
fn reversing_an_unpaid_invoice_clears_all_of_it() {
    let mut f = with_item(&[], "119.00", "open");
    reversing(&mut f, "s", "inv", &INVOICE);
    assert_eq!(enter(&f, "s").unwrap()["created"], 0);
    assert_eq!(made(&f), [clearing("oi", "s1", "119.00")]);
}

#[test]
fn what_was_paid_on_a_reversed_invoice_stays_as_credit() {
    let mut f = paid();
    reversing(&mut f, "s", "inv", &INVOICE);
    enter(&f, "s").unwrap();
    assert_eq!(made(&f), [clearing("oi", "s1", "69.00")]);
}

#[test]
fn reversing_a_paid_invoice_clears_nothing_more() {
    let mut f = with_item(&[], "0.00", "cleared");
    line_of(&mut f, "p2", "pay", "credit", "119.00", "recv");
    add_clearing(&mut f, "c1", "p2", "119.00", None);
    reversing(&mut f, "s", "inv", &INVOICE);
    enter(&f, "s").unwrap();
    assert!(made(&f).is_empty());
    check(&f, "s").unwrap();
}

#[test]
fn reversing_a_payment_opens_its_items_again_and_claims_nothing_new() {
    let mut f = paid();
    reversing(&mut f, "s", "pay", &PAYMENT);
    assert_eq!(enter(&f, "s").unwrap()["created"], 0);
    assert_eq!(made(&f), [clearing("oi", "p2", "-50.00")]);
}

#[test]
fn a_payment_reversed_after_its_invoice_uses_up_the_credit() {
    let mut f = paid();
    reversing(&mut f, "s", "inv", &INVOICE);
    add_clearing(&mut f, "c2", "s1", "69.00", Some("reversal"));
    reversing(&mut f, "t", "pay", &PAYMENT);
    enter(&f, "t").unwrap();
    assert_eq!(
        made(&f),
        [
            clearing("oi", "p2", "-50.00"),
            clearing("oi", "s1", "50.00")
        ]
    );
}

#[test]
fn a_second_run_settles_nothing() {
    let mut f = paid();
    reversing(&mut f, "s", "inv", &INVOICE);
    add_clearing(&mut f, "c2", "s1", "69.00", Some("reversal"));
    enter(&f, "s").unwrap();
    assert!(made(&f).is_empty());
}

#[test]
fn only_a_mirror_of_a_finalized_entry_reverses_it() {
    type Change = fn(&mut Fake);
    let cases: [(&str, Change); 8] = [
        ("other amount", |f| {
            line_of(f, "s1", "s", "credit", "118.00", "recv")
        }),
        ("other account", |f| {
            line_of(f, "s1", "s", "credit", "119.00", "bank")
        }),
        ("same side", |f| {
            line_of(f, "s1", "s", "debit", "119.00", "recv")
        }),
        ("a line too many", |f| {
            line_of(f, "s4", "s", "debit", "1.00", "bank");
            f.objects.get_mut("s").unwrap()["references"]["lines"] =
                json!(["s1", "s2", "s3", "s4"]);
        }),
        ("a line missing", |f| {
            f.objects.get_mut("s").unwrap()["references"]["lines"] = json!(["s1", "s2"]);
        }),
        ("other debtor", |f| {
            f.objects.get_mut("s").unwrap()["references"]["debtor"] = json!(["q"]);
        }),
        ("a draft", |f| {
            f.objects.get_mut("inv").unwrap()["parts"][0]["attributes"]["status"] = json!("draft");
        }),
        ("a reversal", |f| {
            f.objects.get_mut("inv").unwrap()["references"]["reverses"] = json!(["pay"]);
        }),
    ];
    for (name, change) in cases {
        let mut f = with_item(&[], "119.00", "open");
        reversing(&mut f, "s", "inv", &INVOICE);
        change(&mut f);
        let e = enter(&f, "s").unwrap_err();
        assert_eq!(error_id(&e), "accounting.bad_reversal", "{name}");
        assert!(f.system_orders.borrow().is_empty(), "{name}");
    }
}

#[test]
fn an_entry_does_not_reverse_itself() {
    let mut f = with_item(&[], "119.00", "open");
    f.objects.get_mut("inv").unwrap()["references"]["reverses"] = json!(["inv"]);
    assert_eq!(
        error_id(&enter(&f, "inv").unwrap_err()),
        "accounting.bad_reversal"
    );
}

#[test]
fn the_end_state_refuses_a_reversal_that_settled_nothing() {
    // the invoice is still open: `reverses` was linked after the entry was finalized
    let mut f = with_item(&[], "119.00", "open");
    reversing(&mut f, "s", "inv", &INVOICE);
    let e = check(&f, "s").unwrap_err();
    assert_eq!(error_id(&e), "accounting.bad_reversal");
    add_clearing(&mut f, "c2", "s1", "119.00", Some("reversal"));
    check(&f, "s").unwrap();
    // the payment still clears, or the reversal claims something itself
    let mut f = paid();
    reversing(&mut f, "s", "pay", &PAYMENT);
    assert!(check(&f, "s").is_err());
    add_clearing(&mut f, "c2", "p2", "-50.00", Some("reversal"));
    check(&f, "s").unwrap();
    f.objects.get_mut("t2").unwrap()["references"]["openItem"] = json!(["new"]);
    assert!(check(&f, "s").is_err());
}

#[test]
fn the_line_of_a_reversed_payment_clears_nothing_more() {
    let mut f = with_item(&[], "119.00", "open");
    add_clearing(&mut f, "c1", "p2", "10.00", None);
    check_one_clearing(&f, "c1").unwrap();
    reversing(&mut f, "s", "pay", &PAYMENT);
    let e = check_one_clearing(&f, "c1").unwrap_err();
    assert_eq!(error_id(&e), "accounting.bad_clearing");
    assert!(e.contains("is reversed"), "{e}");
    // a draft reverses nothing yet
    f.objects.get_mut("s").unwrap()["parts"][0]["attributes"]["status"] = json!("draft");
    check_one_clearing(&f, "c1").unwrap();
}

#[test]
fn the_kind_marks_reversals_and_nothing_else() {
    // a payment that calls itself a reversal
    let mut f = with_item(&[], "119.00", "open");
    add_clearing(&mut f, "c1", "p2", "10.00", Some("reversal"));
    assert!(check_one_clearing(&f, "c1").is_err());
    // a reversal without the kind, then with it, then taken back
    let mut f = with_item(&[], "119.00", "open");
    reversing(&mut f, "s", "inv", &INVOICE);
    add_clearing(&mut f, "c1", "s1", "119.00", None);
    assert!(check_one_clearing(&f, "c1").is_err());
    let mut f = with_item(&[], "119.00", "open");
    reversing(&mut f, "s", "inv", &INVOICE);
    add_clearing(&mut f, "c1", "s1", "119.00", Some("reversal"));
    check_one_clearing(&f, "c1").unwrap();
    add_clearing(&mut f, "c2", "s1", "-19.00", Some("reversal"));
    let e = check_one_clearing(&f, "c2").unwrap_err();
    assert!(e.contains("not taken back"), "{e}");
}

fn call(f: &Fake, extra: Value) -> Result<Value, String> {
    let mut p = json!({ "id": "inv", "postingDate": "2026-12-20", "documentNumber": "S-1", "reason": "Wrong price" });
    for (k, v) in extra.as_object().unwrap() {
        p[k] = v.clone();
    }
    reverse(f, &p)
}

fn with_year() -> Fake {
    let mut f = with_item(&[], "119.00", "open");
    f.objects.insert("y".into(), obj(YEAR, json!({ "year": 2026, "status": "open", "startDate": "2026-01-01", "endDate": "2026-12-31" }), json!({})));
    f
}

#[test]
fn reverse_writes_the_mirror_and_finalizes_it_as_the_caller() {
    let f = with_year();
    let out = call(&f, json!({})).unwrap();
    assert_eq!(out["id"], "inv");
    assert_eq!(out["status"], "finalized");
    let orders = f.orders.borrow();
    assert_eq!(orders.len(), 2);
    let ops = orders[0].as_array().unwrap();
    let entry = &ops[0]["types"][ENTRY];
    assert_eq!(ops[0]["room"], "room-acc");
    assert_eq!(entry["status"], "draft");
    assert_eq!(entry["documentDate"], "2026-12-20");
    assert_eq!(entry["text"], "Wrong price");
    let links: Vec<(&str, &str)> = ops
        .iter()
        .filter(|o| o["op"] == "link" && o["from"] == ops[0]["ref"])
        .map(|o| (o["reference"].as_str().unwrap(), o["to"].as_str().unwrap()))
        .collect();
    assert_eq!(
        links,
        [
            ("accounting:JournalEntry.fiscalYear", "y"),
            ("accounting:JournalEntry.reverses", "inv"),
            ("accounting:JournalEntry.debtor", "p")
        ]
    );
    let sides: Vec<&str> = ops
        .iter()
        .filter_map(|o| o["types"][LINE]["side"].as_str())
        .collect();
    assert_eq!(sides, ["credit", "debit", "debit"]);
    assert_eq!(orders[1][0]["types"][ENTRY]["status"], "finalized");
    assert!(f.system_orders.borrow().is_empty());
}

#[test]
fn reverse_refuses_what_it_cannot_reverse() {
    let f = with_year();
    for k in ["id", "postingDate", "documentNumber", "reason"] {
        let e = call(&f, json!({ k: null })).unwrap_err();
        assert_eq!(error_id(&e), "accounting.missing_param", "{k}");
    }
    let e = call(&f, json!({ "id": "i1" })).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_an_entry");
    let e = call(&f, json!({ "postingDate": "2027-01-02" })).unwrap_err();
    assert_eq!(error_id(&e), "accounting.no_open_year");
    call(
        &f,
        json!({ "postingDate": "2027-01-02", "fiscalYear": "y2" }),
    )
    .unwrap();
    let mut f = with_year();
    f.hidden.push("inv".into());
    let e = call(&f, json!({})).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_an_entry");
    let mut f = with_year();
    f.objects.get_mut("inv").unwrap()["parts"][0]["attributes"]["status"] = json!("draft");
    let e = call(&f, json!({})).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_finalized");
    let mut f = with_year();
    reversing(&mut f, "s", "inv", &INVOICE);
    let e = call(&f, json!({})).unwrap_err();
    assert_eq!(error_id(&e), "accounting.already_reversed");
    assert!(f.orders.borrow().is_empty());
}
