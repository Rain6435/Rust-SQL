//! Tests for Issue #46: server-side table browse SQL (WHERE, ORDER BY, keyset pagination)
//! and rich cell value classification / hex dump formatting.

use rust_sql::core::table_browse::{
    build_browse_sql, classify_cell_value, format_hex_dump, CellInspectKind, TableBrowseSpec,
};
use serde_json::json;

#[test]
fn server_browse_uses_keyset_pagination_when_pk_cursor_present() {
    let spec = TableBrowseSpec {
        table: "orders".into(),
        schema: Some("public".into()),
        dialect: "postgresql".into(),
        where_clause: Some("status = 'paid'".into()),
        order_by: Some(("id".into(), true)),
        pk_column: Some("id".into()),
        cursor_value: Some(json!(42)),
        page_size: 50,
        offset: 500,
    };
    let sql = build_browse_sql(&spec).unwrap();
    assert_eq!(
        sql,
        r#"SELECT * FROM "public"."orders" WHERE (status = 'paid') AND "id" > 42 ORDER BY "id" ASC LIMIT 50"#
    );

    // Descending keyset uses `<`
    let desc_spec = TableBrowseSpec {
        order_by: Some(("id".into(), false)),
        ..spec.clone()
    };
    let desc_sql = build_browse_sql(&desc_spec).unwrap();
    assert!(desc_sql.contains(r#""id" < 42 ORDER BY "id" DESC LIMIT 50"#));

    // Rejects semicolons in WHERE
    let bad = TableBrowseSpec {
        where_clause: Some("1=1; DROP TABLE orders".into()),
        ..spec
    };
    assert!(build_browse_sql(&bad).is_err());
}

#[test]
fn cell_classifier_identifies_json_uuid_timestamp_and_hex_blob() {
    assert_eq!(
        classify_cell_value(&json!("550e8400-e29b-41d4-a716-446655440000")),
        CellInspectKind::Uuid("550e8400-e29b-41d4-a716-446655440000".into())
    );
    assert_eq!(
        classify_cell_value(&json!("2026-11-29T18:45:00Z")),
        CellInspectKind::Timestamp("2026-11-29T18:45:00Z".into())
    );
    assert_eq!(
        classify_cell_value(&json!(r#"{"a":1,"b":[2,3]}"#)),
        CellInspectKind::Json(json!({"a": 1, "b": [2, 3]}))
    );
    match classify_cell_value(&json!("\\x48656c6c6f")) {
        CellInspectKind::HexBlob(bytes) => {
            assert_eq!(bytes, b"Hello");
            let dump = format_hex_dump(&bytes, 64);
            assert!(dump.contains("48 65 6c 6c 6f"));
            assert!(dump.contains("Hello"));
        }
        other => panic!("expected HexBlob, got {other:?}"),
    }
}
