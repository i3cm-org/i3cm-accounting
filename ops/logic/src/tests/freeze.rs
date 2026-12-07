use super::items::{ledger, with_item};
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
    seal(&g, &json!({ "phase": "after", "id": "gone" })).unwrap();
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
    let e = check_entry(
        &f,
        &json!({ "phase": "commit", "on": "freeze", "type": ENTRY, "id": "e" }),
    )
    .unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_finalized");
}

#[test]
fn freezing_checks_the_status_only() {
    let f = books("finalized", "open", &BALANCED);
    check_entry(
        &f,
        &json!({ "phase": "commit", "on": "freeze", "type": ENTRY, "id": "e" }),
    )
    .unwrap();
    // the balance is the business of the other commit hooks; a closed year does not stop it either
    let mut f = books("finalized", "closed", &[("debit", "1", "EUR")]);
    f.hidden.push("e".into());
    check_entry(
        &f,
        &json!({ "phase": "commit", "on": "freeze", "type": ENTRY, "id": "e" }),
    )
    .unwrap();
}

// --- upgrade

#[test]
fn upgrade_freezes_finalized_entries_and_clearings_in_one_go() {
    let mut f = with_item(&[("c1", "50.00")], "69.00", "partial");
    f.objects.insert("d".into(), entry("draft", &[]));
    let out = upgrade(
        &f,
        &json!({ "on": "upgrade", "module": "accounting", "from": "0.3.1", "to": "0.4.0" }),
    )
    .unwrap();
    assert_eq!(out["frozenEntries"], 2);
    assert_eq!(out["frozenClearings"], 1);
    assert_eq!(out["unbalanced"], json!([]));
    let mut ids = frozen(&f.orders.borrow());
    ids.sort();
    assert_eq!(ids, vec!["c1", "inv", "pay"]);
    assert!(f.system_orders.borrow().is_empty());
}

#[test]
fn a_second_upgrade_writes_nothing() {
    let mut f = with_item(&[("c1", "50.00")], "69.00", "partial");
    upgrade(&f, &json!({ "on": "activate" })).unwrap();
    end_order(&mut f);
    let out = upgrade(&f, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["frozenEntries"], 0);
    assert_eq!(out["frozenClearings"], 0);
    assert!(f.orders.borrow().is_empty());
}

#[test]
fn upgrade_freezes_an_unbalanced_entry_and_names_it() {
    let mut f = ledger();
    f.objects.get_mut("i3").unwrap()["parts"][0]["attributes"]["amount"]["amount"] = json!("9.00");
    let out = upgrade(&f, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["unbalanced"], json!(["inv"]));
    assert_eq!(out["frozenEntries"], 2);
    end_order(&mut f);
    assert_eq!(f.objects["inv"]["frozen"], true);
}
