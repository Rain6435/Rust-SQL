//! Tests for Issue #45: native file dialog filter/title specifications and TLS cert draft round-trip.

use rust_sql::common::types::{SslConfig, SslDetails};
use rust_sql::gui::file_dialog::{
    default_filename, dialog_title, filters_for_kind, FileDialogKind,
};
use rust_sql::gui::ServerFormDraft;

#[test]
fn native_file_dialog_specs_cover_all_workflows() {
    assert_eq!(dialog_title(&FileDialogKind::OpenSql), "Open SQL Query");
    assert_eq!(
        default_filename(&FileDialogKind::SaveSql).as_deref(),
        Some("query.sql")
    );
    assert_eq!(
        default_filename(&FileDialogKind::ExportResult("JSONL".into())).as_deref(),
        Some("export.jsonl")
    );
    assert!(filters_for_kind(&FileDialogKind::ImportData)[0]
        .extensions
        .contains(&"csv"));
    assert!(filters_for_kind(&FileDialogKind::SshPrivateKey)[0]
        .extensions
        .contains(&"pem"));
    assert!(filters_for_kind(&FileDialogKind::TlsCertificate)[0]
        .extensions
        .contains(&"crt"));
}

#[test]
fn server_form_draft_preserves_tls_certificate_paths() {
    let mut draft = ServerFormDraft::from_server(None);
    draft.name = "TLS PG".into();
    draft.client = "postgresql".into();
    draft.host = "db.internal".into();
    draft.ssl = true;
    draft.ssl_ca = "/etc/ssl/ca.pem".into();
    draft.ssl_cert = "/etc/ssl/client.crt".into();
    draft.ssl_key = "/etc/ssl/client.key".into();

    let srv = draft.to_server();
    match &srv.ssl {
        Some(SslConfig::Details(SslDetails { ca, cert, key, .. })) => {
            assert_eq!(ca.as_deref(), Some("/etc/ssl/ca.pem"));
            assert_eq!(cert.as_deref(), Some("/etc/ssl/client.crt"));
            assert_eq!(key.as_deref(), Some("/etc/ssl/client.key"));
        }
        other => panic!("expected SslConfig::Details, got {other:?}"),
    }

    let roundtrip = ServerFormDraft::from_server(Some(&srv));
    assert!(roundtrip.ssl);
    assert_eq!(roundtrip.ssl_ca, "/etc/ssl/ca.pem");
    assert_eq!(roundtrip.ssl_cert, "/etc/ssl/client.crt");
    assert_eq!(roundtrip.ssl_key, "/etc/ssl/client.key");
}
