use super::items::obj;
use super::*;
use crate::guard::guard_delete;
use crate::invoice::invoice_data;
use crate::items::{check_account, check_clearing, check_item, clear, open_items};

pub(super) fn eur(a: &str) -> Value {
    json!({ "amount": a, "currency": "EUR" })
}

pub(super) fn entry(f: &mut Fake, id: &str, refs: Value, lines: &[(&str, &str, &str, &str)]) {
    let mut refs = refs;
    refs["fiscalYear"] = json!(["y"]);
    refs["lines"] = json!(lines.iter().map(|l| l.0).collect::<Vec<_>>());
    let e = json!({ "status": "finalized", "documentNumber": "L-1", "documentDate": "2026-12-01", "dueDate": "2026-12-31" });
    f.objects.insert(id.into(), obj(ENTRY, e, refs));
    for (line, side, amount, account) in lines {
        let l = json!({ "side": side, "amount": eur(amount) });
        f.objects.insert(
            (*line).into(),
            obj(LINE, l, json!({ "entry": [id], "account": [account] })),
        );
    }
}

/// A supplier's invoice `inv` (debit expense 119, credit payables) and a payment `pay` of 50.
pub(super) fn books() -> Fake {
    let mut f = Fake {
        may_write: true,
        no_delete: false,
        ..Default::default()
    };
    f.objects.insert("y".into(), year("open"));
    let account = |kind: &str, payables: bool| {
        obj(
            ACCOUNT,
            json!({ "number": kind, "name": kind, "kind": kind, "payables": payables }),
            json!({}),
        )
    };
    f.objects.insert("owed".into(), account("liability", true));
    f.objects.insert("cost".into(), account("expense", false));
    f.objects.insert("bank".into(), account("asset", false));
    f.objects.insert(
        "k".into(),
        obj(
            CREDITOR,
            json!({ "country": "DE" }),
            json!({ "supplierEntries": ["inv"] }),
        ),
    );
    entry(
        &mut f,
        "inv",
        json!({ "creditor": ["k"] }),
        &[
            ("i1", "credit", "119.00", "owed"),
            ("i2", "debit", "119.00", "cost"),
        ],
    );
    entry(
        &mut f,
        "pay",
        json!({}),
        &[
            ("p1", "debit", "50.00", "owed"),
            ("p2", "credit", "50.00", "bank"),
        ],
    );
    f
}

/// The same with the open item `oi` of the invoice.
pub(super) fn owed(open: &str, status: &str, clearings: &[(&str, &str, &str)]) -> Fake {
    let mut f = books();
    let ids: Vec<&str> = clearings.iter().map(|c| c.0).collect();
    let item = json!({ "dueDate": "2026-12-31", "amount": eur("119.00"), "openAmount": eur(open), "status": status, "direction": "payable" });
    f.objects.insert(
        "oi".into(),
        obj(
            OPEN_ITEM,
            item,
            json!({ "line": ["i1"], "creditor": ["k"], "clearings": ids }),
        ),
    );
    f.objects.get_mut("i1").unwrap()["references"]["openItem"] = json!(["oi"]);
    for (id, line, amount) in clearings {
        f.objects.insert(
            (*id).into(),
            obj(
                CLEARING,
                json!({ "amount": eur(amount) }),
                json!({ "item": ["oi"], "by": [line] }),
            ),
        );
        f.objects.get_mut(*line).unwrap()["references"]["clearings"] = json!([id]);
    }
    f
}

pub(super) fn enter(f: &Fake, id: &str) -> Result<Value, String> {
    open_items(
        f,
        &json!({ "phase": "after", "on": "enter", "filter": "@finalized", "id": id }),
    )
}

fn check(f: &Fake, id: &str) -> Result<Value, String> {
    check_item(
        f,
        &json!({ "phase": "transaction", "changed": [{ "id": id, "kinds": ["update"] }] }),
    )
}

#[test]
fn a_credit_line_on_payables_is_owed_to_the_creditor() {
    let f = books();
    assert_eq!(enter(&f, "inv").unwrap()["created"], 1);
    let orders = f.system_orders.borrow();
    let ops = orders[0].as_array().unwrap();
    let item = &ops[0]["types"][OPEN_ITEM];
    assert_eq!(
        (&item["direction"], &item["amount"], &item["dueDate"]),
        (&json!("payable"), &eur("119.00"), &json!("2026-12-31"))
    );
    assert_eq!(ops[1]["to"], "i1");
    assert_eq!(
        (&ops[2]["reference"], &ops[2]["to"]),
        (&json!("accounting:OpenItem.creditor"), &json!("k"))
    );
    drop(orders);
    // the payment owes nothing: its line on payables is a debit
    assert_eq!(enter(&f, "pay").unwrap()["created"], 0);
}

