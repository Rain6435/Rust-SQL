//! Decodes binary result rows from PostgreSQL prepared statements into JSON values.
//!
//! Numbers and booleans become JSON numbers and booleans. `numeric`, dates, and times become
//! strings in PostgreSQL's text form, so no precision is lost. A column type with no decoder
//! is an error that tells the user to cast it to text, never a guessed value.

use crate::common::types::FieldInfo;
use crate::core::errors::DbCoreError;
use serde_json::{Map, Number, Value};
use std::error::Error;
use std::fmt::Write;
use tokio_postgres::types::{FromSql, Kind, Type};
use tokio_postgres::{Column, Row};

type BoxErr = Box<dyn Error + Sync + Send>;

/// PostgreSQL `numeric`, decoded from its binary form into exact decimal text.
pub(crate) struct PgNumeric(pub String);

impl<'a> FromSql<'a> for PgNumeric {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, BoxErr> {
        let word = |i: usize| -> Result<u16, BoxErr> {
            raw.get(i..i + 2)
                .map(|b| u16::from_be_bytes([b[0], b[1]]))
                .ok_or_else(|| "truncated numeric value".into())
        };
        let ndigits = word(0)? as usize;
        let weight = word(2)? as i16 as i64;
        let sign = word(4)?;
        let dscale = word(6)? as usize;
        let digits = (0..ndigits)
            .map(|i| word(8 + 2 * i))
            .collect::<Result<Vec<_>, _>>()?;
        let digit = |i: i64| -> u16 {
            usize::try_from(i)
                .ok()
                .and_then(|i| digits.get(i).copied())
                .unwrap_or(0)
        };
        let prefix = match sign {
            0x0000 => "",
            0x4000 => "-",
            0xC000 => return Ok(Self("NaN".into())),
            0xD000 => return Ok(Self("Infinity".into())),
            0xF000 => return Ok(Self("-Infinity".into())),
            other => return Err(format!("invalid numeric sign {other:#x}").into()),
        };
        let mut out = prefix.to_string();
        if weight < 0 {
            out.push('0');
        } else {
            for i in 0..=weight {
                if i == 0 {
                    write!(out, "{}", digit(i))?;
                } else {
                    write!(out, "{:04}", digit(i))?;
                }
            }
        }
        if dscale > 0 {
            let mut frac = String::new();
            let mut i = weight + 1;
            while frac.len() < dscale {
                write!(frac, "{:04}", digit(i))?;
                i += 1;
            }
            frac.truncate(dscale);
            out.push('.');
            out.push_str(&frac);
        }
        Ok(Self(out))
    }

    fn accepts(ty: &Type) -> bool {
        *ty == Type::NUMERIC
    }
}

/// Enum labels arrive as their UTF-8 text in binary format.
struct EnumLabel(String);

impl<'a> FromSql<'a> for EnumLabel {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, BoxErr> {
        Ok(Self(std::str::from_utf8(raw)?.to_string()))
    }

    fn accepts(ty: &Type) -> bool {
        matches!(ty.kind(), Kind::Enum(_))
    }
}

fn get<'a, T: FromSql<'a>>(row: &'a Row, idx: usize) -> Result<Option<T>, tokio_postgres::Error> {
    row.try_get::<_, Option<T>>(idx)
}

pub(crate) use super::live_pg_types::{fmt_date, fmt_time};

