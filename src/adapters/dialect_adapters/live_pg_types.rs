//! Extended PostgreSQL binary `FromSql` decoders for `inet`/`cidr`, `interval`,
//! `macaddr`, geometric types (`point`, `box`, `circle`, `lseg`), and graceful fallback
//! formatting for unknown/custom OIDs (Issue #40).

use std::error::Error;
use std::fmt::Write;
use std::net::{Ipv4Addr, Ipv6Addr};
use tokio_postgres::types::{FromSql, Type};

type BoxErr = Box<dyn Error + Sync + Send>;

/// PostgreSQL `inet` / `cidr` binary decoder.
pub struct PgInet(pub String);

impl<'a> FromSql<'a> for PgInet {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, BoxErr> {
        if raw.len() < 4 {
            return Err("truncated inet/cidr value".into());
        }
        let family = raw[0];
        let bits = raw[1];
        let is_cidr = raw[2] != 0;
        let len = raw[3] as usize;
        if raw.len() < 4 + len {
            return Err("truncated inet/cidr address bytes".into());
        }
        let addr_bytes = &raw[4..4 + len];
        let (addr_str, max_bits) = match (family, len) {
            (2, 4) => {
                let ip = Ipv4Addr::new(addr_bytes[0], addr_bytes[1], addr_bytes[2], addr_bytes[3]);
                (ip.to_string(), 32u8)
            }
            (3, 16) => {
                let mut arr = [0u8; 16];
                arr.copy_from_slice(addr_bytes);
                (Ipv6Addr::from(arr).to_string(), 128u8)
            }
            _ => {
                return Err(format!("unsupported inet address family {family} (len {len})").into())
            }
        };
        if is_cidr || bits != max_bits {
            Ok(Self(format!("{addr_str}/{bits}")))
        } else {
            Ok(Self(addr_str))
        }
    }

    fn accepts(ty: &Type) -> bool {
        matches!(*ty, Type::INET | Type::CIDR)
    }
}

/// PostgreSQL 16-byte binary `interval` decoder (`micros: i64, days: i32, months: i32`).
pub struct PgInterval(pub String);

impl<'a> FromSql<'a> for PgInterval {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, BoxErr> {
        if raw.len() != 16 {
            return Err("invalid interval length".into());
        }
        let micros = i64::from_be_bytes(raw[0..8].try_into()?);
        let days = i32::from_be_bytes(raw[8..12].try_into()?);
        let months = i32::from_be_bytes(raw[12..16].try_into()?);

        let mut parts = Vec::new();
        let years = months / 12;
        let rem_months = months % 12;
        if years != 0 {
            parts.push(format!(
                "{years} {}",
                if years.abs() == 1 { "year" } else { "years" }
            ));
        }
        if rem_months != 0 {
            parts.push(format!(
                "{rem_months} {}",
                if rem_months.abs() == 1 { "mon" } else { "mons" }
            ));
        }
        if days != 0 {
            parts.push(format!(
                "{days} {}",
                if days.abs() == 1 { "day" } else { "days" }
            ));
        }
        if micros != 0 || parts.is_empty() {
            let neg = micros < 0;
            let abs = micros.unsigned_abs();
            let total_secs = abs / 1_000_000;
            let frac = abs % 1_000_000;
            let h = total_secs / 3600;
            let m = (total_secs % 3600) / 60;
            let s = total_secs % 60;
            let sign = if neg { "-" } else { "" };
            if frac == 0 {
                parts.push(format!("{sign}{h:02}:{m:02}:{s:02}"));
            } else {
                let frac_str = format!("{frac:06}");
                parts.push(format!(
                    "{sign}{h:02}:{m:02}:{s:02}.{}",
                    frac_str.trim_end_matches('0')
                ));
            }
        }
        Ok(Self(parts.join(" ")))
    }

    fn accepts(ty: &Type) -> bool {
        *ty == Type::INTERVAL
    }
}

/// PostgreSQL `macaddr` / `macaddr8` binary decoder.
pub struct PgMacAddr(pub String);

impl<'a> FromSql<'a> for PgMacAddr {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, BoxErr> {
        let s: Vec<String> = raw.iter().map(|b| format!("{b:02x}")).collect();
        Ok(Self(s.join(":")))
    }

    fn accepts(ty: &Type) -> bool {
        matches!(*ty, Type::MACADDR | Type::MACADDR8)
    }
}

/// PostgreSQL geometric types (`point`, `box`, `lseg`, `circle`) binary decoder.
pub struct PgGeom(pub String);

fn f64_at(raw: &[u8], off: usize) -> Result<f64, BoxErr> {
    let slice: [u8; 8] = raw
        .get(off..off + 8)
        .ok_or("truncated geometric value")?
        .try_into()?;
    Ok(f64::from_be_bytes(slice))
}

impl<'a> FromSql<'a> for PgGeom {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, BoxErr> {
        match *ty {
            Type::POINT => Ok(Self(format!("({},{})", f64_at(raw, 0)?, f64_at(raw, 8)?))),
            Type::BOX | Type::LSEG => Ok(Self(format!(
                "({},{}),({},{})",
                f64_at(raw, 0)?,
                f64_at(raw, 8)?,
                f64_at(raw, 16)?,
                f64_at(raw, 24)?
            ))),
            Type::CIRCLE => Ok(Self(format!(
                "<({},{}),{}>",
                f64_at(raw, 0)?,
                f64_at(raw, 8)?,
                f64_at(raw, 16)?
            ))),
            _ => Err("unsupported geometric type".into()),
        }
    }

    fn accepts(ty: &Type) -> bool {
        matches!(*ty, Type::POINT | Type::BOX | Type::LSEG | Type::CIRCLE)
    }
}

/// Graceful fallback decoder for unknown/custom PostgreSQL OIDs: returns UTF-8 text when
/// valid printable text, otherwise PostgreSQL hex (`\x...`) so queries never crash on custom types.
pub struct PgFallbackRaw(pub String);

impl<'a> FromSql<'a> for PgFallbackRaw {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, BoxErr> {
        if let Ok(text) = std::str::from_utf8(raw) {
            if !text.bytes().any(|b| b < 0x09 || (b > 0x0D && b < 0x20)) {
                return Ok(Self(text.to_string()));
            }
        }
        let hex = raw.iter().fold("\\x".to_string(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        });
        Ok(Self(hex))
    }

    fn accepts(_ty: &Type) -> bool {
        true
    }
}

fn two(n: impl Into<u32>) -> String {
    format!("{:02}", n.into())
}

pub(crate) fn fmt_time(t: time::Time) -> String {
    let mut s = format!("{}:{}:{}", two(t.hour()), two(t.minute()), two(t.second()));
    if t.microsecond() > 0 {
        let frac = format!("{:06}", t.microsecond());
        s.push('.');
        s.push_str(frac.trim_end_matches('0'));
    }
    s
}

pub(crate) fn fmt_date(d: time::Date) -> String {
    format!(
        "{:04}-{}-{}",
        d.year(),
        two(u8::from(d.month())),
        two(d.day())
    )
}