#[test]
fn a_debit_line_settles_a_payable_and_a_credit_line_does_not() {
    let f = owed("119.00", "open", &[]);
    let out = clear(&f, &json!({ "item": "oi", "line": "p1" })).unwrap();
    assert_eq!(out["amount"], eur("50.00"));
    let mut f = owed("119.00", "open", &[]);
    entry(
        &mut f,
        "x",
        json!({}),
        &[
            ("x1", "credit", "5.00", "owed"),
            ("x2", "debit", "5.00", "cost"),
        ],
    );
    for line in ["x1", "p2", "i2"] {
        let e = clear(&f, &json!({ "item": "oi", "line": line })).unwrap_err();
        assert_eq!(error_id(&e), "accounting.bad_clearing", "{line}");
    }
    let f = owed("69.00", "partial", &[("c", "p1", "50.00")]);
    check_clearing(
        &f,
        &json!({ "phase": "transaction", "changed": [{ "id": "c", "kinds": ["create"] }] }),
    )
    .unwrap();
}

#[test]
fn a_payable_follows_its_line_and_its_creditor() {
    check(&owed("119.00", "open", &[]), "oi").unwrap();
    type Change = fn(&mut Value);
    let wrong: [Change; 4] = [
        |i| i["parts"][0]["attributes"]["direction"] = json!("receivable"),
        |i| i["parts"][0]["attributes"]["direction"] = Value::Null,
        |i| i["references"]["creditor"] = json!([]),
        |i| i["references"]["debtor"] = json!(["k"]),
    ];
    for change in wrong {
        let mut f = owed("119.00", "open", &[]);
        change(f.objects.get_mut("oi").unwrap());
        assert_eq!(
            error_id(&check(&f, "oi").unwrap_err()),
            "accounting.item_fixed"
        );
    }
}

#[test]
fn reversing_an_invoice_and_a_payment_of_a_supplier() {
    // the invoice is not paid: all of it is taken back
    let mut f = owed("119.00", "open", &[]);
    entry(
        &mut f,
        "s",
        json!({ "reverses": ["inv"], "creditor": ["k"] }),
        &[
            ("s1", "debit", "119.00", "owed"),
            ("s2", "credit", "119.00", "cost"),
        ],
    );
    f.objects.get_mut("inv").unwrap()["references"]["reversedBy"] = json!(["s"]);
    enter(&f, "s").unwrap();
    let made = |f: &Fake| -> Vec<(Value, Value)> {
        let orders = f.system_orders.borrow();
        let ops: Vec<Value> = orders
            .iter()
            .flat_map(|o| o.as_array().unwrap().clone())
            .collect();
        ops.iter()
            .filter(|o| !o["types"][CLEARING].is_null())
            .map(|o| {
                (
                    o["types"][CLEARING]["amount"]["amount"].clone(),
                    o["types"][CLEARING]["kind"].clone(),
                )
            })
            .collect()
    };
    assert_eq!(made(&f), [(json!("119.00"), json!("reversal"))]);
    // the payment is taken back: we owe it again
    let mut f = owed("69.00", "partial", &[("c", "p1", "50.00")]);
    entry(
        &mut f,
        "s",
        json!({ "reverses": ["pay"] }),
        &[
            ("s1", "credit", "50.00", "owed"),
            ("s2", "debit", "50.00", "bank"),
        ],
    );
    f.objects.get_mut("pay").unwrap()["references"]["reversedBy"] = json!(["s"]);
    assert_eq!(enter(&f, "s").unwrap()["created"], 0);
    assert_eq!(made(&f), [(json!("-50.00"), json!("reversal"))]);
    // another creditor is no reversal
    let mut f = owed("119.00", "open", &[]);
    entry(
        &mut f,
        "s",
        json!({ "reverses": ["inv"] }),
        &[
            ("s1", "debit", "119.00", "owed"),
            ("s2", "credit", "119.00", "cost"),
        ],
    );
    assert_eq!(
        error_id(&enter(&f, "s").unwrap_err()),
        "accounting.bad_reversal"
    );
}

#[test]
fn an_entry_names_one_party_and_an_account_keeps_one_side() {
    let mut f = books();
    let end = |f: &Fake| {
        check_entry(
            f,
            &json!({ "phase": "transaction", "changed": [{ "id": "inv", "kinds": ["update"] }] }),
        )
    };
    end(&f).unwrap();
    f.objects.get_mut("inv").unwrap()["references"]["debtor"] = json!(["k"]);
    assert_eq!(error_id(&end(&f).unwrap_err()), "accounting.two_parties");
    let account = |f: &Fake| {
        check_account(
            f,
            &json!({ "phase": "transaction", "changed": [{ "id": "owed", "kinds": ["update"] }] }),
        )
    };
    account(&f).unwrap();
    f.objects.get_mut("owed").unwrap()["parts"][0]["attributes"]["openItems"] = json!(true);
    assert_eq!(
        error_id(&account(&f).unwrap_err()),
        "accounting.bad_account"
    );
}

#[test]
fn a_creditor_stays_and_a_payable_has_no_invoice_of_ours() {
    let f = owed("119.00", "open", &[]);
    let e = guard_delete(
        &f,
        &json!({ "phase": "before", "on": "delete", "type": CREDITOR, "id": "k" }),
    )
    .unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_deletable");
    let e = invoice_data(&f, &json!({ "id": "oi" })).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_a_receivable");
}
