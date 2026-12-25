use super::payables::{books, enter, entry, eur, owed};
use super::*;
use crate::items::sync_item;
use crate::paying::{block, check, guard_block, instruct, release, withdraw};

fn attach(f: &mut Fake, t: &str, attrs: Value) {
    f.objects.get_mut("oi").unwrap()["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": t, "attributes": attrs }));
}

fn blocked_by(who: &[&str]) -> Fake {
    let mut f = owed("119.00", "open", &[]);
    let blocks: Vec<Value> = who
        .iter()
        .map(|w| json!({ "by": w, "reason": "not checked", "since": "2026-12-01" }))
        .collect();
    attach(&mut f, PAYMENT_BLOCK, json!({ "blocks": blocks }));
    f
}

fn instructed(amount: &str) -> Fake {
    let mut f = owed("119.00", "open", &[]);
    attach(
        &mut f,
        PAYMENT_INSTRUCTED,
        json!({ "date": "2026-12-20", "amount": eur(amount), "key": "K1" }),
    );
    f
}

/// What the module wrote as `ledger`, without holds.
fn written(f: &Fake) -> Vec<Value> {
    let orders = f.system_orders.borrow();
    orders
        .iter()
        .flat_map(|o| o.as_array().unwrap().clone())
        .filter(|o| o["op"] != "hold")
        .collect()
}

fn fails(r: Result<Value, String>, id: &str) {
    assert_eq!(error_id(&r.unwrap_err()), id);
}

fn end(f: &Fake, kind: &str) -> Result<Value, String> {
    check(
        f,
        &json!({ "phase": "transaction", "changed": [{ "id": "oi", "kinds": [kind] }] }),
    )
}

#[test]
fn a_block_of_the_entry_goes_to_its_payable() {
    let mut f = books();
    let e = &mut f.objects.get_mut("inv").unwrap()["parts"][0]["attributes"];
    e["paymentBlock"] = json!("not checked");
    e["discounts"] = json!([{ "until": "2026-12-10", "amount": "2.38" }]);
    enter(&f, "inv").unwrap();
    let types = &written(&f)[0]["types"];
    assert_eq!(
        types[PAYMENT_BLOCK]["blocks"],
        json!([{ "by": "caller", "reason": "not checked", "since": "2026-12-25" }])
    );
    assert_eq!(types[OPEN_ITEM]["discounts"][0]["amount"], "2.38");
    let entry_ok = |f: &Fake, id: &str| {
        check_entry(
            f,
            &json!({ "phase": "transaction", "changed": [{ "id": id, "kinds": ["update"] }] }),
        )
    };
    entry_ok(&f, "inv").unwrap();
    for wrong in [
        json!([{ "until": "soon", "amount": "2.38" }]),
        json!([{ "until": "2026-12-10", "amount": "119.00" }]),
    ] {
        f.objects.get_mut("inv").unwrap()["parts"][0]["attributes"]["discounts"] = wrong;
        fails(entry_ok(&f, "inv"), "accounting.bad_terms");
    }
    // a payment owes nothing
    f.objects.get_mut("pay").unwrap()["parts"][0]["attributes"]["paymentBlock"] = json!("x");
    fails(entry_ok(&f, "pay"), "accounting.bad_terms");
}

#[test]
fn each_account_has_a_block_of_its_own() {
    let f = blocked_by(&["other"]);
    assert_eq!(
        block(&f, &json!({ "item": "oi", "reason": "complaint" })).unwrap()["blocks"],
        2
    );
    assert_eq!(written(&f)[0]["op"], "update");
    let f = blocked_by(&["caller"]);
    assert_eq!(
        block(&f, &json!({ "item": "oi", "reason": "again" })).unwrap()["blocks"],
        1
    );
    fails(
        block(&f, &json!({ "item": "oi", "reason": " " })),
        "accounting.missing_param",
    );
    let mut f = owed("119.00", "open", &[]);
    f.may_write = false;
    fails(
        block(&f, &json!({ "item": "oi", "reason": "x" })),
        "accounting.not_allowed",
    );
    fails(
        block(
            &instructed("119.00"),
            &json!({ "item": "oi", "reason": "x" }),
        ),
        "accounting.payment_instructed",
    );
    // blocked again after a release
    let mut f = owed("119.00", "open", &[]);
    attach(&mut f, PAYMENT_RELEASED, json!({ "date": "2026-12-20" }));
    block(&f, &json!({ "item": "oi", "reason": "x" })).unwrap();
    assert_eq!(
        written(&f)[1],
        json!({ "op": "detach", "id": "oi", "type": PAYMENT_RELEASED })
    );
}

#[test]
fn a_block_is_taken_off_by_its_owner_or_with_a_reason_by_the_head() {
    // not the last one: the item stays blocked
    let mut f = blocked_by(&["caller", "other"]);
    f.may_write = false;
    assert_eq!(release(&f, &json!({ "item": "oi" })).unwrap()["blocks"], 1);
    fails(
        release(&f, &json!({ "item": "oi", "by": "other", "reason": "x" })),
        "accounting.not_allowed",
    );
    let f = blocked_by(&["other"]);
    fails(release(&f, &json!({ "item": "oi" })), "accounting.no_block");
    fails(
        release(&f, &json!({ "item": "oi", "by": "other" })),
        "accounting.missing_param",
    );
    release(
        &f,
        &json!({ "item": "oi", "by": "other", "reason": "settled by phone" }),
    )
    .unwrap();
    let ops = written(&f);
    assert_eq!(
        (&ops[0]["op"], &ops[0]["type"]),
        (&json!("detach"), &json!(PAYMENT_BLOCK))
    );
    assert_eq!(
        ops[1]["values"],
        json!({ "date": "2026-12-25", "reason": "settled by phone" })
    );
    assert_eq!(ops[2]["to"], "caller");
}

