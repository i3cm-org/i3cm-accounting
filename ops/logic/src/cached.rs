//! A host that reads each object once. For the checks on the end state of an order and for what is
//! read before a write: reading a line or an entry again also checks every object linked to it
//! again, which adds up over the clearings of one payment. Do not read through it after a write.

use std::cell::RefCell;
use std::collections::HashMap;

use serde_json::Value;

use crate::Host;

pub(crate) struct Cached<'a> {
    host: &'a dyn Host,
    seen: RefCell<HashMap<String, Value>>,
}

impl<'a> Cached<'a> {
    pub(crate) fn new(host: &'a dyn Host) -> Self {
        Cached {
            host,
            seen: RefCell::default(),
        }
    }
}

impl Host for Cached<'_> {
    fn get(&self, id: &str) -> Result<Value, String> {
        if let Some(view) = self.seen.borrow().get(id) {
            return Ok(view.clone());
        }
        let view = self.host.get(id)?;
        self.seen.borrow_mut().insert(id.to_string(), view.clone());
        Ok(view)
    }
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String> {
        self.host.ends(id, end, offset, limit)
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        self.host.order(ops)
    }
    fn may(&self, id: &str, art: &str) -> Result<bool, String> {
        self.host.may(id, art)
    }
    fn query(&self, t: &str, filter: &Value) -> Result<Value, String> {
        self.host.query(t, filter)
    }
    fn rooms(&self) -> Result<Value, String> {
        self.host.rooms()
    }
    fn me(&self) -> String {
        self.host.me()
    }
    fn today(&self) -> Result<String, String> {
        self.host.today()
    }
    fn system(&self) -> Result<Box<dyn Host + '_>, String> {
        self.host.system()
    }
    fn ledger(&self) -> Result<Box<dyn Host + '_>, String> {
        self.host.ledger()
    }
}
