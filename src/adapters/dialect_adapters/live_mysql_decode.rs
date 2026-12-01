//! MySQL/MariaDB binary row decoding and parameter conversion helpers.

use crate::common::types::FieldInfo;
use crate::core::params::ParamValue;
use mysql_async::{Row, Value as MyVal};
use serde_json::{Map, Value as JsonVal};

pub(crate) fn my_val_to_json(val: MyVal) -> JsonVal {
    match val {
        MyVal::NULL => JsonVal::Null,
        MyVal::Int(i) => JsonVal::Number(i.into()),
        MyVal::UInt(u) => JsonVal::Number(u.into()),
        MyVal::Float(f) => serde_json::Number::from_f64(f64::from(f))
            .map(JsonVal::Number)
            .unwrap_or(JsonVal::Null),
        MyVal::Double(d) => serde_json::Number::from_f64(d)
            .map(JsonVal::Number)
            .unwrap_or(JsonVal::Null),
        MyVal::Bytes(b) => match String::from_utf8(b) {
            Ok(s) => JsonVal::String(s),
            Err(e) => {
                let hex: String = e.into_bytes().iter().map(|x| format!("{x:02x}")).collect();
                JsonVal::String(format!("0x{hex}"))
            }
        },
        MyVal::Date(y, m, d, hh, mm, ss, us) => {
            if hh == 0 && mm == 0 && ss == 0 && us == 0 {
                JsonVal::String(format!("{y:04}-{m:02}-{d:02}"))
            } else if us == 0 {
                JsonVal::String(format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}"))
            } else {
                JsonVal::String(format!(
                    "{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}.{us:06}"
                ))
            }
        }
        MyVal::Time(neg, days, h, m, s, us) => {
            let sign = if neg { "-" } else { "" };
            let total_h = days * 24 + u32::from(h);
            if us == 0 {
                JsonVal::String(format!("{sign}{total_h:02}:{m:02}:{s:02}"))
            } else {
                JsonVal::String(format!("{sign}{total_h:02}:{m:02}:{s:02}.{us:06}"))
            }
        }
    }
}

pub(crate) fn param_to_my(v: &ParamValue) -> MyVal {
    match v {
        ParamValue::Null => MyVal::NULL,
        ParamValue::Bool(b) => MyVal::Int(i64::from(*b)),
        ParamValue::Int(i) => MyVal::Int(*i),
        ParamValue::Float(f) => MyVal::Double(*f),
        ParamValue::Text(s) => MyVal::Bytes(s.as_bytes().to_vec()),
    }
}

pub(crate) fn row_to_map(row: &mut Row) -> (Vec<FieldInfo>, Map<String, JsonVal>) {
    let cols = row.columns_ref();
    let fields: Vec<FieldInfo> = cols
        .iter()
        .map(|c| FieldInfo::with_type(c.name_str().to_string(), format!("{:?}", c.column_type())))
        .collect();
    let mut map = Map::new();
    for (idx, field) in fields.iter().enumerate() {
        let val = row.take::<MyVal, _>(idx).unwrap_or(MyVal::NULL);
        map.insert(field.name.clone(), my_val_to_json(val));
    }
    (fields, map)
}
