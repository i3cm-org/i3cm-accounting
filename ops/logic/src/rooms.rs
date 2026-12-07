//! Rooms and assignments. Each fiscal year and each desk has a room of its own, created by the
//! module's carrier and linked at the object's end `room`. The carrier keeps the assignments that
//! give people access through these rooms in step with the data:
//!
//! * `accounting:desk` at a desk's room, for the desk's clerk;
//! * `accounting:advisor` at the room of each fiscal year a tax advisor's mandates cover, and
//!   `accounting:advisor-base` at the room `accounting` as long as the advisor has a mandate.
//!
//! Every hook here computes the state it wants and writes only what differs, so it may run any
//! number of times and in any order within an order. Rooms are found through the end `room`, never
//! by their name; assignments as `base:Assignment` objects by profile, holder and room.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::items::hook_only;
use crate::{Host, end_of, first_end, param, part};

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

/// One assignment as the carrier reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    pub id: String,
    pub profile: String,
    pub holder: String,
    pub room: String,
}

/// All objects of a type the identity reads, page by page; `filter` is the `where` (empty for all).
pub(crate) fn all_of(host: &dyn Host, t: &str, filter: &str) -> Result<Vec<String>, String> {
    let mut out = vec![];
    let mut after: Option<String> = None;
    loop {
        let mut q = json!({ "limit": 500 });
        if !filter.is_empty() {
            q["where"] = json!(filter);
        }
        if let Some(a) = &after {
            q["after"] = json!(a);
        }
        let page = host.query(t, &q)?;
        out.extend(
            page["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|i| i["id"].as_str().map(String::from)),
        );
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

/// The profile an assignment names, by its name. The end `profile` points to a `base:Profile`; where
/// the carrier reads it, its `name` counts, otherwise the end's value, which then is the name the
/// orders link to.
fn profile_of(host: &dyn Host, view: &Value) -> Option<String> {
    let id = first_end(view, "profile")?;
    if let Ok(pview) = host.get(&id)
        && let Some(name) = part(&pview, PROFILE)
            .and_then(|p| p.get("name"))
            .and_then(Value::as_str)
    {
        return Some(name.to_string());
    }
    Some(id)
}

/// The module's assignments the carrier reads, of the profiles named.
pub fn assignments(host: &dyn Host, profiles: &[&str]) -> Result<Vec<Assignment>, String> {
    let mut out = vec![];
    for id in all_of(host, ASSIGNMENT, "profileRooms = false")? {
        let Ok(view) = host.get(&id) else { continue };
        let (Some(profile), Some(holder), Some(room)) = (
            profile_of(host, &view),
            first_end(&view, "holder"),
            room_of(&view),
        ) else {
            continue;
        };
        if profiles.contains(&profile.as_str()) {
            out.push(Assignment {
                id,
                profile,
                holder,
                room,
            });
        }
    }
    Ok(out)
}

/// The operations of one new assignment (`profileRooms = false`) of `profile` to `holder` at `room`
/// (an id, a module room's name, or the local name of a room created in the same order).
fn assign_ops(local: &str, room: &str, profile: &str, holder: &str) -> [Value; 3] {
    [
        json!({ "op": "create", "ref": local, "room": room, "types": { ASSIGNMENT: { "profileRooms": false } } }),
        json!({ "op": "link", "reference": "base:Assignment.profile", "from": local, "to": profile }),
        json!({ "op": "link", "reference": "base:Assignment.holder", "from": local, "to": holder }),
    ]
}

/// What a hook changed: assignments made (`profile`, `holder`, `room`) and ended (ids).
#[derive(Default)]
struct Changes {
    ops: Vec<Value>,
    assigned: Vec<Value>,
    ended: Vec<String>,
}

impl Changes {
    fn assign(&mut self, room: &str, profile: &str, holder: &str) {
        let local = format!("a{}", self.assigned.len());
        self.ops.extend(assign_ops(&local, room, profile, holder));
        self.assigned
            .push(json!({ "profile": profile, "holder": holder, "room": room }));
    }

    fn end(&mut self, a: &Assignment) {
        self.ops.push(json!({ "op": "delete", "id": a.id }));
        self.ended.push(a.id.clone());
    }

    /// Bring the assignments of `profile` to `holder` (among `have`) to exactly the rooms `want`:
    /// one per room, the rest ended.
    fn reconcile(
        &mut self,
        have: &[Assignment],
        profile: &str,
        holder: &str,
        want: &BTreeSet<String>,
    ) {
        let mut kept: BTreeSet<&str> = BTreeSet::new();
        for a in have
            .iter()
            .filter(|a| a.profile == profile && a.holder == holder)
        {
            if want.contains(&a.room) && kept.insert(a.room.as_str()) {
                continue;
            }
            self.end(a);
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
}

fn name_of(view: &Value, t: &str, attr: &str) -> String {
    match part(view, t).and_then(|p| p.get(attr)) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(v) => v.to_string(),
    }
}

/// Hook `after` on creating a fiscal year, as the carrier: create the year's room under
/// `accounting/years`, named by the year, and link it at `room` in the same order.
pub fn year_room(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "yearRoom")?;
    let Some(id) = param(params, "id") else {
        return Ok(json!({}));
    };
    let sys = host.system()?;
    let Ok(view) = sys.get(id) else {
        return Ok(json!({ "id": id, "created": false }));
    };
    if part(&view, crate::YEAR).is_none() {
        return Ok(json!({ "id": id, "created": false }));
    }
    if let Some(room) = first_end(&view, "room") {
        return Ok(json!({ "id": id, "room": room, "created": false }));
    }
    let out = sys.order(&Value::Array(room_ops(
        "room",
        YEARS_ROOM,
        &name_of(&view, crate::YEAR, "year"),
        "accounting:FiscalYear.room",
        id,
    )))?;
    Ok(
        json!({ "id": id, "room": out.get("room").cloned().unwrap_or(Value::Null), "created": true }),
    )
}

/// Create a room named `name` in `parent` and link it at the end `reference` of `object`.
fn room_ops(local: &str, parent: &str, name: &str, reference: &str, object: &str) -> Vec<Value> {
    vec![
        json!({ "op": "create", "ref": local, "room": parent, "types": { ROOM: { "name": name } } }),
        json!({ "op": "link", "reference": reference, "from": object, "to": local }),
    ]
}

/// Hook on a desk (`after` on create and on linking or unlinking `clerk`, `before` on delete), as
/// the carrier: create the desk's room the first time and link it at `room`; keep exactly one
/// assignment of `desk` at that room, for the current clerk. On delete the assignment ends; the
/// room stays with its entries, where the head of accounting reaches them.
pub fn sync_desk(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "syncDesk")?;
    let Some(id) = param(params, "id") else {
        return Ok(json!({}));
    };
    let deleting = params.get("on").and_then(Value::as_str) == Some("delete");
    let sys = host.system()?;
    let Ok(view) = sys.get(id) else {
        return Ok(json!({ "id": id }));
    };
    if part(&view, DESK).is_none() {
        return Ok(json!({ "id": id }));
    }
    let clerk = if deleting {
        None
    } else {
        first_end(&view, "clerk")
    };
    let mut changes = Changes::default();
    let (room, have) = match first_end(&view, "room") {
        Some(room) => {
            let have: Vec<Assignment> = assignments(sys.as_ref(), &[P_DESK])?
                .into_iter()
                .filter(|a| a.room == room)
                .collect();
            (room, have)
        }
        None if deleting => return Ok(json!({ "id": id, "assigned": [], "ended": [] })),
        None => {
            // a new room, linked in the same order; nobody is assigned there yet
            changes.ops.extend(room_ops(
                "room",
                DESKS_ROOM,
                &name_of(&view, DESK, "name"),
                "accounting:Desk.room",
                id,
            ));
            ("room".to_string(), vec![])
        }
    };
    let want: BTreeSet<String> = clerk.iter().map(|_| room.clone()).collect();
    let mut holders: BTreeSet<String> = have.iter().map(|a| a.holder.clone()).collect();
    holders.extend(clerk.clone());
    for holder in &holders {
        let w = if Some(holder) == clerk.as_ref() {
            want.clone()
        } else {
            BTreeSet::new()
        };
        changes.reconcile(&have, P_DESK, holder, &w);
    }
    changes.write(sys.as_ref())?;
    Ok(json!({ "id": id, "assigned": changes.assigned, "ended": changes.ended }))
}

/// The rooms an advisor's mandates call for: the rooms of all fiscal years of the advisor's
/// mandates, leaving out `without` (a mandate being deleted). Years without a room are skipped.
fn advisor_rooms(
    sys: &dyn Host,
    advisor: &str,
    without: Option<&str>,
) -> Result<(usize, BTreeSet<String>), String> {
    let Ok(aview) = sys.get(advisor) else {
        return Ok((0, BTreeSet::new()));
    };
    let mut mandates = 0;
    let mut rooms = BTreeSet::new();
    let mut seen: BTreeMap<String, Option<String>> = BTreeMap::new();
    for m in end_of(sys, &aview, advisor, "mandates")? {
        if Some(m.as_str()) == without {
            continue;
        }
        let Ok(mview) = sys.get(&m) else { continue };
        if part(&mview, MANDATE).is_none() {
            continue;
        }
        mandates += 1;
        for y in end_of(sys, &mview, &m, "fiscalYears")? {
            let room = match seen.get(&y) {
                Some(r) => r.clone(),
                None => {
                    let r = sys.get(&y).ok().and_then(|v| first_end(&v, "room"));
                    seen.insert(y.clone(), r.clone());
                    r
                }
            };
            rooms.extend(room);
        }
    }
    Ok((mandates, rooms))
}

/// Bring the assignments of one advisor in step with their mandates.
fn sync_advisor(
    sys: &dyn Host,
    have: &[Assignment],
    advisor: &str,
    without: Option<&str>,
    changes: &mut Changes,
) -> Result<(), String> {
    let (mandates, rooms) = advisor_rooms(sys, advisor, without)?;
    changes.reconcile(have, P_ADVISOR, advisor, &rooms);
    // the base profile lies at the room `accounting` only; any existing one counts
    let base: Vec<&Assignment> = have
        .iter()
        .filter(|a| a.profile == P_ADVISOR_BASE && a.holder == advisor)
        .collect();
    if mandates == 0 {
        for a in base {
            changes.end(a);
        }
    } else if base.is_empty() {
        changes.assign(MAIN_ROOM, P_ADVISOR_BASE, advisor);
    } else {
        for a in &base[1..] {
            changes.end(a);
        }
    }
    Ok(())
}

/// Hook on a mandate (`after` on create and on linking or unlinking `advisor` and `fiscalYears`,
/// `before` on delete), as the carrier: for each advisor concerned, `advisor` at the rooms of all
/// years of their mandates and `advisor-base` at the room `accounting` while they have a mandate.
/// A mandate being deleted no longer counts.
pub fn sync_mandate(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "syncMandate")?;
    let Some(id) = param(params, "id") else {
        return Ok(json!({}));
    };
    let on = params.get("on").and_then(Value::as_str);
    let without = (on == Some("delete")).then_some(id);
    let sys = host.system()?;
    let mut advisors: BTreeSet<String> = BTreeSet::new();
    if let Ok(view) = sys.get(id) {
        advisors.extend(first_end(&view, "advisor"));
    }
    // the advisor unlinked from the mandate is concerned as well
    if params.get("end").and_then(Value::as_str) == Some("advisor")
        && let Some(other) = param(params, "other")
    {
        advisors.insert(other.to_string());
    }
    if advisors.is_empty() {
        return Ok(json!({ "id": id, "assigned": [], "ended": [] }));
    }
    let have = assignments(sys.as_ref(), &[P_ADVISOR, P_ADVISOR_BASE])?;
    let mut changes = Changes::default();
    for advisor in &advisors {
        sync_advisor(sys.as_ref(), &have, advisor, without, &mut changes)?;
    }
    changes.write(sys.as_ref())?;
    Ok(json!({ "id": id, "assigned": changes.assigned, "ended": changes.ended }))
}

/// Part A of the lifecycle hook `upgrade`, as the carrier and in one go: a room for every fiscal
/// year without one, then the advisors' assignments for all mandates. Creates no desks. A second
/// run finds nothing to do and writes nothing.
pub fn upgrade_rooms(sys: &dyn Host) -> Result<Value, String> {
    let mut ops = vec![];
    for (i, y) in all_of(sys, crate::YEAR, "")?.iter().enumerate() {
        let Ok(view) = sys.get(y) else { continue };
        if part(&view, crate::YEAR).is_none() || first_end(&view, "room").is_some() {
            continue;
        }
        ops.extend(room_ops(
            &format!("room{i}"),
            YEARS_ROOM,
            &name_of(&view, crate::YEAR, "year"),
            "accounting:FiscalYear.room",
            y,
        ));
    }
    let year_rooms = ops.len() / 2;
    if !ops.is_empty() {
        sys.order(&Value::Array(ops))?;
    }
    let mut advisors: BTreeSet<String> = BTreeSet::new();
    for m in all_of(sys, MANDATE, "")? {
        if let Ok(view) = sys.get(&m) {
            advisors.extend(first_end(&view, "advisor"));
        }
    }
    let have = assignments(sys, &[P_ADVISOR, P_ADVISOR_BASE])?;
    // holders of advisor profiles without any mandate lose them as well
    advisors.extend(have.iter().map(|a| a.holder.clone()));
    let mut changes = Changes::default();
    for advisor in &advisors {
        sync_advisor(sys, &have, advisor, None, &mut changes)?;
    }
    changes.write(sys)?;
    Ok(json!({
        "yearRooms": year_rooms,
        "assigned": changes.assigned.len(),
        "ended": changes.ended.len(),
    }))
}
