use super::*;
use crate::items::*;

pub(super) fn obj(t: &str, attrs: Value, refs: Value) -> Value {
    json!({ "room": "room-acc", "parts": [{ "type": t, "attributes": attrs }], "references": refs, "_version": 1 })
}

fn eur(a: &str) -> Value {
    json!({ "amount": a, "currency": "EUR" })
}

/// A finalized invoice entry `inv` (debit receivables 119, credit revenue 100 and VAT 19) and a
/// finalized payment entry `pay` (debit bank 50, credit receivables 50).
pub(super) fn ledger() -> Fake {
    let mut f = Fake {
        may_write: true,
        no_delete: false,
        ..Default::default()
    };
    f.objects.insert("y".into(), year("open"));
    f.objects.insert(
        "recv".into(),
        obj(
            ACCOUNT,
            json!({ "number": "1400", "name": "Receivables", "kind": "asset", "openItems": true }),
            json!({}),
        ),
    );
    f.objects.insert(
        "bank".into(),
        obj(
            ACCOUNT,
            json!({ "number": "1200", "name": "Bank", "kind": "asset" }),
            json!({}),
        ),
    );
    f.objects.insert("rev".into(), obj(ACCOUNT, json!({ "number": "8400", "name": "Revenue 19 %", "kind": "revenue", "vatCategory": "S", "vatRate": "19.00" }), json!({})));
    f.objects.insert(
        "tax".into(),
        obj(
            ACCOUNT,
            json!({ "number": "1776", "name": "VAT 19 %", "kind": "liability" }),
            json!({}),
        ),
    );
    f.objects.insert("inv".into(), obj(ENTRY, json!({ "status": "finalized", "documentNumber": "R-1", "documentDate": "2026-11-29", "dueDate": "2026-12-13", "text": "Workshop" }),
        json!({ "fiscalYear": ["y"], "lines": ["i1", "i2", "i3"], "debtor": ["p"] })));
    f.objects.insert(
        "i1".into(),
        obj(
            LINE,
            json!({ "side": "debit", "amount": eur("119.00") }),
            json!({ "entry": ["inv"], "account": ["recv"] }),
        ),
    );
    f.objects.insert(
        "i2".into(),
        obj(
            LINE,
            json!({ "side": "credit", "amount": eur("100.00") }),
            json!({ "entry": ["inv"], "account": ["rev"] }),
        ),
    );
    f.objects.insert(
        "i3".into(),
        obj(
            LINE,
            json!({ "side": "credit", "amount": eur("19.00") }),
            json!({ "entry": ["inv"], "account": ["tax"] }),
        ),
    );
    f.objects.insert(
        "pay".into(),
        obj(
            ENTRY,
            json!({ "status": "finalized", "documentNumber": "B-1" }),
            json!({ "fiscalYear": ["y"], "lines": ["p1", "p2"] }),
        ),
    );
    f.objects.insert(
        "p1".into(),
        obj(
            LINE,
            json!({ "side": "debit", "amount": eur("50.00") }),
            json!({ "entry": ["pay"], "account": ["bank"] }),
        ),
    );
    f.objects.insert(
        "p2".into(),
        obj(
            LINE,
            json!({ "side": "credit", "amount": eur("50.00") }),
            json!({ "entry": ["pay"], "account": ["recv"] }),
        ),
    );
    f
}

/// `ledger` with the open item `oi` of `i1` and the given clearings (id, amount).
pub(super) fn with_item(clearings: &[(&str, &str)], open: &str, status: &str) -> Fake {
    let mut f = ledger();
    let ids: Vec<&str> = clearings.iter().map(|(id, _)| *id).collect();
    f.objects.insert("oi".into(), obj(OPEN_ITEM, json!({ "dueDate": "2026-12-13", "amount": eur("119.00"), "openAmount": eur(open), "status": status }),
        json!({ "line": ["i1"], "debtor": ["p"], "clearings": ids })));
    f.objects.get_mut("i1").unwrap()["references"]["openItem"] = json!(["oi"]);
    for (id, a) in clearings {
        f.objects.insert(
            (*id).into(),
            obj(
                CLEARING,
                json!({ "amount": eur(a) }),
                json!({ "item": ["oi"], "by": ["p2"] }),
            ),
        );
    }
    f
}

