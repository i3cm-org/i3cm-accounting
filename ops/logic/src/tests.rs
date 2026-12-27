use super::*;

mod booking;
mod copying;
mod freeze;
mod guard;
mod invoice;
mod items;
mod payables;
mod paying;
mod payments;
mod reversal;
mod rooms;
mod suggesting;
mod tax;
use std::cell::RefCell;
use std::collections::HashMap;

fn filter_after(filter: &Value) -> Option<String> {
    filter["after"].as_str().map(String::from)
}

/// Objects in memory; `order` records what it is given.
#[derive(Default)]
struct Fake {
    objects: HashMap<String, Value>,
    hidden: Vec<String>,
    /// Parts (object, type) the caller cannot read, though they read the rest of the object.
    hidden_parts: Vec<(String, String)>,
    /// Outside the rooms of the module: the account `ledger` cannot read them.
    outside: Vec<String>,
    may_write: bool,
    /// Without the right to delete, which modules that pay hold and the head of accounting does not.
    no_delete: bool,
    orders: RefCell<Vec<Value>>,
    system_orders: RefCell<Vec<Value>>,
    queries: RefCell<Vec<String>>,
}

impl Fake {
    fn read(&self, id: &str, as_system: bool) -> Result<Value, String> {
        if !as_system && self.hidden.iter().any(|h| h == id) {
            return Err(error("object.not_found", 404, "not found", "", json!({})));
        }
        let mut view = self
            .objects
            .get(id)
            .cloned()
            .ok_or_else(|| error("object.not_found", 404, "not found", "", json!({})))?;
        if !as_system && let Some(parts) = view["parts"].as_array_mut() {
            parts.retain(|p| {
                !self
                    .hidden_parts
                    .iter()
                    .any(|(o, t)| o == id && p["type"] == t.as_str())
            });
        }
        Ok(view)
    }
    /// Objects of a type; of the filter only a status, `openItems = true`, `payables = true` and `_frozen = false` count.
    /// `equals` compares own attributes and answers a plain array, as the kernel does.
    fn find(&self, t: &str, filter_value: &Value, as_system: bool) -> Value {
        if let Some(eq) = filter_value["equals"].as_object() {
            let mut ids: Vec<&String> = self
                .objects
                .iter()
                .filter(|(id, v)| (as_system || !self.hidden.contains(id)) && part(v, t).is_some())
                .filter(|(_, v)| {
                    part(v, t).is_some_and(|p| eq.iter().all(|(k, want)| p.get(k) == Some(want)))
                })
                .map(|(id, _)| id)
                .collect();
            ids.sort();
            return json!(ids.iter().map(|id| json!({ "id": id })).collect::<Vec<_>>());
        }
        let filter = filter_value["where"].as_str().unwrap_or("");
        let status = ["finalized", "closed"]
            .into_iter()
            .find(|s| filter.contains(&format!("status = '{s}'")));
        let with_items = filter.contains("openItems = true");
        let with_payables = filter.contains("payables = true");
        let unfrozen = filter.contains("_frozen = false");
        let payment = filter.contains("payment = true");
        let active = filter.contains("active = true");
        let mut ids: Vec<&String> = self
            .objects
            .iter()
            .filter(|(id, v)| (as_system || !self.hidden.contains(id)) && part(v, t).is_some())
            .filter(|(_, v)| {
                status
                    .is_none_or(|s| part(v, t).is_some_and(|p| p.get("status") == Some(&json!(s))))
            })
            .filter(|(_, v)| {
                !with_items || part(v, t).is_some_and(|p| p.get("openItems") == Some(&json!(true)))
            })
            .filter(|(_, v)| {
                !with_payables
                    || part(v, t).is_some_and(|p| p.get("payables") == Some(&json!(true)))
            })
            .filter(|(_, v)| !unfrozen || v["frozen"] != true)
            .filter(|(_, v)| {
                let on = |k: &str| part(v, t).is_some_and(|p| p.get(k) == Some(&json!(true)));
                (!payment || on("payment")) && (!active || on("active"))
            })
            .map(|(id, _)| id)
            .collect();
        ids.sort();
        // paged by id as the kernel does: `after`, `limit` (default 100, 1 to 500), `next`
        if let Some(after) = filter_after(filter_value) {
            ids.retain(|id| id.as_str() > after.as_str());
        }
        let limit = filter_value["limit"].as_u64().unwrap_or(100).clamp(1, 500) as usize;
        let more = ids.len() > limit;
        ids.truncate(limit);
        let next = if more { json!(ids.last()) } else { Value::Null };
        json!({ "items": ids.iter().map(|id| json!({ "id": id })).collect::<Vec<_>>(), "next": next })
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
    fn query(&self, t: &str, filter: &Value) -> Result<Value, String> {
        self.0.queries.borrow_mut().push(t.to_string());
        Ok(self.0.find(t, filter, true))
    }
    fn rooms(&self) -> Result<Value, String> {
        Ok(
            json!({ "accounting": "room-acc", "accounting/desks": "room-desks", "accounting/years": "room-years" }),
        )
    }
    fn me(&self) -> String {
        "system".into()
    }
    fn today(&self) -> Result<String, String> {
        Ok("2026-12-25".into())
    }
    fn system(&self) -> Result<Box<dyn Host + '_>, String> {
        Ok(Box::new(FakeSystem(self.0)))
    }
    fn ledger(&self) -> Result<Box<dyn Host + '_>, String> {
        Ok(Box::new(FakeLedger(self.0)))
    }
}

