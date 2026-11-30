//! Cassandra CQL value decoding and parameter conversion helpers.

use crate::core::params::ParamValue;
use scylla::value::CqlValue;
use serde_json::Value as JsonVal;

pub(crate) fn cql_to_json(val: &CqlValue) -> JsonVal {
    match val {
        CqlValue::Empty => JsonVal::Null,
        CqlValue::Boolean(b) => JsonVal::Bool(*b),
        CqlValue::TinyInt(i) => JsonVal::Number((*i).into()),
        CqlValue::SmallInt(i) => JsonVal::Number((*i).into()),
        CqlValue::Int(i) => JsonVal::Number((*i).into()),
        CqlValue::BigInt(i) => JsonVal::Number((*i).into()),
        CqlValue::Float(f) => serde_json::Number::from_f64(f64::from(*f))
            .map(JsonVal::Number)
            .unwrap_or(JsonVal::Null),
        CqlValue::Double(d) => serde_json::Number::from_f64(*d)
            .map(JsonVal::Number)
            .unwrap_or(JsonVal::Null),
        CqlValue::Text(s) | CqlValue::Ascii(s) => JsonVal::String(s.clone()),
        CqlValue::Uuid(u) => JsonVal::String(u.to_string()),
        CqlValue::Inet(ip) => JsonVal::String(ip.to_string()),
        CqlValue::Blob(b) => {
            let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
            JsonVal::String(format!("0x{hex}"))
        }
        other => JsonVal::String(format!("{other:?}")),
    }
}

pub(crate) fn param_to_cql(v: &ParamValue) -> Option<CqlValue> {
    match v {
        ParamValue::Null => None,
        ParamValue::Bool(b) => Some(CqlValue::Boolean(*b)),
        ParamValue::Int(i) => Some(CqlValue::BigInt(*i)),
        ParamValue::Float(f) => Some(CqlValue::Double(*f)),
        ParamValue::Text(s) => Some(CqlValue::Text(s.clone())),
    }
}
