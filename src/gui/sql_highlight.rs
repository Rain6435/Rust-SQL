//! Dialect-aware SQL syntax highlighting (`LayoutJob`), bracket matching,
//! server error-line extraction, and Find & Replace state for the Desktop SQL editor (Issue #41).

use crate::gui::theme::AppTheme;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId};
use regex::{Regex, RegexBuilder};

const SQL_KEYWORDS: &[&str] = &[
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

const SQL_FUNCTIONS: &[&str] = &[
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

/// Builds a syntax-highlighted [`LayoutJob`] for `text` with optional error-line highlighting.
pub fn highlight_sql(
    text: &str,
    font_size: f32,
    theme: &AppTheme,
    error_line: Option<usize>,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(font_size);

    let kw_color = theme.accent_primary;
    let fn_color = theme.accent_secondary;
    let str_color = theme.semantic_ok;
    let num_color = theme.semantic_warn;
    let comment_color = theme.text_muted;
    let text_color = theme.text_primary;
    let err_bg = theme.semantic_err.gamma_multiply(0.18);

    let mut line_no: usize = 1;
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    let push_seg = |job: &mut LayoutJob, slice: &str, color: Color32, cur_line: usize| {
        if slice.is_empty() {
            return;
        }
        let mut fmt = TextFormat::simple(font.clone(), color);
        if error_line == Some(cur_line) {
            fmt.background = err_bg;
        }
        job.append(slice, 0.0, fmt);
    };

    while i < len {
        let b = bytes[i];
        if b == b'\n' {
            push_seg(&mut job, "\n", text_color, line_no);
            line_no += 1;
            i += 1;
            continue;
        }
        // Line comment --
        if b == b'-' && i + 1 < len && bytes[i + 1] == b'-' {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            push_seg(&mut job, &text[start..i], comment_color, line_no);
            continue;
        }
        // Block comment /* ... */
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    push_seg(&mut job, &text[start..i + 1], comment_color, line_no);
                    line_no += 1;
                    i += 1;
                    let seg_start = i;
                    while i < len
                        && bytes[i] != b'\n'
                        && !(i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/')
                    {
                        i += 1;
                    }
                    if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        i += 2;
                        push_seg(&mut job, &text[seg_start..i], comment_color, line_no);
                        break;
                    }
                    push_seg(&mut job, &text[seg_start..i], comment_color, line_no);
                    continue;
                }
                i += 1;
            }
            if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                i += 2;
            }
            let emitted = job.text.len();
            if start < i && emitted < i {
                push_seg(&mut job, &text[emitted..i], comment_color, line_no);
            }
            continue;
        }
        // Single-quoted string literal
        if b == b'\'' {
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\'' {
                    i += 1;
                    if i < len && bytes[i] == b'\'' {
                        i += 1;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            push_seg(&mut job, &text[start..i], str_color, line_no);
            continue;
        }
        // Numeric literal
        if b.is_ascii_digit() {
            let start = i;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            push_seg(&mut job, &text[start..i], num_color, line_no);
            continue;
        }
        // Parameter placeholder (:name, @name, $1)
        if matches!(b, b':' | b'@' | b'$')
            && i + 1 < len
            && (bytes[i + 1].is_ascii_alphanumeric() || bytes[i + 1] == b'_')
        {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            push_seg(&mut job, &text[start..i], num_color, line_no);
            continue;
        }
        // Identifier / Keyword / Function
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &text[start..i];
            let upper = word.to_ascii_uppercase();
            let color = if SQL_KEYWORDS.contains(&upper.as_str()) {
                kw_color
            } else if SQL_FUNCTIONS.contains(&upper.as_str()) {
                fn_color
            } else {
                text_color
            };
            push_seg(&mut job, word, color, line_no);
            continue;
        }
        // Any other UTF-8 char
        let ch = text[i..].chars().next().unwrap();
        let next = i + ch.len_utf8();
        push_seg(&mut job, &text[i..next], text_color, line_no);
        i = next;
    }
    job
}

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
