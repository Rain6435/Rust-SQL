//! Unit & integration tests for DBA Server Activity Monitor and Dump/Restore utilities (Issue #39).

use rust_sql::common::types::{Password, Server};
use rust_sql::core::dba::{
    activity_query, build_dump_command, build_restore_command, cancel_backend_sql, locks_query,
    sizes_query, terminate_backend_sql, DumpFormat, DumpOptions, RestoreOptions,
};

#[test]
fn diagnostic_queries_and_backend_controls_cover_supported_dialects() {
    assert!(activity_query("postgresql").contains("pg_stat_activity"));
    assert!(locks_query("postgresql").contains("pg_blocking_pids"));
    assert!(sizes_query("postgresql").contains("pg_total_relation_size"));
    assert_eq!(
        cancel_backend_sql("postgresql", 1234).as_deref(),
        Some("SELECT pg_cancel_backend(1234)")
    );
    assert_eq!(
        terminate_backend_sql("postgresql", 1234).as_deref(),
        Some("SELECT pg_terminate_backend(1234)")
    );

    assert!(activity_query("mysql").contains("processlist"));
    assert_eq!(
        cancel_backend_sql("mysql", 77).as_deref(),
        Some("KILL QUERY 77")
    );
    assert_eq!(
        terminate_backend_sql("mysql", 77).as_deref(),
        Some("KILL 77")
    );
    assert!(activity_query("sqlserver").contains("sys.dm_exec_requests"));
    assert!(activity_query("sqlite").contains("sqlite_master"));
}

#[test]
fn dump_and_restore_commands_pass_passwords_via_env_only() {
    let secret = "pg-dump-secret-xyz";
    let srv = Server {
        id: "pg1".into(),
        name: "Prod PG".into(),
        client: "postgresql".into(),
        host: Some("db.internal".into()),
        port: Some(5432),
        user: Some("dba".into()),
        password: Some(Password::plain(secret)),
        database: Some("sales".into()),
        ..Default::default()
    };

    let dump = build_dump_command(
        &srv,
        "sales",
        &DumpOptions {
            output_path: "/tmp/sales.dump".into(),
            schema_only: true,
            data_only: false,
            format: DumpFormat::Custom,
        },
    )
    .expect("build pg_dump");
    assert_eq!(dump.program, "pg_dump");
    assert!(dump.args.contains(&"--schema-only".to_string()));
    assert!(dump.args.contains(&"c".to_string()));
    assert!(
        !dump.args.iter().any(|a| a.contains(secret)),
        "secret in CLI args!"
    );
    assert_eq!(dump.envs, vec![("PGPASSWORD".into(), secret.into())]);

    let restore = build_restore_command(
        &srv,
        "sales",
        &RestoreOptions {
            input_path: "/tmp/sales.dump".into(),
            schema_only: false,
            data_only: true,
            clean: true,
            format: DumpFormat::Custom,
        },
    )
    .expect("build pg_restore");
    assert_eq!(restore.program, "pg_restore");
    assert!(restore.args.contains(&"--clean".to_string()));
    assert!(restore.args.contains(&"--data-only".to_string()));
    assert!(!restore.args.iter().any(|a| a.contains(secret)));

    // Reject conflicting flags
    assert!(build_dump_command(
        &srv,
        "sales",
        &DumpOptions {
            output_path: "/tmp/x.sql".into(),
            schema_only: true,
            data_only: true,
            format: DumpFormat::Plain,
        },
    )
    .is_err());
}
