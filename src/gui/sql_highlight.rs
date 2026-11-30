//! Dialect-aware SQL syntax highlighting (`LayoutJob`), bracket matching,
//! server error-line extraction, and Find & Replace state for the Desktop SQL editor (Issue #41).

use crate::gui::theme::AppTheme;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId};

use super::sql_highlight_find::{SQL_FUNCTIONS, SQL_KEYWORDS};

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

pub use super::sql_highlight_find::{extract_error_line, find_matching_bracket, FindReplaceState};
