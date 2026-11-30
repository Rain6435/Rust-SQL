//! UTF-8 safe SQL editor selection slicing and statement-at-cursor resolution.

use crate::core::sql_identifier::splitter::split_sql_statements;

/// Converts a Unicode scalar (`char`) index in `s` to its byte offset, clamping at `s.len()`.
pub fn char_to_byte_index(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(byte_idx, _)| byte_idx)
        .unwrap_or(s.len())
}

/// Returns the highlighted SQL slice for a pair of `char` cursor positions, or `None` when empty.
pub fn selected_sql_slice(sql: &str, primary_char: usize, secondary_char: usize) -> Option<&str> {
    if primary_char == secondary_char {
        return None;
    }
    let (lo, hi) = if primary_char < secondary_char {
        (primary_char, secondary_char)
    } else {
        (secondary_char, primary_char)
    };
    let start = char_to_byte_index(sql, lo);
    let end = char_to_byte_index(sql, hi);
    (start < end).then(|| &sql[start..end])
}

/// Returns the semicolon-delimited SQL statement containing `char_cursor`.
///
/// Handles quoted strings, dollar-quoted blocks, comments, and `BEGIN ... END` blocks via
/// [`split_sql_statements`]. When the cursor sits on trailing whitespace or directly after a
/// semicolon, falls back to the preceding non-empty statement (or the next one if none precedes).
pub fn statement_at_cursor(sql: &str, char_cursor: usize) -> Option<&str> {
    let stmts = split_sql_statements(sql);
    if stmts.is_empty() {
        return None;
    }
    let byte_pos = char_to_byte_index(sql, char_cursor);
    for &(start, end, slice) in &stmts {
        if byte_pos >= start && byte_pos <= end {
            let trimmed = slice.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    // Cursor is in whitespace/delimiters between statements: prefer the nearest preceding statement.
    let mut preceding: Option<&str> = None;
    for &(start, _end, slice) in &stmts {
        let trimmed = slice.trim();
        if trimmed.is_empty() {
            continue;
        }
        if start <= byte_pos {
            preceding = Some(trimmed);
        } else if preceding.is_none() {
            return Some(trimmed);
        }
    }
    preceding
}
