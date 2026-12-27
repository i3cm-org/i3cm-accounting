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
//! `assignments`, by the profile's name and the room. Only assignments the module made (`origin`
//! `module:accounting`, set by the kernel) are kept in step; one a tenant administrator made by
//! hand is left alone. Deleting a desk, a mandate or a fiscal year is seen by a filter hook on
//! leaving (`deleted` and `old` in the parameters), which runs after the delete and may write.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::items::hook_only;
use crate::{Host, YEAR, all_ends, end_of, error, first_end, param, part};

pub const DESK: &str = "accounting:Desk";
pub const MANDATE: &str = "accounting:Mandate";
pub const ROOM: &str = "base:Room";
pub const ASSIGNMENT: &str = "base:Assignment";
/// The `origin` the kernel gives an assignment made by this module's code.
pub const ORIGIN: &str = "module:accounting";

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

pub(crate) fn ids_of(answer: &Value) -> Vec<String> {
    answer
        .as_array()
        .or_else(|| answer["items"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|x| x["id"].as_str().map(String::from))
        .collect()
}

/// All objects of a type the identity reads, page by page.
pub(crate) fn all_of(host: &dyn Host, t: &str) -> Result<Vec<String>, String> {
    all_where(host, t, "")
}

/// All objects of a type the identity reads that match a filter expression (none: all), page by
/// page.
pub(crate) fn all_where(host: &dyn Host, t: &str, filter: &str) -> Result<Vec<String>, String> {
    Ok(ids_of(&Value::Array(all_views(host, t, filter)?)))
}

/// The same with their views, which carry the parts but no references.
fn all_views(host: &dyn Host, t: &str, filter: &str) -> Result<Vec<Value>, String> {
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
        let mut page = host.query(t, &q)?;
        if let Some(items) = page["items"].as_array_mut() {
            out.append(items);
        }
        match page["next"].as_str() {
            Some(n) if Some(n) != after.as_deref() => after = Some(n.to_string()),
            _ => return Ok(out),
        }
    }
}