#[test]
fn a_payable_is_instructed_once_and_not_while_blocked() {
    let f = owed("119.00", "open", &[]);
    let out = instruct(&f, &json!({ "item": "oi", "key": "K1" })).unwrap();
    assert_eq!(
        (&out["amount"], &out["date"]),
        (&eur("119.00"), &json!("2026-12-25"))
    );
    assert_eq!(
        f.orders.borrow()[0][0]["op"],
        "attach",
        "written as the caller"
    );
    instruct(
        &f,
        &json!({ "item": "oi", "key": "K1", "amount": "116.62" }),
    )
    .unwrap();
    for amount in ["119.01", "0", "-1"] {
        fails(
            instruct(&f, &json!({ "item": "oi", "key": "K1", "amount": amount })),
            "accounting.bad_instruction",
        );
    }
    fails(
        instruct(&instructed("119.00"), &json!({ "item": "oi", "key": "K2" })),
        "accounting.payment_instructed",
    );
    fails(
        instruct(
            &blocked_by(&["other"]),
            &json!({ "item": "oi", "key": "K1" }),
        ),
        "accounting.payment_blocked",
    );
    let f = owed("0.00", "cleared", &[("c", "p1", "119.00")]);
    fails(
        instruct(&f, &json!({ "item": "oi", "key": "K1" })),
        "accounting.not_payable",
    );
}

#[test]
fn a_receivable_is_neither_blocked_nor_instructed() {
    let mut f = owed("119.00", "open", &[]);
    f.objects.get_mut("oi").unwrap()["parts"][0]["attributes"]["direction"] = Value::Null;
    fails(
        instruct(&f, &json!({ "item": "oi", "key": "K1" })),
        "accounting.not_payable",
    );
    fails(
        block(&f, &json!({ "item": "oi", "reason": "x" })),
        "accounting.not_payable",
    );
    attach(
        &mut f,
        PAYMENT_INSTRUCTED,
        json!({ "date": "2026-12-20", "amount": eur("1.00"), "key": "K1" }),
    );
    fails(end(&f, "attach"), "accounting.not_payable");
}

#[test]
fn an_instruction_is_withdrawn_by_its_key() {
    let f = instructed("119.00");
    fails(
        withdraw(&f, &json!({ "item": "oi", "key": "K2" })),
        "accounting.not_instructed",
    );
    withdraw(&f, &json!({ "item": "oi", "key": "K1" })).unwrap();
    assert_eq!(f.orders.borrow()[0][0]["op"], "detach");
}

#[test]
fn the_end_state_holds_for_direct_writes_too() {
    end(&instructed("119.00"), "attach").unwrap();
    let f = instructed("200.00");
    fails(end(&f, "attach"), "accounting.bad_instruction");
    // the amount counts only when instructed: a part may be paid since
    end(&f, "update").unwrap();
    let mut f = instructed("119.00");
    attach(&mut f, PAYMENT_BLOCK, json!({ "blocks": [] }));
    fails(end(&f, "attach"), "accounting.payment_blocked");
    let mut f = instructed("119.00");
    let twin = f.objects["oi"].clone();
    f.objects.insert("oj".into(), twin);
    fails(end(&f, "attach"), "accounting.key_in_use");
}

#[test]
fn nobody_blocks_in_the_name_of_another_account() {
    let f = owed("119.00", "open", &[]);
    let hook = |by: &str| {
        guard_block(
            &f,
            &json!({ "phase": "before", "on": "create", "id": "oi", "op": { "op": "attach", "types": { PAYMENT_BLOCK: { "blocks": [{ "by": by, "reason": "x", "since": "2026-12-25" }] } } } }),
        )
    };
    hook("caller").unwrap();
    fails(hook("other"), "accounting.bad_block");
}

#[test]
fn an_instruction_goes_when_the_item_is_settled_and_keeps_its_invoice() {
    let mut f = instructed("119.00");
    entry(
        &mut f,
        "s",
        json!({ "reverses": ["inv"], "creditor": ["k"] }),
        &[
            ("s1", "debit", "119.00", "owed"),
            ("s2", "credit", "119.00", "cost"),
        ],
    );
    f.objects.get_mut("inv").unwrap()["references"]["reversedBy"] = json!(["s"]);
    fails(enter(&f, "s"), "accounting.payment_instructed");
    let mut f = owed("119.00", "open", &[("c", "p1", "119.00")]);
    attach(
        &mut f,
        PAYMENT_INSTRUCTED,
        json!({ "date": "2026-12-20", "amount": eur("119.00"), "key": "K1" }),
    );
    sync_item(
        &f,
        &json!({ "phase": "after", "on": "link", "end": "item", "id": "c", "other": "oi" }),
    )
    .unwrap();
    assert_eq!(
        written(&f)[1],
        json!({ "op": "detach", "id": "oi", "type": PAYMENT_INSTRUCTED })
    );
}
