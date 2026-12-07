//! Rooms and assignments. Each fiscal year and each desk has a room of its own, created by the
//! module's carrier and linked at the object's end `room`. The carrier keeps the assignments that
//! give people access through these rooms in step with the data:
//!
//! * `accounting:desk` at the room of every desk of a clerk;
//! * `accounting:advisor` at the room of each fiscal year a tax advisor's mandates cover, and
//!   `accounting:advisor-base` at the room `accounting` as long as the advisor has a mandate.
//!
//! The assignments are computed per holder (clerk or advisor) from the data and only what differs
//! is written, so a hook may run any number of times and in any order within an order. Rooms are
//! found through the end `room`, never by their name; a holder's assignments through its end
//! `assignments`, by profile and room. Deleting a desk, a mandate or a fiscal year is seen by a
//! filter hook on leaving (`deleted` and `old` in the parameters), which runs after the delete and
//! may write.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::items::hook_only;
use crate::{Host, YEAR, end_of, error, first_end, param, part};

pub const DESK: &str = "accounting:Desk";
pub const MANDATE: &str = "accounting:Mandate";
pub const ROOM: &str = "base:Room";
pub const ASSIGNMENT: &str = "base:Assignment";
pub const PROFILE: &str = "base:Profile";

/// The module room the rooms of desks are created in.
pub const DESKS_ROOM: &str = "accounting/desks";
/// The module room the rooms of fiscal years are created in.
pub const YEARS_ROOM: &str = "accounting/years";
/// The module's main room.
pub const MAIN_ROOM: &str = "accounting";

pub const P_DESK: &str = "accounting:desk";
pub const P_ADVISOR: &str = "accounting:advisor";
pub const P_ADVISOR_BASE: &str = "accounting:advisor-base";

/// The id of one of the module's rooms, by its name.
pub fn module_room(host: &dyn Host, name: &str) -> Result<String, String> {
    host.rooms()?[name]
        .as_str()
        .map(String::from)
        .ok_or_else(|| {
            error(
                "accounting.room_missing",
                409,
                "a room of the module is missing in the tenant",
                "Sync the module again; the kernel creates the rooms of the module.",
                json!({ "room": name }),
            )
        })
}

