use super::items::{obj, with_item};
use super::*;
use crate::freeze::*;

/// What the orders froze, in order.
fn frozen(orders: &[Value]) -> Vec<String> {
    orders
        .iter()
        .flat_map(|o| o.as_array().cloned().unwrap_or_default())
        .filter(|op| op["op"] == "freeze")
        .filter_map(|op| op["id"].as_str().map(String::from))
        .collect()
}

/// The kernel's end of the order: what was marked is frozen now.
fn end_order(f: &mut Fake) {
    let ids = frozen(&f.orders.borrow());
    for id in ids {
        f.objects.get_mut(&id).unwrap()["frozen"] = json!(true);
    }
    f.orders.borrow_mut().clear();
}

// --- seal

#[test]
fn seal_freezes_a_finalized_entry_as_the_carrier() {
    let mut f = books("finalized", "open", &BALANCED);
    f.hidden.push("e".into());
    let out = seal(&f, &json!({ "phase": "after", "on": "enter", "filter": "@finalized", "type": ENTRY, "id": "e" })).unwrap();
    assert_eq!(out["sealed"], true);
    assert!(f.orders.borrow().is_empty());
    assert_eq!(frozen(&f.system_orders.borrow()), vec!["e".to_string()]);
}

#[test]
fn seal_leaves_drafts_and_frozen_entries_alone() {
    let f = books("draft", "open", &BALANCED);
    seal(&f, &json!({ "phase": "after", "id": "e" })).unwrap();
    let mut g = books("finalized", "open", &BALANCED);
    g.objects.get_mut("e").unwrap()["frozen"] = json!(true);
    seal(&g, &json!({ "phase": "after", "id": "e" })).unwrap();
    assert!(f.system_orders.borrow().is_empty() && g.system_orders.borrow().is_empty());
}

#[test]
fn seal_and_upgrade_refuse_direct_calls() {
    let f = books("finalized", "open", &BALANCED);
    assert_eq!(
        error_id(&seal(&f, &json!({ "id": "e" })).unwrap_err()),
        "accounting.hook_only"
    );
    assert_eq!(
        error_id(&upgrade(&f, &json!({})).unwrap_err()),
        "accounting.hook_only"
    );
    assert!(f.system_orders.borrow().is_empty() && f.orders.borrow().is_empty());
}

// --- checkEntry on freezing

#[test]
fn freezing_a_draft_is_refused() {
    let f = books("draft", "open", &BALANCED);
    let e = check_entry(&f, &tx("e", &["freeze"])).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_finalized");
}

#[test]
fn freezing_checks_the_status_only() {
    let f = books("finalized", "open", &BALANCED);
    check_entry(&f, &tx("e", &["freeze"])).unwrap();
    // the balance was checked when the entry was finalized; a closed year does not stop it either
    let mut f = books("finalized", "closed", &[("debit", "1", "EUR")]);
    f.hidden.push("e".into());
    check_entry(&f, &tx("e", &["freeze"])).unwrap();
}

// --- upgrade

#[test]
fn upgrade_freezes_finalized_entries_and_clearings_in_one_go() {
    let mut f = with_item(&[("c1", "50.00")], "69.00", "partial");
    f.objects.insert("d".into(), entry("draft", &[]));
    let out = all_sections(
        &f,
        &json!({ "on": "upgrade", "module": "accounting", "from": "0.3.1", "to": "0.4.0" }),
    )
    .unwrap();
    assert_eq!(out["frozenEntries"], 2);
    assert_eq!(out["frozenClearings"], 1);
    assert!(out.get("unbalanced").is_none());
    let mut ids = frozen(&f.orders.borrow());
    ids.sort();
    assert_eq!(ids, vec!["c1", "inv", "pay"]);
    assert!(f.system_orders.borrow().is_empty());
}

#[test]
fn a_second_upgrade_writes_nothing() {
    let mut f = with_item(&[("c1", "50.00")], "69.00", "partial");
    // the fiscal year has its room already; rooms and assignments are tested with `rooms`
    f.objects.get_mut("y").unwrap()["references"]["room"] = json!(["room-y"]);
    all_sections(&f, &json!({ "on": "activate" })).unwrap();
    end_order(&mut f);
    let out = all_sections(&f, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["frozenEntries"], 0);
    assert_eq!(out["frozenClearings"], 0);
    assert!(f.orders.borrow().is_empty());
}

