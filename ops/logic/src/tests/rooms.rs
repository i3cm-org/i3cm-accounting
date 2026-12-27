//! Rooms of fiscal years and desks and the assignments the module keeps, against a host that applies
//! the orders to its objects: rooms and assignments are objects (`base:Room`, `base:Assignment`
//! with the attribute `profile` and the end `holder`), created in the room given by id or by the
//! local name of a room of the same order. As the kernel does, an assignment created by the
//! module's code gets the `origin` `module:accounting`. A `before` hook gets a read-only handle, as in the kernel: every write
//! through it fails with `module.read_only`.
//!
//! As the kernel, the host names in an object's `rooms` only rooms the identity reads: the carrier
//! reads the rooms below `accounting`, not the room `accounting` itself, which lies in the root. A
//! local name is used once in an order, also across the orders of its hooks (`in_one_order`).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use super::all_sections;
use crate::rooms::*;
use crate::{CLEARING, ENTRY, Host, YEAR, part};

const R_MAIN: &str = "r-acc";
const R_DESKS: &str = "r-desks";
const R_YEARS: &str = "r-years";

/// Objects in memory; every order is applied at once and recorded with who wrote it.
#[derive(Default)]
struct World {
    objects: RefCell<BTreeMap<String, Value>>,
    counter: Cell<usize>,
    orders: RefCell<Vec<(bool, Value)>>,
    /// The local names used in the open order.
    names: RefCell<BTreeSet<String>>,
    /// Several calls of `order` belong to one order; otherwise each call is an order of its own.
    one_order: Cell<bool>,
    /// The objects read as a whole, with everything that points at them.
    reads: RefCell<Vec<String>>,
    /// Deleted by the open order: `get` finds them no more, `ends` still lists their links (kernel
    /// 0.13.0-beta.2), and nothing can be linked to them.
    gone: RefCell<BTreeSet<String>>,
}

/// The reverse end of a reference, where the code reads one.
fn reverse(reference: &str) -> Option<&'static str> {
    Some(match reference {
        "accounting:Desk.room" => "desk",
        "accounting:Desk.clerk" => "desks",
        "accounting:FiscalYear.room" => "fiscalYear",
        "accounting:Mandate.advisor" => "mandates",
        "accounting:Mandate.fiscalYears" => "mandates",
        "base:Assignment.holder" => "assignments",
        _ => return None,
    })
}

fn not_found() -> String {
    crate::error("object.not_found", 404, "not found", "", json!({}))
}

impl World {
    fn insert(&self, id: &str, view: Value) {
        self.objects.borrow_mut().insert(id.to_string(), view);
    }

    fn view(&self, id: &str) -> Option<Value> {
        self.objects.borrow().get(id).cloned()
    }

    fn push_end(&self, id: &str, end: &str, to: &str) {
        let mut objects = self.objects.borrow_mut();
        let Some(o) = objects.get_mut(id) else { return };
        let mut list = o["references"][end].as_array().cloned().unwrap_or_default();
        if !list.iter().any(|x| x == to) {
            list.push(json!(to));
            o["references"][end] = Value::Array(list);
        }
    }

    fn drop_end(&self, id: &str, end: &str, to: &str) {
        let mut objects = self.objects.borrow_mut();
        let Some(o) = objects.get_mut(id) else { return };
        if let Some(list) = o["references"][end].as_array_mut() {
            list.retain(|x| x != to);
        }
    }

    fn link(&self, reference: &str, from: &str, to: &str) {
        let end = reference.rsplit('.').next().unwrap();
        self.push_end(from, end, to);
        if let Some(rev) = reverse(reference) {
            self.push_end(to, rev, from);
        }
    }

    fn unlink(&self, reference: &str, from: &str, to: &str) {
        let end = reference.rsplit('.').next().unwrap();
        self.drop_end(from, end, to);
        if let Some(rev) = reverse(reference) {
            self.drop_end(to, rev, from);
        }
    }

    /// Delete an object; its links end with it.
    fn delete(&self, id: &str) {
        let mut objects = self.objects.borrow_mut();
        objects.remove(id);
        for o in objects.values_mut() {
            if let Some(refs) = o["references"].as_object_mut() {
                for list in refs.values_mut() {
                    if let Some(l) = list.as_array_mut() {
                        l.retain(|x| x != id);
                    }
                }
            }
        }
    }

