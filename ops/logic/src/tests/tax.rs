use super::items::obj;
use super::*;
use crate::tax::{check_tax_rate, guard_tax_rate, tax_rate};

fn row(class: &str, reason: Value, rate: &str, category: &str, from: &str) -> Value {
    obj(
        TAX_RATE,
        json!({ "taxClass": class, "reason": reason, "rate": rate, "category": category, "validFrom": from }),
        json!({}),
    )
}

/// Standard 19 % since 2007, 16 % for half of 2020, then 19 % again, and one row to come; reduced; none.
fn rates() -> Fake {
    let mut f = Fake::default();
    for (id, r) in [
        ("s07", row("standard", Value::Null, "19", "S", "2007-01-01")),
        ("s20", row("standard", Value::Null, "16", "S", "2020-07-01")),
        ("s21", row("standard", Value::Null, "19", "S", "2021-01-01")),
        (
            "s27",
            row("standard", Value::Null, "20.5", "S", "2027-01-01"),
        ),
        ("r07", row("reduced", Value::Null, "7", "S", "2007-01-01")),
        ("ne", row("none", json!("exempt"), "0", "E", "2007-01-01")),
        ("no", row("none", json!("outside"), "0", "O", "2007-01-01")),
    ] {
        f.objects.insert(id.into(), r);
    }
    f
}

fn ask(f: &Fake, class: &str, reason: Value, date: &str) -> Result<Value, String> {
    tax_rate(
        f,
        &json!({ "taxClass": class, "reason": reason, "date": date }),
    )
}

fn check(f: &Fake, id: &str, kinds: &[&str]) -> Result<Value, String> {
    check_tax_rate(
        f,
        &json!({ "phase": "transaction", "changed": [{ "id": id, "kinds": kinds }] }),
    )
}

fn link(f: &mut Fake, new: &str, old: &str, correction: &str) {
    f.objects.get_mut(new).unwrap()["references"]["replaces"] = json!([old]);
    f.objects.get_mut(new).unwrap()["parts"][0]["attributes"]["correction"] = json!(correction);
    f.objects.get_mut(old).unwrap()["references"]["replacedBy"] = json!([new]);
}

#[test]
fn the_latest_row_begun_on_the_day_holds() {
    let f = rates();
    for (date, id, rate) in [
        ("2007-01-01", "s07", "19.00"),
        ("2020-06-30", "s07", "19.00"),
        ("2020-07-01", "s20", "16.00"),
        ("2020-12-31", "s20", "16.00"),
        ("2026-12-31", "s21", "19.00"),
        ("2027-01-01", "s27", "20.50"),
    ] {
        let a = ask(&f, "standard", Value::Null, date).unwrap();
        assert_eq!(
            (a["id"].as_str(), a["rate"].as_str()),
            (Some(id), Some(rate)),
            "{date}"
        );
        assert_eq!(a["category"], "S");
    }
    assert_eq!(
        ask(&f, "none", json!("exempt"), "2026-12-25").unwrap()["category"],
        "E"
    );
    assert_eq!(
        ask(&f, "none", json!("outside"), "2026-12-25").unwrap()["category"],
        "O"
    );
}

#[test]
fn what_is_not_asked_right_or_not_there_is_refused() {
    let f = rates();
    let id = |r: Result<Value, String>| error_id(&r.unwrap_err());
    assert_eq!(
        id(ask(&f, "standard", Value::Null, "2006-12-31")),
        "accounting.no_tax_rate"
    );
    assert_eq!(
        id(ask(&f, "standard", Value::Null, "31.12.2026")),
        "accounting.bad_date"
    );
    assert_eq!(
        id(ask(&f, "none", Value::Null, "2026-12-25")),
        "accounting.bad_tax_class"
    );
    assert_eq!(
        id(ask(&f, "standard", json!("exempt"), "2026-12-25")),
        "accounting.bad_tax_class"
    );
    assert_eq!(
        id(tax_rate(&f, &json!({ "date": "2026-12-25" }))),
        "accounting.missing_param"
    );
}

#[test]
fn a_row_fits_its_class_and_day() {
    let mut f = rates();
    for (new, want) in [
        (
            row("standard", Value::Null, "0", "S", "2028-01-01"),
            "accounting.bad_tax_rate",
        ),
        (
            row("standard", Value::Null, "19", "O", "2028-01-01"),
            "accounting.bad_tax_rate",
        ),
        (
            row("none", json!("exempt"), "0", "O", "2028-01-01"),
            "accounting.bad_tax_rate",
        ),
        (
            row("none", Value::Null, "0", "E", "2028-01-01"),
            "accounting.bad_tax_class",
        ),
        (
            row("standard", Value::Null, "19", "S", "2027-01-01"),
            "accounting.tax_rate_exists",
        ),
    ] {
        f.objects.insert("x".into(), new);
        assert_eq!(error_id(&check(&f, "x", &["create"]).unwrap_err()), want);
    }
    f.objects.insert(
        "x".into(),
        row("standard", Value::Null, "0", "Z", "2028-01-01"),
    );
    check(&f, "x", &["create"]).unwrap();
    assert!(check_tax_rate(&f, &json!({})).is_err());
}