#[test]
fn finalizing_creates_one_item_per_debit_line_on_open_item_accounts() {
    let f = ledger();
    let out = open_items(
        &f,
        &json!({ "phase": "after", "on": "enter", "filter": "@finalized", "id": "inv" }),
    )
    .unwrap();
    assert_eq!(out["created"], 1);
    let orders = f.system_orders.borrow();
    let ops = orders[0].as_array().unwrap();
    let item = &ops[0]["types"][OPEN_ITEM];
    assert_eq!(item["amount"], eur("119.00"));
    assert_eq!(item["openAmount"], eur("119.00"));
    assert_eq!(item["status"], "open");
    assert_eq!(item["dueDate"], "2026-12-13");
    assert_eq!(ops[0]["room"], "room-acc");
    assert!(
        ops.iter()
            .any(|o| o["reference"] == "accounting:OpenItem.line" && o["to"] == "i1")
    );
    assert!(
        ops.iter()
            .any(|o| o["reference"] == "accounting:OpenItem.debtor" && o["to"] == "p")
    );
    assert!(
        f.orders.borrow().is_empty(),
        "open items are written only as the carrier"
    );
}

#[test]
fn payments_and_other_accounts_make_no_items() {
    let f = ledger();
    // credit on receivables (a payment) and debit on the bank
    assert_eq!(
        open_items(&f, &json!({ "phase": "after", "id": "pay" })).unwrap()["created"],
        0
    );
    assert!(f.system_orders.borrow().is_empty());
}

#[test]
fn due_date_falls_back_to_the_document_date_and_items_are_made_once() {
    let mut f = ledger();
    f.objects.get_mut("inv").unwrap()["parts"][0]["attributes"]
        .as_object_mut()
        .unwrap()
        .remove("dueDate");
    open_items(&f, &json!({ "phase": "after", "id": "inv" })).unwrap();
    assert_eq!(
        f.system_orders.borrow()[0][0]["types"][OPEN_ITEM]["dueDate"],
        "2026-11-29"
    );
    let f = with_item(&[], "119.00", "open");
    assert_eq!(
        open_items(&f, &json!({ "phase": "after", "id": "inv" })).unwrap()["created"],
        0
    );
}

#[test]
fn drafts_make_no_items() {
    let mut f = ledger();
    f.objects.get_mut("inv").unwrap()["parts"][0]["attributes"]["status"] = json!("draft");
    assert_eq!(
        open_items(&f, &json!({ "phase": "after", "id": "inv" })).unwrap()["created"],
        0
    );
}

#[test]
fn sync_sets_partial_cleared_and_back() {
    let f = with_item(&[("c1", "50.00")], "119.00", "open");
    let out = sync_item(
        &f,
        &json!({ "phase": "after", "on": "link", "end": "item", "id": "c1", "other": "oi" }),
    )
    .unwrap();
    assert_eq!(out["status"], "partial");
    let o = f.system_orders.borrow();
    assert_eq!(o[0][0]["types"][OPEN_ITEM]["openAmount"], eur("69.00"));
    assert_eq!(o[0][0]["types"][OPEN_ITEM]["status"], "partial");
    drop(o);

    let f = with_item(&[("c1", "50.00"), ("c2", "69.00")], "69.00", "partial");
    assert_eq!(
        sync_item(&f, &json!({ "phase": "after", "id": "c2", "other": "oi" })).unwrap()["status"],
        "cleared"
    );

    // a reversal brings it back to open
    let f = with_item(&[("c1", "50.00"), ("c2", "-50.00")], "69.00", "partial");
    assert_eq!(
        sync_item(&f, &json!({ "phase": "after", "id": "c2", "other": "oi" })).unwrap()["status"],
        "open"
    );
}