fn ids_of(answer: &Value) -> Vec<String> {
    answer
        .as_array()
        .or_else(|| answer["items"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|x| x["id"].as_str().map(String::from))
        .collect()
}

/// The profile object of a profile of the module, by its name.
pub fn find_profile(host: &dyn Host, name: &str) -> Result<String, String> {
    let found = host.query(PROFILE, &json!({ "equals": { "name": name } }))?;
    ids_of(&found).into_iter().next().ok_or_else(|| {
        error(
            "accounting.profile_missing",
            409,
            "a profile of the module is missing in the tenant",
            "Sync the module again; the kernel creates the profiles of the module.",
            json!({ "profile": name }),
        )
    })
}

/// All objects of a type the identity reads, page by page.
pub(crate) fn all_of(host: &dyn Host, t: &str) -> Result<Vec<String>, String> {
    let mut out = vec![];
    let mut after: Option<String> = None;
    loop {
        let mut q = json!({ "limit": 500 });
        if let Some(a) = &after {
            q["after"] = json!(a);
        }
        let page = host.query(t, &q)?;
        out.extend(ids_of(&page));
        match page["next"].as_str() {
            Some(n) if Some(n) != after.as_deref() => after = Some(n.to_string()),
            _ => return Ok(out),
        }
    }
}

/// The room an object lies in first, from the object view (`rooms`, else `room`).
fn room_of(view: &Value) -> Option<String> {
    view["rooms"]
        .as_array()
        .and_then(|a| a.first())
        .or(view.get("room"))
        .and_then(Value::as_str)
        .map(String::from)
}

/// The ids of the module's profiles, resolved once per hook.
struct Profiles {
    desk: String,
    advisor: String,
    advisor_base: String,
}

impl Profiles {
    fn of(host: &dyn Host) -> Result<Self, String> {
        Ok(Profiles {
            desk: find_profile(host, P_DESK)?,
            advisor: find_profile(host, P_ADVISOR)?,
            advisor_base: find_profile(host, P_ADVISOR_BASE)?,
        })
    }
}

/// One assignment of a holder: its id, the profile's id and the room.
#[derive(Debug, Clone)]
struct Held {
    id: String,
    profile: String,
    room: String,
}

/// The assignments of `holder` of the profiles given (ids), through the holder's end `assignments`.
fn held(sys: &dyn Host, holder: &str, profiles: &[&str]) -> Result<Vec<Held>, String> {
    let Ok(view) = sys.get(holder) else {
        return Ok(vec![]);
    };
    let mut out = vec![];
    for a in end_of(sys, &view, holder, "assignments")? {
        let Ok(aview) = sys.get(&a) else { continue };
        if part(&aview, ASSIGNMENT).is_none() {
            continue;
        }
        let (Some(profile), Some(room)) = (first_end(&aview, "profile"), room_of(&aview)) else {
            continue;
        };
        if profiles.contains(&profile.as_str()) {
            out.push(Held {
                id: a,
                profile,
                room,
            });
        }
    }
    Ok(out)
}

/// The orders a hook writes: assignments made (`profile`, `holder`, `room`) and ended (ids).
#[derive(Default)]
struct Changes {
    ops: Vec<Value>,
    assigned: Vec<Value>,
    ended: Vec<String>,
}

impl Changes {
    /// A new assignment (`profileRooms = false`) of the profile (id) to `holder` at `room` (id).
    fn assign(&mut self, room: &str, profile: &str, holder: &str) {
        let local = format!("a{}", self.assigned.len());
        self.ops.extend([
            json!({ "op": "create", "ref": local, "room": room, "types": { ASSIGNMENT: { "profileRooms": false } } }),
            json!({ "op": "link", "reference": "base:Assignment.profile", "from": local, "to": profile }),
            json!({ "op": "link", "reference": "base:Assignment.holder", "from": local, "to": holder }),
        ]);
        self.assigned
            .push(json!({ "profile": profile, "holder": holder, "room": room }));
    }

    fn end(&mut self, id: &str) {
        self.ops.push(json!({ "op": "delete", "id": id }));
        self.ended.push(id.to_string());
    }

    /// Bring the assignments of `profile` to `holder` (among `have`) to exactly the rooms `want`:
    /// one per room, the rest ended.
    fn reconcile(&mut self, have: &[Held], profile: &str, holder: &str, want: &BTreeSet<String>) {
        let mut kept: BTreeSet<&str> = BTreeSet::new();
        for a in have.iter().filter(|a| a.profile == profile) {
            if want.contains(&a.room) && kept.insert(a.room.as_str()) {
                continue;
            }
            self.end(&a.id);
        }
        for room in want {
            if !kept.contains(room.as_str()) {
                self.assign(room, profile, holder);
            }
        }
    }

    fn write(&self, sys: &dyn Host) -> Result<(), String> {
        if !self.ops.is_empty() {
            sys.order(&Value::Array(self.ops.clone()))?;
        }
        Ok(())
    }

    fn answer(&self, id: &str) -> Value {
        json!({ "id": id, "assigned": self.assigned, "ended": self.ended })
    }
}

fn name_of(view: &Value, t: &str, attr: &str) -> String {
    match part(view, t).and_then(|p| p.get(attr)) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(v) => v.to_string(),
    }
}

/// The operations that create a room named `name` in `parent` (id) and link it at the end
/// `reference` of `object`, in one order.
fn room_ops(local: &str, parent: &str, name: &str, reference: &str, object: &str) -> [Value; 2] {
    [
        json!({ "op": "create", "ref": local, "room": parent, "types": { ROOM: { "name": name } } }),
        json!({ "op": "link", "reference": reference, "from": object, "to": local }),
    ]
}

/// Give the object its room if it has none: create it in the module room `parent` and link it at
/// `reference`, in one order. Answers the room and whether it was created.
fn ensure_room(
    sys: &dyn Host,
    view: &Value,
    id: &str,
    parent: &str,
    name: &str,
    reference: &str,
) -> Result<(String, bool), String> {
    if let Some(room) = first_end(view, "room") {
        return Ok((room, false));
    }
    let parent = module_room(sys, parent)?;
    let out = sys.order(&Value::Array(
        room_ops("room", &parent, name, reference, id).to_vec(),
    ))?;
    let room = out["room"].as_str().unwrap_or_default().to_string();
    Ok((room, true))
}

