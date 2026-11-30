//! Tests for Issue #51: schema-grouped database object tree, system-schema filtering,
//! and extended catalog object categorization.

use rust_sql::common::types::{ListRoutineResult, ListTableResult, ListViewResult};
use rust_sql::core::catalog::{
    group_objects_by_schema, is_system_schema, CatalogObject, CatalogObjectKind, PG_ENUM_TYPES_SQL,
    PG_EXTENSIONS_SQL, PG_MATERIALIZED_VIEWS_SQL, PG_PARTITIONS_SQL, PG_ROLES_SQL,
    PG_SEQUENCES_SQL,
};

#[test]
fn schema_grouping_organizes_all_catalog_objects_and_hides_system_schemas() {
    assert!(is_system_schema("pg_catalog"));
    assert!(is_system_schema("information_schema"));
    assert!(is_system_schema("pg_temp_3"));
    assert!(!is_system_schema("public"));
    assert!(!is_system_schema("analytics"));

    let tables = vec![
        ListTableResult {
            schema: Some("public".into()),
            name: "users".into(),
        },
        ListTableResult {
            schema: Some("analytics".into()),
            name: "events".into(),
        },
        ListTableResult {
            schema: Some("pg_catalog".into()),
            name: "pg_class".into(),
        },
    ];
    let views = vec![ListViewResult {
        schema: Some("analytics".into()),
        name: "daily_active".into(),
    }];
    let routines = vec![ListRoutineResult {
        schema: Some("public".into()),
        routine_name: "calc_total".into(),
        routine_type: "FUNCTION".into(),
    }];
    let catalog = vec![
        CatalogObject {
            schema: Some("analytics".into()),
            name: "mv_revenue".into(),
            kind: CatalogObjectKind::MaterializedView,
            detail: None,
        },
        CatalogObject {
            schema: Some("public".into()),
            name: "users_id_seq".into(),
            kind: CatalogObjectKind::Sequence,
            detail: None,
        },
        CatalogObject {
            schema: Some("public".into()),
            name: "order_status".into(),
            kind: CatalogObjectKind::EnumType,
            detail: Some("e".into()),
        },
        CatalogObject {
            schema: Some("analytics".into()),
            name: "events_2026".into(),
            kind: CatalogObjectKind::Partition,
            detail: Some("events".into()),
        },
        CatalogObject {
            schema: None,
            name: "pgcrypto".into(),
            kind: CatalogObjectKind::Extension,
            detail: Some("1.3".into()),
        },
        CatalogObject {
            schema: None,
            name: "postgres".into(),
            kind: CatalogObjectKind::Role,
            detail: Some("SUPERUSER".into()),
        },
    ];

    let (hidden, exts, roles) = group_objects_by_schema(&tables, &views, &routines, &catalog, true);
    assert!(!hidden.contains_key("pg_catalog"));
    assert_eq!(hidden["public"].tables.len(), 1);
    assert_eq!(hidden["public"].sequences.len(), 1);
    assert_eq!(hidden["public"].enum_types.len(), 1);
    assert_eq!(hidden["analytics"].materialized_views.len(), 1);
    assert_eq!(hidden["analytics"].partitions.len(), 1);
    assert_eq!(exts.len(), 1);
    assert_eq!(roles.len(), 1);

    let (shown, _, _) = group_objects_by_schema(&tables, &views, &routines, &catalog, false);
    assert!(shown.contains_key("pg_catalog"));

    for sql in [
        PG_MATERIALIZED_VIEWS_SQL,
        PG_SEQUENCES_SQL,
        PG_ENUM_TYPES_SQL,
        PG_EXTENSIONS_SQL,
        PG_PARTITIONS_SQL,
        PG_ROLES_SQL,
    ] {
        assert!(sql.contains("SELECT"));
    }
}
