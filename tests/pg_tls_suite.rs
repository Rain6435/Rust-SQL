//! Integration tests for PostgreSQL/Redshift rustls TLS support (Issue #37).

use rust_sql::adapters::dialect_adapters::live_pg::connect_live_postgres;
use rust_sql::adapters::dialect_adapters::live_pg_tls::build_pg_tls;
use rust_sql::common::types::{Password, Server, SslConfig, SslDetails, SslMode};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[test]
fn ssl_modes_and_config_builders_cover_all_modes_and_mtls() {
    assert_eq!(SslMode::parse_mode("disable"), Some(SslMode::Disable));
    assert_eq!(SslMode::parse_mode("prefer"), Some(SslMode::Prefer));
    assert_eq!(SslMode::parse_mode("require"), Some(SslMode::Require));
    assert_eq!(SslMode::parse_mode("verify-ca"), Some(SslMode::VerifyCa));
    assert_eq!(
        SslMode::parse_mode("verify-full"),
        Some(SslMode::VerifyFull)
    );

    // Disable returns None
    assert!(build_pg_tls(Some(&SslConfig::Bool(false)))
        .unwrap()
        .is_none());
    assert!(build_pg_tls(Some(&SslConfig::Details(SslDetails {
        mode: Some(SslMode::Disable),
        ..Default::default()
    })))
    .unwrap()
    .is_none());

    // Prefer / Require / VerifyCa / VerifyFull all build valid connectors
    for mode in [
        SslMode::Prefer,
        SslMode::Require,
        SslMode::VerifyCa,
        SslMode::VerifyFull,
    ] {
        let built = build_pg_tls(Some(&SslConfig::Details(SslDetails {
            mode: Some(mode),
            ..Default::default()
        })))
        .expect("build_pg_tls");
        assert!(built.is_some());
    }

    // Custom CA + mTLS client cert/key generated via rcgen
    let cert = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
    let cert_pem = cert.cert.pem();
    let key_pem = cert.signing_key.serialize_pem();
    let mtls = build_pg_tls(Some(&SslConfig::Details(SslDetails {
        mode: Some(SslMode::VerifyFull),
        ca: Some(cert_pem.clone()),
        cert: Some(cert_pem.clone()),
        key: Some(key_pem),
    })));
    assert!(mtls.is_ok(), "mTLS config should build: {:?}", mtls.err());

    // Providing only cert without key must fail clearly
    let partial = build_pg_tls(Some(&SslConfig::Details(SslDetails {
        mode: Some(SslMode::Require),
        cert: Some(cert_pem),
        ..Default::default()
    })));
    assert!(partial.is_err());
}

#[tokio::test]
async fn verify_full_rejects_untrusted_cert_without_leaking_password() {
    // Spawn a minimal PG SSL server that responds 'S' to SSLRequest and upgrades with a self-signed cert.
    let cert = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
    let cert_der = rustls_pki_types::CertificateDer::from(cert.cert.der().to_vec());
    let key_der =
        rustls_pki_types::PrivateKeyDer::try_from(cert.signing_key.serialize_der()).unwrap();
    #[allow(deprecated)]
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let server_cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert_der], key_der)
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(std::sync::Arc::new(server_cfg));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let mut req = [0u8; 8];
            if sock.read_exact(&mut req).await.is_ok() {
                let _ = sock.write_all(b"S").await;
                let _ = acceptor.accept(sock).await;
            }
        }
    });

    let secret = "super-secret-pg-pass";
    let srv = Server {
        id: "tls-test".into(),
        name: "TLS Test".into(),
        client: "postgresql".into(),
        host: Some("localhost".into()),
        port: Some(port as u32),
        user: Some("postgres".into()),
        password: Some(Password::plain(secret)),
        database: Some("appdb".into()),
        ssl: Some(SslConfig::Details(SslDetails {
            mode: Some(SslMode::VerifyFull),
            ..Default::default()
        })),
        ..Default::default()
    };

    let err = connect_live_postgres("postgresql", &srv, "appdb")
        .await
        .err()
        .expect("untrusted self-signed cert must fail verify-full")
        .to_string();
    assert!(err.contains("TLS connection failed"), "{err}");
    assert!(!err.contains(secret), "password leaked: {err}");
}