    fn apply(&self, as_system: bool, order: &Value) -> Result<Value, String> {
        self.orders.borrow_mut().push((as_system, order.clone()));
        let ops = order["ops"]
            .as_array()
            .or(order.as_array())
            .cloned()
            .unwrap_or_default();
        if !self.one_order.get() {
            self.names.borrow_mut().clear();
        }
        for op in &ops {
            if let Some(r) = op["ref"].as_str()
                && !self.names.borrow_mut().insert(r.to_string())
            {
                return Err(crate::error(
                    "order.duplicate_ref",
                    400,
                    "local reference used twice",
                    "",
                    json!({ "ref": r }),
                ));
            }
        }
        let mut locals: Map<String, Value> = Map::new();
        let resolve = |locals: &Map<String, Value>, v: &Value| -> String {
            let s = v.as_str().unwrap_or_default();
            locals
                .get(s)
                .and_then(Value::as_str)
                .unwrap_or(s)
                .to_string()
        };
        for op in ops {
            match op["op"].as_str().unwrap_or_default() {
                "create" => {
                    let n = self.counter.get() + 1;
                    self.counter.set(n);
                    let id = format!("new{n}");
                    let parts: Vec<Value> = op["types"]
                        .as_object()
                        .unwrap()
                        .iter()
                        .map(|(t, a)| {
                            let mut a = a.clone();
                            if t == ASSIGNMENT {
                                assert!(a.get("origin").is_none(), "only the kernel sets origin");
                                a["origin"] = json!(ORIGIN);
                            }
                            json!({ "type": t, "attributes": a })
                        })
                        .collect();
                    let room = resolve(&locals, &op["room"]);
                    assert!(
                        room.starts_with("r-") || room.starts_with("new"),
                        "a room by id, not by name: {room}"
                    );
                    self.insert(
                        &id,
                        json!({ "rooms": [room], "parts": parts, "references": {} }),
                    );
                    locals.insert(op["ref"].as_str().unwrap().to_string(), json!(id));
                }
                "link" => {
                    let to = resolve(&locals, &op["to"]);
                    assert!(self.view(&to).is_some(), "link to an unknown object {to}");
                    if self.gone.borrow().contains(&to) {
                        return Err(crate::error(
                            "object.deleted",
                            409,
                            "deleted",
                            "",
                            json!({}),
                        ));
                    }
                    self.link(
                        op["reference"].as_str().unwrap(),
                        &resolve(&locals, &op["from"]),
                        &to,
                    )
                }
                "unlink" => self.unlink(
                    op["reference"].as_str().unwrap(),
                    &resolve(&locals, &op["from"]),
                    &resolve(&locals, &op["to"]),
                ),
                "delete" => self.delete(&resolve(&locals, &op["id"])),
                "freeze" => {
                    if let Some(o) = self
                        .objects
                        .borrow_mut()
                        .get_mut(op["id"].as_str().unwrap())
                    {
                        o["frozen"] = json!(true);
                    }
                }
                other => panic!("unexpected op {other}"),
            }
        }
        Ok(Value::Object(locals))
    }

    fn find(&self, t: &str, filter: &Value) -> Value {
        let objects = self.objects.borrow();
        if let Some(eq) = filter["equals"].as_object() {
            let hits: Vec<Value> = objects
                .iter()
                .filter(|(_, v)| {
                    part(v, t).is_some_and(|p| eq.iter().all(|(k, x)| p.get(k) == Some(x)))
                })
                .map(|(id, v)| json!({ "id": id, "parts": v["parts"] }))
                .collect();
            return Value::Array(hits);
        }
        let w = filter["where"].as_str().unwrap_or("");
        // `profile = '<name>' or profile = '<name>'`, as the module asks for assignments
        let profiles: Vec<&str> = w
            .split("profile = '")
            .skip(1)
            .filter_map(|s| s.split('\'').next())
            .collect();
        let mut ids: Vec<&String> = objects
            .iter()
            .filter(|(_, v)| part(v, t).is_some())
            .filter(|(_, v)| {
                !w.contains("status = 'finalized'")
                    || part(v, t).unwrap().get("status") == Some(&json!("finalized"))
            })
            .filter(|(_, v)| !w.contains("_frozen = false") || v["frozen"] != true)
            .filter(|(_, v)| {
                profiles.is_empty()
                    || profiles
                        .iter()
                        .any(|p| part(v, t).unwrap().get("profile") == Some(&json!(p)))
            })
            .map(|(id, _)| id)
            .collect();
        if let Some(after) = filter["after"].as_str() {
            ids.retain(|id| id.as_str() > after);
        }
        let limit = filter["limit"].as_u64().unwrap_or(100).clamp(1, 500) as usize;
        let more = ids.len() > limit;
        ids.truncate(limit);
        let next = if more { json!(ids.last()) } else { Value::Null };
        json!({ "items": ids.iter().map(|id| json!({ "id": id, "parts": objects[*id]["parts"] })).collect::<Vec<_>>(), "next": next })
    }

    /// Writes so far, by anyone.
    fn writes(&self) -> usize {
        self.orders.borrow().len()
    }

    /// Current assignments of a profile (by name) as `(holder, room)`, sorted.
    fn assigned(&self, profile: &str) -> Vec<(String, String)> {
        let objects = self.objects.borrow();
        let mut out: Vec<(String, String)> = objects
            .values()
            .filter(|v| part(v, ASSIGNMENT).is_some_and(|a| a["profile"] == json!(profile)))
            .map(|v| {
                (
                    v["references"]["holder"][0].as_str().unwrap().to_string(),
                    v["rooms"][0].as_str().unwrap().to_string(),
                )
            })
            .collect();
        out.sort();
        out
    }

    /// Run `f` as the hooks of one order: the calls of `order` in it share the order's local names.
    fn in_one_order<T>(&self, f: impl FnOnce() -> T) -> T {
        self.one_order.set(true);
        self.names.borrow_mut().clear();
        let out = f();
        self.one_order.set(false);
        out
    }

    fn room_of(&self, id: &str) -> String {
        self.view(id).unwrap()["references"]["room"][0]
            .as_str()
            .unwrap()
            .to_string()
    }
}

/// Can the carrier read the object? Not an assignment that lies only in the root room (the carrier
/// reads assignments in `accounting` and below); everything else here it reads.
fn readable(view: &Value) -> bool {
    part(view, ASSIGNMENT).is_none() || view["rooms"] != json!(["root"])
}

