use super::*;

mod invoice;
mod items;
use std::cell::RefCell;
use std::collections::HashMap;

/// Objects in memory; `order` records what it is given.
#[derive(Default)]
struct Fake {
    objects: HashMap<String, Value>,
    hidden: Vec<String>,
    may_write: bool,
    orders: RefCell<Vec<Value>>,
    system_orders: RefCell<Vec<Value>>,
    queries: RefCell<Vec<String>>,
}

impl Fake {
    fn read(&self, id: &str, as_system: bool) -> Result<Value, String> {
        if !as_system && self.hidden.iter().any(|h| h == id) {
            return Err(error("object.not_found", 404, "not found", "", json!({})));
        }
        self.objects
            .get(id)
            .cloned()
            .ok_or_else(|| error("object.not_found", 404, "not found", "", json!({})))
    }
    fn find(&self, t: &str, as_system: bool) -> Value {
        let mut ids: Vec<&String> = self
            .objects
            .iter()
            .filter(|(id, v)| (as_system || !self.hidden.contains(id)) && part(v, t).is_some())
            .map(|(id, _)| id)
            .collect();
        ids.sort();
        json!({ "items": ids.iter().map(|id| json!({ "id": id })).collect::<Vec<_>>(), "next": null })
    }
}

/// The fake acting as the carrier: sees hidden objects, records its orders apart.
struct FakeSystem<'a>(&'a Fake);

impl Host for FakeSystem<'_> {
    fn get(&self, id: &str) -> Result<Value, String> {
        self.0.read(id, true)
    }
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String> {
        let v = self.get(id)?;
        let all: Vec<String> = v["references"][end]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        Ok(all
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .collect())
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        self.0.system_orders.borrow_mut().push(ops.clone());
        Ok(json!({}))
    }
    fn may(&self, _id: &str, _art: &str) -> Result<bool, String> {
        Ok(true)
    }
    fn query(&self, t: &str, _filter: &Value) -> Result<Value, String> {
        self.0.queries.borrow_mut().push(t.to_string());
        Ok(self.0.find(t, true))
    }
    fn system(&self) -> Result<Box<dyn Host + '_>, String> {
        Ok(Box::new(FakeSystem(self.0)))
    }
}

impl Host for Fake {
    fn get(&self, id: &str) -> Result<Value, String> {
        self.read(id, false)
    }
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String> {
        let v = self.get(id)?;
        let all: Vec<String> = v["references"][end]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        Ok(all
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .collect())
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        self.orders.borrow_mut().push(ops.clone());
        Ok(json!({}))
    }
    fn may(&self, _id: &str, _art: &str) -> Result<bool, String> {
        Ok(self.may_write)
    }
    fn query(&self, t: &str, _filter: &Value) -> Result<Value, String> {
        self.queries.borrow_mut().push(t.to_string());
        Ok(self.find(t, false))
    }
    fn system(&self) -> Result<Box<dyn Host + '_>, String> {
        Ok(Box::new(FakeSystem(self)))
    }
}

fn year(status: &str) -> Value {
    json!({ "parts": [{ "type": YEAR, "attributes": { "year": 2026, "status": status } }], "references": {}, "_version": 1 })
}

fn entry(status: &str, lines: &[&str]) -> Value {
    json!({ "parts": [{ "type": ENTRY, "attributes": { "status": status } }],
            "references": { "fiscalYear": ["y"], "lines": lines }, "_version": 7 })
}

fn line(entry: &str, side: &str, amount: &str, currency: &str) -> Value {
    json!({ "parts": [{ "type": LINE, "attributes": { "side": side, "amount": { "amount": amount, "currency": currency } } }],
            "references": { "entry": [entry], "account": ["a"] }, "_version": 1 })
}

fn books(status: &str, year_status: &str, lines: &[(&str, &str, &str)]) -> Fake {
    let mut f = Fake {
        may_write: true,
        ..Default::default()
    };
    f.objects.insert("y".into(), year(year_status));
    let ids: Vec<String> = (0..lines.len()).map(|i| format!("l{i}")).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    f.objects.insert("e".into(), entry(status, &refs));
    for (i, (side, amount, cur)) in lines.iter().enumerate() {
        f.objects
            .insert(ids[i].clone(), line("e", side, amount, cur));
    }
    f.objects.insert(
        "a".into(),
        json!({ "parts": [{ "type": "accounting:Account", "attributes": {} }], "references": {} }),
    );
    f
}