/// The ids at one end of an object; none if the identity cannot read it. For accounts and years: the
/// view of such an object brings along the entries that point at it, which takes seconds in a
/// database without statistics.
fn end_ids(host: &dyn Host, id: &str, end: &str) -> Result<Vec<String>, String> {
    match all_ends(host, id, end) {
        Err(e) if e.contains("\"object.not_found\"") => Ok(vec![]),
        r => r,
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

/// One assignment of a holder: its id, the profile's name and the room.
#[derive(Debug, Clone)]
struct Held {
    id: String,
    profile: String,
    room: String,
}

/// The assignments the module made to `holder` of the profiles given (names), through the holder's
/// end `assignments`.
///
/// The kernel names in an object's `rooms` only the rooms the identity reads. The carrier reads the
/// rooms below `accounting` (those of desks and years), not the room `accounting` itself, so an
/// assignment of `advisor-base`, which the module makes only there, shows no room: it is taken as
/// one at `main_room`. Any other assignment without a readable room is passed over.
fn held(
    sys: &dyn Host,
    holder: &str,
    profiles: &[&str],
    main_room: Option<&str>,
) -> Result<Vec<Held>, String> {
    let mut out = vec![];
    for a in end_ids(sys, holder, "assignments")? {
        let Ok(aview) = sys.get(&a) else { continue };
        let Some(attrs) = part(&aview, ASSIGNMENT) else {
            continue;
        };
        if attrs.get("origin").and_then(Value::as_str) != Some(ORIGIN) {
            continue;
        }
        let Some(profile) = attrs
            .get("profile")
            .and_then(Value::as_str)
            .map(String::from)
        else {
            continue;
        };
        let room = match (room_of(&aview), main_room) {
            (Some(room), _) => room,
            (None, Some(main)) if profile == P_ADVISOR_BASE => main.to_string(),
            // e.g. `advisor` at the room of a deleted year, which is no longer readable: skipped
            (None, _) => continue,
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
pub(crate) struct Changes {
    ops: Vec<Value>,
    pub(crate) assigned: Vec<Value>,
    pub(crate) ended: Vec<String>,
}

impl Changes {
    /// A new assignment (`profileRooms = false`) of the profile (name) to `holder` at `room` (id).
    fn assign(&mut self, room: &str, profile: &str, holder: &str) {
        let local = local_name("assignment", &format!("{holder}:{profile}:{room}"));
        self.ops.extend([
            json!({ "op": "create", "ref": local, "room": room,
                "types": { ASSIGNMENT: { "profile": profile, "profileRooms": false } } }),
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

/// The local name of an object a hook creates, from what it is (`kind`) and what makes it unique
/// (`key`: the object a room is for; holder, profile and room of an assignment).
///
/// The kernel keeps one set of local names for a whole order, the orders of its hooks included, so a
/// hook that runs twice in one order (two desks or years created in one order, or a mandate with its
/// advisor and years) must not reuse a name. A name made from ids differs between the objects of one
/// order.
///
/// Limit: an object created, deleted and created again in one order gets the same name twice, for
/// example the assignment of a desk's clerk who is linked, unlinked and linked again; the kernel
/// then refuses the order with `order.duplicate_ref`. Once the kernel keeps local names per call of
/// `order`, fixed names are enough again and the limit goes.
pub(crate) fn local_name(kind: &str, key: &str) -> String {
    format!("{kind}:{key}")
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
    let local = local_name("room", id);
    let out = sys.order(&Value::Array(
        room_ops(&local, &parent, name, reference, id).to_vec(),
    ))?;
    let room = out[&local].as_str().unwrap_or_default().to_string();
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

/// Has the open order deleted this holder? From kernel 0.13.0-beta.2 on, `ends` still lists the desks
/// and mandates of such a holder, and the kernel refuses an assignment to it. Asked only before the
/// first assignment of a holder: reading a user account brings along everything that points at it.
fn is_gone(sys: &dyn Host, holder: &str) -> Result<bool, String> {
    match sys.get(holder) {
        Err(e) if e.contains("\"object.not_found\"") => Ok(true),
        r => r.map(|_| false),
    }
}

/// Bring a clerk's `desk` assignments in step with the desks they book at: one at the room of each
/// desk whose `clerk` they are.
fn sync_clerk(sys: &dyn Host, clerk: &str, changes: &mut Changes) -> Result<(), String> {
    let mut want = BTreeSet::new();
    for d in end_ids(sys, clerk, "desks")? {
        if let Ok(dview) = sys.get(&d)
            && part(&dview, DESK).is_some()
        {
            want.extend(first_end(&dview, "room"));
        }
    }
    let have = held(sys, clerk, &[P_DESK], None)?;
    if have.is_empty() && !want.is_empty() && is_gone(sys, clerk)? {
        return Ok(());
    }
    changes.reconcile(&have, P_DESK, clerk, &want);
    Ok(())
}

/// Bring an advisor's assignments in step with their mandates: `advisor` at the rooms of all fiscal
/// years of their mandates (years without a room are left out), `advisor-base` at the room
/// `accounting` while they have a mandate.
fn sync_advisor(
    sys: &dyn Host,
    main_room: &str,
    advisor: &str,
    in_hook: bool,
    changes: &mut Changes,
) -> Result<(), String> {
    let mut mandates = 0;
    let mut rooms = BTreeSet::new();
    let mut seen: BTreeMap<String, Option<String>> = BTreeMap::new();
    for m in end_ids(sys, advisor, "mandates")? {
        let Ok(mview) = sys.get(&m) else { continue };
        if part(&mview, MANDATE).is_none() {
            continue;
        }
        mandates += 1;
        for y in end_of(sys, &mview, &m, "fiscalYears")? {
            if !seen.contains_key(&y) {
                seen.insert(y.clone(), room_of_year(sys, &y)?);
            }
            rooms.extend(seen[&y].clone());
        }
    }
    let have = held(sys, advisor, &[P_ADVISOR, P_ADVISOR_BASE], Some(main_room))?;
    if in_hook && have.is_empty() && mandates > 0 && is_gone(sys, advisor)? {
        return Ok(());
    }
    changes.reconcile(&have, P_ADVISOR, advisor, &rooms);
    let base: BTreeSet<String> = if mandates > 0 {
        BTreeSet::from([main_room.to_string()])
    } else {
        BTreeSet::new()
    };
    changes.reconcile(&have, P_ADVISOR_BASE, advisor, &base);
    Ok(())
}

/// Sync the advisors given, in one order. `in_hook`: in a caller's order, which may have deleted one
/// of them; the upgrade deletes no holder and does not ask.
fn sync_advisors(
    sys: &dyn Host,
    advisors: &BTreeSet<String>,
    in_hook: bool,
) -> Result<Changes, String> {
    let mut changes = Changes::default();
    if advisors.is_empty() {
        return Ok(changes);
    }
    let main_room = module_room(sys, MAIN_ROOM)?;
    for advisor in advisors {
        sync_advisor(sys, &main_room, advisor, in_hook, &mut changes)?;
    }
    changes.write(sys)?;
    Ok(changes)
}

/// The holders of the advisors' assignments the module made, as the carrier reads them.
fn advisor_holders(sys: &dyn Host) -> Result<BTreeSet<String>, String> {
    let filter = format!("profile = '{P_ADVISOR}' or profile = '{P_ADVISOR_BASE}'");
    let mut holders = BTreeSet::new();
    for a in all_where(sys, ASSIGNMENT, &filter)? {
        let Ok(view) = sys.get(&a) else { continue };
        let made_here = part(&view, ASSIGNMENT)
            .and_then(|p| p.get("origin"))
            .and_then(Value::as_str)
            == Some(ORIGIN);
        if made_here {
            holders.extend(first_end(&view, "holder"));
        }
    }
    Ok(holders)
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
        true,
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
        for clerk in &clerks {
            sync_clerk(sys.as_ref(), clerk, &mut changes)?;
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
    let changes = sync_advisors(sys.as_ref(), &advisors, true)?;
    Ok(changes.answer(id))
}

/// The room of a fiscal year, asking for this end only.
fn room_of_year(sys: &dyn Host, year: &str) -> Result<Option<String>, String> {
    Ok(end_ids(sys, year, "room")?.into_iter().next())
}

/// Step of the lifecycle hook, as the carrier: a room for every fiscal year without one. Creates no
/// desks. Answers how many; a second run finds nothing to do.
pub(crate) fn upgrade_years(sys: &dyn Host) -> Result<usize, String> {
    let mut ops = vec![];
    let mut parent: Option<String> = None;
    for view in all_views(sys, YEAR, "")? {
        let Some(y) = view["id"].as_str().map(String::from) else {
            continue;
        };
        if room_of_year(sys, &y)?.is_some() {
            continue;
        }
        if parent.is_none() {
            parent = Some(module_room(sys, YEARS_ROOM)?);
        }
        ops.extend(room_ops(
            &local_name("room", &y),
            parent.as_deref().unwrap_or_default(),
            &name_of(&view, YEAR, "year"),
            "accounting:FiscalYear.room",
            &y,
        ));
    }
    let year_rooms = ops.len() / 2;
    if !ops.is_empty() {
        sys.order(&Value::Array(ops))?;
    }
    Ok(year_rooms)
}

/// Step of the lifecycle hook, as the carrier, after the rooms of the years: the advisors' assignments
/// for all mandates. A second run writes nothing.
pub(crate) fn upgrade_advisors(sys: &dyn Host) -> Result<Changes, String> {
    let mandates = all_of(sys, MANDATE)?;
    let mut advisors = advisors_of(sys, &mandates);
    // also who still holds an advisor's assignment without a mandate, and duplicates of
    // `advisor-base` that versions before 0.5.1 made on every sync: the sync ends them
    advisors.extend(advisor_holders(sys)?);
    sync_advisors(sys, &advisors, false)
}