/// The references of the object a hook concerns: of `old` when the object was deleted (a filter
/// hook on leaving), else as the carrier reads it now. `None` if it is gone or not of type `t`.
fn subject(sys: &dyn Host, params: &Value, id: &str, t: &str) -> Option<(Value, bool)> {
    if params.get("deleted").and_then(Value::as_bool) == Some(true) {
        return Some((params.get("old").cloned().unwrap_or(Value::Null), true));
    }
    let view = sys.get(id).ok()?;
    part(&view, t)?;
    Some((view, false))
}

/// The ids at an end of a view as the kernel shows it (at most 100; enough for one object's
/// clerk or advisor).
fn refs(view: &Value, end: &str) -> Vec<String> {
    view["references"][end]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(String::from))
        .collect()
}

/// The other end of a link or unlink at `end`, if the hook is one.
fn other_at(params: &Value, end: &str) -> Option<String> {
    if params.get("end").and_then(Value::as_str) == Some(end) {
        param(params, "other").map(String::from)
    } else {
        None
    }
}

/// Bring a clerk's `desk` assignments in step with the desks they book at: one at the room of each
/// desk whose `clerk` they are.
fn sync_clerk(
    sys: &dyn Host,
    p: &Profiles,
    clerk: &str,
    changes: &mut Changes,
) -> Result<(), String> {
    let mut want = BTreeSet::new();
    if let Ok(view) = sys.get(clerk) {
        for d in end_of(sys, &view, clerk, "desks")? {
            if let Ok(dview) = sys.get(&d)
                && part(&dview, DESK).is_some()
            {
                want.extend(first_end(&dview, "room"));
            }
        }
    }
    let have = held(sys, clerk, &[&p.desk])?;
    changes.reconcile(&have, &p.desk, clerk, &want);
    Ok(())
}

/// Bring an advisor's assignments in step with their mandates: `advisor` at the rooms of all fiscal
/// years of their mandates (years without a room are left out), `advisor-base` at the room
/// `accounting` while they have a mandate.
fn sync_advisor(
    sys: &dyn Host,
    p: &Profiles,
    main_room: &str,
    advisor: &str,
    changes: &mut Changes,
) -> Result<(), String> {
    let mut mandates = 0;
    let mut rooms = BTreeSet::new();
    let mut seen: BTreeMap<String, Option<String>> = BTreeMap::new();
    if let Ok(aview) = sys.get(advisor) {
        for m in end_of(sys, &aview, advisor, "mandates")? {
            let Ok(mview) = sys.get(&m) else { continue };
            if part(&mview, MANDATE).is_none() {
                continue;
            }
            mandates += 1;
            for y in end_of(sys, &mview, &m, "fiscalYears")? {
                let room = seen
                    .entry(y.clone())
                    .or_insert_with(|| sys.get(&y).ok().and_then(|v| first_end(&v, "room")))
                    .clone();
                rooms.extend(room);
            }
        }
    }
    let have = held(sys, advisor, &[&p.advisor, &p.advisor_base])?;
    changes.reconcile(&have, &p.advisor, advisor, &rooms);
    let base: BTreeSet<String> = if mandates > 0 {
        BTreeSet::from([main_room.to_string()])
    } else {
        BTreeSet::new()
    };
    changes.reconcile(&have, &p.advisor_base, advisor, &base);
    Ok(())
}

/// Sync the advisors given, in one order.
fn sync_advisors(sys: &dyn Host, advisors: &BTreeSet<String>) -> Result<Changes, String> {
    let mut changes = Changes::default();
    if advisors.is_empty() {
        return Ok(changes);
    }
    let p = Profiles::of(sys)?;
    let main_room = module_room(sys, MAIN_ROOM)?;
    for advisor in advisors {
        sync_advisor(sys, &p, &main_room, advisor, &mut changes)?;
    }
    changes.write(sys)?;
    Ok(changes)
}

/// The advisors of the mandates given (ids), as the carrier reads them.
fn advisors_of(sys: &dyn Host, mandates: &[String]) -> BTreeSet<String> {
    mandates
        .iter()
        .filter_map(|m| sys.get(m).ok())
        .filter_map(|v| first_end(&v, "advisor"))
        .collect()
}

