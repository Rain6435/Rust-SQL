//! Validated single sign-on settings, resolved from `web.oidc` at startup.

use crate::common::types::OidcConfig;
use url::Url;

/// Who may still sign in with a password once SSO is configured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordLogin {
    /// Everyone (default).
    Enabled,
    /// Administrators only, as a break-glass path when the provider is unavailable.
    AdminsOnly,
    /// Nobody; SSO is the only way in.
    Disabled,
}

/// Resolved settings. The client secret is read from the environment, never from the file.
#[derive(Clone, PartialEq, Eq)]
pub struct OidcSettings {
    /// Issuer URL without a trailing slash.
    pub issuer: String,
    /// OAuth client ID.
    pub client_id: String,
    /// OAuth client secret, if the client is confidential.
    pub client_secret: Option<String>,
    /// Registered callback URL.
    pub redirect_url: String,
    /// Scopes to request; always includes `openid`.
    pub scopes: Vec<String>,
    /// Preferred username claim.
    pub username_claim: String,
    /// Groups claim.
    pub groups_claim: String,
    /// Groups that make an administrator.
    pub admin_groups: Vec<String>,
    /// Groups allowed to sign in (empty: all).
    pub allowed_groups: Vec<String>,
    /// Allowed email domains, lower case (empty: all).
    pub allowed_email_domains: Vec<String>,
    /// Password policy next to SSO.
    pub password_login: PasswordLogin,
    /// Sign-in button text.
    pub button_label: String,
}

impl std::fmt::Debug for OidcSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OidcSettings")
            .field("issuer", &self.issuer)
            .field("client_id", &self.client_id)
            .field(
                "client_secret",
                &self.client_secret.as_ref().map(|_| "<redacted>"),
            )
            .finish_non_exhaustive()
    }
}

/// Whether `url` may be fetched or redirected to: HTTPS, or HTTP on a loopback address.
pub fn url_allowed(url: &Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")),
        _ => false,
    }
}

fn lower_list(list: &Option<Vec<String>>) -> Vec<String> {
    list.iter()
        .flatten()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn trimmed_list(list: &Option<Vec<String>>) -> Vec<String> {
    list.iter()
        .flatten()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

impl OidcSettings {
    /// Validates `cfg`, reading the client secret through `env`.
    pub fn resolve(cfg: &OidcConfig, env: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let issuer = cfg.issuer.trim().trim_end_matches('/').to_string();
        let parsed =
            Url::parse(&issuer).map_err(|e| format!("web.oidc.issuer is not a URL: {e}"))?;
        if !url_allowed(&parsed) {
            return Err("web.oidc.issuer must use https (http is allowed only on loopback)".into());
        }
        if cfg.client_id.trim().is_empty() {
            return Err("web.oidc.clientId is required".into());
        }
        let redirect = Url::parse(cfg.redirect_url.trim())
            .map_err(|e| format!("web.oidc.redirectUrl is not a URL: {e}"))?;
        if !url_allowed(&redirect) || !redirect.path().ends_with("/auth/oidc/callback") {
            return Err(
                "web.oidc.redirectUrl must be an https URL ending in /auth/oidc/callback".into(),
            );
        }
        let client_secret = match cfg
            .client_secret_env
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            None => None,
            Some(name) => Some(env(name).filter(|v| !v.is_empty()).ok_or_else(|| {
                format!("web.oidc.clientSecretEnv names {name}, which is not set")
            })?),
        };
        let password_login = match cfg.password_login.as_deref().unwrap_or("enabled") {
            "enabled" => PasswordLogin::Enabled,
            "admins" => PasswordLogin::AdminsOnly,
            "disabled" => PasswordLogin::Disabled,
            other => {
                return Err(format!(
                    "web.oidc.passwordLogin must be enabled, admins, or disabled, not '{other}'"
                ))
            }
        };
        let mut scopes = trimmed_list(&cfg.scopes);
        if scopes.is_empty() {
            scopes = vec!["openid".into(), "profile".into(), "email".into()];
        }
        if !scopes.iter().any(|s| s == "openid") {
            scopes.insert(0, "openid".into());
        }
        let claim = |v: &Option<String>, default: &str| {
            v.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(default)
                .to_string()
        };
        Ok(Self {
            issuer,
            client_id: cfg.client_id.trim().to_string(),
            client_secret,
            redirect_url: cfg.redirect_url.trim().to_string(),
            scopes,
            username_claim: claim(&cfg.username_claim, "preferred_username"),
            groups_claim: claim(&cfg.groups_claim, "groups"),
            admin_groups: trimmed_list(&cfg.admin_groups),
            allowed_groups: trimmed_list(&cfg.allowed_groups),
            allowed_email_domains: lower_list(&cfg.allowed_email_domains),
            password_login,
            button_label: claim(&cfg.button_label, "Sign in with SSO"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> OidcConfig {
        OidcConfig {
            issuer: "https://idp.example.com/realm/".into(),
            client_id: "rust-sql".into(),
            redirect_url: "https://sql.example.com/auth/oidc/callback".into(),
            ..Default::default()
        }
    }
    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn defaults_and_normalization() {
        let s = OidcSettings::resolve(&cfg(), no_env).unwrap();
        assert_eq!(s.issuer, "https://idp.example.com/realm");
        assert_eq!(s.scopes, ["openid", "profile", "email"]);
        assert_eq!(
            (s.username_claim.as_str(), s.groups_claim.as_str()),
            ("preferred_username", "groups")
        );
        assert_eq!(s.password_login, PasswordLogin::Enabled);
        assert!(s.client_secret.is_none());
        let custom = OidcConfig {
            scopes: Some(vec!["email".into()]),
            ..cfg()
        };
        assert_eq!(
            OidcSettings::resolve(&custom, no_env).unwrap().scopes,
            ["openid", "email"]
        );
    }

    #[test]
    fn secret_comes_from_the_environment_and_never_prints() {
        let c = OidcConfig {
            client_secret_env: Some("SECRET_VAR".into()),
            ..cfg()
        };
        let err = OidcSettings::resolve(&c, no_env).unwrap_err();
        assert!(err.contains("SECRET_VAR"), "{err}");
        let s = OidcSettings::resolve(&c, |n| (n == "SECRET_VAR").then(|| "s3cret".to_string()))
            .unwrap();
        assert_eq!(s.client_secret.as_deref(), Some("s3cret"));
        assert!(!format!("{s:?}").contains("s3cret"));
    }

    #[test]
    fn rejects_unsafe_or_incomplete_settings() {
        let bad = |f: &dyn Fn(&mut OidcConfig)| {
            let mut c = cfg();
            f(&mut c);
            OidcSettings::resolve(&c, no_env).is_err()
        };
        assert!(bad(&|c| c.issuer = "http://idp.example.com".into()));
        assert!(bad(&|c| c.issuer = "not a url".into()));
        assert!(bad(&|c| c.client_id = " ".into()));
        assert!(bad(
            &|c| c.redirect_url = "http://sql.example.com/auth/oidc/callback".into()
        ));
        assert!(bad(
            &|c| c.redirect_url = "https://sql.example.com/callback".into()
        ));
        assert!(bad(&|c| c.password_login = Some("sometimes".into())));
        assert!(!bad(&|c| {
            c.issuer = "http://127.0.0.1:9000".into();
            c.redirect_url = "http://127.0.0.1:8080/auth/oidc/callback".into();
        }));
    }
}