#[test]
fn sync_writes_nothing_when_nothing_changes() {
    let f = with_item(&[("c1", "50.00")], "69.00", "partial");
    sync_item(&f, &json!({ "phase": "after", "id": "c1", "other": "oi" })).unwrap();
    assert!(f.system_orders.borrow().is_empty());
    // the right number in the wrong currency is rewritten
    let mut f = with_item(&[("c1", "50.00")], "69.00", "partial");
    f.objects.get_mut("oi").unwrap()["parts"][0]["attributes"]["openAmount"] =
        json!({ "amount": "69.00", "currency": "USD" });
    sync_item(&f, &json!({ "phase": "after", "id": "c1", "other": "oi" })).unwrap();
    assert_eq!(
        f.system_orders.borrow()[0][0]["types"][OPEN_ITEM]["openAmount"],
        eur("69.00")
    );
}

#[test]
fn sync_refuses_too_much_and_reversing_too_much() {
    let f = with_item(&[("c1", "100.00"), ("c2", "20.00")], "19.00", "partial");
    assert_eq!(
        error_id(
            &sync_item(&f, &json!({ "phase": "after", "id": "c2", "other": "oi" })).unwrap_err()
        ),
        "accounting.overcleared"
    );
    let f = with_item(&[("c1", "-1.00")], "119.00", "open");
    assert_eq!(
        error_id(
            &sync_item(&f, &json!({ "phase": "after", "id": "c1", "other": "oi" })).unwrap_err()
        ),
        "accounting.overcleared"
    );
}

#[test]
fn sync_refuses_another_currency() {
    let mut f = with_item(&[("c1", "50.00")], "119.00", "open");
    f.objects.get_mut("c1").unwrap()["parts"][0]["attributes"]["amount"] =
        json!({ "amount": "50", "currency": "USD" });
    assert_eq!(
        error_id(
            &sync_item(&f, &json!({ "phase": "after", "id": "c1", "other": "oi" })).unwrap_err()
        ),
        "accounting.bad_clearing"
    );
}

#[test]
fn check_clearing_accepts_a_payment_on_the_same_account() {
    let f = with_item(&[("c1", "50.00")], "69.00", "partial");
    check_clearing(&f, &tx("c1", &["create"])).unwrap();
}

#[test]
fn check_clearing_refuses_what_does_not_fit() {
    // debit line, other account, draft entry
    for (by, change) in [("p1", None), ("i2", None), ("p2", Some("draft"))] {
        let mut f = with_item(&[("c1", "50.00")], "69.00", "partial");
        f.objects.get_mut("c1").unwrap()["references"]["by"] = json!([by]);
        if let Some(status) = change {
            f.objects.get_mut("pay").unwrap()["parts"][0]["attributes"]["status"] = json!(status);
        }
        let e = check_clearing(&f, &tx("c1", &["create"])).unwrap_err();
        assert_eq!(error_id(&e), "accounting.bad_clearing", "{by}: {e}");
    }
    let mut f = with_item(&[("c1", "50.00")], "69.00", "partial");
    f.objects.get_mut("c1").unwrap()["references"]["by"] = json!([]);
    assert_eq!(
        error_id(&check_clearing(&f, &tx("c1", &["create"])).unwrap_err()),
        "accounting.bad_clearing"
    );
}

#[test]
fn clear_takes_the_smaller_amount_by_default() {
    let f = with_item(&[], "119.00", "open");
    let out = clear(
        &f,
        &json!({ "item": "oi", "line": "p2", "date": "2026-12-01" }),
    )
    .unwrap();
    assert_eq!(out["amount"], eur("50.00"));
    let orders = f.orders.borrow();
    let ops = orders[0].as_array().unwrap();
    assert_eq!(ops[0]["types"][CLEARING]["amount"], eur("50.00"));
    assert_eq!(ops[0]["types"][CLEARING]["date"], "2026-12-01");
    // in the room `accounting`, wherever the item lies
    assert_eq!(ops[0]["room"], "room-acc");
    assert!(
        ops.iter()
            .any(|o| o["reference"] == "accounting:Clearing.item" && o["to"] == "oi")
    );
    assert!(
        ops.iter()
            .any(|o| o["reference"] == "accounting:Clearing.by" && o["to"] == "p2")
    );
}

