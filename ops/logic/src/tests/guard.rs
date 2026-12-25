use super::items::obj;
use super::*;
use crate::guard::guard_delete;

fn delete(f: &Fake, t: &str, id: &str) -> Result<Value, String> {
    guard_delete(
        f,
        &json!({ "phase": "before", "on": "delete", "type": t, "id": id, "op": { "op": "delete", "id": id } }),
    )
}

fn refused(f: &Fake, t: &str, id: &str) {
    let e = delete(f, t, id).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_deletable");
    let e: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(e["status"], 409);
    assert_eq!(e["params"], json!({ "id": id, "type": t }));
}

#[test]
fn a_finalized_entry_is_not_deleted_and_who_cannot_read_it_learns_nothing() {
    let mut f = books("finalized", "open", &BALANCED);
    refused(&f, ENTRY, "e");
    f.hidden.push("e".into());
    assert_eq!(
        error_id(&delete(&f, ENTRY, "e").unwrap_err()),
        "object.not_found"
    );
}

#[test]
fn an_object_only_the_caller_reads_is_not_let_through() {
    let mut f = Fake::default();
    // `ledger` reads only the types of its profile
    f.objects
        .insert("x".into(), obj("other:Type", json!({}), json!({})));
    assert_eq!(
        error_id(&delete(&f, ACCOUNT, "x").unwrap_err()),
        "accounting.not_checkable"
    );
}

#[test]
fn a_draft_is_deleted() {
    let f = books("draft", "open", &BALANCED);
    delete(&f, ENTRY, "e").unwrap();
    assert!(f.orders.borrow().is_empty() && f.system_orders.borrow().is_empty());
}

#[test]
fn clearings_and_open_items_are_not_deleted() {
    let mut f = Fake::default();
    f.objects
        .insert("c".into(), obj(CLEARING, json!({}), json!({})));
    f.objects
        .insert("o".into(), obj(OPEN_ITEM, json!({}), json!({})));
    refused(&f, CLEARING, "c");
    refused(&f, OPEN_ITEM, "o");
}

#[test]
fn an_account_goes_only_without_lines_and_a_year_only_without_entries() {
    let mut f = Fake::default();
    for (t, end) in [(ACCOUNT, "lines"), (YEAR, "entries")] {
        f.objects
            .insert("used".into(), obj(t, json!({}), json!({ end: ["x"] })));
        f.objects
            .insert("unused".into(), obj(t, json!({}), json!({})));
        refused(&f, t, "used");
        delete(&f, t, "unused").unwrap();
    }
}

#[test]
fn an_object_nobody_reads_is_not_let_through() {
    let f = Fake::default();
    assert_eq!(
        error_id(&delete(&f, ENTRY, "gone").unwrap_err()),
        "object.not_found"
    );
}

#[test]
fn a_direct_call_is_refused() {
    let f = books("draft", "open", &BALANCED);
    assert_eq!(
        error_id(&guard_delete(&f, &json!({ "type": ENTRY, "id": "e" })).unwrap_err()),
        "accounting.hook_only"
    );
}

#[test]
fn a_debtor_stays_once_a_finalized_entry_names_it() {
    let mut f = books("draft", "open", &BALANCED);
    f.objects.insert(
        "d".into(),
        obj(
            DEBTOR,
            json!({ "country": "DE" }),
            json!({ "entries": ["e"] }),
        ),
    );
    delete(&f, DEBTOR, "d").unwrap();
    f.objects.get_mut("e").unwrap()["parts"][0]["attributes"]["status"] = json!("finalized");
    refused(&f, DEBTOR, "d");
}
