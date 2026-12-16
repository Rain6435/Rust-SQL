//! Configuration of the multi-user web server (`"web"` section of `rust-sql.json`).

use serde::{Deserialize, Serialize};

/// Web server settings. Every field is optional; see `web::settings` for defaults and checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WebConfig {
    /// IP address to bind (default `127.0.0.1`). A non-loopback address requires TLS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind_address: Option<String>,
    /// TCP port (default `8080`; `--port` overrides it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// PEM certificate chain for HTTPS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls_cert_path: Option<String>,
    /// PEM private key for HTTPS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls_key_path: Option<String>,
    /// Development only: allow plain HTTP on a loopback bind address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_insecure_http: Option<bool>,
    /// Accepted `Host` header values (`host` or `host:port`). Default: the bind address and port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_hosts: Option<Vec<String>>,
    /// Session lifetime in hours (default 12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_ttl_hours: Option<u64>,
    /// Maximum concurrent IPC requests per session (default 8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_concurrent_requests_per_session: Option<usize>,
    /// Single sign-on through an OpenID Connect identity provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oidc: Option<OidcConfig>,
}

/// OpenID Connect settings (`web.oidc`). The client secret is never stored here: name the
/// environment variable that holds it in `clientSecretEnv`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OidcConfig {
    /// Issuer URL; `/.well-known/openid-configuration` must be served under it.
    #[serde(default)]
    pub issuer: String,
    /// OAuth client ID registered at the identity provider.
    #[serde(default)]
    pub client_id: String,
    /// Environment variable holding the client secret. Omit for a public (PKCE-only) client.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret_env: Option<String>,
    /// Exact callback URL registered at the provider, ending in `/auth/oidc/callback`.
    #[serde(default)]
    pub redirect_url: String,
    /// Requested scopes (default `openid profile email`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scopes: Option<Vec<String>>,
    /// Claim used as the username (default `preferred_username`, then `email`, then `sub`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username_claim: Option<String>,
    /// Claim listing the user's groups (default `groups`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub groups_claim: Option<String>,
    /// Members of any of these groups are administrators. When empty, admin rights are
    /// managed in the Users page instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin_groups: Option<Vec<String>>,
    /// Only these email domains may sign in (default: any).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_email_domains: Option<Vec<String>>,
    /// Only members of one of these groups may sign in (default: every authenticated user).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_groups: Option<Vec<String>>,
    /// Who may still use a password: `enabled` (default), `admins` (break-glass), or `disabled`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password_login: Option<String>,
    /// Text of the sign-in button (default `Sign in with SSO`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button_label: Option<String>,
}
