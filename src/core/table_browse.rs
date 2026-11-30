//! Server-side table browsing SQL builder (WHERE, ORDER BY, keyset/cursor pagination)
//! and rich cell value classifier/formatter (JSON, UUID, Timestamp, Hex/Blob) (Issue #46).

use crate::adapters::registry::wrap_identifier_for_adapter as quote_ident;
use serde_json::Value;

/// Specification for a server-side table browse query.
#[derive(Debug, Clone, Default)]
pub struct TableBrowseSpec {
    /// Target table name.
    pub table: String,
    /// Optional schema name.
    pub schema: Option<String>,
    /// Dialect key for identifier quoting.
    pub dialect: String,
    /// Optional user-supplied SQL `WHERE` predicate (without the `WHERE` keyword).
    pub where_clause: Option<String>,
    /// Optional `(column_name, ascending)` for `ORDER BY`.
    pub order_by: Option<(String, bool)>,
    /// Primary key column used for keyset pagination when available.
    pub pk_column: Option<String>,
    /// Last-seen primary key value from the previous page (enables keyset pagination).
    pub cursor_value: Option<Value>,
    /// Maximum rows per page.
    pub page_size: usize,
    /// Fallback offset when keyset cursor is unavailable.
    pub offset: usize,
}

fn sql_literal(val: &Value) -> String {
    match val {
        Value::Null => "NULL".to_string(),
        Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => format!("'{}'", s.replace('\'', "''")),
        other => format!("'{}'", other.to_string().replace('\'', "''")),
    }
}

/// Builds a server-side `SELECT` query with `WHERE`, `ORDER BY`, and keyset pagination
/// when `pk_column` + `cursor_value` are provided (falling back to `LIMIT`/`OFFSET`).
pub fn build_browse_sql(spec: &TableBrowseSpec) -> Result<String, String> {
    if spec.table.trim().is_empty() {
        return Err("Table name is required for server-side browse".to_string());
    }
    let qtable = match spec
        .schema
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(sc) => format!(
            "{}.{}",
            quote_ident(&spec.dialect, sc),
            quote_ident(&spec.dialect, &spec.table)
        ),
        None => quote_ident(&spec.dialect, &spec.table),
    };

    let mut predicates: Vec<String> = Vec::new();
    if let Some(ref w) = spec.where_clause {
        let trimmed = w.trim();
        if !trimmed.is_empty() {
            if trimmed.contains(';') {
                return Err("WHERE filter must not contain semicolons".to_string());
            }
            predicates.push(format!("({trimmed})"));
        }
    }

    let mut used_keyset = false;
    let order_col_asc = spec
        .order_by
        .clone()
        .or_else(|| spec.pk_column.as_ref().map(|pk| (pk.clone(), true)));

    if let (Some(pk), Some(cursor)) = (
        spec.pk_column.as_deref().filter(|s| !s.trim().is_empty()),
        spec.cursor_value.as_ref().filter(|v| !v.is_null()),
    ) {
        let can_keyset = match &order_col_asc {
            Some((col, _)) => col == pk,
            None => true,
        };
        if can_keyset {
            let asc = order_col_asc.as_ref().map(|(_, a)| *a).unwrap_or(true);
            let op = if asc { ">" } else { "<" };
            predicates.push(format!(
                "{} {} {}",
                quote_ident(&spec.dialect, pk),
                op,
                sql_literal(cursor)
            ));
            used_keyset = true;
        }
    }

    let mut sql = format!("SELECT * FROM {qtable}");
    if !predicates.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(&predicates.join(" AND "));
    }
    if let Some((col, asc)) = order_col_asc {
        let dir = if asc { "ASC" } else { "DESC" };
        sql.push_str(&format!(
            " ORDER BY {} {dir}",
            quote_ident(&spec.dialect, &col)
        ));
    }

    let limit = spec.page_size.max(1);
    if used_keyset || spec.offset == 0 {
        sql.push_str(&format!(" LIMIT {limit}"));
    } else {
        sql.push_str(&format!(" LIMIT {limit} OFFSET {}", spec.offset));
    }
    Ok(sql)
}

