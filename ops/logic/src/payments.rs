//! Up to which day the payments are booked, per payment account. Whoever writes reminders asks for the
//! oldest of these days.

use serde_json::{Value, json};

use crate::items::hook_only;
use crate::rooms::all_where;
use crate::{ACCOUNT, Host, PAYMENTS_BOOKED, changed, error, param, part};

/// A day as `YYYY-MM-DD`, so that days compare as text.
pub(crate) fn is_day(s: &str) -> bool {
    let shape = s.len() == 10
        && s.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        });
    if !shape {
        return false;
    }
    let n = |r: std::ops::Range<usize>| s[r].parse::<u32>().unwrap_or(0);
    let (y, m, d) = (n(0..4), n(5..7), n(8..10));
    let last = match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    (1..=last).contains(&d)
}

pub(crate) fn bad_date(date: &str) -> String {
    error(
        "accounting.bad_date",
        400,
        "not a day",
        "Pass a day as YYYY-MM-DD.",
        json!({ "date": date }),
    )
}

fn future(date: &str, today: &str) -> String {
    error(
        "accounting.date_in_future",
        422,
        "payments cannot be booked up to a day to come",
        "Give today or an earlier day.",
        json!({ "date": date, "today": today }),
    )
}

/// The payment accounts in use: `payment` and `active`.
fn accounts(host: &dyn Host) -> Result<Vec<String>, String> {
    all_where(host, ACCOUNT, "payment = true and active = true")
}

/// Transaction hook on `PaymentsBooked`: only at a payment account, and no day to come.
pub fn check_payments(host: &dyn Host, params: &Value) -> Result<Value, String> {
    hook_only(params, "checkPayments")?;
    let ledger = host.ledger()?;
    let today = host.today()?;
    for (id, kinds) in changed(params) {
        let view = ledger.get(id)?;
        let Some(p) = part(&view, PAYMENTS_BOOKED) else {
            continue;
        };
        let through = p.get("through").and_then(Value::as_str).unwrap_or_default();
        if through > today.as_str() {
            return Err(future(through, &today));
        }
        // only when attached: the head of accounting may take `payment` off again, and the day then says nothing
        if kinds.iter().any(|k| matches!(*k, "create" | "attach"))
            && !part(&view, ACCOUNT).is_some_and(|a| a.get("payment") == Some(&json!(true)))
        {
            return Err(not_a_payment_account(id));
        }
    }
    Ok(json!({}))
}

fn not_a_payment_account(id: &str) -> String {
    error(
        "accounting.not_a_payment_account",
        422,
        "the object is not a payment account in use",
        "Pass an active account with `payment` set, such as a bank account or the cash box.",
        json!({ "id": id }),
    )
}

/// Operation `confirmPayments` (`{date?, account?}`): the payments are booked up to the day (today if
/// not given), at one payment account or at all in use, written with the caller's rights.
pub fn confirm_payments(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let today = host.today()?;
    let date = param(params, "date").unwrap_or(&today);
    if !is_day(date) {
        return Err(bad_date(date));
    }
    if date > today.as_str() {
        return Err(future(date, &today));
    }
    let mut ids = accounts(host)?;
    if let Some(one) = param(params, "account") {
        if !ids.iter().any(|id| id == one) {
            return Err(not_a_payment_account(one));
        }
        ids = vec![one.to_string()];
    }
    if ids.is_empty() {
        return Err(error(
            "accounting.no_payment_account",
            422,
            "no account is marked as a payment account",
            "The head of accounting sets `payment` on the bank accounts and the cash box.",
            json!({}),
        ));
    }
    let mut ops = vec![];
    for id in &ids {
        ops.push(if part(&host.get(id)?, PAYMENTS_BOOKED).is_some() {
            json!({ "op": "update", "id": id, "types": { PAYMENTS_BOOKED: { "through": date } } })
        } else {
            json!({ "op": "attach", "id": id, "type": PAYMENTS_BOOKED, "values": { "through": date } })
        });
    }
    host.order(&Value::Array(ops))?;
    Ok(json!({ "through": date, "accounts": ids }))
}

/// Operation `paymentsBooked`: the oldest day of all payment accounts in use, read with the caller's
/// rights; `null` as long as one of them has none, there is no payment account, or the caller does not
/// read them all: a day too recent would lead to wrong reminders.
pub fn payments_booked(host: &dyn Host, _params: &Value) -> Result<Value, String> {
    let mut days = vec![];
    let mut list = vec![];
    for id in accounts(host)? {
        let view = host.get(&id)?;
        let through = part(&view, PAYMENTS_BOOKED)
            .and_then(|p| p.get("through")?.as_str())
            .map(String::from);
        list.push(json!({ "id": id, "through": through }));
        days.push(through);
    }
    let all = accounts(host.ledger()?.as_ref())?.len() == days.len();
    // `None` sorts before every day
    let through = days.into_iter().min().flatten().filter(|_| all);
    Ok(json!({ "through": through, "accounts": list }))
}