#[test]
fn clear_checks_amounts_and_params() {
    let mut f = with_item(&[("c1", "100.00")], "19.00", "partial");
    f.objects.get_mut("p2").unwrap()["parts"][0]["attributes"]["amount"] = eur("200.00");
    f.objects.get_mut("p2").unwrap()["references"]["clearings"] = json!(["c1"]);
    assert_eq!(
        error_id(&clear(&f, &json!({ "item": "oi", "line": "p2", "amount": "20" })).unwrap_err()),
        "accounting.overcleared"
    );
    assert_eq!(
        error_id(&clear(&f, &json!({ "item": "oi", "line": "p2", "amount": "-101" })).unwrap_err()),
        "accounting.overcleared"
    );
    clear(&f, &json!({ "item": "oi", "line": "p2", "amount": "-100" })).unwrap();
    assert_eq!(
        error_id(&clear(&f, &json!({ "item": "oi" })).unwrap_err()),
        "accounting.missing_id"
    );
    assert_eq!(
        error_id(&clear(&f, &json!({ "item": "inv", "line": "p2" })).unwrap_err()),
        "accounting.not_an_item"
    );
    assert_eq!(
        error_id(&clear(&f, &json!({ "item": "oi", "line": "p1" })).unwrap_err()),
        "accounting.bad_clearing"
    );
}

/// `with_item` where the payment line `p2` (50.00) already carries the clearings given.
fn paid(clearings: &[(&str, &str)], open: &str, status: &str) -> Fake {
    let mut f = with_item(clearings, open, status);
    let ids: Vec<&str> = clearings.iter().map(|(id, _)| *id).collect();
    f.objects.get_mut("p2").unwrap()["references"]["clearings"] = json!(ids);
    f
}

#[test]
fn a_payment_line_clears_at_most_its_amount() {
    // 30 of the 50 are used: the default takes the 20 left, more is refused
    let f = paid(&[("c1", "30.00")], "89.00", "partial");
    assert_eq!(
        clear(&f, &json!({ "item": "oi", "line": "p2" })).unwrap()["amount"],
        eur("20.00")
    );
    assert_eq!(
        error_id(&clear(&f, &json!({ "item": "oi", "line": "p2", "amount": "21" })).unwrap_err()),
        "accounting.line_exhausted"
    );
    let f = paid(&[("c1", "50.00")], "69.00", "partial");
    assert_eq!(
        error_id(&clear(&f, &json!({ "item": "oi", "line": "p2" })).unwrap_err()),
        "accounting.bad_clearing"
    );
    // on the end state as well
    let f = paid(&[("c1", "30.00"), ("c2", "30.00")], "59.00", "partial");
    assert_eq!(
        error_id(&check_clearing(&f, &tx("c2", &["create"])).unwrap_err()),
        "accounting.line_exhausted"
    );
}

#[test]
fn an_empty_due_date_falls_back_to_the_document_date() {
    let mut f = ledger();
    f.objects.get_mut("inv").unwrap()["parts"][0]["attributes"]["dueDate"] = Value::Null;
    open_items(&f, &json!({ "phase": "after", "id": "inv" })).unwrap();
    assert_eq!(
        f.system_orders.borrow()[0][0]["types"][OPEN_ITEM]["dueDate"],
        "2026-11-29"
    );
}

#[test]
fn hooks_refuse_direct_calls() {
    let f = ledger();
    for e in [
        open_items(&f, &json!({ "id": "inv" })),
        sync_item(&f, &json!({ "id": "c1" })),
        check_clearing(&f, &json!({ "id": "c1" })),
        check_item(&f, &json!({ "id": "oi" })),
    ] {
        assert_eq!(error_id(&e.unwrap_err()), "accounting.hook_only");
    }
}

#[test]
fn hooks_read_as_the_carrier() {
    // the caller cannot read the second clearing; the sum must still count it
    let mut f = with_item(&[("c1", "50.00"), ("c2", "69.00")], "69.00", "partial");
    f.hidden.push("c2".into());
    assert_eq!(
        sync_item(&f, &json!({ "phase": "after", "id": "c1", "other": "oi" })).unwrap()["status"],
        "cleared"
    );
    // and a finalized entry the caller cannot read still gets its open item
    let mut f = ledger();
    f.hidden.push("inv".into());
    assert_eq!(
        open_items(&f, &json!({ "phase": "after", "id": "inv" })).unwrap()["created"],
        1
    );
}

