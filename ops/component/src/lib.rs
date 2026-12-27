//! The accounting module's code as a WebAssembly component (world `i3cm:module`): dispatches
//! operations and hooks by name to `accounting-logic`, with the kernel's connection as host.

wit_bindgen::generate!({ path: "../wit", world: "module" });

use accounting_logic::Host;
use serde_json::{Value, json};

struct Accounting;

/// The kernel's connection of the call.
struct Kernel<'a>(&'a Connection);

fn parse(text: Result<String, String>) -> Result<Value, String> {
    serde_json::from_str(&text?).map_err(|e| e.to_string())
}

impl Host for Kernel<'_> {
    fn get(&self, id: &str) -> Result<Value, String> {
        let view = parse(self.0.get(id))?;
        // from kernel 0.13.0-beta.2 on, what the open order deleted is still answered, marked
        if view["deleted"] == true {
            return Err(accounting_logic::error(
                "object.not_found",
                404,
                "not allowed or not found",
                "",
                json!({ "id": id }),
            ));
        }
        Ok(view)
    }

    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String> {
        let v = parse(self.0.ends(id, end, offset, limit))?;
        Ok(v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default())
    }

    fn order(&self, ops: &Value) -> Result<Value, String> {
        parse(self.0.order(&ops.to_string()))
    }

    fn may(&self, id: &str, art: &str) -> Result<bool, String> {
        // no fallback: the code asks only `write@…`, where the fallback does not count
        self.0.may(id, art, None)
    }

    fn query(&self, t: &str, filter: &Value) -> Result<Value, String> {
        parse(self.0.query(t, &filter.to_string()))
    }

    fn rooms(&self) -> Result<Value, String> {
        parse(self.0.rooms())
    }

    fn me(&self) -> String {
        self.0.me()
    }

    fn today(&self) -> Result<String, String> {
        parse(self.0.tenant_time("{}"))?["today"]
            .as_str()
            .map(String::from)
            .ok_or_else(|| "the kernel gave no day".into())
    }

    fn system(&self) -> Result<Box<dyn Host + '_>, String> {
        Ok(Box::new(System(self.0.impersonate("system")?)))
    }

    fn ledger(&self) -> Result<Box<dyn Host + '_>, String> {
        Ok(Box::new(System(self.0.impersonate("ledger")?)))
    }
}

/// The kernel's connection acting as one of the module's carriers (`system` or `ledger`).
struct System(Connection);

impl Host for System {
    fn get(&self, id: &str) -> Result<Value, String> {
        Kernel(&self.0).get(id)
    }
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String> {
        Kernel(&self.0).ends(id, end, offset, limit)
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        Kernel(&self.0).order(ops)
    }
    fn may(&self, id: &str, art: &str) -> Result<bool, String> {
        Kernel(&self.0).may(id, art)
    }
    fn query(&self, t: &str, filter: &Value) -> Result<Value, String> {
        Kernel(&self.0).query(t, filter)
    }
    fn rooms(&self) -> Result<Value, String> {
        Kernel(&self.0).rooms()
    }
    fn me(&self) -> String {
        self.0.me()
    }
    fn today(&self) -> Result<String, String> {
        Kernel(&self.0).today()
    }
    fn system(&self) -> Result<Box<dyn Host + '_>, String> {
        Ok(Box::new(System(self.0.impersonate("system")?)))
    }
    fn ledger(&self) -> Result<Box<dyn Host + '_>, String> {
        Ok(Box::new(System(self.0.impersonate("ledger")?)))
    }
}

impl Guest for Accounting {
    fn run(conn: &Connection, op: String, params: String) -> Result<String, String> {
        let params: Value = serde_json::from_str(&params).unwrap_or(Value::Null);
        let host = Kernel(conn);
        let out = match op.as_str() {
            "finalize" => accounting_logic::finalize(&host, &params),
            "checkEntry" => accounting_logic::check_entry(&host, &params),
            "draftCopy" => accounting_logic::copying::draft_copy(&host, &params),
            "seal" => accounting_logic::freeze::seal(&host, &params),
            "upgrade" => accounting_logic::freeze::upgrade(&host, &params),
            "yearRoom" => accounting_logic::rooms::year_room(&host, &params),
            "syncDesk" => accounting_logic::rooms::sync_desk(&host, &params),
            "syncMandate" => accounting_logic::rooms::sync_mandate(&host, &params),
            "reverse" => accounting_logic::reversal::reverse(&host, &params),
            "bookPayment" => accounting_logic::booking::book_payment(&host, &params),
            "suggestItems" => accounting_logic::suggesting::suggest(&host, &params),
            "clear" => accounting_logic::items::clear(&host, &params),
            "invoiceData" => accounting_logic::invoice::invoice_data(&host, &params),
            "openItems" => accounting_logic::items::open_items(&host, &params),
            "syncItem" => accounting_logic::items::sync_item(&host, &params),
            "holdLine" => accounting_logic::items::hold_line(&host, &params),
            "checkClearing" => accounting_logic::items::check_clearing(&host, &params),
            "checkItem" => accounting_logic::items::check_item(&host, &params),
            "checkAccount" => accounting_logic::items::check_account(&host, &params),
            "blockPayment" => accounting_logic::paying::block(&host, &params),
            "releasePayment" => accounting_logic::paying::release(&host, &params),
            "instructPayment" => accounting_logic::paying::instruct(&host, &params),
            "withdrawPayment" => accounting_logic::paying::withdraw(&host, &params),
            "guardBlock" => accounting_logic::paying::guard_block(&host, &params),
            "checkPaying" => accounting_logic::paying::check(&host, &params),
            "backfillOpenItems" => accounting_logic::items::backfill(&host, &params),
            "guardTaxRate" => accounting_logic::tax::guard_tax_rate(&host, &params),
            "checkTaxRate" => accounting_logic::tax::check_tax_rate(&host, &params),
            "taxRate" => accounting_logic::tax::tax_rate(&host, &params),
            "checkPayments" => accounting_logic::payments::check_payments(&host, &params),
            "confirmPayments" => accounting_logic::payments::confirm_payments(&host, &params),
            "paymentsBooked" => accounting_logic::payments::payments_booked(&host, &params),
            "guardYear" => accounting_logic::guard_year(&host, &params),
            "guardDelete" => accounting_logic::guard::guard_delete(&host, &params),
            other => Err(accounting_logic::error(
                "accounting.unknown_operation",
                404,
                "no such operation",
                "See the operations in the module's README.",
                json!({ "op": other }),
            )),
        };
        out.map(|v| v.to_string())
    }
}

export!(Accounting);
