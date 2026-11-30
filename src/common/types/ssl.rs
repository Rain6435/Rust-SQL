//! SSL/TLS mode and certificate configuration types for database server profiles.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SslMode {
    /// Plaintext connection without TLS.
    Disable,
    /// Attempt TLS first, falling back to plaintext if the server declines SSL.
    Prefer,
    /// Require TLS encryption without verifying server certificates.
    Require,
    /// Require TLS and verify the server certificate chain against trusted CAs.
    VerifyCa,
    /// Require TLS and verify both the certificate chain and server hostname.
    #[default]
    VerifyFull,
}

impl SslMode {
    /// Parses a libpq-style SSL mode string (`disable`, `prefer`, `require`, `verify-ca`, `verify-full`).
    pub fn parse_mode(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "disable" | "off" | "false" => Some(Self::Disable),
            "prefer" => Some(Self::Prefer),
            "require" => Some(Self::Require),
            "verify-ca" | "verify_ca" => Some(Self::VerifyCa),
            "verify-full" | "verify_full" | "on" | "true" => Some(Self::VerifyFull),
            _ => None,
        }
    }

    /// Returns the canonical libpq mode label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disable => "disable",
            Self::Prefer => "prefer",
            Self::Require => "require",
            Self::VerifyCa => "verify-ca",
            Self::VerifyFull => "verify-full",
        }
    }
}

/// Custom PEM certificate paths and verification mode for SSL/TLS database connections.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SslDetails {
    /// Verification mode (`disable`, `prefer`, `require`, `verify-ca`, `verify-full`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<SslMode>,
    /// Client private key PEM content or path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Certificate Authority (CA) PEM content or path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ca: Option<String>,
    /// Client certificate PEM content or path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cert: Option<String>,
}

/// SSL/TLS configuration supporting either a simple boolean toggle or explicit certificate details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SslConfig {
    /// Simple boolean toggle enabling or disabling SSL/TLS.
    Bool(bool),
    /// Detailed certificate configuration.
    Details(SslDetails),
}

impl Default for SslConfig {
    fn default() -> Self {
        SslConfig::Bool(false)
    }
}

impl SslConfig {
    /// Returns the effective [`SslMode`] for this configuration.
    pub fn effective_mode(&self) -> SslMode {
        match self {
            SslConfig::Bool(false) => SslMode::Disable,
            SslConfig::Bool(true) => SslMode::VerifyFull,
            SslConfig::Details(d) => d.mode.unwrap_or(SslMode::VerifyFull),
        }
    }

    /// Returns `true` if SSL/TLS is enabled.
    pub fn is_enabled(&self) -> bool {
        self.effective_mode() != SslMode::Disable
    }
}
