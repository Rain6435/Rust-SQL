//! Tests for inline data grid editing, staged SQL diff preview, range selection,
//! and Foreign Key jump queries (Issue #44).

use rust_sql::common::types::FieldInfo;
use rust_sql::core::grid_edit::{fk_jump_query, CellEditValue, GridEditSession};
use serde_json::{json, Map, Value};

fn sample_rows() -> Vec<Map<String, Value>> {
    let mut r0 = Map::new();
    r0.insert("id".into(), json!(1));
    r0.insert("name".into(), json!("Alice"));
    r0.insert("bio".into(), json!("Engineer"));

    let mut r1 = Map::new();
    r1.insert("id".into(), json!(2));
    r1.insert("name".into(), json!("Bob"));
    r1.insert("bio".into(), Value::Null);
    vec![r0, r1]
}

#[test]
fn staged_grid_edits_distinguish_null_vs_empty_string_and_generate_transactional_sql() {
    let rows = sample_rows();
    let mut sess = GridEditSession::new("users", Some("public"), "id", "postgresql");

    // Set bio to NULL, name to empty string ""
    sess.stage_cell(0, "bio", CellEditValue::Null);
    sess.stage_cell(0, "name", CellEditValue::Value(String::new()));
    // Duplicate row 0 and delete row 1
    sess.duplicate_row(&rows[0]);
    sess.deleted_rows.insert(1);

    assert_eq!(sess.staged_count(), 4);
    let sql = sess.generate_sql_script(&rows).expect("generate sql");
    assert!(sql.starts_with("BEGIN;"));
    assert!(sql.ends_with("COMMIT;"));
    assert!(
        sql.contains(r#"UPDATE "public"."users" SET "bio" = NULL, "name" = '' WHERE "id" = 1;"#),
        "{sql}"
    );
    assert!(sql.contains(r#"INSERT INTO "public"."users""#), "{sql}");
    assert!(
        sql.contains(r#"DELETE FROM "public"."users" WHERE "id" = 2;"#),
        "{sql}"
    );
}

#[test]
fn rectangular_selection_copies_tsv_and_fk_jump_builds_query() {
    let rows = sample_rows();
    let fields = vec![
        FieldInfo::new("id"),
        FieldInfo::new("name"),
        FieldInfo::new("bio"),
    ];
    let mut sess = GridEditSession::new("users", None, "id", "sqlite");
    sess.select_rect(0, 0, 1, 2);
    let tsv = sess.copy_selection_tsv(&rows, &fields);
    assert_eq!(tsv, "1\tAlice\tEngineer\n2\tBob\tNULL");

    let fk_sql = fk_jump_query("organizations", "id", &json!(42), "postgresql");
    assert_eq!(
        fk_sql,
        r#"SELECT * FROM "organizations" WHERE "id" = 42 LIMIT 100;"#
    );
}