#[test]
fn debits_of_zero_or_less_make_no_items() {
    let mut f = ledger();
    f.objects.get_mut("i1").unwrap()["parts"][0]["attributes"]["amount"] = eur("0.00");
    assert_eq!(
        open_items(&f, &json!({ "phase": "after", "id": "inv" })).unwrap()["created"],
        0
    );
    f.objects.get_mut("i1").unwrap()["parts"][0]["attributes"]["amount"] = eur("-5.00");
    assert_eq!(
        open_items(&f, &json!({ "phase": "after", "id": "inv" })).unwrap()["created"],
        0
    );
}

#[test]
fn a_reversal_is_bounded_per_item_and_line() {
    // line p2 (raised to 100) cleared 50 on oi and 50 on another item: reversing 100 on oi is refused
    let mut f = paid(&[("c1", "50.00")], "69.00", "partial");
    f.objects.get_mut("p2").unwrap()["parts"][0]["attributes"]["amount"] = eur("100.00");
    f.objects.insert(
        "c9".into(),
        obj(
            CLEARING,
            json!({ "amount": eur("50.00") }),
            json!({ "item": ["other"], "by": ["p2"] }),
        ),
    );
    f.objects.get_mut("p2").unwrap()["references"]["clearings"] = json!(["c1", "c9"]);
    assert_eq!(
        error_id(&clear(&f, &json!({ "item": "oi", "line": "p2", "amount": "-100" })).unwrap_err()),
        "accounting.overcleared"
    );
    clear(&f, &json!({ "item": "oi", "line": "p2", "amount": "-50" })).unwrap();
    // on the end state as well
    f.objects.insert(
        "c2".into(),
        obj(
            CLEARING,
            json!({ "amount": eur("-60.00") }),
            json!({ "item": ["oi"], "by": ["p2"] }),
        ),
    );
    f.objects.get_mut("oi").unwrap()["references"]["clearings"] = json!(["c1", "c2"]);
    f.objects.get_mut("oi").unwrap()["parts"][0]["attributes"]["amount"] = eur("119.00");
    let e = check_clearing(&f, &tx("c2", &["create"])).unwrap_err();
    assert_eq!(error_id(&e), "accounting.overcleared", "{e}");
}

#[test]
fn clear_keeps_the_decimal_places_of_the_item() {
    let f = paid(&[], "119.00", "open");
    assert_eq!(
        error_id(
            &clear(
                &f,
                &json!({ "item": "oi", "line": "p2", "amount": "10.005" })
            )
            .unwrap_err()
        ),
        "accounting.bad_clearing"
    );
}

#[test]
fn an_unreadable_line_is_not_readable_not_another_account() {
    let mut f = paid(&[], "119.00", "open");
    f.hidden.push("p2".into());
    assert_eq!(
        error_id(&clear(&f, &json!({ "item": "oi", "line": "p2" })).unwrap_err()),
        "accounting.not_readable"
    );
}

#[test]
fn an_open_item_keeps_its_debtor_and_line() {
    let f = with_item(&[], "119.00", "open");
    check_item(&f, &tx("oi", &["create"])).unwrap();
    // moved to another debtor
    let mut f = with_item(&[], "119.00", "open");
    f.objects.get_mut("oi").unwrap()["references"]["debtor"] = json!(["q"]);
    assert_eq!(
        error_id(&check_item(&f, &tx("oi", &["link"])).unwrap_err()),
        "accounting.item_fixed"
    );
    // debtor removed
    let mut f = with_item(&[], "119.00", "open");
    f.objects.get_mut("oi").unwrap()["references"]["debtor"] = json!([]);
    assert_eq!(
        error_id(&check_item(&f, &tx("oi", &["unlink"])).unwrap_err()),
        "accounting.item_fixed"
    );
    // moved to a line of a draft
    let mut f = with_item(&[], "119.00", "open");
    f.objects.get_mut("inv").unwrap()["parts"][0]["attributes"]["status"] = json!("draft");
    assert_eq!(
        error_id(&check_item(&f, &tx("oi", &["update"])).unwrap_err()),
        "accounting.item_fixed"
    );
}

