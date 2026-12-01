//! Tests for Issue #50: Visual Table Designer (`CREATE`/`ALTER TABLE`) and Schema Diff migration generator.

use rust_sql::core::schema_designer::{
    generate_alter_table_sql, generate_create_table_sql, DesignerColumn, DesignerIndex, TableDesign,
};
use rust_sql::core::schema_diff::{
    diff_schemas, generate_migration_sql, SchemaDiffItem, SchemaSnapshot,
};

#[test]
fn table_designer_generates_create_and_alter_table_sql() {
    let before = TableDesign {
        schema: Some("public".into()),
        table: "users".into(),
        dialect: "postgresql".into(),
        columns: vec![
            DesignerColumn {
                name: "id".into(),
                data_type: "BIGSERIAL".into(),
                nullable: false,
                primary_key: true,
                ..Default::default()
            },
            DesignerColumn {
                name: "email".into(),
                data_type: "VARCHAR(100)".into(),
                nullable: false,
                unique: true,
                ..Default::default()
            },
        ],
        indexes: vec![DesignerIndex {
            name: "idx_users_email".into(),
            columns: vec!["email".into()],
            unique: true,
        }],
    };

    let create_sql = generate_create_table_sql(&before).unwrap();
    assert!(create_sql.contains(r#"CREATE TABLE IF NOT EXISTS "public"."users""#));
    assert!(create_sql.contains(r#"PRIMARY KEY ("id")"#));
    assert!(create_sql.contains(r#"CREATE UNIQUE INDEX IF NOT EXISTS "idx_users_email""#));

    let mut after = before.clone();
    after.columns[1].data_type = "VARCHAR(255)".into();
    after.columns.push(DesignerColumn {
        name: "active".into(),
        data_type: "BOOLEAN".into(),
        nullable: false,
        default_expr: Some("TRUE".into()),
        ..Default::default()
    });
    let alter_sql = generate_alter_table_sql(&before, &after).unwrap();
    assert!(alter_sql.contains(r#"ALTER COLUMN "email" TYPE VARCHAR(255)"#));
    assert!(alter_sql.contains(r#"ADD COLUMN "active" BOOLEAN NOT NULL DEFAULT TRUE"#));
}

#[test]
fn schema_diff_computes_diffs_and_idempotent_migration_sql() {
    let source = SchemaSnapshot {
        dialect: "postgresql".into(),
        tables: vec![
            TableDesign {
                table: "users".into(),
                dialect: "postgresql".into(),
                columns: vec![
                    DesignerColumn {
                        name: "id".into(),
                        data_type: "BIGINT".into(),
                        primary_key: true,
                        ..Default::default()
                    },
                    DesignerColumn {
                        name: "bio".into(),
                        data_type: "TEXT".into(),
                        nullable: true,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            TableDesign {
                table: "audit_log".into(),
                dialect: "postgresql".into(),
                columns: vec![DesignerColumn {
                    name: "id".into(),
                    data_type: "BIGINT".into(),
                    primary_key: true,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
    };

    let target = SchemaSnapshot {
        dialect: "postgresql".into(),
        tables: vec![TableDesign {
            table: "users".into(),
            dialect: "postgresql".into(),
            columns: vec![DesignerColumn {
                name: "id".into(),
                data_type: "INTEGER".into(),
                primary_key: true,
                ..Default::default()
            }],
            ..Default::default()
        }],
    };

    let diffs = diff_schemas(&source, &target);
    assert!(diffs.contains(&SchemaDiffItem::CreateTable("audit_log".into())));
    assert!(diffs.iter().any(|d| matches!(
        d,
        SchemaDiffItem::AddColumn { table, column, .. } if table == "users" && column == "bio"
    )));
    assert!(diffs.iter().any(|d| matches!(
        d,
        SchemaDiffItem::AlterColumnType { table, column, .. } if table == "users" && column == "id"
    )));

    let sql = generate_migration_sql(&source, &target);
    assert!(sql.contains(r#"CREATE TABLE IF NOT EXISTS "audit_log""#));
    assert!(sql.contains(r#"ADD COLUMN IF NOT EXISTS "bio" TEXT"#));
    assert!(sql.contains(r#"ALTER COLUMN "id" TYPE BIGINT"#));
}