/// Hook on a fiscal year, as the carrier: `after` its creation it creates the year's room under
/// `accounting/years`, named by the year, links it at `room` in the same order, and brings the
/// advisors of the year's mandates in step. When the year is deleted (filter hook on leaving), the
/// advisors of its mandates lose their assignment at its room; the room stays.
pub fn year_room(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "yearRoom")?;
    let Some(id) = param(params, "id") else {
        return Ok(json!({}));
    };
    let sys = host.system()?;
    let Some((view, deleted)) = subject(sys.as_ref(), params, id, YEAR) else {
        return Ok(json!({ "id": id, "created": false }));
    };
    let (room, created) = if deleted {
        (Value::Null, false)
    } else {
        let (room, created) = ensure_room(
            sys.as_ref(),
            &view,
            id,
            YEARS_ROOM,
            &name_of(&view, YEAR, "year"),
            "accounting:FiscalYear.room",
        )?;
        (json!(room), created)
    };
    let changes = sync_advisors(
        sys.as_ref(),
        &advisors_of(sys.as_ref(), &refs(&view, "mandates")),
    )?;
    Ok(json!({ "id": id, "room": room, "created": created,
        "assigned": changes.assigned, "ended": changes.ended }))
}

/// Hook on a desk, as the carrier: `after` its creation and after its `clerk` is linked or unlinked
/// it creates the desk's room under `accounting/desks` the first time and links it at `room`, then
/// brings the `desk` assignments of the current and the former clerk in step. When the desk is
/// deleted (filter hook on leaving), its clerk loses the assignment at its room; the room stays
/// with its entries, where the head of accounting reaches them.
pub fn sync_desk(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "syncDesk")?;
    let Some(id) = param(params, "id") else {
        return Ok(json!({}));
    };
    let sys = host.system()?;
    let Some((view, deleted)) = subject(sys.as_ref(), params, id, DESK) else {
        return Ok(json!({ "id": id }));
    };
    if !deleted {
        ensure_room(
            sys.as_ref(),
            &view,
            id,
            DESKS_ROOM,
            &name_of(&view, DESK, "name"),
            "accounting:Desk.room",
        )?;
    }
    let mut clerks: BTreeSet<String> = refs(&view, "clerk").into_iter().collect();
    clerks.extend(other_at(params, "clerk"));
    let mut changes = Changes::default();
    if !clerks.is_empty() {
        let p = Profiles::of(sys.as_ref())?;
        for clerk in &clerks {
            sync_clerk(sys.as_ref(), &p, clerk, &mut changes)?;
        }
        changes.write(sys.as_ref())?;
    }
    Ok(changes.answer(id))
}

/// Hook on a mandate, as the carrier: `after` its creation and after its `advisor` or `fiscalYears`
/// are linked or unlinked, and when it is deleted (filter hook on leaving), it brings the
/// assignments of its advisor, and of an advisor just unlinked, in step with their mandates.
pub fn sync_mandate(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "syncMandate")?;
    let Some(id) = param(params, "id") else {
        return Ok(json!({}));
    };
    let sys = host.system()?;
    let mut advisors: BTreeSet<String> = BTreeSet::new();
    if let Some((view, _)) = subject(sys.as_ref(), params, id, MANDATE) {
        advisors.extend(refs(&view, "advisor"));
    }
    advisors.extend(other_at(params, "advisor"));
    let changes = sync_advisors(sys.as_ref(), &advisors)?;
    Ok(changes.answer(id))
}

/// Part A of the lifecycle hook `upgrade`, as the carrier and in one go: a room for every fiscal
/// year without one, then the advisors' assignments for all mandates. Creates no desks. A second
/// run finds nothing to do and writes nothing.
pub fn upgrade_rooms(sys: &dyn Host) -> Result<Value, String> {
    let mut ops = vec![];
    let mut parent: Option<String> = None;
    for (i, y) in all_of(sys, YEAR)?.iter().enumerate() {
        let Ok(view) = sys.get(y) else { continue };
        if part(&view, YEAR).is_none() || first_end(&view, "room").is_some() {
            continue;
        }
        if parent.is_none() {
            parent = Some(module_room(sys, YEARS_ROOM)?);
        }
        ops.extend(room_ops(
            &format!("room{i}"),
            parent.as_deref().unwrap_or_default(),
            &name_of(&view, YEAR, "year"),
            "accounting:FiscalYear.room",
            y,
        ));
    }
    let year_rooms = ops.len() / 2;
    if !ops.is_empty() {
        sys.order(&Value::Array(ops))?;
    }
    let mandates = all_of(sys, MANDATE)?;
    let changes = sync_advisors(sys, &advisors_of(sys, &mandates))?;
    Ok(json!({
        "yearRooms": year_rooms,
        "assigned": changes.assigned.len(),
        "ended": changes.ended.len(),
    }))
}
