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
        json!({ "reverses": ["o"], "issuedBy": ["u"] }),
    );
    let ops = copied(&f, json!({ "clonedFrom": "s" }));
    assert_eq!(
        ops[0]["types"][ENTRY],
        json!({ "status": "draft", "invoiceState": null })
    );
    let ends: Vec<_> = ops[1..].iter().map(|o| (&o["op"], &o["end"])).collect();
    assert_eq!(
        json!(ends),
        json!([["unlink", "reverses"], ["unlink", "issuedBy"]])
    );
}

#[test]
fn an_entry_that_is_no_copy_stays_as_it_is() {
    let f = with(&[], json!({}));
    assert!(copied(&f, json!({})).is_empty());
    assert!(draft_copy(&f, &json!({ "id": "e", "clonedFrom": "s" })).is_err());
}

#[test]
fn the_copy_of_an_entry_of_a_closed_year_goes_to_the_open_one() {
    let mut f = with(&[], json!({ "clonedFrom": ["s"] }));
    f.objects.insert("y".into(), year("closed"));
    let leave = json!({ "phase": "before", "id": "e", "end": "fiscalYear", "other": "y" });
    assert!(guard_year(&f, &leave).is_err());
    let e = draft_copy(
        &f,
        &json!({ "phase": "after", "id": "e", "clonedFrom": "s" }),
    )
    .unwrap_err();
    assert_eq!(error_id(&e), "accounting.no_open_year");
    let mut open = year("open");
    open["parts"][0]["attributes"]["startDate"] = json!("2026-01-01");
    open["parts"][0]["attributes"]["endDate"] = json!("2026-12-31");
    f.objects.insert("y2".into(), open);
    let ops = copied(&f, json!({ "clonedFrom": "s" }));
    assert_eq!(ops[0]["types"][ENTRY]["postingDate"], "2026-12-25");
    assert_eq!(ops[1]["end"], "fiscalYear");
    assert_eq!(ops[2]["to"], "y2");
    f.objects.get_mut("e").unwrap()["parts"][0]["attributes"]["status"] = json!("draft");
    guard_year(&f, &leave).unwrap();
    // an entry that is no copy stays in its closed year
    f.objects.get_mut("e").unwrap()["references"]["clonedFrom"] = json!([]);
    assert!(guard_year(&f, &leave).is_err());
}

#[test]
fn a_clearing_is_not_copied() {
    let view = json!({ "references": { "clonedFrom": ["c"] } });
    let e = crate::copying::no_copy("c2", &view).unwrap_err();
    assert_eq!(error_id(&e), "accounting.not_clonable");
    crate::copying::no_copy("c2", &json!({ "references": {} })).unwrap();
}