#[test]
fn an_open_item_keeps_the_amounts_of_its_line_and_clearings() {
    // consistent: 50 of 119 cleared
    let f = with_item(&[("c1", "50.00")], "69.00", "partial");
    check_item(&f, &tx("oi", &["update"])).unwrap();
    // open amount and status written by hand
    for (open, status) in [
        ("0.00", "cleared"),
        ("69.00", "cleared"),
        ("119.00", "partial"),
    ] {
        let f = with_item(&[("c1", "50.00")], open, status);
        assert_eq!(
            error_id(&check_item(&f, &tx("oi", &["update"])).unwrap_err()),
            "accounting.item_fixed",
            "{open} {status}"
        );
    }
    // amount differs from the line
    let mut f = with_item(&[], "100.00", "open");
    f.objects.get_mut("oi").unwrap()["parts"][0]["attributes"]["amount"] = eur("100.00");
    assert_eq!(
        error_id(&check_item(&f, &tx("oi", &["update"])).unwrap_err()),
        "accounting.item_fixed"
    );
}

#[test]
fn the_amounts_of_an_open_item_count_with_their_currency_and_scale() {
    let update = tx("oi", &["update"]);
    // accepted: fully cleared; cleared and reversed again; the same amount written with another scale
    check_item(
        &with_item(&[("c1", "50.00"), ("c2", "69.00")], "0.00", "cleared"),
        &update,
    )
    .unwrap();
    check_item(
        &with_item(&[("c1", "50.00"), ("c2", "-50.00")], "119.00", "open"),
        &update,
    )
    .unwrap();
    let mut f = with_item(&[], "119", "open");
    f.objects.get_mut("oi").unwrap()["parts"][0]["attributes"]["amount"] = eur("119");
    check_item(&f, &update).unwrap();
    // refused: open amount in another currency, the item's amount in another currency
    let mut f = with_item(&[("c1", "50.00")], "69.00", "partial");
    f.objects.get_mut("oi").unwrap()["parts"][0]["attributes"]["openAmount"] =
        json!({ "amount": "69.00", "currency": "USD" });
    assert_eq!(
        error_id(&check_item(&f, &update).unwrap_err()),
        "accounting.item_fixed"
    );
    let mut f = with_item(&[], "119.00", "open");
    f.objects.get_mut("oi").unwrap()["parts"][0]["attributes"]["amount"] =
        json!({ "amount": "119.00", "currency": "USD" });
    assert_eq!(
        error_id(&check_item(&f, &update).unwrap_err()),
        "accounting.item_fixed"
    );
    // refused: the line's amount is missing, so nothing matches it
    let mut f = with_item(&[], "119.00", "open");
    f.objects.get_mut("i1").unwrap()["parts"][0]["attributes"]
        .as_object_mut()
        .unwrap()
        .remove("amount");
    assert_eq!(
        error_id(&check_item(&f, &update).unwrap_err()),
        "accounting.item_fixed"
    );
    // refused: open amount or status missing
    for key in ["openAmount", "status"] {
        let mut f = with_item(&[], "119.00", "open");
        f.objects.get_mut("oi").unwrap()["parts"][0]["attributes"]
            .as_object_mut()
            .unwrap()
            .remove(key);
        assert_eq!(
            error_id(&check_item(&f, &update).unwrap_err()),
            "accounting.item_fixed",
            "{key}"
        );
    }
}

#[test]
fn backfill_makes_the_missing_items_for_the_chief_only() {
    let f = ledger();
    let out = backfill(&f, &json!({})).unwrap();
    assert_eq!(out["created"], 1);
    assert_eq!(out["entries"], 2);
    let mut f = ledger();
    f.may_write = false;
    assert_eq!(
        error_id(&backfill(&f, &json!({})).unwrap_err()),
        "accounting.not_allowed"
    );
    assert!(f.system_orders.borrow().is_empty());
}