/// A handle on the world; `read_only` as the kernel gives a `before` hook.
struct Hand<'a> {
    world: &'a World,
    system: bool,
    read_only: bool,
}

impl Host for Hand<'_> {
    fn me(&self) -> String {
        "system".into()
    }
    /// The object as the kernel shows it: `rooms` without the room `accounting`, which nobody
    /// here reads (the carrier reads only the rooms below it).
    fn get(&self, id: &str) -> Result<Value, String> {
        self.world.reads.borrow_mut().push(id.to_string());
        let mut v = self.world.view(id).ok_or_else(not_found)?;
        if !readable(&v) || self.world.gone.borrow().contains(id) {
            return Err(not_found());
        }
        if let Some(rooms) = v["rooms"].as_array_mut() {
            rooms.retain(|r| r != R_MAIN);
        }
        Ok(v)
    }
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String> {
        let v = self.world.view(id).filter(readable).ok_or_else(not_found)?;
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
        if self.read_only {
            return Err(crate::error(
                "module.read_only",
                409,
                "read only",
                "",
                json!({ "reason": "hook" }),
            ));
        }
        self.world.apply(self.system, ops)
    }
    fn may(&self, _id: &str, _art: &str) -> Result<bool, String> {
        Ok(true)
    }
    fn query(&self, t: &str, filter: &Value) -> Result<Value, String> {
        let mut v = self.world.find(t, filter);
        let keep = |x: &Value| {
            x["id"]
                .as_str()
                .and_then(|id| self.world.view(id))
                .is_some_and(|o| readable(&o))
        };
        if let Some(a) = v.as_array_mut() {
            a.retain(keep);
        } else if let Some(a) = v["items"].as_array_mut() {
            a.retain(keep);
        }
        Ok(v)
    }
    fn rooms(&self) -> Result<Value, String> {
        Ok(
            json!({ "accounting": R_MAIN, "accounting/desks": R_DESKS, "accounting/years": R_YEARS }),
        )
    }
    fn today(&self) -> Result<String, String> {
        Ok("2026-12-25".into())
    }
    fn system(&self) -> Result<Box<dyn Host + '_>, String> {
        Ok(Box::new(Hand {
            world: self.world,
            system: true,
            read_only: self.read_only,
        }))
    }
    fn ledger(&self) -> Result<Box<dyn Host + '_>, String> {
        self.system()
    }
}

type Hook = fn(&dyn Host, &Value) -> Result<Value, String>;

/// Run a hook as the kernel would: in a `before` phase on a read-only handle.
fn run(w: &World, f: Hook, params: &Value) -> Result<Value, String> {
    let hand = Hand {
        world: w,
        system: false,
        read_only: params["phase"] == "before",
    };
    f(&hand, params)
}

/// Delete an object and run the filter hook on leaving, with the old state as the kernel gives it.
fn delete_with_hook(w: &World, f: Hook, filter: &str, t: &str, id: &str) -> Value {
    let old = w.view(id).unwrap();
    w.delete(id);
    run(
        w,
        f,
        &json!({ "phase": "after", "on": "leave", "filter": filter, "type": t, "id": id, "deleted": true, "old": old }),
    )
    .unwrap()
}

fn obj(t: &str, attrs: Value, refs: Value) -> Value {
    json!({ "rooms": [R_MAIN], "parts": [{ "type": t, "attributes": attrs }], "references": refs })
}

/// Accounts of two clerks and two advisors.
fn books() -> World {
    let w = World::default();
    for a in ["clerk1", "clerk2", "adv1", "adv2"] {
        w.insert(a, obj("base:PersonAccount", json!({}), json!({})));
    }
    w
}

fn add_year(w: &World, id: &str, year: i64) {
    w.insert(
        id,
        obj(YEAR, json!({ "year": year, "status": "open" }), json!({})),
    );
}

fn add_desk(w: &World, id: &str, name: &str, clerk: &str) {
    w.insert(id, obj(DESK, json!({ "name": name }), json!({})));
    w.link("accounting:Desk.clerk", id, clerk);
}

fn add_mandate(w: &World, id: &str, advisor: &str, years: &[&str]) {
    w.insert(
        id,
        obj(MANDATE, json!({ "startDate": "2026-01-01" }), json!({})),
    );
    w.link("accounting:Mandate.advisor", id, advisor);
    for y in years {
        w.link("accounting:Mandate.fiscalYears", id, y);
    }
}

fn hook(on: &str, t: &str, id: &str) -> Value {
    json!({ "phase": "after", "on": on, "type": t, "id": id })
}

fn error_id(e: &str) -> String {
    serde_json::from_str::<Value>(e).unwrap()["error_id"]
        .as_str()
        .unwrap()
        .to_string()
}

/// Is every room created in an order linked in the same order?
fn rooms_linked_in_the_same_order(w: &World) {
    for (_, order) in w.orders.borrow().iter() {
        let ops = order.as_array().unwrap();
        for c in ops
            .iter()
            .filter(|o| o["op"] == "create" && o["types"][ROOM].is_object())
        {
            assert!(
                ops.iter().any(|o| o["op"] == "link"
                    && o["to"] == c["ref"]
                    && o["reference"].as_str().unwrap().ends_with(".room")),
                "room {} not linked in its order",
                c["ref"]
            );
        }
    }
}

fn pairs<S: AsRef<str>>(holder: &str, rooms: &[S]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = rooms
        .iter()
        .map(|r| (holder.to_string(), r.as_ref().to_string()))
        .collect();
    v.sort();
    v
}