/// The types the profile `ledger` reads (and its rooms hold them all).
const LEDGER_READS: [&str; 17] = [
    PAYMENT_BLOCK,
    PAYMENT_RELEASED,
    PAYMENT_INSTRUCTED,
    PAYMENT_WITHDRAWN,
    CREDITOR,
    TAX_RATE,
    PAYMENTS_BOOKED,
    ACCOUNT,
    YEAR,
    ENTRY,
    LINE,
    CLEARING,
    OPEN_ITEM,
    DEBTOR,
    "accounting:Desk",
    "base:Room",
    "base:Carrier",
];

fn denied(what: &str) -> String {
    error(
        "rights.denied",
        403,
        "the account `ledger` holds no such right",
        "",
        json!({ "what": what }),
    )
}

/// The fake acting as the carrier `ledger`: it holds only the rights of the profile `ledger`, so a
/// hook that needs more fails its test. Reads objects carrying one of `LEDGER_READS`; writes only
/// open items (create, update, links from an open item) with their blocks and releases, and new clearings;
/// takes instructions off; freezes only entries and lines.
struct FakeLedger<'a>(&'a Fake);

impl FakeLedger<'_> {
    fn carries(&self, id: &str, types: &[&str]) -> bool {
        self.0
            .objects
            .get(id)
            .is_some_and(|v| types.iter().any(|t| part(v, t).is_some()))
    }

    fn allowed(&self, op: &Value) -> bool {
        let id = op["id"].as_str().unwrap_or_default();
        match op["op"].as_str().unwrap_or_default() {
            "create" => op["types"].as_object().is_some_and(|t| {
                t.keys()
                    .all(|k| [OPEN_ITEM, CLEARING, PAYMENT_BLOCK].contains(&k.as_str()))
            }),
            "attach" => [PAYMENT_BLOCK, PAYMENT_RELEASED, PAYMENT_WITHDRAWN]
                .iter()
                .any(|t| op["type"] == *t),
            "detach" => [PAYMENT_BLOCK, PAYMENT_RELEASED, PAYMENT_INSTRUCTED]
                .iter()
                .any(|t| op["type"] == *t),
            "update" => self.carries(id, &[OPEN_ITEM]),
            "link" => op["reference"].as_str().is_some_and(|r| {
                ["OpenItem.", "Clearing."].iter().any(|t| {
                    r.strip_prefix("accounting:")
                        .is_some_and(|r| r.starts_with(t))
                })
            }),
            "freeze" => self.carries(id, &[ENTRY, LINE]),
            "hold" => self.carries(id, &[LINE, OPEN_ITEM]),
            _ => false,
        }
    }
}