/// Rich semantic classification of a cell value for the side-panel inspector.
#[derive(Debug, Clone, PartialEq)]
pub enum CellInspectKind {
    /// SQL `NULL`.
    Null,
    /// Structured JSON object or array (either native or parsed from JSON text).
    Json(Value),
    /// Standard 36-char UUID string.
    Uuid(String),
    /// ISO-8601 / RFC3339 timestamp string.
    Timestamp(String),
    /// Binary/hex blob (`\x...` or `0x...`) with decoded bytes.
    HexBlob(Vec<u8>),
    /// Numeric value.
    Number(String),
    /// Boolean value.
    Bool(bool),
    /// Plain text.
    Text(String),
}

fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 36 {
        return false;
    }
    for (i, &ch) in b.iter().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if ch != b'-' {
                return false;
            }
        } else if !ch.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

fn is_iso_timestamp(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 19
        && b[4] == b'-'
        && b[7] == b'-'
        && (b[10] == b'T' || b[10] == b' ')
        && b[13] == b':'
        && b[16] == b':'
        && b[0..4].iter().all(u8::is_ascii_digit)
}

fn decode_hex_blob(s: &str) -> Option<Vec<u8>> {
    let hex = s.strip_prefix("\\x").or_else(|| s.strip_prefix("0x"))?;
    if hex.is_empty() || hex.len() % 2 != 0 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().as_chunks::<2>().0 {
        let hi = (pair[0] as char).to_digit(16)? as u8;
        let lo = (pair[1] as char).to_digit(16)? as u8;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

/// Classifies `val` into a [`CellInspectKind`] for rich rendering in the inspector.
pub fn classify_cell_value(val: &Value) -> CellInspectKind {
    match val {
        Value::Null => CellInspectKind::Null,
        Value::Bool(b) => CellInspectKind::Bool(*b),
        Value::Number(n) => CellInspectKind::Number(n.to_string()),
        Value::Array(_) | Value::Object(_) => CellInspectKind::Json(val.clone()),
        Value::String(s) => {
            let trimmed = s.trim();
            if is_uuid(trimmed) {
                return CellInspectKind::Uuid(trimmed.to_string());
            }
            if is_iso_timestamp(trimmed) {
                return CellInspectKind::Timestamp(trimmed.to_string());
            }
            if let Some(bytes) = decode_hex_blob(trimmed) {
                return CellInspectKind::HexBlob(bytes);
            }
            if (trimmed.starts_with('{') && trimmed.ends_with('}'))
                || (trimmed.starts_with('[') && trimmed.ends_with(']'))
            {
                if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
                    if parsed.is_object() || parsed.is_array() {
                        return CellInspectKind::Json(parsed);
                    }
                }
            }
            CellInspectKind::Text(s.clone())
        }
    }
}

/// Formats `bytes` as a classic 16-byte-per-line hex + ASCII dump (capped at `max_bytes`).
pub fn format_hex_dump(bytes: &[u8], max_bytes: usize) -> String {
    let slice = &bytes[..bytes.len().min(max_bytes)];
    let mut out = String::new();
    for (row_idx, chunk) in slice.chunks(16).enumerate() {
        out.push_str(&format!("{:08x}  ", row_idx * 16));
        for i in 0..16 {
            if let Some(&b) = chunk.get(i) {
                out.push_str(&format!("{b:02x} "));
            } else {
                out.push_str("   ");
            }
        }
        out.push(' ');
        for &b in chunk {
            let ch = if b.is_ascii_graphic() || b == b' ' {
                b as char
            } else {
                '.'
            };
            out.push(ch);
        }
        out.push('\n');
    }
    if bytes.len() > max_bytes {
        out.push_str(&format!(
            "... ({} more bytes truncated)\n",
            bytes.len() - max_bytes
        ));
    }
    out
}