#[test]
fn upgrade_names_several_issuers_and_deletes_none() {
    let mut f = with_item(&[], "69.00", "open");
    f.objects.get_mut("y").unwrap()["references"]["room"] = json!(["room-y"]);
    let out = all_sections(&f, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["issuers"], json!([]));
    for id in ["iss1", "iss2"] {
        f.objects.insert(
            id.into(),
            obj(ISSUER, json!({ "name": id, "country": "DE" }), json!({})),
        );
    }
    f.orders.borrow_mut().clear();
    let out = all_sections(&f, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["issuers"], json!(["iss1", "iss2"]));
    let deleted = f
        .orders
        .borrow()
        .iter()
        .flat_map(|o| o.as_array().cloned().unwrap_or_default())
        .any(|op| op["op"] == "delete");
    assert!(!deleted);
}

/// Every op the orders of the caller carried.
fn all_ops(f: &Fake) -> Vec<Value> {
    f.orders
        .borrow()
        .iter()
        .flat_map(|o| o.as_array().cloned().unwrap_or_default())
        .collect()
}

#[test]
fn upgrade_writes_nothing_for_the_issuer() {
    let mut f = with_item(&[], "69.00", "open");
    f.objects.get_mut("y").unwrap()["references"]["room"] = json!(["room-y"]);
    f.objects.insert(
        "iss".into(),
        obj(ISSUER, json!({ "name": "A", "country": "DE" }), json!({})),
    );
    let out = all_sections(&f, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["issuers"], json!([]));
    assert!(out.get("moduleUnset").is_none());
    assert!(
        all_ops(&f)
            .iter()
            .all(|op| op["from"] != "iss" && op["id"] != "iss")
    );
}

#[test]
fn seal_refuses_an_entry_the_carrier_cannot_read() {
    let f = books("finalized", "open", &BALANCED);
    let e = seal(&f, &json!({ "phase": "after", "id": "elsewhere" })).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_sealable");
    assert!(f.system_orders.borrow().is_empty());
}

#[test]
fn an_upgrade_freezes_many_entries_in_sections() {
    let mut f = Fake::default();
    for i in 0..230 {
        f.objects
            .insert(format!("e{i:04}"), entry("finalized", &[]));
    }
    f.objects.insert("d".into(), entry("draft", &[]));
    for on in ["activate", "upgrade"] {
        let mut p = json!({ "on": on });
        let mut sizes = vec![];
        let out = loop {
            let out = upgrade(&f, &p).unwrap();
            sizes.push(frozen(&f.orders.borrow()).len());
            end_order(&mut f);
            if out["more"] != true {
                break out;
            }
            p["state"] = out["state"].clone();
        };
        if on == "activate" {
            // full sections first; what finds nothing needs none of its own
            assert_eq!(sizes, [100, 100, 30, 0]);
            assert_eq!(out["frozenEntries"], 230);
        } else {
            // each step looks through the stock with a time limit of its own
            assert_eq!(sizes, [0; 5]);
            assert_eq!(out["frozenEntries"], 0);
        }
        assert!(out.get("step").is_none());
    }
    assert!(f.objects["d"]["frozen"].is_null());
}

#[test]
fn an_activation_with_nothing_to_freeze_is_one_order() {
    let out = upgrade(&Fake::default(), &json!({ "on": "activate" })).unwrap();
    assert!(out.get("more").is_none());
    assert_eq!(out["issuers"], json!([]));
}

#[test]
fn an_upgrade_from_a_version_that_froze_everything_does_not_look_for_more() {
    for (from, looks) in [
        ("0.4.0", true),
        ("0.5.0", true),
        ("0.5.1", false),
        ("0.13.0", false),
        ("1.0.0-beta.1", false),
        ("unknown", true),
    ] {
        let f = Fake::default();
        all_sections(&f, &json!({ "on": "upgrade", "from": from })).unwrap();
        assert_eq!(
            f.queries.borrow().iter().any(|q| q == ENTRY),
            looks,
            "{from}"
        );
    }
}

/// The fake does not freeze by itself: the next section finds the same entries again.
#[test]
fn an_upgrade_that_gets_nowhere_ends() {
    let mut f = Fake::default();
    for i in 0..150 {
        f.objects
            .insert(format!("e{i:04}"), entry("finalized", &[]));
    }
    let e = all_sections(&f, &json!({ "on": "upgrade" })).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_frozen");
}