fn decode_value(row: &Row, idx: usize, col: &Column) -> Result<Value, DbCoreError> {
    let ty = col.type_();
    let float = |f: Option<f64>| {
        f.map(|f| Number::from_f64(f).map_or_else(|| Value::String(f.to_string()), Value::Number))
    };
    let decoded = match *ty {
        Type::BOOL => get::<bool>(row, idx).map(|v| v.map(Value::Bool)),
        Type::INT2 => get::<i16>(row, idx).map(|v| v.map(Value::from)),
        Type::INT4 => get::<i32>(row, idx).map(|v| v.map(Value::from)),
        Type::INT8 => get::<i64>(row, idx).map(|v| v.map(Value::from)),
        Type::OID => get::<u32>(row, idx).map(|v| v.map(Value::from)),
        Type::FLOAT4 => get::<f32>(row, idx).map(|v| float(v.map(f64::from))),
        Type::FLOAT8 => get::<f64>(row, idx).map(float),
        Type::NUMERIC => get::<PgNumeric>(row, idx).map(|v| v.map(|n| Value::String(n.0))),
        Type::JSON | Type::JSONB => get::<Value>(row, idx),
        Type::UUID => get::<uuid::Uuid>(row, idx).map(|v| v.map(|u| Value::String(u.to_string()))),
        Type::BYTEA => get::<Vec<u8>>(row, idx).map(|v| {
            v.map(|b| {
                Value::String(b.iter().fold("\\x".to_string(), |mut s, x| {
                    let _ = write!(s, "{x:02x}");
                    s
                }))
            })
        }),
        Type::DATE => get::<time::Date>(row, idx).map(|v| v.map(|d| Value::String(fmt_date(d)))),
        Type::TIME => get::<time::Time>(row, idx).map(|v| v.map(|t| Value::String(fmt_time(t)))),
        Type::TIMESTAMP => get::<time::PrimitiveDateTime>(row, idx).map(|v| {
            v.map(|t| Value::String(format!("{} {}", fmt_date(t.date()), fmt_time(t.time()))))
        }),
        Type::TIMESTAMPTZ => get::<time::OffsetDateTime>(row, idx).map(|v| {
            v.map(|t| {
                let t = t.to_offset(time::UtcOffset::UTC);
                Value::String(format!("{} {}+00", fmt_date(t.date()), fmt_time(t.time())))
            })
        }),
        Type::INET | Type::CIDR => {
            get::<crate::adapters::dialect_adapters::live_pg_types::PgInet>(row, idx)
                .map(|v| v.map(|x| Value::String(x.0)))
        }
        Type::INTERVAL => {
            get::<crate::adapters::dialect_adapters::live_pg_types::PgInterval>(row, idx)
                .map(|v| v.map(|x| Value::String(x.0)))
        }
        Type::MACADDR | Type::MACADDR8 => {
            get::<crate::adapters::dialect_adapters::live_pg_types::PgMacAddr>(row, idx)
                .map(|v| v.map(|x| Value::String(x.0)))
        }
        Type::POINT | Type::BOX | Type::LSEG | Type::CIRCLE => {
            get::<crate::adapters::dialect_adapters::live_pg_types::PgGeom>(row, idx)
                .map(|v| v.map(|x| Value::String(x.0)))
        }
        Type::BOOL_ARRAY => get::<Vec<Option<bool>>>(row, idx).map(|v| {
            v.map(|arr| {
                Value::Array(
                    arr.into_iter()
                        .map(|x| x.map_or(Value::Null, Value::Bool))
                        .collect(),
                )
            })
        }),
        Type::INT2_ARRAY => get::<Vec<Option<i16>>>(row, idx).map(|v| {
            v.map(|arr| {
                Value::Array(
                    arr.into_iter()
                        .map(|x| x.map_or(Value::Null, Value::from))
                        .collect(),
                )
            })
        }),
        Type::INT4_ARRAY => get::<Vec<Option<i32>>>(row, idx).map(|v| {
            v.map(|arr| {
                Value::Array(
                    arr.into_iter()
                        .map(|x| x.map_or(Value::Null, Value::from))
                        .collect(),
                )
            })
        }),
        Type::INT8_ARRAY => get::<Vec<Option<i64>>>(row, idx).map(|v| {
            v.map(|arr| {
                Value::Array(
                    arr.into_iter()
                        .map(|x| x.map_or(Value::Null, Value::from))
                        .collect(),
                )
            })
        }),
        Type::FLOAT4_ARRAY => get::<Vec<Option<f32>>>(row, idx).map(|v| {
            v.map(|arr| {
                Value::Array(
                    arr.into_iter()
                        .map(|x| float(x.map(f64::from)).unwrap_or(Value::Null))
                        .collect(),
                )
            })
        }),
        Type::FLOAT8_ARRAY => get::<Vec<Option<f64>>>(row, idx).map(|v| {
            v.map(|arr| {
                Value::Array(
                    arr.into_iter()
                        .map(|x| float(x).unwrap_or(Value::Null))
                        .collect(),
                )
            })
        }),
        Type::TEXT_ARRAY | Type::VARCHAR_ARRAY | Type::NAME_ARRAY => {
            get::<Vec<Option<String>>>(row, idx).map(|v| {
                v.map(|arr| {
                    Value::Array(
                        arr.into_iter()
                            .map(|x| x.map_or(Value::Null, Value::String))
                            .collect(),
                    )
                })
            })
        }
        Type::UUID_ARRAY => get::<Vec<Option<uuid::Uuid>>>(row, idx).map(|v| {
            v.map(|arr| {
                Value::Array(
                    arr.into_iter()
                        .map(|x| x.map_or(Value::Null, |u| Value::String(u.to_string())))
                        .collect(),
                )
            })
        }),
        Type::JSON_ARRAY | Type::JSONB_ARRAY => get::<Vec<Option<Value>>>(row, idx).map(|v| {
            v.map(|arr| Value::Array(arr.into_iter().map(|x| x.unwrap_or(Value::Null)).collect()))
        }),
        _ if <&str as FromSql>::accepts(ty) => {
            get::<&str>(row, idx).map(|v| v.map(|s| Value::String(s.to_string())))
        }
        _ if EnumLabel::accepts(ty) => {
            get::<EnumLabel>(row, idx).map(|v| v.map(|e| Value::String(e.0)))
        }
        _ => get::<crate::adapters::dialect_adapters::live_pg_types::PgFallbackRaw>(row, idx)
            .map(|v| v.map(|raw| Value::String(raw.0))),
    };
    decoded
        .map(|v| v.unwrap_or(Value::Null))
        .map_err(|e| DbCoreError::Message(format!("Could not read column \"{}\": {e}", col.name())))
}

/// Converts prepared-statement rows into result fields and JSON row maps.
pub(crate) fn decode_rows(
    columns: &[Column],
    rows: &[Row],
) -> Result<(Vec<FieldInfo>, Vec<Map<String, Value>>), DbCoreError> {
    let fields = columns
        .iter()
        .map(|c| FieldInfo::with_type(c.name(), c.type_().name()))
        .collect();
    let decoded = rows
        .iter()
        .map(|row| {
            columns
                .iter()
                .enumerate()
                .map(|(idx, col)| decode_value(row, idx, col).map(|v| (col.name().to_string(), v)))
                .collect::<Result<Map<_, _>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((fields, decoded))
}
