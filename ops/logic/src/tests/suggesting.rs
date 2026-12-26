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
        json!({ "text": "x1", "direction": 7 }),
        json!({ "text": "x1", "limit": "ten" }),
        json!({ "text": "x1", "limit": 0 }),
        json!({ "text": 12345, "amount": eur("1") }),
        json!({ "iban": 1, "text": "x1" }),
    ] {
        assert_eq!(
            error_id(&suggest(&f, &q).unwrap_err()),
            "accounting.bad_search"
        );
    }
}

#[test]
fn a_rare_number_comes_before_a_common_one() {
    let mut f = two();
    // `other` is due earlier, but two entries have its number
    for (entry, line) in [("e1", "l1"), ("e2", "l2")] {
        let mut e = f.objects["inv"].clone();
        e["parts"][0]["attributes"]["documentNumber"] = json!("2026-11");
        e["references"]["lines"] = json!([line]);
        f.objects.insert(entry.into(), e);
        let mut l = f.objects["i1"].clone();
        l["references"]["openItem"] = json!(["other"]);
        f.objects.insert(line.into(), l);
    }
    let items = found(&f, json!({ "text": "2026-11, RE 2026-17" }));
    let ids: Vec<_> = items.iter().map(|(i, _)| i.as_str()).collect();
    assert_eq!(ids, ["oi", "other"]);
}

/// More entries with the number than may be read, none of them with an open item.
#[test]
fn a_number_many_entries_have_is_not_read_without_end() {
    let mut f = two();
    for n in 0..350 {
        let mut e = f.objects["pay"].clone();
        e["parts"][0]["attributes"]["documentNumber"] = json!("2026");
        f.objects.insert(format!("e{n:03}"), e);
    }
    let q = json!({ "text": "RE 2026-17 vom 1. 12. 2026", "direction": "payable" });
    let out = suggest(&f, &q).unwrap();
    assert_eq!(
        (&out["more"], out["items"].as_array().unwrap().len()),
        (&json!(true), 1)
    );
    // a day alone is no document number
    let out = suggest(
        &f,
        &json!({ "text": "re 2026-17, 12", "direction": "payable" }),
    )
    .unwrap();
    assert_eq!(
        (&out["more"], out["items"].as_array().unwrap().len()),
        (&json!(false), 1)
    );
}

#[test]
fn nothing_is_looked_up_for_who_reads_no_open_item() {
    let mut f = two();
    f.hidden = vec!["oi".into(), "other".into()];
    f.queries.borrow_mut().clear();
    assert_eq!(
        suggest(&f, &json!({ "text": "RE 2026-17" })).unwrap()["items"],
        json!([])
    );
    assert_eq!(*f.queries.borrow(), [OPEN_ITEM]);
}
