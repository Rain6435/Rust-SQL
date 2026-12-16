//! Column type classification for the results grid: alignment, formatting and default widths.

use serde_json::Value;

/// How a result column is displayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKind {
    Number,
    Bool,
    Temporal,
    Json,
    Uuid,
    Text,
}

impl CellKind {
    /// Classifies a column from its driver type name, falling back to a sample value.
    pub fn classify(data_type: Option<&str>, sample: Option<&Value>) -> Self {
        let lower = data_type.unwrap_or("").trim().to_ascii_lowercase();
        let word = lower.split([' ', '(']).next().unwrap_or("");
        if word.contains("json") {
            return Self::Json;
        }
        if word == "uuid" || word == "uniqueidentifier" {
            return Self::Uuid;
        }
        if matches!(word, "bool" | "boolean" | "bit") {
            return Self::Bool;
        }
        if word == "interval"
            || ["timestamp", "datetime", "date", "time"]
                .iter()
                .any(|p| word.starts_with(p))
        {
            return Self::Temporal;
        }
        const NUMERIC: [&str; 16] = [
            "int",
            "tinyint",
            "smallint",
            "mediumint",
            "bigint",
            "serial",
            "smallserial",
            "bigserial",
            "numeric",
            "decimal",
            "float",
            "double",
            "real",
            "money",
            "number",
            "uint",
        ];
        if NUMERIC.iter().any(|p| word.starts_with(p)) {
            return Self::Number;
        }
        match sample {
            Some(Value::Number(_)) if word.is_empty() => Self::Number,
            Some(Value::Bool(_)) if word.is_empty() => Self::Bool,
            Some(Value::String(t)) if word.is_empty() => Self::infer_text(t),
            _ => Self::Text,
        }
    }

    /// Guesses a kind from driver text when no column type is reported.
    fn infer_text(t: &str) -> Self {
        let t = t.trim();
        let b = t.as_bytes();
        if t.len() == 36 && b[8] == b'-' && b[13] == b'-' && b[18] == b'-' && b[23] == b'-' {
            return Self::Uuid;
        }
        if t.len() >= 10 && b[4] == b'-' && b[7] == b'-' && b[..4].iter().all(u8::is_ascii_digit) {
            return Self::Temporal;
        }
        if (t.starts_with('{') || t.starts_with('[')) && serde_json::from_str::<Value>(t).is_ok() {
            return Self::Json;
        }
        if !t.is_empty() && t.parse::<f64>().is_ok_and(f64::is_finite) && !t.starts_with('+') {
            return Self::Number;
        }
        Self::Text
    }

    /// Numbers are right-aligned so digits line up.
    pub fn right_aligned(self) -> bool {
        self == Self::Number
    }

    /// Monospace rendering for values where character alignment matters.
    pub fn monospace(self) -> bool {
        matches!(self, Self::Number | Self::Uuid | Self::Json)
    }

    /// Initial column width in points given the longest sampled value length.
    pub fn default_width(self, max_chars: usize) -> f32 {
        let n = max_chars as f32;
        match self {
            Self::Bool => 76.0,
            Self::Temporal => 212.0,
            Self::Uuid => 292.0,
            Self::Json => 220.0,
            Self::Number => (n * 7.6 + 24.0).clamp(76.0, 170.0),
            Self::Text => (n * 7.0 + 24.0).clamp(96.0, 360.0),
        }
    }
}

/// Interprets common driver spellings of a boolean (`t`, `true`, `1`, `f`, ...).
pub fn parse_bool(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "t" | "true" | "1" | "yes" => Some(true),
        "f" | "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn infers_kind_from_text_without_type() {
        let c = |t: &str| CellKind::classify(None, Some(&json!(t)));
        assert_eq!(c("922.26"), CellKind::Number);
        assert_eq!(c("2026-12-09 12:50:23+00"), CellKind::Temporal);
        assert_eq!(c("c69b78a2-9607-4156-92b6-281b051cbc86"), CellKind::Uuid);
        assert_eq!(c("{\"a\":1}"), CellKind::Json);
        assert_eq!(c("pending"), CellKind::Text);
    }

    #[test]
    fn classifies_common_driver_types() {
        let c = |t| CellKind::classify(Some(t), None);
        assert_eq!(c("int4"), CellKind::Number);
        assert_eq!(c("numeric(12,2)"), CellKind::Number);
        assert_eq!(c("bigint unsigned"), CellKind::Number);
        assert_eq!(c("timestamptz"), CellKind::Temporal);
        assert_eq!(c("interval"), CellKind::Temporal);
        assert_eq!(c("jsonb"), CellKind::Json);
        assert_eq!(c("uuid"), CellKind::Uuid);
        assert_eq!(c("bool"), CellKind::Bool);
        assert_eq!(c("text"), CellKind::Text);
    }

    #[test]
    fn point_and_inet_are_not_numbers() {
        assert_eq!(CellKind::classify(Some("point"), None), CellKind::Text);
        assert_eq!(CellKind::classify(Some("inet"), None), CellKind::Text);
    }

    #[test]
    fn untyped_columns_fall_back_to_the_sample_value() {
        assert_eq!(CellKind::classify(None, Some(&json!(3))), CellKind::Number);
        assert_eq!(CellKind::classify(None, Some(&json!(true))), CellKind::Bool);
        assert_eq!(CellKind::classify(None, Some(&json!("x"))), CellKind::Text);
    }

    #[test]
    fn booleans_parse_driver_spellings() {
        assert_eq!(parse_bool("t"), Some(true));
        assert_eq!(parse_bool("False"), Some(false));
        assert_eq!(parse_bool("maybe"), None);
    }

    #[test]
    fn only_numbers_right_align() {
        assert!(CellKind::Number.right_aligned());
        assert!(!CellKind::Text.right_aligned());
    }
}