#[test]
fn a_row_in_force_stays_and_a_coming_one_changes() {
    let mut f = rates();
    let guard = |f: &Fake, id: &str| {
        guard_tax_rate(f, &json!({ "phase": "before", "on": "update", "id": id }))
    };
    assert_eq!(
        error_id(&guard(&f, "s21").unwrap_err()),
        "accounting.tax_rate_in_force"
    );
    guard(&f, "s27").unwrap();
    // valid from today
    f.objects.insert(
        "t".into(),
        row("reduced", Value::Null, "7", "S", "2026-12-25"),
    );
    guard(&f, "t").unwrap_err();
    f.hidden.push("s21".into());
    assert_eq!(error_id(&guard(&f, "s21").unwrap_err()), "object.not_found");
}

#[test]
fn a_wrong_row_is_replaced_and_no_longer_counts() {
    let mut f = rates();
    f.objects.insert(
        "fix".into(),
        row("standard", Value::Null, "18", "S", "2021-01-01"),
    );
    link(&mut f, "fix", "s21", " ");
    assert_eq!(
        error_id(&check(&f, "fix", &["create", "link"]).unwrap_err()),
        "accounting.no_correction"
    );
    link(&mut f, "fix", "s21", "typing error");
    let both = json!({ "phase": "transaction", "changed": [
        { "id": "fix", "kinds": ["create", "link"] }, { "id": "s21", "kinds": ["link"] }] });
    check_tax_rate(&f, &both).unwrap();
    assert_eq!(
        ask(&f, "standard", Value::Null, "2026-12-25").unwrap()["id"],
        "fix"
    );
    // the replacement is replaced in turn
    f.objects.insert(
        "fix2".into(),
        row("standard", Value::Null, "19", "S", "2021-01-01"),
    );
    link(&mut f, "fix2", "fix", "it was right");
    let both = json!({ "phase": "transaction", "changed": [
        { "id": "fix", "kinds": ["link"] }, { "id": "fix2", "kinds": ["create", "link"] }] });
    check_tax_rate(&f, &both).unwrap();
    assert_eq!(
        ask(&f, "standard", Value::Null, "2026-12-25").unwrap()["id"],
        "fix2"
    );
}

#[test]
fn an_old_row_does_not_replace_another_later() {
    let mut f = rates();
    link(&mut f, "s20", "s07", "never existed");
    assert_eq!(
        error_id(&check(&f, "s20", &["link"]).unwrap_err()),
        "accounting.tax_rate_in_force"
    );
}

#[test]
fn two_rows_of_one_day_give_no_rate() {
    let mut f = rates();
    f.objects.insert(
        "twin".into(),
        row("standard", Value::Null, "18", "S", "2021-01-01"),
    );
    assert_eq!(
        error_id(&ask(&f, "standard", Value::Null, "2026-12-25").unwrap_err()),
        "accounting.tax_rate_ambiguous"
    );
}

#[test]
fn a_finalized_line_has_category_and_rate_that_fit() {
    let with = |status: &str, tax: Value| {
        let mut f = books(status, "open", &BALANCED);
        let a = f.objects.get_mut("l1").unwrap()["parts"][0]["attributes"]
            .as_object_mut()
            .unwrap();
        a.extend(tax.as_object().unwrap().clone());
        check_one(&f, "e")
    };
    with("finalized", json!({ "taxCategory": "S", "taxRate": "19" })).unwrap();
    with("finalized", json!({ "taxCategory": "AE" })).unwrap();
    for bad in [
        json!({ "taxRate": "19" }),
        json!({ "taxCategory": "S" }),
        json!({ "taxCategory": "S", "taxRate": "0" }),
        json!({ "taxCategory": "AE", "taxRate": "19" }),
    ] {
        with("draft", bad.clone()).unwrap();
        assert_eq!(
            error_id(&with("finalized", bad).unwrap_err()),
            "accounting.bad_line"
        );
    }
}

#[test]
fn a_coming_row_that_replaced_one_in_force_is_fixed_at_once() {
    let mut f = rates();
    let guard = |f: &Fake, id: &str| {
        guard_tax_rate(f, &json!({ "phase": "before", "on": "unlink", "id": id }))
    };
    // replaces a row that is itself to come: free to change
    f.objects.insert(
        "x".into(),
        row("standard", Value::Null, "21", "S", "2027-01-01"),
    );
    link(&mut f, "x", "s27", "typing error");
    guard(&f, "x").unwrap();
    // in force since 2021, replaced by a coming one, and that one by another
    f.objects.insert(
        "y".into(),
        row("standard", Value::Null, "19", "S", "2027-06-01"),
    );
    link(&mut f, "y", "s21", "wrong day");
    f.objects.insert(
        "z".into(),
        row("standard", Value::Null, "19", "S", "2027-07-01"),
    );
    link(&mut f, "z", "y", "wrong day again");
    for id in ["y", "z"] {
        assert_eq!(
            error_id(&guard(&f, id).unwrap_err()),
            "accounting.tax_rate_in_force"
        );
    }
}

#[test]
fn a_replaced_row_does_not_come_back_beside_another() {
    let mut f = rates();
    f.objects.insert(
        "v".into(),
        row("standard", Value::Null, "21", "S", "2027-02-01"),
    );
    link(&mut f, "v", "s27", "wrong day");
    let delete =
        |f: &Fake| guard_tax_rate(f, &json!({ "phase": "before", "on": "delete", "id": "v" }));
    delete(&f).unwrap();
    f.objects.insert(
        "x".into(),
        row("standard", Value::Null, "20", "S", "2027-01-01"),
    );
    assert_eq!(
        error_id(&delete(&f).unwrap_err()),
        "accounting.tax_rate_exists"
    );
}