fn error_id(e: &str) -> String {
    serde_json::from_str::<Value>(e).unwrap()["error_id"]
        .as_str()
        .unwrap()
        .to_string()
}

const BALANCED: [(&str, &str, &str); 2] = [("debit", "120.00", "EUR"), ("credit", "120", "EUR")];

// --- money

#[test]
fn parses_decimals_exactly() {
    assert_eq!(money::parse_decimal("12.50").unwrap(), 12_500_000_000_000);
    assert_eq!(money::parse_decimal("-0.125").unwrap(), -125_000_000_000);
    assert_eq!(
        money::parse_decimal("3").unwrap(),
        money::parse_decimal("3.000").unwrap()
    );
    assert!(money::parse_decimal("1e3").is_err());
    assert!(money::parse_decimal("").is_err());
    assert!(money::parse_decimal("0.0000000000001").is_err());
}

#[test]
fn formats_differences() {
    assert_eq!(
        money::format_decimal(money::parse_decimal("0.1").unwrap()),
        "0.10"
    );
    assert_eq!(
        money::format_decimal(money::parse_decimal("-12.345").unwrap()),
        "-12.345"
    );
}

#[test]
fn thirds_do_not_round_into_balance() {
    // 0.1 + 0.2 against 0.3 balances exactly, unlike floating point
    let lines = [
        ("debit", "0.1", "EUR"),
        ("debit", "0.2", "EUR"),
        ("credit", "0.3", "EUR"),
    ];
    let f = books("finalized", "open", &lines);
    check_one(&f, "e").unwrap();
}

// --- balance on commit

#[test]
fn balanced_finalized_entry_passes() {
    check_one(&books("finalized", "open", &BALANCED), "e").unwrap();
}

#[test]
fn unbalanced_finalized_entry_is_refused() {
    let f = books(
        "finalized",
        "open",
        &[("debit", "120.00", "EUR"), ("credit", "100.00", "EUR")],
    );
    let e = check_one(&f, "e").unwrap_err();
    assert_eq!(error_id(&e), "accounting.unbalanced");
    assert!(e.contains("\"EUR\":\"20.00\""), "{e}");
}

#[test]
fn balance_is_per_currency() {
    let f = books(
        "finalized",
        "open",
        &[("debit", "10", "EUR"), ("credit", "10", "USD")],
    );
    let e = check_one(&f, "e").unwrap_err();
    assert!(
        e.contains("\"EUR\":\"10.00\"") && e.contains("\"USD\":\"-10.00\""),
        "{e}"
    );
    let f = books(
        "finalized",
        "open",
        &[
            ("debit", "10", "EUR"),
            ("credit", "10", "EUR"),
            ("debit", "5", "USD"),
            ("credit", "5", "USD"),
        ],
    );
    check_one(&f, "e").unwrap();
}

#[test]
fn finalized_entry_needs_two_lines() {
    let e = check_one(&books("finalized", "open", &[("debit", "0", "EUR")]), "e").unwrap_err();
    assert_eq!(error_id(&e), "accounting.unbalanced");
}

#[test]
fn unbalanced_draft_passes() {
    check_one(&books("draft", "open", &[("debit", "1", "EUR")]), "e").unwrap();
}

#[test]
fn closed_year_is_refused_for_drafts_too() {
    let e = check_one(&books("draft", "closed", &BALANCED), "e").unwrap_err();
    assert_eq!(error_id(&e), "accounting.year_closed");
}

#[test]
fn bad_line_is_reported() {
    let f = books(
        "finalized",
        "open",
        &[("debit", "abc", "EUR"), ("credit", "1", "EUR")],
    );
    assert_eq!(
        error_id(&check_one(&f, "e").unwrap_err()),
        "accounting.bad_line"
    );
}

#[test]
fn commit_hook_on_a_line_checks_its_entry() {
    let f = books(
        "finalized",
        "open",
        &[("debit", "1", "EUR"), ("credit", "2", "EUR")],
    );
    let e = check_entry(
        &f,
        &json!({ "phase": "commit", "on": "update", "type": LINE, "id": "l0" }),
    )
    .unwrap_err();
    assert_eq!(error_id(&e), "accounting.unbalanced");
}