// --- yearRoom

#[test]
fn year_room_creates_the_room_once_as_the_carrier() {
    let w = books();
    add_year(&w, "y26", 2026);
    let out = run(&w, year_room, &hook("create", YEAR, "y26")).unwrap();
    assert_eq!(out["created"], true);
    let room = w.room_of("y26");
    assert_eq!(out["room"], json!(room));
    let rview = w.view(&room).unwrap();
    assert_eq!(rview["rooms"][0], R_YEARS);
    assert_eq!(part(&rview, ROOM).unwrap()["name"], "2026");
    let orders = w.orders.borrow().clone();
    assert_eq!(orders.len(), 1);
    assert!(orders[0].0, "written as the carrier");
    rooms_linked_in_the_same_order(&w);
    // a second run writes nothing
    let out = run(&w, year_room, &hook("create", YEAR, "y26")).unwrap();
    assert_eq!(out["created"], false);
    assert_eq!(w.writes(), 1);
}

#[test]
fn room_hooks_refuse_direct_calls() {
    let w = books();
    add_year(&w, "y26", 2026);
    add_desk(&w, "d1", "Front desk", "clerk1");
    add_mandate(&w, "m1", "adv1", &["y26"]);
    for (f, id) in [
        (year_room as Hook, "y26"),
        (sync_desk, "d1"),
        (sync_mandate, "m1"),
    ] {
        let e = run(&w, f, &json!({ "id": id })).unwrap_err();
        assert_eq!(error_id(&e), "accounting.hook_only");
    }
    assert_eq!(w.writes(), 0);
}

#[test]
fn a_before_hook_could_not_write() {
    // the reason the delete hooks run on leaving a filter: a `before` handle is read-only
    let w = books();
    add_desk(&w, "d1", "Front desk", "clerk1");
    let e = run(
        &w,
        sync_desk,
        &json!({ "phase": "before", "on": "delete", "type": DESK, "id": "d1" }),
    )
    .unwrap_err();
    assert_eq!(error_id(&e), "module.read_only");
}

#[test]
fn an_assignment_made_by_hand_is_left_alone() {
    // a tenant administrator assigned `desk` at a desk room by hand: not the module's to end
    let w = books();
    add_desk(&w, "d1", "Front desk", "clerk1");
    run(&w, sync_desk, &hook("create", DESK, "d1")).unwrap();
    let room = w.room_of("d1");
    w.insert(
        "by-hand",
        json!({ "rooms": [room], "parts": [{ "type": ASSIGNMENT, "attributes": { "profile": P_DESK } }],
                "references": { "holder": ["clerk2"] } }),
    );
    w.push_end("clerk2", "assignments", "by-hand");
    run(&w, sync_desk, &json!({ "phase": "after", "on": "unlink", "type": DESK, "id": "d1", "end": "clerk", "other": "clerk2" })).unwrap();
    assert!(w.view("by-hand").is_some());
}

// --- syncDesk

#[test]
fn a_new_desk_gets_its_room_and_its_clerk_the_profile_there() {
    let w = books();
    add_desk(&w, "d1", "Front desk", "clerk1");
    // create and link of the clerk in the same order: both hooks run, in either order
    run(&w, sync_desk, &hook("link", DESK, "d1")).unwrap();
    let writes = w.writes();
    run(&w, sync_desk, &hook("create", DESK, "d1")).unwrap();
    assert_eq!(
        w.writes(),
        writes,
        "the second hook finds everything in place"
    );
    let room = w.room_of("d1");
    let rview = w.view(&room).unwrap();
    assert_eq!(rview["rooms"][0], R_DESKS);
    assert_eq!(part(&rview, ROOM).unwrap()["name"], "Front desk");
    assert_eq!(w.assigned(P_DESK), vec![("clerk1".to_string(), room)]);
    assert!(
        w.orders.borrow().iter().all(|(sys, _)| *sys),
        "written as the carrier"
    );
    rooms_linked_in_the_same_order(&w);
    let orders = w.orders.borrow();
    let ops: Vec<&Value> = orders
        .iter()
        .flat_map(|(_, o)| o.as_array().unwrap())
        .collect();
    assert!(
        ops.iter()
            .any(|op| op["types"][ASSIGNMENT]["profileRooms"] == false
                && op["types"][ASSIGNMENT]["profile"] == P_DESK)
    );
    assert!(
        ops.iter()
            .all(|op| op["reference"] != "base:Assignment.profile")
    );
}

#[test]
fn a_change_of_clerk_moves_the_assignment() {
    let w = books();
    add_desk(&w, "d1", "Front desk", "clerk1");
    run(&w, sync_desk, &hook("create", DESK, "d1")).unwrap();
    let room = w.room_of("d1");
    // the head of accounting unlinks the clerk, then links another
    w.unlink("accounting:Desk.clerk", "d1", "clerk1");
    let out = run(
        &w,
        sync_desk,
        &json!({ "phase": "after", "on": "unlink", "type": DESK, "id": "d1", "end": "clerk", "other": "clerk1" }),
    )
    .unwrap();
    assert_eq!(out["ended"].as_array().unwrap().len(), 1);
    assert!(w.assigned(P_DESK).is_empty());
    w.link("accounting:Desk.clerk", "d1", "clerk2");
    run(&w, sync_desk, &hook("link", DESK, "d1")).unwrap();
    assert_eq!(
        w.assigned(P_DESK),
        vec![("clerk2".to_string(), room.clone())]
    );
    assert_eq!(w.room_of("d1"), room, "the room stays");
    let before = w.writes();
    run(&w, sync_desk, &hook("link", DESK, "d1")).unwrap();
    assert_eq!(w.writes(), before);
}

