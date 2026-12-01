//! Tests for SQL editor syntax highlighting, error-line extraction, bracket matching,
//! Find & Replace, and CTE/function autocompletion (Issue #41).

use rust_sql::core::completion::{complete, extract_cte_names, CompletionSchema};
use rust_sql::gui::sql_highlight::{
    extract_error_line, find_matching_bracket, highlight_sql, FindReplaceState,
};
use rust_sql::gui::theme::AppTheme;

#[test]
fn sql_syntax_highlighter_preserves_text_and_formats_tokens() {
    let theme = AppTheme::from_dark(true);
    let sql = "WITH active AS (SELECT id, COUNT(*) FROM users WHERE name = 'alice' -- comment\n)";
    let job = highlight_sql(sql, 13.0, &theme, Some(2));
    assert_eq!(job.text, sql);
    assert!(
        job.sections.len() > 5,
        "should produce styled token sections"
    );
}

#[test]
fn error_line_extraction_and_bracket_matching_work() {
    assert_eq!(
        extract_error_line("ERROR: syntax error at or near \"FROM\"\nLINE 4: FROM x"),
        Some(4)
    );
    assert_eq!(extract_error_line("near \"foo\" at line 12"), Some(12));
    assert_eq!(extract_error_line("permission denied"), None);

    let sql = "SELECT (1 + (2 * 3))";
    assert_eq!(find_matching_bracket(sql, 7), Some((7, 19)));
    assert_eq!(find_matching_bracket(sql, 19), Some((7, 19)));
    assert_eq!(find_matching_bracket(sql, 12), Some((12, 18)));
}

#[test]
fn find_and_replace_supports_case_sensitivity_and_regex() {
    let mut fr = FindReplaceState {
        open: true,
        show_replace: true,
        query: "users".into(),
        replacement: "accounts".into(),
        case_sensitive: false,
        use_regex: false,
    };
    let sql = "SELECT * FROM users JOIN USERS ON users.id = USERS.id;";
    assert_eq!(fr.find_matches(sql).unwrap().len(), 4);
    let (out, count) = fr.replace_all(sql).unwrap();
    assert_eq!(count, 4);
    assert!(!out.to_lowercase().contains("users"));

    fr.case_sensitive = true;
    assert_eq!(fr.find_matches(sql).unwrap().len(), 2);

    fr.use_regex = true;
    fr.query = r"USER\w+".into();
    assert_eq!(fr.find_matches(sql).unwrap().len(), 2);
}

#[test]
fn completion_resolves_cte_names_and_sql_functions() {
    let sql =
        "WITH recent_orders AS (SELECT id FROM orders), top_users AS (SELECT 1) SELECT * FROM rec";
    let ctes = extract_cte_names(sql);
    assert_eq!(ctes, vec!["recent_orders", "top_users"]);

    let schema = CompletionSchema::default();
    let res = complete(sql, sql.chars().count(), &schema, true);
    assert!(
        res.items.iter().any(|i| i.label == "recent_orders"),
        "expected CTE completion: {:?}",
        res.items
    );

    let fn_sql = "SELECT ROW_";
    let fn_res = complete(fn_sql, fn_sql.chars().count(), &schema, true);
    assert!(
        fn_res
            .items
            .iter()
            .any(|i| i.label.starts_with("ROW_NUMBER")),
        "expected window function completion: {:?}",
        fn_res.items
    );
}