impl Host for FakeLedger<'_> {
    fn get(&self, id: &str) -> Result<Value, String> {
        let view = self.0.read(id, true)?;
        if self.0.outside.iter().any(|o| o == id)
            || !LEDGER_READS.iter().any(|t| part(&view, t).is_some())
        {
            return Err(error("object.not_found", 404, "not found", "", json!({})));
        }
        Ok(view)
    }
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String> {
        let v = self.get(id)?;
        Ok(v["references"][end]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(String::from))
            .skip(offset as usize)
            .take(limit as usize)
            .collect())
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        let list = ops["ops"]
            .as_array()
            .or(ops.as_array())
            .cloned()
            .unwrap_or_default();
        if let Some(op) = list.iter().find(|op| !self.allowed(op)) {
            return Err(denied(&op.to_string()));
        }
        FakeSystem(self.0).order(ops)
    }
    fn may(&self, _id: &str, _art: &str) -> Result<bool, String> {
        Ok(true)
    }
    fn query(&self, t: &str, filter: &Value) -> Result<Value, String> {
        if !LEDGER_READS.contains(&t) {
            return Err(denied(t));
        }
        FakeSystem(self.0).query(t, filter)
    }
    fn rooms(&self) -> Result<Value, String> {
        FakeSystem(self.0).rooms()
    }
    fn me(&self) -> String {
        "ledger".into()
    }
    fn today(&self) -> Result<String, String> {
        Ok("2026-12-25".into())
    }
    fn system(&self) -> Result<Box<dyn Host + '_>, String> {
        Ok(Box::new(FakeSystem(self.0)))
    }
    fn ledger(&self) -> Result<Box<dyn Host + '_>, String> {
        Ok(Box::new(FakeLedger(self.0)))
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
    fn may(&self, id: &str, art: &str) -> Result<bool, String> {
        // as the kernel: a type attached already may not be created again, unless this order took it off
        if let Some(t) = art.strip_prefix("create@")
            && self.objects.get(id).is_some_and(|v| part(v, t).is_some())
        {
            let orders = self.system_orders.borrow();
            let off = json!({ "op": "detach", "id": id, "type": t });
            if !orders
                .iter()
                .any(|o| o.as_array().is_some_and(|o| o.contains(&off)))
            {
                return Ok(false);
            }
        }
        Ok(self.may_write && !(self.no_delete && art.starts_with("delete@")))
    }
    fn query(&self, t: &str, filter: &Value) -> Result<Value, String> {
        self.queries.borrow_mut().push(t.to_string());
        Ok(self.find(t, filter, false))
    }
    fn rooms(&self) -> Result<Value, String> {
        Ok(
            json!({ "accounting": "room-acc", "accounting/desks": "room-desks", "accounting/years": "room-years" }),
        )
    }
    fn me(&self) -> String {
        "caller".into()
    }
    fn today(&self) -> Result<String, String> {
        Ok("2026-12-25".into())
    }
    fn system(&self) -> Result<Box<dyn Host + '_>, String> {
        Ok(Box::new(FakeSystem(self)))
    }
    fn ledger(&self) -> Result<Box<dyn Host + '_>, String> {
        Ok(Box::new(FakeLedger(self)))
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
        no_delete: false,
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

