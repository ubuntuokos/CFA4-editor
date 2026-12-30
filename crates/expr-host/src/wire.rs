//! The line protocol between the host and `cfa4-expr-worker`: one JSON object per line on the worker's
//! stdin and stdout. The worker sends property reads (`keyInfo`, `valueAt`) back to the host, because
//! the expression's properties live in the host's project; it never sees the project itself.

use cfa4_expr::{KeyInfo, Value};
use serde::{Deserialize, Serialize};

/// A property value on the wire.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WireValue {
    Num(f64),
    Vec(Vec<f64>),
    Text(String),
}

impl From<&Value> for WireValue {
    fn from(v: &Value) -> Self {
        match v {
            Value::Num(n) => WireValue::Num(*n),
            Value::Vec(v) => WireValue::Vec(v.clone()),
            Value::Text(t) => WireValue::Text(t.clone()),
        }
    }
}

impl From<WireValue> for Value {
    fn from(v: WireValue) -> Self {
        match v {
            WireValue::Num(n) => Value::Num(n),
            WireValue::Vec(v) => Value::Vec(v),
            WireValue::Text(t) => Value::Text(t),
        }
    }
}

/// The keyframes of a property on the wire.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WireKeys {
    pub times: Vec<f64>,
    pub values: Vec<WireValue>,
}

impl From<&KeyInfo> for WireKeys {
    fn from(k: &KeyInfo) -> Self {
        WireKeys { times: k.times.clone(), values: k.values.iter().map(WireValue::from).collect() }
    }
}

impl From<WireKeys> for KeyInfo {
    fn from(k: WireKeys) -> Self {
        KeyInfo { times: k.times, values: k.values.into_iter().map(Value::from).collect() }
    }
}

/// One evaluation the host asks for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvalRequest {
    pub text: String,
    /// The time, in `cfa4_time::Tick` units.
    pub tick: i64,
    pub value: WireValue,
    pub property: String,
    pub property_uid: u64,
    pub layer_index: u64,
    pub frame_duration: f64,
}

/// Host to worker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum ToWorker {
    Eval(Box<EvalRequest>),
    /// The answer to `keyInfo`: `None` when there is no such property.
    Keys {
        keys: Option<WireKeys>,
    },
    /// The answer to `valueAt`.
    Value {
        value: Option<WireValue>,
    },
}

/// Worker to host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum FromWorker {
    KeyInfo {
        path: String,
    },
    ValueAt {
        path: String,
        time: f64,
    },
    Done {
        value: WireValue,
    },
    /// The expression failed (an AE-style message): the worker is still usable.
    Error {
        message: String,
    },
}
