//! OpenID Connect relying party: discovery, key set, authorization URL with PKCE, and the
//! authorization-code exchange.
//!
//! Each sign-in has a server-side record (`state` -> nonce and PKCE verifier) that lives ten
//! minutes and is consumed once, so a callback cannot be replayed. Endpoints found through
//! discovery must be HTTPS (or loopback HTTP) and the discovery document must name the
//! configured issuer. Metadata and keys are cached for an hour, and keys are re-fetched at most
//! every 30 seconds when a token names an unknown `kid`.

use crate::core::appdb::sessions::random_token;
use crate::web::oidc_discovery::{Discovery, MAX_BODY};
use crate::web::oidc_jwt::{verify_id_token, JwtError};
use crate::web::oidc_settings::OidcSettings;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use jsonwebtoken::jwk::JwkSet;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex as StdMutex;
use std::time::{Duration, Instant};
use url::Url;

const PENDING_TTL: Duration = Duration::from_secs(600);
const MAX_PENDING: usize = 2000;

/// Why a sign-in attempt failed. The `code` is safe to show; details only go to the audit log.
#[derive(Debug)]
pub enum SsoError {
    /// Unknown, expired, or reused `state`.
    State,
    /// The provider reported an error or could not be reached.
    Idp(String),
    /// The token response or ID token was rejected.
    Token(String),
}

impl SsoError {
    /// Short code passed to the login page.
    pub fn code(&self) -> &'static str {
        match self {
            SsoError::State => "state",
            SsoError::Idp(_) => "idp",
            SsoError::Token(_) => "token",
        }
    }
    /// Detail for the audit log.
    pub fn detail(&self) -> String {
        match self {
            SsoError::State => "unknown, expired, or reused state".into(),
            SsoError::Idp(m) | SsoError::Token(m) => m.clone(),
        }
    }
}

struct Pending {
    nonce: String,
    verifier: String,
    created: Instant,
}

/// One configured identity provider.
pub struct OidcClient {
    /// Validated settings.
    pub settings: OidcSettings,
    http: reqwest::Client,
    discovery: Discovery,
    pending: StdMutex<HashMap<String, Pending>>,
}

fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

impl OidcClient {
    /// Builds the client. Nothing is fetched until the first sign-in.
    pub fn new(settings: OidcSettings) -> Result<Self, String> {
        let loopback = Url::parse(&settings.issuer)
            .ok()
            .and_then(|u| {
                u.host_str()
                    .map(|h| matches!(h, "localhost" | "127.0.0.1" | "[::1]"))
            })
            .unwrap_or(false);
        let mut builder = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none());
        if loopback {
            builder = builder.no_proxy();
        }
        let http = builder.build().map_err(|e| e.to_string())?;
        Ok(Self {
            discovery: Discovery::new(http.clone(), settings.issuer.clone()),
            settings,
            http,
            pending: StdMutex::new(HashMap::new()),
        })
    }

    /// Starts a sign-in: returns the provider URL to send the browser to and the `state` value.
    pub async fn begin(&self) -> Result<(String, String), String> {
        let meta = self.discovery.metadata().await?;
        let (state, nonce, verifier) = (
            random_token(),
            random_token(),
            format!("{}{}", random_token(), random_token()),
        );
        let mut url = meta.authorization_endpoint.clone();
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.settings.client_id)
            .append_pair("redirect_uri", &self.settings.redirect_url)
            .append_pair("scope", &self.settings.scopes.join(" "))
            .append_pair("state", &state)
            .append_pair("nonce", &nonce)
            .append_pair("code_challenge", &pkce_challenge(&verifier))
            .append_pair("code_challenge_method", "S256");
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        pending.retain(|_, p| p.created.elapsed() < PENDING_TTL);
        if pending.len() >= MAX_PENDING {
            return Err("too many sign-ins in progress; try again shortly".into());
        }
        pending.insert(
            state.clone(),
            Pending {
                nonce,
                verifier,
                created: Instant::now(),
            },
        );
        Ok((url.into(), state))
    }

    /// Completes a sign-in: consumes `state`, exchanges `code`, and returns the verified claims.
    pub async fn finish(&self, code: &str, state: &str) -> Result<Map<String, Value>, SsoError> {
        let pending = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(state);
        let Some(p) = pending.filter(|p| p.created.elapsed() < PENDING_TTL) else {
            return Err(SsoError::State);
        };
        let meta = self.discovery.metadata().await.map_err(SsoError::Idp)?;
        let mut form = vec![
            ("grant_type", "authorization_code".to_string()),
            ("code", code.to_string()),
            ("redirect_uri", self.settings.redirect_url.clone()),
            ("client_id", self.settings.client_id.clone()),
            ("code_verifier", p.verifier),
        ];
        let mut req = self.http.post(meta.token_endpoint.clone());
        match (&self.settings.client_secret, meta.basic_auth) {
            (Some(secret), true) => req = req.basic_auth(&self.settings.client_id, Some(secret)),
            (Some(secret), false) => form.push(("client_secret", secret.clone())),
            (None, _) => {}
        }
        let resp = req
            .form(&form)
            .send()
            .await
            .map_err(|e| SsoError::Idp(e.to_string()))?;
        let status = resp.status();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| SsoError::Idp(e.to_string()))?;
        let body: Value =
            serde_json::from_slice(&bytes[..bytes.len().min(MAX_BODY)]).map_err(|_| {
                SsoError::Token(format!(
                    "token endpoint answered HTTP {status} without JSON"
                ))
            })?;
        if !status.is_success() {
            let why = body["error"].as_str().unwrap_or("unknown error");
            return Err(SsoError::Token(format!(
                "token endpoint refused the code: {why}"
            )));
        }
        let id_token = body["id_token"]
            .as_str()
            .ok_or_else(|| SsoError::Token("no id_token in the response".into()))?;
        let verify = |keys: &JwkSet| {
            verify_id_token(
                id_token,
                keys,
                &self.settings.issuer,
                &self.settings.client_id,
                &p.nonce,
            )
        };
        let keys = self
            .discovery
            .key_set(&meta, false)
            .await
            .map_err(SsoError::Idp)?;
        match verify(&keys) {
            Err(JwtError::UnknownKey) => {
                let fresh = self
                    .discovery
                    .key_set(&meta, true)
                    .await
                    .map_err(SsoError::Idp)?;
                verify(&fresh)
            }
            other => other,
        }
        .map_err(|e| match e {
            JwtError::UnknownKey => SsoError::Token("no signing key matches the token".into()),
            JwtError::Invalid(m) => SsoError::Token(m),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_matches_the_rfc_7636_example() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }
}
