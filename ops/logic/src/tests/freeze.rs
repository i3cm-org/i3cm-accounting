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
    upgrade(&f, &json!({ "on": "activate" })).unwrap();
    end_order(&mut f);
    let out = upgrade(&f, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["frozenEntries"], 0);
    assert_eq!(out["frozenClearings"], 0);
    assert!(f.orders.borrow().is_empty());
}

#[test]
fn upgrade_names_several_issuers_and_deletes_none() {
    let mut f = with_item(&[], "69.00", "open");
    f.objects.get_mut("y").unwrap()["references"]["room"] = json!(["room-y"]);
    let out = upgrade(&f, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["issuers"], json!([]));
    for id in ["iss1", "iss2"] {
        f.objects.insert(
            id.into(),
            obj(ISSUER, json!({ "name": id, "country": "DE" }), json!({})),
        );
    }
    f.orders.borrow_mut().clear();
    let out = upgrade(&f, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["issuers"], json!(["iss1", "iss2"]));
    let deleted = f
        .orders
        .borrow()
        .iter()
        .flat_map(|o| o.as_array().cloned().unwrap_or_default())
        .any(|op| op["op"] == "delete");
    assert!(!deleted);
}

/// The orders that link an issuer's `module`.
fn module_links(f: &Fake) -> Vec<Value> {
    f.orders
        .borrow()
        .iter()
        .flat_map(|o| o.as_array().cloned().unwrap_or_default())
        .filter(|op| op["reference"] == "base:ModuleConfig.module")
        .collect()
}

/// `with_item` with one issuer and the module objects of `accounting` and another module.
fn with_issuer() -> Fake {
    let mut f = with_item(&[("c1", "50.00")], "69.00", "partial");
    f.objects.get_mut("y").unwrap()["references"]["room"] = json!(["room-y"]);
    f.objects.insert(
        "iss".into(),
        obj(ISSUER, json!({ "name": "A", "country": "DE" }), json!({})),
    );
    // another module's object sorts first: the lookup has to go by name
    f.objects.insert(
        "a-mod".into(),
        obj("base:Module", json!({ "name": "members" }), json!({})),
    );
    f.objects.insert(
        "mod".into(),
        obj("base:Module", json!({ "name": "accounting" }), json!({})),
    );
    f.may_write = true;
    f
}

#[test]
fn upgrade_links_the_module_of_a_single_issuer_once() {
    let mut f = with_issuer();
    let out = upgrade(&f, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["moduleLinked"], true);
    assert_eq!(out["moduleLinkSkipped"], Value::Null);
    let links = module_links(&f);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0]["from"], "iss");
    assert_eq!(links[0]["to"], "mod");
    // linked now: a second run leaves it alone
    f.objects.get_mut("iss").unwrap()["references"]["module"] = json!(["mod"]);
    f.orders.borrow_mut().clear();
    let out = upgrade(&f, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["moduleLinked"], false);
    assert_eq!(out["moduleLinkSkipped"], "linked_already");
    assert!(module_links(&f).is_empty());
}

#[test]
fn a_link_the_kernel_would_refuse_is_not_tried() {
    for art in ["write@base:ModuleConfig", "read@base:Module"] {
        let mut f = with_issuer();
        // a link order would fail and abort the whole upgrade; it must not be sent
        f.refuse_reference = Some("base:ModuleConfig.module".into());
        f.refuse_may = vec![art.into()];
        let out = upgrade(&f, &json!({ "on": "upgrade" })).unwrap();
        assert_eq!(out["moduleLinked"], false, "{art}");
        assert_eq!(out["moduleLinkSkipped"], "not_permitted", "{art}");
        assert!(!f.poisoned.get(), "{art}");
        assert!(module_links(&f).is_empty());
        // the other parts ran all the same
        assert_eq!(out["frozenEntries"], 2);
        assert_eq!(out["frozenClearings"], 1);
    }
}

#[test]
fn without_the_module_object_nothing_is_linked() {
    let mut f = with_issuer();
    f.objects.remove("mod");
    let out = upgrade(&f, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["moduleLinkSkipped"], "no_module_object");
    assert!(module_links(&f).is_empty());
}

#[test]
fn upgrade_links_no_module_with_several_issuers() {
    let mut f = with_issuer();
    f.objects.insert(
        "iss2".into(),
        obj(ISSUER, json!({ "name": "B", "country": "DE" }), json!({})),
    );
    let out = upgrade(&f, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["moduleLinked"], false);
    assert_eq!(out["moduleLinkSkipped"], "several_issuers");
    assert!(module_links(&f).is_empty());
}

#[test]
fn seal_refuses_an_entry_the_carrier_cannot_read() {
    let f = books("finalized", "open", &BALANCED);
    let e = seal(&f, &json!({ "phase": "after", "id": "elsewhere" })).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_sealable");
    assert!(f.system_orders.borrow().is_empty());
}

#[test]
fn upgrade_pages_through_many_entries_and_freezes_in_chunks() {
    let mut f = Fake::default();
    for i in 0..1201 {
        f.objects
            .insert(format!("e{i:04}"), entry("finalized", &[]));
    }
    f.objects.insert("d".into(), entry("draft", &[]));
    let out = upgrade(&f, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["frozenEntries"], 1201);
    let sizes: Vec<usize> = f
        .orders
        .borrow()
        .iter()
        .map(|o| o.as_array().unwrap().len())
        .collect();
    assert_eq!(sizes, vec![500, 500, 201]);
    let mut ids = frozen(&f.orders.borrow());
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 1201);
    // three pages of entries, one of clearings
    let queries = f.queries.borrow();
    assert_eq!(queries.iter().filter(|q| q.as_str() == ENTRY).count(), 3);
    assert_eq!(queries.iter().filter(|q| q.as_str() == CLEARING).count(), 1);
}