#[test]
fn a_clearing_in_fractions_of_a_cent_is_refused_on_the_end_state() {
    let f = paid(&[("c1", "10.005")], "108.995", "partial");
    assert_eq!(
        error_id(&check_clearing(&f, &tx("c1", &["create"])).unwrap_err()),
        "accounting.bad_clearing"
    );
}

#[test]
fn clearing_the_same_pair_twice_in_one_order_names_the_clearings_apart() {
    let mut f = with_item(&[], "119.00", "open");
    clear(
        &f,
        &json!({ "item": "oi", "line": "p2", "amount": "20.00" }),
    )
    .unwrap();
    let first = f.orders.borrow()[0][0]["ref"].clone();
    // the kernel applies the first clearing in the open order: the item now shows it
    f.objects.insert(
        "c-first".into(),
        obj(
            CLEARING,
            json!({ "amount": eur("20.00") }),
            json!({ "item": ["oi"], "by": ["p2"] }),
        ),
    );
    f.objects.get_mut("oi").unwrap()["references"]["clearings"] = json!(["c-first"]);
    clear(
        &f,
        &json!({ "item": "oi", "line": "p2", "amount": "10.00" }),
    )
    .unwrap();
    let second = f.orders.borrow()[1][0]["ref"].clone();
    assert_ne!(first, second);
}

#[test]
fn a_clerk_clears_an_item_whose_entry_they_cannot_read() {
    // the invoice was booked in the room `accounting`, the payment at the clerk's desk
    let mut f = with_item(&[], "119.00", "open");
    f.hidden = vec!["inv".into(), "i1".into(), "i2".into(), "i3".into()];
    let out = clear(&f, &json!({ "item": "oi", "line": "p2" })).unwrap();
    assert_eq!(out["amount"], eur("50.00"));
    assert_eq!(f.orders.borrow().len(), 1, "the clearing is the caller's");
    // the module holds the line and the item, and writes nothing
    let orders = f.system_orders.borrow();
    assert!(
        orders
            .iter()
            .flat_map(|o| o.as_array().unwrap())
            .all(|o| o["op"] == "hold")
    );
}

#[test]
fn clear_needs_an_item_and_a_line_the_caller_reads() {
    let mut f = with_item(&[], "119.00", "open");
    f.hidden = vec!["p2".into()];
    let e = clear(&f, &json!({ "item": "oi", "line": "p2" })).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_readable");
    f.hidden = vec!["oi".into()];
    let e = clear(&f, &json!({ "item": "oi", "line": "p2" })).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_an_item");
    assert!(f.orders.borrow().is_empty());
}

#[test]
fn clear_counts_clearings_the_caller_cannot_read() {
    // 20 of the payment of 50 are used, by a clearing the caller does not see
    let mut f = with_item(&[("c1", "20.00")], "99.00", "partial");
    f.objects.get_mut("p2").unwrap()["references"]["clearings"] = json!(["c1"]);
    f.hidden = vec!["inv".into(), "i1".into(), "c1".into()];
    let out = clear(&f, &json!({ "item": "oi", "line": "p2" })).unwrap();
    assert_eq!(out["amount"], eur("30.00"));
    let orders = f.orders.borrow();
    assert_eq!(
        orders[0][0]["ref"],
        crate::rooms::local_name("clearing", "oi:p2:1")
    );
}

#[test]
fn clear_asks_for_the_item_and_the_line_not_for_a_foreign_part() {
    let mut f = with_item(&[], "119.00", "open");
    f.hidden_parts = vec![("oi".into(), OPEN_ITEM.into())];
    let huge = json!({ "item": "oi", "line": "p2", "amount": "999999" });
    let e = clear(&f, &huge).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_an_item");
    assert!(!e.contains("119"), "the open amount stays unknown");
    // a debit line the caller cannot read is not told apart from any other
    f.hidden_parts = vec![("p1".into(), LINE.into())];
    let e = clear(&f, &json!({ "item": "oi", "line": "p1" })).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_readable");
}
