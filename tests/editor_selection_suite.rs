//! Tests for SQL editor text selection slicing and statement-at-cursor execution (Issue #35).

use rust_sql::core::sql_identifier::{selected_sql_slice, statement_at_cursor};

#[test]
fn selected_sql_slice_handles_forward_reverse_empty_and_utf8() {
    let sql = "SELECT 'héllo'; SELECT 2;";
    assert_eq!(selected_sql_slice(sql, 5, 5), None);
    assert_eq!(selected_sql_slice(sql, 0, 6), Some("SELECT"));
    assert_eq!(selected_sql_slice(sql, 6, 0), Some("SELECT"));
    // Multi-byte 'é' is 1 char, 2 bytes.
    assert_eq!(selected_sql_slice(sql, 7, 14), Some("'héllo'"));
}

#[test]
fn statement_at_cursor_resolves_multi_statement_boundaries() {
    let sql = "SELECT 1;\nSELECT 'a;b' AS txt;\nSELECT 3;";
    // Inside first statement
    assert_eq!(statement_at_cursor(sql, 3), Some("SELECT 1;"));
    // Inside second statement (contains a semicolon inside string literal)
    let second_pos = sql.find("'a;b'").unwrap();
    let second_char = sql[..second_pos].chars().count() + 2;
    assert_eq!(
        statement_at_cursor(sql, second_char),
        Some("SELECT 'a;b' AS txt;")
    );
    // Inside third statement
    let third_pos = sql.find("SELECT 3").unwrap();
    let third_char = sql[..third_pos].chars().count() + 4;
    assert_eq!(statement_at_cursor(sql, third_char), Some("SELECT 3;"));
    // At very end of buffer
    assert_eq!(
        statement_at_cursor(sql, sql.chars().count()),
        Some("SELECT 3;")
    );
}

#[test]
fn statement_at_cursor_handles_comments_and_dollar_quotes() {
    let sql = "CREATE FUNCTION f() RETURNS void AS $$ BEGIN PERFORM 1; END; $$ LANGUAGE plpgsql;\nSELECT 99;";
    let mid = sql.find("PERFORM").unwrap();
    let mid_char = sql[..mid].chars().count();
    assert!(statement_at_cursor(sql, mid_char)
        .unwrap()
        .starts_with("CREATE FUNCTION f()"));

    let end_stmt = sql.find("SELECT 99").unwrap();
    let end_char = sql[..end_stmt].chars().count() + 2;
    assert_eq!(statement_at_cursor(sql, end_char), Some("SELECT 99;"));
}
