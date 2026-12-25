use super::items::obj;
use super::*;
use crate::payments::{check_payments, confirm_payments, payments_booked};

fn account(payment: bool, active: bool) -> Value {
    obj(
        ACCOUNT,
        json!({ "number": "1", "payment": payment, "active": active }),
        json!({}),
    )
}

fn booked(f: &mut Fake, id: &str, through: &str) {
    f.objects.get_mut(id).unwrap()["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": PAYMENTS_BOOKED, "attributes": { "through": through } }));
}

/// A bank account and a cash box in use, a closed bank account and a revenue account.
fn accounts() -> Fake {
    let mut f = Fake::default();
    f.objects.insert("bank".into(), account(true, true));
    f.objects.insert("cash".into(), account(true, true));
    f.objects.insert("closed".into(), account(true, false));
    f.objects.insert("rev".into(), account(false, true));
    f
}

#[test]
fn the_oldest_day_counts_and_nothing_until_every_account_has_one() {
    let mut f = accounts();
    let through = |f: &Fake| payments_booked(f, &json!({})).unwrap()["through"].clone();
    assert_eq!(through(&Fake::default()), Value::Null);
    assert_eq!(through(&f), Value::Null);
    booked(&mut f, "bank", "2026-12-24");
    assert_eq!(through(&f), Value::Null);
    booked(&mut f, "cash", "2026-12-20");
    booked(&mut f, "closed", "2020-01-01");
    assert_eq!(through(&f), "2026-12-20");
}

#[test]
fn one_click_sets_today_at_every_payment_account_in_use() {
    let mut f = accounts();
    booked(&mut f, "bank", "2026-12-01");
    let out = confirm_payments(&f, &json!({})).unwrap();
    assert_eq!(
        out,
        json!({ "through": "2026-12-25", "accounts": ["bank", "cash"] })
    );
    let orders = f.orders.borrow();
    assert_eq!(orders[0][0]["op"], "update");
    assert_eq!(
        orders[0][1],
        json!({ "op": "attach", "id": "cash", "type": PAYMENTS_BOOKED, "values": { "through": "2026-12-25" } })
    );
    assert_eq!(orders[0].as_array().unwrap().len(), 2);
    assert!(
        f.system_orders.borrow().is_empty(),
        "with the caller's rights"
    );
}

#[test]
fn one_account_and_an_earlier_day() {
    let f = accounts();
    let out = confirm_payments(&f, &json!({ "account": "cash", "date": "2026-12-20" })).unwrap();
    assert_eq!(
        out,
        json!({ "through": "2026-12-20", "accounts": ["cash"] })
    );
}

#[test]
fn what_cannot_be_confirmed_is_refused() {
    let f = accounts();
    let id = |p: Value| error_id(&confirm_payments(&f, &p).unwrap_err());
    assert_eq!(
        id(json!({ "date": "2026-12-26" })),
        "accounting.date_in_future"
    );
    assert_eq!(id(json!({ "date": "today" })), "accounting.bad_date");
    assert_eq!(
        id(json!({ "account": "rev" })),
        "accounting.not_a_payment_account"
    );
    assert_eq!(
        id(json!({ "account": "closed" })),
        "accounting.not_a_payment_account"
    );
    assert!(f.orders.borrow().is_empty());
    assert_eq!(
        error_id(&confirm_payments(&Fake::default(), &json!({})).unwrap_err()),
        "accounting.no_payment_account"
    );
}

#[test]
fn a_direct_write_is_checked_too() {
    let mut f = accounts();
    let check = |f: &Fake, id: &str| {
        check_payments(
            f,
            &json!({ "phase": "transaction", "changed": [{ "id": id, "kinds": ["attach"], "attached": [PAYMENTS_BOOKED] }] }),
        )
    };
    booked(&mut f, "bank", "2026-12-25");
    check(&f, "bank").unwrap();
    booked(&mut f, "cash", "2026-12-26");
    assert_eq!(
        error_id(&check(&f, "cash").unwrap_err()),
        "accounting.date_in_future"
    );
    booked(&mut f, "rev", "2026-12-25");
    assert_eq!(
        error_id(&check(&f, "rev").unwrap_err()),
        "accounting.not_a_payment_account"
    );
}

#[test]
fn an_account_the_caller_cannot_read_leaves_no_day() {
    let mut f = accounts();
    booked(&mut f, "bank", "2026-12-24");
    booked(&mut f, "cash", "2026-12-20");
    f.hidden.push("cash".into());
    assert_eq!(
        payments_booked(&f, &json!({})).unwrap()["through"],
        Value::Null
    );
}

#[test]
fn an_account_stops_being_a_payment_account() {
    let mut f = accounts();
    booked(&mut f, "rev", "2026-12-20");
    let hook = |k: &str| json!({ "phase": "transaction", "changed": [{ "id": "rev", "kinds": [k], "attached": if k == "attach" { json!([PAYMENTS_BOOKED]) } else { json!([]) } }] });
    check_payments(&f, &hook("update")).unwrap();
    check_payments(&f, &hook("attach")).unwrap_err();
    // a type of another module attached to the account is none of this hook's business
    check_payments(&f, &json!({ "phase": "transaction", "changed": [{ "id": "rev", "kinds": ["attach"], "attached": ["x:Mark"] }] })).unwrap();
}