#[test]
fn deleting_a_desk_ends_the_assignment_and_keeps_the_room() {
    let w = books();
    add_desk(&w, "d1", "Front desk", "clerk1");
    add_desk(&w, "d2", "Back office", "clerk1");
    run(&w, sync_desk, &hook("create", DESK, "d1")).unwrap();
    run(&w, sync_desk, &hook("create", DESK, "d2")).unwrap();
    let (room1, room2) = (w.room_of("d1"), w.room_of("d2"));
    w.insert(
        "e1",
        json!({ "rooms": [room1], "parts": [{ "type": ENTRY, "attributes": { "status": "draft" } }], "references": {} }),
    );
    let out = delete_with_hook(&w, sync_desk, "@anyDesk", DESK, "d1");
    assert_eq!(out["ended"].as_array().unwrap().len(), 1);
    assert_eq!(
        w.assigned(P_DESK),
        vec![("clerk1".to_string(), room2)],
        "the other desk stays"
    );
    assert!(w.view(&room1).is_some() && w.view("e1").is_some());
    let last = w.orders.borrow().last().unwrap().1.clone();
    assert_eq!(
        last.as_array().unwrap().len(),
        1,
        "only the assignment ends"
    );
    assert_eq!(last[0]["op"], "delete");
}

// --- syncMandate

/// Two fiscal years with their rooms.
fn years(w: &World) -> (String, String) {
    add_year(w, "y25", 2025);
    add_year(w, "y26", 2026);
    run(w, year_room, &hook("create", YEAR, "y25")).unwrap();
    run(w, year_room, &hook("create", YEAR, "y26")).unwrap();
    (w.room_of("y25"), w.room_of("y26"))
}

#[test]
fn a_mandate_assigns_the_advisor_at_its_years_and_the_chart_of_accounts() {
    let w = books();
    let (r25, r26) = years(&w);
    add_mandate(&w, "m1", "adv1", &["y25", "y26"]);
    run(&w, sync_mandate, &hook("create", MANDATE, "m1")).unwrap();
    assert_eq!(w.assigned(P_ADVISOR), pairs("adv1", &[&r25, &r26]));
    assert_eq!(w.assigned(P_ADVISOR_BASE), pairs("adv1", &[R_MAIN]));
    assert!(w.orders.borrow().iter().all(|(sys, _)| *sys));
    // the link hooks of the same order find everything in place
    let before = w.writes();
    run(&w, sync_mandate, &hook("link", MANDATE, "m1")).unwrap();
    assert_eq!(w.writes(), before);
}

#[test]
fn a_year_room_made_after_the_mandate_reaches_its_advisor() {
    // the mandate's hooks ran before the year had a room: the year's hook catches up
    let w = books();
    add_year(&w, "y26", 2026);
    add_mandate(&w, "m1", "adv1", &["y26"]);
    run(&w, sync_mandate, &hook("create", MANDATE, "m1")).unwrap();
    assert!(w.assigned(P_ADVISOR).is_empty());
    assert_eq!(w.assigned(P_ADVISOR_BASE), pairs("adv1", &[R_MAIN]));
    run(&w, year_room, &hook("create", YEAR, "y26")).unwrap();
    assert_eq!(w.assigned(P_ADVISOR), pairs("adv1", &[w.room_of("y26")]));
}

#[test]
fn two_mandates_for_one_year_keep_the_assignment_until_the_last_goes() {
    let w = books();
    let (_, r26) = years(&w);
    add_mandate(&w, "m1", "adv1", &["y26"]);
    add_mandate(&w, "m2", "adv1", &["y26"]);
    run(&w, sync_mandate, &hook("create", MANDATE, "m1")).unwrap();
    run(&w, sync_mandate, &hook("create", MANDATE, "m2")).unwrap();
    assert_eq!(w.assigned(P_ADVISOR), pairs("adv1", &[&r26]));
    let before = w.writes();
    delete_with_hook(&w, sync_mandate, "@anyMandate", MANDATE, "m2");
    assert_eq!(
        w.writes(),
        before,
        "the other mandate still covers the year"
    );
    assert_eq!(w.assigned(P_ADVISOR), pairs("adv1", &[&r26]));
    delete_with_hook(&w, sync_mandate, "@anyMandate", MANDATE, "m1");
    assert!(w.assigned(P_ADVISOR).is_empty());
    assert!(
        w.assigned(P_ADVISOR_BASE).is_empty(),
        "the last mandate ends the base profile"
    );
}

#[test]
fn unlinking_a_year_ends_its_assignment_only() {
    let w = books();
    let (_, r26) = years(&w);
    add_mandate(&w, "m1", "adv1", &["y25", "y26"]);
    run(&w, sync_mandate, &hook("create", MANDATE, "m1")).unwrap();
    w.unlink("accounting:Mandate.fiscalYears", "m1", "y25");
    let out = run(
        &w,
        sync_mandate,
        &json!({ "phase": "after", "on": "unlink", "type": MANDATE, "id": "m1", "end": "fiscalYears", "other": "y25" }),
    )
    .unwrap();
    assert_eq!(out["ended"].as_array().unwrap().len(), 1);
    assert_eq!(w.assigned(P_ADVISOR), pairs("adv1", &[&r26]));
    assert_eq!(w.assigned(P_ADVISOR_BASE), pairs("adv1", &[R_MAIN]));
}