/// One entry checked as the transaction hook does.
fn check_one(f: &Fake, id: &str) -> Result<(), String> {
    check_view(f, id, &f.get(id)?, &closed_years(f)?)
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
fn an_entry_waiting_for_its_invoice_stays_a_draft() {
    let with = |status: &str, state: &str| {
        let mut f = books(status, "open", &BALANCED);
        f.objects.get_mut("e").unwrap()["parts"][0]["attributes"]["invoiceState"] = json!(state);
        check_one(&f, "e")
    };
    with("draft", "pending").unwrap();
    with("draft", "issued").unwrap();
    with("finalized", "issued").unwrap();
    let e = with("finalized", "pending").unwrap_err();
    assert_eq!(error_id(&e), "accounting.invoice_pending");
}

#[test]
fn a_module_that_books_names_who_caused_the_entry() {
    let with = |status: &str, account: &str, by: bool| {
        let mut f = books(status, "open", &BALANCED);
        let e = f.objects.get_mut("e").unwrap();
        e["placements"] =
            json!([{ "room": "ry", "origin": "rule" }, { "room": "rd", "origin": "own" }]);
        if by {
            e["references"]["issuedBy"] = json!(["someone"]);
        }
        f.objects.insert("rd".into(), json!({ "parts": [{ "type": "base:Room", "attributes": {} }], "references": { "desk": ["d"] } }));
        f.objects.insert("d".into(), json!({ "parts": [{ "type": "accounting:Desk", "attributes": {} }], "references": { "clerk": ["c"] } }));
        f.objects.insert(
            "c".into(),
            json!({ "types": [{ "type": "base:Carrier" }, { "type": account }],
            "parts": [{ "type": "base:Carrier", "attributes": {} }], "references": {} }),
        );
        // as the hook does: with the rights of `ledger` only
        let ledger = f.ledger().unwrap();
        check_view(ledger.as_ref(), "e", &f.objects["e"], &[])
    };
    let e = with("finalized", "base:AgentAccount", false).unwrap_err();
    assert_eq!(error_id(&e), "accounting.missing_issuer");
    with("finalized", "base:DroneAccount", false).unwrap_err();
    with("draft", "base:AgentAccount", false).unwrap();
    with("finalized", "base:AgentAccount", true).unwrap();
    with("finalized", "base:PersonAccount", false).unwrap();
    with("finalized", "base:Group", false).unwrap();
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

/// What the kernel gives a hook of phase `transaction` for one changed object.
fn tx(id: &str, kinds: &[&str]) -> Value {
    json!({ "phase": "transaction", "page": 0, "pages": 1,
        "changed": [{ "id": id, "kinds": kinds, "deleted": kinds.contains(&"delete"), "by": "u" }] })
}

#[test]
fn a_changed_line_checks_its_entry() {
    let f = books(
        "finalized",
        "open",
        &[("debit", "1", "EUR"), ("credit", "2", "EUR")],
    );
    for kinds in [&["part"][..], &["update", "freeze"], &["create", "part"]] {
        let e = check_entry(&f, &tx("e", kinds)).unwrap_err();
        assert_eq!(error_id(&e), "accounting.unbalanced", "{kinds:?}");
    }
}

#[test]
fn a_changed_line_of_a_draft_in_a_closed_year_is_refused() {
    let f = books("draft", "closed", &BALANCED);
    let e = check_entry(&f, &tx("e", &["part"])).unwrap_err();
    assert_eq!(error_id(&e), "accounting.year_closed");
}

#[test]
fn every_changed_entry_is_checked_and_deleted_ones_are_not() {
    let mut f = books("finalized", "open", &BALANCED);
    check_entry(&f, &tx("gone", &["update", "delete"])).unwrap();
    f.objects.insert("e2".into(), entry("finalized", &[]));
    let list = json!({ "phase": "transaction", "changed": [
        { "id": "gone", "kinds": ["delete"], "deleted": true },
        { "id": "e", "kinds": ["update"], "deleted": false },
        { "id": "e2", "kinds": ["part"], "deleted": false } ] });
    let e = check_entry(&f, &list).unwrap_err();
    assert_eq!(error_id(&e), "accounting.unbalanced");
    assert!(e.contains("\"e2\""), "{e}");
}

#[test]
fn the_check_reads_as_the_module_and_runs_only_as_a_hook() {
    let mut f = books("finalized", "open", &[("debit", "1", "EUR")]);
    f.hidden.push("e".into());
    assert_eq!(
        error_id(&check_entry(&f, &tx("e", &["update"])).unwrap_err()),
        "accounting.unbalanced"
    );
    assert_eq!(
        error_id(&check_entry(&f, &json!({ "id": "e" })).unwrap_err()),
        "accounting.hook_only"
    );
}

#[test]
fn an_entry_the_module_cannot_read_is_refused() {
    let f = Fake::default();
    assert_eq!(
        error_id(&check_entry(&f, &tx("x", &["create"])).unwrap_err()),
        "accounting.not_checkable"
    );
}

#[test]
fn freezing_with_a_link_checks_the_status_only() {
    let f = books("finalized", "closed", &BALANCED);
    check_entry(&f, &tx("e", &["freeze", "link"])).unwrap();
}

#[test]
fn a_closed_year_takes_and_gives_no_entry() {
    for (status, ok) in [("open", true), ("closed", false)] {
        let f = books("draft", status, &BALANCED);
        let year = first_end(&f.objects["e"], "fiscalYear").unwrap();
        for on in ["link", "unlink"] {
            let r = guard_year(
                &f,
                &json!({ "phase": "before", "on": on, "type": ENTRY, "id": "e", "end": "fiscalYear", "other": year }),
            );
            match r {
                Ok(_) => assert!(ok, "{on}"),
                Err(e) => {
                    assert!(!ok, "{on}: {e}");
                    assert_eq!(error_id(&e), "accounting.year_closed");
                }
            }
        }
    }
}

#[test]
fn a_draft_in_a_closed_year_keeps_its_receipt_and_debtor() {
    for (status, ok) in [("open", true), ("closed", false)] {
        let f = books("draft", status, &BALANCED);
        let link = json!({ "phase": "before", "on": "link", "type": ENTRY, "id": "e", "end": "debtor", "other": "p" });
        for r in [
            check_entry(&f, &tx("e", &["content"])),
            guard_year(&f, &link),
        ] {
            assert_eq!(r.is_ok(), ok, "{r:?}");
            if let Err(e) = r {
                assert_eq!(error_id(&e), "accounting.year_closed");
            }
        }
    }
}

#[test]
fn an_entry_the_module_cannot_read_takes_and_gives_no_debtor() {
    let mut f = books("draft", "open", &BALANCED);
    f.outside.push("e".into());
    for (on, end, refused) in [
        ("link", "debtor", true),
        ("unlink", "debtor", true),
        ("unlink", "fiscalYear", false),
    ] {
        let other = first_end(&f.objects["e"], "fiscalYear").unwrap();
        let r = guard_year(
            &f,
            &json!({ "phase": "before", "on": on, "type": ENTRY, "id": "e", "end": end, "other": other }),
        );
        assert_eq!(r.is_err(), refused, "{on} {end}: {r:?}");
        if let Err(e) = r {
            assert_eq!(error_id(&e), "accounting.not_checkable");
        }
    }
}

#[test]
fn a_caller_who_cannot_read_the_entry_learns_nothing_about_it() {
    // neither that its year is closed nor that `ledger` cannot read it
    for outside in [false, true] {
        let mut f = books("draft", "closed", &BALANCED);
        f.hidden.push("e".into());
        if outside {
            f.outside.push("e".into());
        }
        let link = json!({ "phase": "before", "on": "link", "type": ENTRY, "id": "e", "end": "debtor", "other": "p" });
        assert_eq!(
            error_id(&guard_year(&f, &link).unwrap_err()),
            "object.not_found"
        );
    }
}

#[test]
fn the_years_are_read_once_for_all_entries() {
    let mut f = books("draft", "open", &BALANCED);
    let list: Vec<Value> = (0..100)
        .map(|i| {
            f.objects.insert(format!("n{i}"), entry("draft", &[]));
            json!({ "id": format!("n{i}"), "kinds": ["create", "part"], "deleted": false })
        })
        .collect();
    check_entry(&f, &json!({ "phase": "transaction", "changed": list })).unwrap();
    assert_eq!(*f.queries.borrow(), [YEAR]);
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

#[test]
fn the_ledger_fake_holds_only_the_ledger_profile() {
    let mut f = books("finalized", "open", &BALANCED);
    f.objects.insert(
        "iss".into(),
        json!({ "parts": [{ "type": ISSUER, "attributes": { "name": "A" } }], "references": {} }),
    );
    let l = f.ledger().unwrap();
    assert!(l.get("e").is_ok());
    assert!(l.get("iss").is_err(), "no read on the issuer");
    assert!(l.query("accounting:Mandate", &json!({})).is_err());
    let e = l
        .order(&json!([{ "op": "update", "id": "e", "types": { ENTRY: { "text": "x" } } }]))
        .unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
    assert!(l.order(&json!([{ "op": "freeze", "id": "e" }])).is_ok());
    assert!(
        l.order(
            &json!([{ "op": "create", "ref": "r", "room": "room-acc", "types": { ISSUER: {} } }])
        )
        .is_err()
    );
}

/// The upgrade hook to its last section, as the kernel calls it.
fn all_sections(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let mut params = params.clone();
    for _ in 0..20 {
        let out = crate::freeze::upgrade(host, &params)?;
        if out["more"] != true {
            return Ok(out);
        }
        params["state"] = out["state"].clone();
    }
    panic!("the upgrade does not end: {params}");
}
