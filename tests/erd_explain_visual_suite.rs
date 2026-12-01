//! Tests for Issue #52: visual EXPLAIN parser (PostgreSQL JSON & SQLite QUERY PLAN)
//! and interactive ERD Mermaid parser.

use rust_sql::core::explain_plan::{parse_pg_explain_json, parse_sqlite_explain_query_plan};
use rust_sql::gui::erd_canvas::parse_mermaid_erd;
use serde_json::{json, Map};

#[test]
fn pg_explain_json_builds_cost_tree_and_flags_seq_scans() {
    let pg_json = r#"[{
        "Plan": {
            "Node Type": "Hash Join",
            "Startup Cost": 12.5,
            "Total Cost": 200.0,
            "Plan Rows": 100,
            "Actual Rows": 95,
            "Actual Total Time": 4.2,
            "Hash Cond": "(o.user_id = u.id)",
            "Plans": [
                {
                    "Node Type": "Seq Scan",
                    "Relation Name": "orders",
                    "Startup Cost": 0.0,
                    "Total Cost": 150.0,
                    "Plan Rows": 5000,
                    "Actual Rows": 5000,
                    "Actual Total Time": 3.1
                },
                {
                    "Node Type": "Index Scan",
                    "Relation Name": "users",
                    "Startup Cost": 0.15,
                    "Total Cost": 20.0,
                    "Plan Rows": 100,
                    "Actual Rows": 100,
                    "Actual Total Time": 0.4
                }
            ]
        }
    }]"#;

    let root = parse_pg_explain_json(pg_json).unwrap();
    assert_eq!(root.node_type, "Hash Join");
    assert_eq!(root.children.len(), 2);
    assert_eq!(root.children[0].node_type, "Seq Scan");
    assert!(root.children[0].is_slow);
    assert!((root.children[0].cost_pct - 75.0).abs() < 0.1);
    assert!(!root.children[1].is_slow);
    assert_eq!(root.children[1].actual_rows, Some(100));
}

#[test]
fn sqlite_explain_query_plan_parses_scan_and_index_search() {
    let mut r1 = Map::new();
    r1.insert("id".into(), json!(2));
    r1.insert("parent".into(), json!(0));
    r1.insert("detail".into(), json!("SCAN orders"));
    let mut r2 = Map::new();
    r2.insert("id".into(), json!(4));
    r2.insert("parent".into(), json!(2));
    r2.insert(
        "detail".into(),
        json!("SEARCH users USING INTEGER PRIMARY KEY (rowid=?)"),
    );

    let root = parse_sqlite_explain_query_plan(&[r1, r2]).unwrap();
    assert!(root.node_type.contains("SCAN"));
    assert!(root.is_slow);
    assert_eq!(root.children.len(), 1);
    assert!(root.children[0].node_type.contains("INDEX"));
    assert!(!root.children[0].is_slow);
}

#[test]
fn mermaid_erd_parser_extracts_tables_columns_keys_and_relations() {
    let mermaid = r#"erDiagram
    users {
        bigint id PK
        text email
    }
    orders {
        bigint id PK
        bigint user_id FK
    }
    orders }o--|| users : "user_id"
"#;
    let (tables, rels) = parse_mermaid_erd(mermaid);
    assert_eq!(tables.len(), 2);
    assert_eq!(tables[0].name, "users");
    assert_eq!(tables[0].columns[0].2.as_deref(), Some("PK"));
    assert_eq!(rels.len(), 1);
    assert_eq!(rels[0].from_table, "orders");
    assert_eq!(rels[0].to_table, "users");
    assert_eq!(rels[0].label, "user_id");
}