#[test]
fn deleting_a_year_ends_its_assignments_and_keeps_its_room() {
    let w = books();
    let (r25, r26) = years(&w);
    add_mandate(&w, "m1", "adv1", &["y25", "y26"]);
    run(&w, sync_mandate, &hook("create", MANDATE, "m1")).unwrap();
    delete_with_hook(&w, year_room, "@anyYear", YEAR, "y25");
    assert_eq!(w.assigned(P_ADVISOR), pairs("adv1", &[&r26]));
    assert!(w.view(&r25).is_some());
}

#[test]
fn a_change_of_advisor_moves_the_assignments() {
    let w = books();
    let (_, r26) = years(&w);
    add_mandate(&w, "m1", "adv1", &["y26"]);
    run(&w, sync_mandate, &hook("create", MANDATE, "m1")).unwrap();
    // unlink and link in one order; the unlink hook names the old advisor
    w.unlink("accounting:Mandate.advisor", "m1", "adv1");
    w.link("accounting:Mandate.advisor", "m1", "adv2");
    run(
        &w,
        sync_mandate,
        &json!({ "phase": "after", "on": "unlink", "type": MANDATE, "id": "m1", "end": "advisor", "other": "adv1" }),
    )
    .unwrap();
    assert_eq!(w.assigned(P_ADVISOR), pairs("adv2", &[&r26]));
    assert_eq!(w.assigned(P_ADVISOR_BASE), pairs("adv2", &[R_MAIN]));
    let before = w.writes();
    run(&w, sync_mandate, &hook("link", MANDATE, "m1")).unwrap();
    assert_eq!(w.writes(), before);
}

// --- upgrade, parts A and B

