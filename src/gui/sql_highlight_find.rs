//! SQL error-line extraction, bracket matching, and Find & Replace state (Issue #41).

use regex::{Regex, RegexBuilder};

/// Extracts a 1-indexed line number from a database error string (e.g., `LINE 3:`, `at line 5`).
pub fn extract_error_line(err: &str) -> Option<usize> {
    let re = Regex::new(r"(?i)\bline\s+(\d+)").ok()?;
    re.captures(err)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<usize>().ok())
        .filter(|&n| n >= 1)
}

/// Finds the matching `()` or `[]` bracket pair (char indices) adjacent to `cursor_char`.
pub fn find_matching_bracket(text: &str, cursor_char: usize) -> Option<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let pos = if cursor_char < chars.len() && matches!(chars[cursor_char], '(' | ')' | '[' | ']') {
        cursor_char
    } else if cursor_char > 0 && matches!(chars[cursor_char - 1], '(' | ')' | '[' | ']') {
        cursor_char - 1
    } else {
        return None;
    };
    let (open, close, forward) = match chars[pos] {
        '(' => ('(', ')', true),
        ')' => ('(', ')', false),
        '[' => ('[', ']', true),
        ']' => ('[', ']', false),
        _ => return None,
    };
    let mut depth = 0i32;
    if forward {
        for (idx, &ch) in chars.iter().enumerate().skip(pos) {
            if ch == open {
                depth += 1;
            } else if ch == close {
                depth -= 1;
                if depth == 0 {
                    return Some((pos, idx));
                }
            }
        }
    } else {
        for idx in (0..=pos).rev() {
            if chars[idx] == close {
                depth += 1;
            } else if chars[idx] == open {
                depth -= 1;
                if depth == 0 {
                    return Some((idx, pos));
                }
            }
        }
    }
    None
}

/// Interactive Find & Replace bar state for the SQL editor.
#[derive(Debug, Clone, Default)]
pub struct FindReplaceState {
    /// Whether the Find bar is visible.
    pub open: bool,
    /// Whether the Replace row is also visible.
    pub show_replace: bool,
    /// Search pattern text.
    pub query: String,
    /// Replacement text.
    pub replacement: String,
    /// Case-sensitive matching toggle.
    pub case_sensitive: bool,
    /// Regular expression matching toggle.
    pub use_regex: bool,
}

impl FindReplaceState {
    /// Returns `(start_byte, end_byte)` ranges of all matches in `text`.
    pub fn find_matches(&self, text: &str) -> Result<Vec<(usize, usize)>, String> {
        if self.query.is_empty() {
            return Ok(Vec::new());
        }
        let pattern = if self.use_regex {
            self.query.clone()
        } else {
            regex::escape(&self.query)
        };
        let re = RegexBuilder::new(&pattern)
            .case_insensitive(!self.case_sensitive)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(re.find_iter(text).map(|m| (m.start(), m.end())).collect())
    }

    /// Replaces all matches in `text`, returning `(updated_text, replacements_count)`.
    pub fn replace_all(&self, text: &str) -> Result<(String, usize), String> {
        let matches = self.find_matches(text)?;
        if matches.is_empty() {
            return Ok((text.to_string(), 0));
        }
        let pattern = if self.use_regex {
            self.query.clone()
        } else {
            regex::escape(&self.query)
        };
        let re = RegexBuilder::new(&pattern)
            .case_insensitive(!self.case_sensitive)
            .build()
            .map_err(|e| e.to_string())?;
        let out = re.replace_all(text, self.replacement.as_str()).into_owned();
        Ok((out, matches.len()))
    }
}

pub(crate) const SQL_KEYWORDS: &[&str] = &[
    "SELECT",
    "FROM",
    "WHERE",
    "AND",
    "OR",
    "NOT",
    "IN",
    "IS",
    "NULL",
    "AS",
    "ON",
    "JOIN",
    "INNER",
    "LEFT",
    "RIGHT",
    "FULL",
    "OUTER",
    "CROSS",
    "GROUP",
    "BY",
    "ORDER",
    "HAVING",
    "LIMIT",
    "OFFSET",
    "UNION",
    "ALL",
    "DISTINCT",
    "INSERT",
    "INTO",
    "VALUES",
    "UPDATE",
    "SET",
    "DELETE",
    "CREATE",
    "ALTER",
    "DROP",
    "TABLE",
    "VIEW",
    "INDEX",
    "TRIGGER",
    "FUNCTION",
    "PROCEDURE",
    "DATABASE",
    "SCHEMA",
    "PRIMARY",
    "KEY",
    "FOREIGN",
    "REFERENCES",
    "CONSTRAINT",
    "DEFAULT",
    "UNIQUE",
    "CHECK",
    "CASE",
    "WHEN",
    "THEN",
    "ELSE",
    "END",
    "WITH",
    "RECURSIVE",
    "OVER",
    "PARTITION",
    "WINDOW",
    "RETURNING",
    "BEGIN",
    "COMMIT",
    "ROLLBACK",
    "TRANSACTION",
    "EXPLAIN",
    "ANALYZE",
    "ASC",
    "DESC",
    "LIKE",
    "ILIKE",
    "BETWEEN",
    "EXISTS",
    "CAST",
    "TRUE",
    "FALSE",
    "PRAGMA",
    "TRUNCATE",
    "GRANT",
    "REVOKE",
    "MATERIALIZED",
    "SEQUENCE",
];

pub(crate) const SQL_FUNCTIONS: &[&str] = &[
    "COUNT",
    "SUM",
    "AVG",
    "MIN",
    "MAX",
    "COALESCE",
    "NULLIF",
    "NOW",
    "CURRENT_TIMESTAMP",
    "DATE_TRUNC",
    "EXTRACT",
    "LOWER",
    "UPPER",
    "LENGTH",
    "TRIM",
    "SUBSTRING",
    "CONCAT",
    "REPLACE",
    "ROUND",
    "ABS",
    "ROW_NUMBER",
    "RANK",
    "DENSE_RANK",
    "LAG",
    "LEAD",
    "JSON_AGG",
    "JSONB_BUILD_OBJECT",
    "ARRAY_AGG",
    "STRING_AGG",
    "GENERATE_SERIES",
    "VERSION",
];
