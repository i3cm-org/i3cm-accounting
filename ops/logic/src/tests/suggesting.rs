use super::payables::{eur, owed};
use super::*;
use crate::suggesting::suggest;

/// The payable `oi` of 119.00 for the invoice `RE 2026-17`, and `other` of the same amount, due earlier.
fn two() -> Fake {
    let mut f = owed("119.00", "open", &[]);
    f.objects.get_mut("i1").unwrap()["references"]["openItem"] = json!(["oi"]);
    f.objects.get_mut("inv").unwrap()["parts"][0]["attributes"]["documentNumber"] =
        json!("RE 2026-17");
    let i = &mut f.objects.get_mut("oi").unwrap()["parts"][0]["attributes"];
    i["dueDate"] = json!("2026-12-20");
    i["direction"] = json!("payable");
    let mut other = f.objects["oi"].clone();
    other["parts"][0]["attributes"]["dueDate"] = json!("2026-12-01");
    // as the line had it, and nothing cleared yet
    other["parts"][0]["attributes"]["openAmount"] = json!({ "amount": "119", "currency": "EUR" });
    f.objects.insert("other".into(), other);
    let k = f.objects.get_mut("k").unwrap();
    k["parts"][0]["attributes"]["iban"] = json!("DE89 3704 0044 0532 0130 00");
    k["references"]["payables"] = json!(["oi"]);
    f
}

fn found(f: &Fake, mut q: Value) -> Vec<(String, Value)> {
    q["direction"] = json!("payable");
    let out = suggest(f, &q).unwrap();
    out["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (i["item"].as_str().unwrap().to_string(), i["by"].clone()))
        .collect()
}

#[test]
fn the_document_number_in_the_text_comes_first() {
    let f = two();
    let q = json!({ "text": "Rechnung Nr.:RE 2026-17, danke", "amount": eur("119.00") });
    assert_eq!(
        found(&f, q),
        [
            ("oi".into(), json!(["documentNumber", "amount"])),
            ("other".into(), json!(["amount"]))
        ]
    );
    // broken by the bank in the middle of the number
    let mut f = two();
    f.objects.get_mut("inv").unwrap()["parts"][0]["attributes"]["documentNumber"] =
        json!("RE2026-17");
    assert_eq!(found(&f, json!({ "text": "RE202 6-17" })).len(), 1);
    assert_eq!(found(&f, json!({ "text": "Beitrag Dezember" })).len(), 0);
}

#[test]
fn the_bank_account_counts_more_than_the_amount() {
    let f = two();
    let q = json!({ "iban": "de89370400440532013000", "amount": eur("119") });
    assert_eq!(
        found(&f, q),
        [
            ("oi".into(), json!(["iban", "amount"])),
            ("other".into(), json!(["amount"]))
        ]
    );
}

#[test]
fn equal_amounts_come_by_due_date_and_the_answer_says_if_there_are_more() {
    let f = two();
    let q = json!({ "amount": eur("119.00"), "direction": "payable", "limit": 1 });
    let out = suggest(&f, &q).unwrap();
    assert_eq!(
        (&out["items"][0]["item"], &out["more"]),
        (&json!("other"), &json!(true))
    );
}

#[test]
fn settled_hidden_and_opposite_items_are_left_out() {
    let mut f = two();
    f.hidden.push("oi".into());
    let q = json!({ "text": "RE 2026-17" });
    assert!(
        found(&f, q.clone()).is_empty(),
        "the caller does not read it"
    );
    f.hidden.clear();
    f.objects.get_mut("oi").unwrap()["parts"][0]["attributes"]["status"] = json!("cleared");
    assert!(found(&f, q.clone()).is_empty());
    let f = two();
    assert_eq!(suggest(&f, &q).unwrap()["items"], json!([]), "a payable");
}

#[test]
fn a_search_names_something_to_look_for() {
    let f = two();
    for q in [
        json!({}),
        json!({ "text": " " }),
        json!({ "amount": "119.00" }),
        json!({ "amount": eur("-1") }),
        json!({ "text": "x1", "direction": "both" }),
    ] {
        assert_eq!(
            error_id(&suggest(&f, &q).unwrap_err()),
            "accounting.bad_search"
        );
    }
}