#[test]
fn upgrade_freezes_then_builds_rooms_and_mandates_in_one_go() {
    let w = books();
    add_year(&w, "y25", 2025);
    add_year(&w, "y26", 2026);
    add_mandate(&w, "m1", "adv1", &["y25", "y26"]);
    add_desk(&w, "d-old", "Old desk", "clerk1");
    w.insert(
        "fin",
        obj(
            ENTRY,
            json!({ "status": "finalized" }),
            json!({ "fiscalYear": ["y26"] }),
        ),
    );
    w.insert(
        "draft",
        obj(
            ENTRY,
            json!({ "status": "draft" }),
            json!({ "fiscalYear": ["y26"] }),
        ),
    );
    w.insert("cl", obj(CLEARING, json!({}), json!({})));
    let host = Hand {
        world: &w,
        system: true,
        read_only: false,
    };
    let out = all_sections(
        &host,
        &json!({ "on": "upgrade", "module": "accounting", "from": "0.3.1", "to": "0.5.0" }),
    )
    .unwrap();
    assert_eq!(out["frozenEntries"], 1);
    assert_eq!(out["frozenClearings"], 1);
    assert_eq!(out["yearRooms"], 2);
    assert_eq!(out["assigned"], 3);
    assert_eq!(out["ended"], 0);
    // freezing first, then rooms, then assignments
    let kinds: Vec<String> = w
        .orders
        .borrow()
        .iter()
        .map(|(_, o)| o[0]["op"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(kinds, ["freeze", "freeze", "create", "create"]);
    rooms_linked_in_the_same_order(&w);
    assert_eq!(w.view("fin").unwrap()["frozen"], true);
    assert!(w.view("draft").unwrap().get("frozen").is_none());
    let (r25, r26) = (w.room_of("y25"), w.room_of("y26"));
    assert_eq!(w.assigned(P_ADVISOR), pairs("adv1", &[&r25, &r26]));
    assert_eq!(w.assigned(P_ADVISOR_BASE), pairs("adv1", &[R_MAIN]));
    // no desks are made from the old data, and an old desk gets no room from the upgrade
    assert!(w.assigned(P_DESK).is_empty());
    assert!(w.view("d-old").unwrap()["references"]["room"].is_null());
    // a second run writes nothing
    let before = w.writes();
    let out = all_sections(&host, &json!({ "on": "activate" })).unwrap();
    assert_eq!(w.writes(), before);
    assert_eq!(out["frozenEntries"], 0);
    assert_eq!(out["yearRooms"], 0);
    assert_eq!(out["assigned"], 0);
    assert_eq!(out["ended"], 0);
}

// --- the room `accounting`, which the carrier does not read

#[test]
fn the_carrier_sees_no_room_on_an_assignment_at_the_room_accounting() {
    let w = books();
    years(&w);
    add_mandate(&w, "m1", "adv1", &["y26"]);
    run(&w, sync_mandate, &hook("create", MANDATE, "m1")).unwrap();
    let base = w.view("adv1").unwrap()["references"]["assignments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap().to_string())
        .find(|a| part(&w.view(a).unwrap(), ASSIGNMENT).unwrap()["profile"] == P_ADVISOR_BASE)
        .unwrap();
    let hand = Hand {
        world: &w,
        system: true,
        read_only: false,
    };
    assert_eq!(hand.get(&base).unwrap()["rooms"], json!([]));
}

#[test]
fn advisor_base_is_made_once_and_ends_with_the_last_mandate() {
    let w = books();
    let (_, r26) = years(&w);
    add_mandate(&w, "m1", "adv1", &["y26"]);
    add_mandate(&w, "m2", "adv1", &["y25"]);
    for _ in 0..3 {
        run(&w, sync_mandate, &hook("create", MANDATE, "m1")).unwrap();
        run(&w, sync_mandate, &hook("create", MANDATE, "m2")).unwrap();
    }
    assert_eq!(w.assigned(P_ADVISOR_BASE), pairs("adv1", &[R_MAIN]));
    w.unlink("accounting:Mandate.fiscalYears", "m1", "y26");
    run(
        &w,
        sync_mandate,
        &json!({ "phase": "after", "on": "unlink", "type": MANDATE, "id": "m1", "end": "fiscalYears", "other": "y26" }),
    )
    .unwrap();
    assert!(!w.assigned(P_ADVISOR).contains(&("adv1".to_string(), r26)));
    delete_with_hook(&w, sync_mandate, "@anyMandate", MANDATE, "m1");
    assert_eq!(w.assigned(P_ADVISOR_BASE), pairs("adv1", &[R_MAIN]));
    delete_with_hook(&w, sync_mandate, "@anyMandate", MANDATE, "m2");
    assert!(w.assigned(P_ADVISOR).is_empty());
    assert!(w.assigned(P_ADVISOR_BASE).is_empty());
}

/// An assignment of `profile` to `holder` at `room` as the module made it.
fn module_assignment(w: &World, id: &str, profile: &str, holder: &str, room: &str) {
    w.insert(
        id,
        json!({ "rooms": [room], "parts": [{ "type": ASSIGNMENT, "attributes": { "profile": profile, "profileRooms": false, "origin": ORIGIN } }],
                "references": { "holder": [holder] } }),
    );
    w.push_end(holder, "assignments", id);
}

#[test]
fn upgrade_ends_duplicates_and_assignments_without_a_mandate() {
    // left by earlier versions: three of `advisor-base` for adv1, and adv2 without a mandate
    let w = books();
    let (_, r26) = years(&w);
    add_mandate(&w, "m1", "adv1", &["y26"]);
    run(&w, sync_mandate, &hook("create", MANDATE, "m1")).unwrap();
    module_assignment(&w, "dup1", P_ADVISOR_BASE, "adv1", R_MAIN);
    module_assignment(&w, "dup2", P_ADVISOR_BASE, "adv1", R_MAIN);
    module_assignment(&w, "old-base", P_ADVISOR_BASE, "adv2", R_MAIN);
    module_assignment(&w, "old-year", P_ADVISOR, "adv2", &r26);
    let host = Hand {
        world: &w,
        system: true,
        read_only: false,
    };
    let out = all_sections(&host, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["assigned"], 0);
    assert_eq!(out["ended"], 4);
    assert_eq!(w.assigned(P_ADVISOR_BASE), pairs("adv1", &[R_MAIN]));
    assert_eq!(w.assigned(P_ADVISOR), pairs("adv1", &[&r26]));
    let before = w.writes();
    let out = all_sections(&host, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(w.writes(), before, "a second run writes nothing");
    assert_eq!(out["ended"], 0);
}

/// The view of a year carries every entry of the year: without statistics in the database that
/// read alone takes longer than a section may.
#[test]
fn an_upgrade_does_not_read_a_year_that_has_its_room() {
    let w = books();
    years(&w);
    add_mandate(&w, "m1", "adv1", &["y25", "y26"]);
    let host = Hand {
        world: &w,
        system: true,
        read_only: false,
    };
    w.reads.borrow_mut().clear(); // the hooks that made the rooms read the years
    all_sections(&host, &json!({ "on": "upgrade" })).unwrap();
    let reads = w.reads.borrow();
    assert!(reads.iter().any(|r| r == "m1"));
    assert!(!reads.iter().any(|r| r == "y25" || r == "y26"));
    // the same holds for the account of the advisor, who may have issued entries
    assert!(!reads.iter().any(|r| r == "adv1"));
}

// --- several hook runs in one order: local names do not collide

#[test]
fn two_years_in_one_order() {
    let w = books();
    add_year(&w, "y25", 2025);
    add_year(&w, "y26", 2026);
    w.in_one_order(|| {
        run(&w, year_room, &hook("create", YEAR, "y25")).unwrap();
        run(&w, year_room, &hook("create", YEAR, "y26")).unwrap();
    });
    assert_ne!(w.room_of("y25"), w.room_of("y26"));
}

#[test]
fn two_desks_for_one_clerk_in_one_order() {
    let w = books();
    add_desk(&w, "d1", "Front desk", "clerk1");
    add_desk(&w, "d2", "Back office", "clerk1");
    w.in_one_order(|| {
        for d in ["d1", "d2"] {
            run(&w, sync_desk, &hook("create", DESK, d)).unwrap();
            run(&w, sync_desk, &hook("link", DESK, d)).unwrap();
        }
    });
    assert_eq!(
        w.assigned(P_DESK),
        pairs("clerk1", &[w.room_of("d1"), w.room_of("d2")])
    );
}

/// `[delete clerk1, unlink d1.clerk, unlink d2.clerk]`: at the first unlink the other desk still names
/// the deleted clerk, whose assignments ended with the delete. The same with an advisor's mandates.
#[test]
fn a_holder_deleted_in_the_same_order_gets_no_assignment() {
    let w = books();
    add_desk(&w, "d1", "One", "clerk1");
    add_desk(&w, "d2", "Two", "clerk1");
    for d in ["d1", "d2"] {
        run(&w, sync_desk, &hook("create", DESK, d)).unwrap();
    }
    assert_eq!(w.assigned("accounting:desk").len(), 2);
    add_year(&w, "y1", 2026);
    run(&w, year_room, &hook("create", YEAR, "y1")).unwrap();
    add_mandate(&w, "m1", "adv1", &["y1"]);
    add_mandate(&w, "m2", "adv1", &["y1"]);
    run(&w, sync_mandate, &hook("create", MANDATE, "m1")).unwrap();
    assert_eq!(w.assigned("accounting:advisor").len(), 1);

    let assignments: Vec<String> = w
        .objects
        .borrow()
        .iter()
        .filter(|(_, v)| part(v, ASSIGNMENT).is_some())
        .map(|(id, _)| id.clone())
        .collect();
    for a in &assignments {
        w.delete(a);
    }
    w.gone
        .borrow_mut()
        .extend(["clerk1".to_string(), "adv1".to_string()]);
    for (f, t, reference, end, from, to) in [
        (
            sync_desk as Hook,
            DESK,
            "accounting:Desk.clerk",
            "clerk",
            "d1",
            "clerk1",
        ),
        (
            sync_mandate as Hook,
            MANDATE,
            "accounting:Mandate.advisor",
            "advisor",
            "m1",
            "adv1",
        ),
    ] {
        w.unlink(reference, from, to);
        run(&w, f, &json!({ "phase": "after", "on": "unlink", "type": t, "id": from, "end": end, "other": to })).unwrap();
    }
    assert!(w.assigned("accounting:desk").is_empty());
    assert!(w.assigned("accounting:advisor").is_empty());
    assert!(w.assigned("accounting:advisor-base").is_empty());
}

#[test]
fn a_mandate_with_advisor_and_years_in_one_order() {
    let w = books();
    let (r25, r26) = years(&w);
    add_mandate(&w, "m1", "adv1", &["y25", "y26"]);
    add_mandate(&w, "m2", "adv2", &["y26"]);
    w.in_one_order(|| {
        for m in ["m1", "m2"] {
            run(&w, sync_mandate, &hook("create", MANDATE, m)).unwrap();
            run(&w, sync_mandate, &json!({ "phase": "after", "on": "link", "type": MANDATE, "id": m, "end": "advisor" })).unwrap();
            run(&w, sync_mandate, &json!({ "phase": "after", "on": "link", "type": MANDATE, "id": m, "end": "fiscalYears" })).unwrap();
        }
    });
    let mut advisor = pairs("adv1", &[&r25, &r26]);
    advisor.extend(pairs("adv2", &[&r26]));
    advisor.sort();
    assert_eq!(w.assigned(P_ADVISOR), advisor);
    let mut base = pairs("adv1", &[R_MAIN]);
    base.extend(pairs("adv2", &[R_MAIN]));
    assert_eq!(w.assigned(P_ADVISOR_BASE), base);
}

#[test]
fn the_test_kernel_refuses_a_local_name_used_twice_in_one_order() {
    let w = books();
    let hand = Hand {
        world: &w,
        system: true,
        read_only: false,
    };
    let create =
        json!([{ "op": "create", "ref": "x", "room": R_MAIN, "types": { ROOM: { "name": "x" } } }]);
    let e = w.in_one_order(|| {
        hand.order(&create).unwrap();
        hand.order(&create).unwrap_err()
    });
    assert_eq!(error_id(&e), "order.duplicate_ref");
    hand.order(&create).unwrap();
    hand.order(&create).unwrap();
}

#[test]
fn a_clerk_linked_unlinked_and_linked_again_in_one_order_repeats_a_name() {
    // the limit of names made from ids: the desk's assignment is created twice with the same name;
    // the kernel refuses the order until it keeps local names per call of `order`
    let w = books();
    add_desk(&w, "d1", "Front desk", "clerk1");
    run(&w, sync_desk, &hook("create", DESK, "d1")).unwrap();
    w.unlink("accounting:Desk.clerk", "d1", "clerk1");
    run(&w, sync_desk, &json!({ "phase": "after", "on": "unlink", "type": DESK, "id": "d1", "end": "clerk", "other": "clerk1" })).unwrap();
    let e = w.in_one_order(|| {
        w.link("accounting:Desk.clerk", "d1", "clerk1");
        run(&w, sync_desk, &hook("link", DESK, "d1")).unwrap();
        w.unlink("accounting:Desk.clerk", "d1", "clerk1");
        run(&w, sync_desk, &json!({ "phase": "after", "on": "unlink", "type": DESK, "id": "d1", "end": "clerk", "other": "clerk1" })).unwrap();
        w.link("accounting:Desk.clerk", "d1", "clerk1");
        run(&w, sync_desk, &hook("link", DESK, "d1")).unwrap_err()
    });
    assert_eq!(error_id(&e), "order.duplicate_ref");
}

#[test]
fn upgrade_passes_over_assignments_the_carrier_cannot_read() {
    // an `advisor-base` assignment in the root room: neither the query nor the holder's end shows it
    let w = books();
    module_assignment(&w, "in-root", P_ADVISOR_BASE, "adv2", "root");
    let host = Hand {
        world: &w,
        system: true,
        read_only: false,
    };
    let out = all_sections(&host, &json!({ "on": "upgrade" })).unwrap();
    assert_eq!(out["ended"], 0);
    assert!(w.view("in-root").is_some());
}
