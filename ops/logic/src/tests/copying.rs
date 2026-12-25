use super::*;
use crate::copying::draft_copy;

fn copied(f: &Fake, more: Value) -> Vec<Value> {
    let mut p = json!({ "phase": "after", "on": "create", "id": "e" });
    for (k, v) in more.as_object().unwrap() {
        p[k] = v.clone();
    }
    draft_copy(f, &p).unwrap();
    let orders = f.orders.borrow();
    orders
        .iter()
        .flat_map(|o| o.as_array().unwrap().clone())
        .collect()
}

fn with(attrs: &[(&str, &str)], references: Value) -> Fake {
    let mut f = books("finalized", "open", &[]);
    let e = f.objects.get_mut("e").unwrap();
    for (k, v) in attrs {
        e["parts"][0]["attributes"][*k] = json!(v);
    }
    for (k, v) in references.as_object().unwrap() {
        e["references"][k] = v.clone();
    }
    f
}

#[test]
fn the_copy_of_a_finalized_entry_is_a_draft() {
    let f = with(
        &[("status", "finalized"), ("invoiceState", "issued")],
        json!({ "reverses": ["o"] }),
    );
    let ops = copied(&f, json!({ "clonedFrom": "s" }));
    assert_eq!(
        ops[0]["types"][ENTRY],
        json!({ "status": "draft", "invoiceState": null })
    );
    assert_eq!(
        ops[1],
        json!({ "op": "unlink", "id": "e", "end": "reverses" })
    );
}

#[test]
fn other_entries_stay_as_they_are() {
    let f = with(&[("status", "finalized")], json!({}));
    assert!(copied(&f, json!({})).is_empty());
    let f = with(
        &[("status", "draft"), ("invoiceState", "pending")],
        json!({}),
    );
    assert!(copied(&f, json!({ "clonedFrom": "s" })).is_empty());
    assert!(draft_copy(&f, &json!({ "id": "e", "clonedFrom": "s" })).is_err());
}

#[test]
fn a_clearing_is_not_copied() {
    let view = json!({ "references": { "clonedFrom": ["c"] } });
    let e = crate::copying::no_copy("c2", &view).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_clonable");
    crate::copying::no_copy("c2", &json!({ "references": {} })).unwrap();
}
