//! Tests for Issue #47: live DDL introspection and CREATE TABLE/VIEW/INDEX/TRIGGER reconstruction.

use rust_sql::adapters::dialect_adapters::live_ddl::{
    format_pg_create_view_ddl, reconstruct_pg_create_table_ddl, DdlColumnDef, DdlConstraintDef,
    PgTableDdlInput,
};
use rust_sql::adapters::registry::CLIENTS;
use rust_sql::adapters::sqlite::SqliteAdapter;
use rust_sql::adapters::DatabaseAdapter;

#[test]
fn pg_ddl_reconstructor_emits_columns_constraints_indexes_and_triggers() {
    let ddl = reconstruct_pg_create_table_ddl(&PgTableDdlInput {
        schema: "public".into(),
        table: "orders".into(),
        columns: vec![
            DdlColumnDef {
                name: "id".into(),
                data_type: "bigint".into(),
                not_null: true,
                default_expr: Some("nextval('orders_id_seq'::regclass)".into()),
            },
            DdlColumnDef {
                name: "total_cents".into(),
                data_type: "integer".into(),
                not_null: true,
                default_expr: Some("0".into()),
            },
        ],
        constraints: vec![
            DdlConstraintDef {
                name: "orders_pkey".into(),
                definition: "PRIMARY KEY (id)".into(),
            },
            DdlConstraintDef {
                name: "orders_total_nonneg".into(),
                definition: "CHECK ((total_cents >= 0))".into(),
            },
        ],
        indexes: vec![
            "CREATE INDEX idx_orders_total ON public.orders USING btree (total_cents)".into(),
        ],
        triggers: vec![
            "CREATE TRIGGER trg_orders_audit AFTER INSERT ON public.orders FOR EACH ROW EXECUTE FUNCTION audit_fn()".into(),
        ],
    });

    assert!(ddl.contains(r#"CREATE TABLE "public"."orders""#));
    assert!(ddl.contains(r#""id" bigint DEFAULT nextval('orders_id_seq'::regclass) NOT NULL"#));
    assert!(ddl.contains(r#"CONSTRAINT "orders_pkey" PRIMARY KEY (id)"#));
    assert!(ddl.contains(r#"CONSTRAINT "orders_total_nonneg" CHECK ((total_cents >= 0))"#));
    assert!(ddl.contains("CREATE INDEX idx_orders_total"));
    assert!(ddl.contains("CREATE TRIGGER trg_orders_audit"));

    let view_ddl = format_pg_create_view_ddl("public", "active_orders", "SELECT id FROM orders;");
    assert_eq!(
        view_ddl,
        "CREATE OR REPLACE VIEW \"public\".\"active_orders\" AS\nSELECT id FROM orders;"
    );
}

#[tokio::test]
async fn sqlite_live_ddl_returns_table_indexes_triggers_and_views() {
    let srv = rust_sql::common::types::Server {
        id: "sqlite-ddl".into(),
        name: "SQLite".into(),
        client: "sqlite".into(),
        database: Some(":memory:".into()),
        ..Default::default()
    };
    let mut adapter = SqliteAdapter::new(&srv, Some(":memory:"));
    adapter.connect().await.unwrap();
    adapter
        .execute_query(
            "CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT NOT NULL); \
             CREATE INDEX idx_items_name ON items(name); \
             CREATE TRIGGER trg_items_ins AFTER INSERT ON items BEGIN SELECT 1; END; \
             CREATE VIEW v_items AS SELECT name FROM items;",
        )
        .await
        .unwrap();

    let table_scripts = adapter
        .get_table_create_script("items", None)
        .await
        .unwrap();
    assert_eq!(table_scripts.len(), 1);
    let combined = &table_scripts[0];
    assert!(combined.contains("CREATE TABLE items"));
    assert!(combined.contains("CREATE INDEX idx_items_name"));
    assert!(combined.contains("CREATE TRIGGER trg_items_ins"));

    let view_scripts = adapter
        .get_view_create_script("v_items", None)
        .await
        .unwrap();
    assert_eq!(view_scripts.len(), 1);
    assert!(view_scripts[0].contains("CREATE VIEW v_items"));

    for key in [
        "postgresql",
        "redshift",
        "sqlite",
        "mysql",
        "mariadb",
        "sqlserver",
    ] {
        let info = CLIENTS.iter().find(|c| c.key == key).unwrap();
        assert!(
            !info
                .disabled_features
                .iter()
                .any(|f| f == "scriptCreateTable"),
            "{key} should allow scriptCreateTable"
        );
    }
}
