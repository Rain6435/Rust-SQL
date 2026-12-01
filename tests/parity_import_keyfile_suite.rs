//! Tests for Issue #48: headless Linux EnvKeyProvider/KeyfileProvider, profile importers
//! (.pgpass, pg_service.conf, DBeaver, TablePlus), and Web UI Read-Only + multi-tab parity.

use rust_sql::common::types::{SslConfig, SslMode};
use rust_sql::core::keys::{EnvKeyProvider, KeyProvider, KeyfileProvider};
use rust_sql::core::profile_import::{
    import_dbeaver_json, import_pg_service_conf, import_pgpass, import_tableplus_json,
};
use rust_sql::web::assets_editor::RUST_SQL_WEB_EDITOR_JS;
use rust_sql::web::state::WebIpcState;

#[test]
fn env_key_and_keyfile_providers_work_and_enforce_permissions() {
    let hex_key = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let env_p = EnvKeyProvider::new(hex_key.into());
    assert_eq!(env_p.master_key().unwrap().as_bytes()[0], 0x01);

    let bad_p = EnvKeyProvider::new("too-short".into());
    assert!(bad_p.master_key().is_err());

    let dir = tempfile::tempdir().unwrap();
    let kf_path = dir.path().join("master.key");
    let kf = KeyfileProvider::new(&kf_path);
    let k1 = kf.master_key().unwrap();
    let k2 = kf.master_key().unwrap();
    assert_eq!(k1.as_bytes(), k2.as_bytes());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&kf_path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(kf.master_key().is_err());
    }
}

#[test]
fn profile_importers_parse_pgpass_pg_service_dbeaver_and_tableplus() {
    let pgpass = "# comment\ndb.example.com:5432:appdb:alice:s3cr\\:et\n";
    let s = import_pgpass(pgpass);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].host.as_deref(), Some("db.example.com"));
    assert_eq!(s[0].port, Some(5432));
    assert_eq!(s[0].database.as_deref(), Some("appdb"));
    assert_eq!(s[0].user.as_deref(), Some("alice"));
    assert_eq!(
        s[0].password.as_ref().and_then(|p| p.as_plain()),
        Some("s3cr:et")
    );

    let pg_svc =
        "[analytics]\nhost=pg.internal\nport=5433\ndbname=dw\nuser=bi\nsslmode=verify-ca\n";
    let svcs = import_pg_service_conf(pg_svc);
    assert_eq!(svcs.len(), 1);
    assert_eq!(svcs[0].name, "analytics");
    assert_eq!(svcs[0].port, Some(5433));
    assert!(matches!(
        svcs[0].ssl.as_ref().map(SslConfig::effective_mode),
        Some(SslMode::VerifyCa)
    ));

    let dbeaver = r#"{"connections":{"c1":{"name":"My MySQL","provider":"mysql","configuration":{"host":"127.0.0.1","port":"3306","database":"shop","user":"root"}}}}"#;
    let dbv = import_dbeaver_json(dbeaver).unwrap();
    assert_eq!(dbv.len(), 1);
    assert_eq!(dbv[0].client, "mysql");
    assert_eq!(dbv[0].port, Some(3306));

    let tableplus = r#"[{"ConnectionName":"Prod PG","Driver":"PostgreSQL","DatabaseHost":"prod.db","DatabasePort":5432,"DatabaseName":"main","DatabaseUser":"app"}]"#;
    let tp = import_tableplus_json(tableplus).unwrap();
    assert_eq!(tp.len(), 1);
    assert_eq!(tp[0].client, "postgresql");
    assert_eq!(tp[0].name, "Prod PG");
}

#[test]
fn web_session_read_only_and_multi_tab_assets_are_present() {
    let st = WebIpcState::new(4);
    assert!(!st.is_read_only());
    st.set_read_only(true);
    assert!(st.is_read_only());
    assert!(RUST_SQL_WEB_EDITOR_JS.contains("WEB_SET_READ_ONLY"));
    assert!(RUST_SQL_WEB_EDITOR_JS.contains("web-add-tab"));
}
