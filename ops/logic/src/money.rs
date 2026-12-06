//! Exact sums of money amounts: decimal strings as fixed-point integers, never floating point.

use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Decimal places kept; amounts with more are refused.
pub const SCALE: u32 = 12;

/// One line's amount, debit positive and credit negative, in units of 10^-SCALE.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Amount {
    pub currency: String,
    pub value: i128,
}

/// Parse a decimal string (`"12.50"`, `"-3"`, `"0.125"`) into units of 10^-SCALE.
pub fn parse_decimal(s: &str) -> Result<i128, String> {
    let s = s.trim();
    let (neg, digits) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let (int, frac) = digits.split_once('.').unwrap_or((digits, ""));
    if int.is_empty() && frac.is_empty() {
        return Err(format!("not a number: {s:?}"));
    }
    if !int.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("not a number: {s:?}"));
    }
    if frac.len() > SCALE as usize {
        return Err(format!("more than {SCALE} decimal places: {s:?}"));
    }
    if int.len() > 24 {
        return Err(format!("too large: {s:?}"));
    }
    let int: i128 = if int.is_empty() {
        0
    } else {
        int.parse().map_err(|_| format!("not a number: {s:?}"))?
    };
    let mut f: i128 = if frac.is_empty() {
        0
    } else {
        frac.parse().map_err(|_| format!("not a number: {s:?}"))?
    };
    f *= 10i128.pow(SCALE - frac.len() as u32);
    let v = int * 10i128.pow(SCALE) + f;
    Ok(if neg { -v } else { v })
}

/// Format units of 10^-SCALE as a decimal string without trailing zeros (at least two places).
pub fn format_decimal(v: i128) -> String {
    let neg = v < 0;
    let a = v.unsigned_abs();
    let unit = 10u128.pow(SCALE);
    let mut frac = format!("{:0width$}", a % unit, width = SCALE as usize);
    while frac.len() > 2 && frac.ends_with('0') {
        frac.pop();
    }
    format!("{}{}.{}", if neg { "-" } else { "" }, a / unit, frac)
}

impl Amount {
    /// From the attributes of a line: `side` (`debit` or `credit`) and `amount` (`Money`).
    pub fn from_line(line: &Map<String, Value>) -> Result<Amount, String> {
        let sign = match line.get("side").and_then(Value::as_str) {
            Some("debit") => 1,
            Some("credit") => -1,
            other => return Err(format!("side {other:?}")),
        };
        let money = line.get("amount").ok_or("no amount")?;
        let currency = money["currency"]
            .as_str()
            .filter(|c| !c.is_empty())
            .ok_or("no currency")?
            .to_string();
        let value = match &money["amount"] {
            Value::String(s) => parse_decimal(s)?,
            Value::Number(n) => parse_decimal(&n.to_string())?,
            _ => return Err("no amount".into()),
        };
        Ok(Amount {
            currency,
            value: sign * value,
        })
    }
}

/// Debit minus credit per currency.
#[derive(Debug, Default)]
pub struct Balance(pub BTreeMap<String, i128>);

impl Balance {
    pub fn of(lines: &[Amount]) -> Balance {
        let mut b = BTreeMap::new();
        for l in lines {
            *b.entry(l.currency.clone()).or_insert(0) += l.value;
        }
        Balance(b)
    }

    /// Currencies whose debit and credit differ, with debit minus credit.
    pub fn unbalanced(&self) -> Vec<(String, String)> {
        self.0
            .iter()
            .filter(|(_, v)| **v != 0)
            .map(|(c, v)| (c.clone(), format_decimal(*v)))
            .collect()
    }
}

/// One cent in units of 10^-SCALE.
pub const CENT: i128 = 10i128.pow(SCALE - 2);

/// `n / d` rounded half away from zero (`d > 0`).
fn div_round(n: i128, d: i128) -> i128 {
    let (q, r) = (n / d, n % d);
    if r.abs() * 2 >= d { q + n.signum() } else { q }
}

/// Round units of 10^-SCALE to whole cents, half away from zero.
pub fn round_cents(v: i128) -> i128 {
    div_round(v, CENT) * CENT
}

/// VAT on `base` at `rate` percent (both in units of 10^-SCALE), rounded once from the exact product
/// to whole cents, half away from zero. `None` if the product does not fit.
pub fn vat(base: i128, rate: i128) -> Option<i128> {
    let exact = base.checked_mul(rate)?; // units of 10^-2·SCALE
    let per_cent = 10i128.pow(SCALE).checked_mul(100)?.checked_mul(CENT)?;
    Some(div_round(exact, per_cent) * CENT)
}

/// Money as the kernel writes it: `{"amount", "currency"}`.
pub fn money(v: i128, currency: &str) -> Value {
    serde_json::json!({ "amount": format_decimal(v), "currency": currency })
}

/// Amount and currency of a `Money` value.
pub fn parse_money(m: &Value) -> Result<(i128, String), String> {
    let currency = m["currency"]
        .as_str()
        .filter(|c| !c.is_empty())
        .ok_or("no currency")?
        .to_string();
    let value = match &m["amount"] {
        Value::String(s) => parse_decimal(s)?,
        Value::Number(n) => parse_decimal(&n.to_string())?,
        _ => return Err("no amount".into()),
    };
    Ok((value, currency))
}

/// A decimal attribute (string or number).
pub fn parse_value(v: &Value) -> Result<i128, String> {
    match v {
        Value::String(s) => parse_decimal(s),
        Value::Number(n) => parse_decimal(&n.to_string()),
        _ => Err("not a number".into()),
    }
}
