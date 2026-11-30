//! Rustls TLS connector for live PostgreSQL and Redshift connections (`tokio-postgres`).
//!
//! Supports `disable`, `prefer`, `require`, `verify-ca`, and `verify-full` modes,
//! custom root CA bundles, and mutual TLS (client certificate + private key).

use crate::common::types::{SslConfig, SslDetails, SslMode};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::WebPkiServerVerifier;
use rustls::crypto::ring::default_provider;
use rustls::{
    ClientConfig, DigitallySignedStruct, Error as TlsError, RootCertStore, SignatureScheme,
};
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio_postgres::tls::{ChannelBinding, MakeTlsConnect, TlsConnect, TlsStream};
use tokio_rustls::TlsConnector;

/// `tokio-postgres` TLS connector backed by `rustls` / `tokio-rustls`.
#[derive(Clone)]
pub struct PgRustlsConnect {
    config: Arc<ClientConfig>,
}

impl PgRustlsConnect {
    /// Wraps a configured [`rustls::ClientConfig`].
    pub fn new(config: ClientConfig) -> Self {
        Self {
            config: Arc::new(config),
        }
    }
}

/// Active TLS stream wrapper implementing [`tokio_postgres::tls::TlsStream`].
pub struct PgRustlsStream<S>(tokio_rustls::client::TlsStream<S>);

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncRead for PgRustlsStream<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncWrite for PgRustlsStream<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> TlsStream for PgRustlsStream<S> {
    fn channel_binding(&self) -> ChannelBinding {
        ChannelBinding::none()
    }
}

/// Per-host TLS handshake adapter for `tokio-postgres`.
pub struct PgRustlsHandshake {
    connector: TlsConnector,
    server_name: ServerName<'static>,
}

impl<S> MakeTlsConnect<S> for PgRustlsConnect
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    type Stream = PgRustlsStream<S>;
    type TlsConnect = PgRustlsHandshake;
    type Error = io::Error;

    fn make_tls_connect(&mut self, domain: &str) -> Result<Self::TlsConnect, Self::Error> {
        let server_name = ServerName::try_from(domain.to_string()).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Invalid TLS server name: {domain}"),
            )
        })?;
        Ok(PgRustlsHandshake {
            connector: TlsConnector::from(self.config.clone()),
            server_name,
        })
    }
}

impl<S> TlsConnect<S> for PgRustlsHandshake
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    type Stream = PgRustlsStream<S>;
    type Error = io::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Stream, Self::Error>> + Send>>;

    fn connect(self, stream: S) -> Self::Future {
        Box::pin(async move {
            let tls = self.connector.connect(self.server_name, stream).await?;
            Ok(PgRustlsStream(tls))
        })
    }
}

/// Certificate verifier for `sslmode=require` / `prefer` (encrypts without CA verification).
#[derive(Debug)]
struct NoVerifyCertVerifier(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for NoVerifyCertVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// Certificate verifier for `sslmode=verify-ca` (verifies CA chain, ignores hostname mismatch).
#[derive(Debug)]
struct VerifyCaOnlyVerifier(Arc<WebPkiServerVerifier>);

impl ServerCertVerifier for VerifyCaOnlyVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        match self
            .0
            .verify_server_cert(end_entity, intermediates, server_name, ocsp, now)
        {
            Ok(v) => Ok(v),
            Err(TlsError::InvalidCertificate(rustls::CertificateError::NotValidForName))
            | Err(TlsError::InvalidCertificate(
                rustls::CertificateError::NotValidForNameContext { .. },
            )) => Ok(ServerCertVerified::assertion()),
            Err(e) => Err(e),
        }
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        self.0.verify_tls12_signature(message, cert, dss)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        self.0.verify_tls13_signature(message, cert, dss)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.supported_verify_schemes()
    }
}

fn read_pem_bytes(input: &str, label: &str) -> Result<Vec<u8>, String> {
    let trimmed = input.trim();
    if trimmed.starts_with("-----BEGIN ") {
        return Ok(trimmed.as_bytes().to_vec());
    }
    std::fs::read(trimmed).map_err(|e| format!("Could not read TLS {label} file '{trimmed}': {e}"))
}

fn load_certs(input: &str, label: &str) -> Result<Vec<CertificateDer<'static>>, String> {
    let bytes = read_pem_bytes(input, label)?;
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(&bytes)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Invalid PEM in TLS {label}: {e}"))?;
    if certs.is_empty() {
        return Err(format!("No certificates found in TLS {label}"));
    }
    Ok(certs)
}

fn load_private_key(input: &str) -> Result<PrivateKeyDer<'static>, String> {
    let bytes = read_pem_bytes(input, "client key")?;
    PrivateKeyDer::from_pem_slice(&bytes)
        .map_err(|e| format!("Invalid PEM private key in TLS client key: {e}"))
}

/// Builds a PostgreSQL [`tokio_postgres::config::SslMode`] and [`PgRustlsConnect`] from [`SslConfig`].
///
/// Returns `Ok(None)` when TLS is disabled (`SslMode::Disable`).
pub fn build_pg_tls(
    ssl: Option<&SslConfig>,
) -> Result<Option<(tokio_postgres::config::SslMode, PgRustlsConnect)>, String> {
    let Some(ssl_cfg) = ssl else {
        return Ok(None);
    };
    let mode = ssl_cfg.effective_mode();
    if mode == SslMode::Disable {
        return Ok(None);
    }
    let details = match ssl_cfg {
        SslConfig::Bool(_) => SslDetails::default(),
        SslConfig::Details(d) => d.clone(),
    };

    let provider = Arc::new(default_provider());
    let mut roots = RootCertStore::empty();
    let native = rustls_native_certs::load_native_certs();
    for cert in native.certs {
        let _ = roots.add(cert);
    }
    if let Some(ca_src) = details.ca.as_deref().filter(|s| !s.trim().is_empty()) {
        for cert in load_certs(ca_src, "CA")? {
            roots
                .add(cert)
                .map_err(|e| format!("Could not add custom TLS CA certificate: {e}"))?;
        }
    }

    let builder = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS protocol configuration failed: {e}"))?;

    let wants_auth = match mode {
        SslMode::VerifyFull => builder.with_root_certificates(roots),
        SslMode::VerifyCa => {
            let webpki = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider)
                .build()
                .map_err(|e| format!("TLS CA verifier initialization failed: {e}"))?;
            builder
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(VerifyCaOnlyVerifier(webpki)))
        }
        SslMode::Require | SslMode::Prefer => builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(NoVerifyCertVerifier(provider))),
        SslMode::Disable => unreachable!(),
    };

    let client_config = match (
        details.cert.as_deref().filter(|s| !s.trim().is_empty()),
        details.key.as_deref().filter(|s| !s.trim().is_empty()),
    ) {
        (Some(cert_src), Some(key_src)) => {
            let chain = load_certs(cert_src, "client certificate")?;
            let key = load_private_key(key_src)?;
            wants_auth
                .with_client_auth_cert(chain, key)
                .map_err(|e| format!("Invalid TLS client certificate or key: {e}"))?
        }
        (Some(_), None) | (None, Some(_)) => {
            return Err(
                "Both TLS client certificate and private key must be provided for mTLS".to_string(),
            );
        }
        (None, None) => wants_auth.with_no_client_auth(),
    };

    let pg_mode = match mode {
        SslMode::Prefer => tokio_postgres::config::SslMode::Prefer,
        _ => tokio_postgres::config::SslMode::Require,
    };
    Ok(Some((pg_mode, PgRustlsConnect::new(client_config))))
}