#[test]
fn commit_hook_on_unlink_finds_the_entry_at_the_other_end() {
    let mut f = books(
        "finalized",
        "open",
        &[("debit", "1", "EUR"), ("credit", "2", "EUR")],
    );
    // the line no longer points to the entry after the unlink
    f.objects.insert(
        "l9".into(),
        json!({ "parts": [{ "type": LINE, "attributes": {} }], "references": {} }),
    );
    let e = check_entry(&f, &json!({ "phase": "commit", "on": "unlink", "type": LINE, "id": "l9", "end": "entry", "other": "e" })).unwrap_err();
    assert_eq!(error_id(&e), "accounting.unbalanced");
}

#[test]
fn commit_hook_ignores_deleted_entries() {
    let f = Fake::default();
    check_entry(
        &f,
        &json!({ "phase": "commit", "on": "update", "type": ENTRY, "id": "gone" }),
    )
    .unwrap();
}

// --- guards before the change

#[test]
fn guard_refuses_changes_to_finalized_entries_and_lines() {
    let f = books("finalized", "open", &BALANCED);
    for id in ["e", "l0"] {
        let e = guard_finalized(&f, &json!({ "phase": "before", "on": "update", "id": id }))
            .unwrap_err();
        assert_eq!(error_id(&e), "accounting.finalized");
    }
}

#[test]
fn guard_lets_drafts_change() {
    let f = books("draft", "open", &BALANCED);
    guard_finalized(
        &f,
        &json!({ "phase": "before", "on": "delete", "id": "l1" }),
    )
    .unwrap();
    guard_finalized(
        &f,
        &json!({ "phase": "before", "on": "content", "id": "e" }),
    )
    .unwrap();
}

#[test]
fn guard_leaves_unreadable_objects_to_the_rights_check() {
    let mut f = books("finalized", "open", &BALANCED);
    f.hidden.push("e".into());
    guard_finalized(&f, &json!({ "id": "e" })).unwrap();
}

#[test]
fn link_guard_refuses_new_line_on_finalized_entry() {
    let mut f = books("finalized", "open", &BALANCED);
    f.objects.insert(
        "new".into(),
        json!({ "parts": [{ "type": LINE, "attributes": {} }], "references": {} }),
    );
    for (id, other) in [("new", "e"), ("e", "new")] {
        let e = guard_link(&f, &json!({ "phase": "before", "on": "link", "type": LINE, "end": "entry", "id": id, "other": other })).unwrap_err();
        assert_eq!(error_id(&e), "accounting.finalized");
    }
}

#[test]
fn link_guard_refuses_changing_the_account_of_a_finalized_line() {
    let f = books("finalized", "open", &BALANCED);
    let e = guard_link(
        &f,
        &json!({ "on": "unlink", "end": "account", "id": "l0", "other": "a" }),
    )
    .unwrap_err();
    assert_eq!(error_id(&e), "accounting.finalized");
}

#[test]
fn link_guard_lets_drafts_link() {
    let f = books("draft", "open", &BALANCED);
    guard_link(
        &f,
        &json!({ "on": "link", "end": "account", "id": "l0", "other": "a" }),
    )
    .unwrap();
}

// --- finalize

#[test]
fn finalize_sets_status_with_expected_version() {
    let f = books("draft", "open", &BALANCED);
    let out = finalize(&f, &json!({ "id": "e" })).unwrap();
    assert_eq!(out["status"], "finalized");
    let orders = f.orders.borrow();
    assert_eq!(orders[0]["expectVersions"]["e"], 7);
    assert_eq!(orders[0]["ops"][0]["types"][ENTRY]["status"], "finalized");
}

#[test]
fn finalize_refuses_twice_and_without_right() {
    let f = books("finalized", "open", &BALANCED);
    assert_eq!(
        error_id(&finalize(&f, &json!({ "id": "e" })).unwrap_err()),
        "accounting.already_finalized"
    );
    let mut f = books("draft", "open", &BALANCED);
    f.may_write = false;
    assert_eq!(
        error_id(&finalize(&f, &json!({ "id": "e" })).unwrap_err()),
        "accounting.not_allowed"
    );
    assert!(f.orders.borrow().is_empty());
    assert_eq!(
        error_id(&finalize(&f, &json!({ "id": "l0" })).unwrap_err()),
        "accounting.not_an_entry"
    );
    assert_eq!(
        error_id(&finalize(&f, &json!({})).unwrap_err()),
        "accounting.missing_id"
    );
}
