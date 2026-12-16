//! Discovery and signing-key retrieval for an OpenID Connect provider, with caching.
//!
//! Endpoints must be HTTPS (or loopback HTTP) and the discovery document must name the configured
//! issuer. Metadata and keys are cached for an hour; keys are re-fetched at most every 30 seconds
//! when a token names a `kid` that is not in the cached set.

use crate::web::oidc_settings::url_allowed;
use jsonwebtoken::jwk::JwkSet;
use serde_json::Value;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use url::Url;

const CACHE_TTL: Duration = Duration::from_secs(3600);
const KEY_REFRESH_MIN: Duration = Duration::from_secs(30);
/// Largest provider response read, in bytes.
pub const MAX_BODY: usize = 1024 * 1024;

/// Endpoints from the discovery document.
pub struct Metadata {
    /// Where the browser is sent to sign in.
    pub authorization_endpoint: Url,
    /// Where the code is exchanged.
    pub token_endpoint: Url,
    /// Where the signing keys are published.
    pub jwks_uri: Url,
    /// Whether to authenticate with HTTP Basic (otherwise the secret goes in the form body).
    pub basic_auth: bool,
}

/// Cached discovery state for one issuer.
pub struct Discovery {
    http: reqwest::Client,
    issuer: String,
    meta: Mutex<Option<(Arc<Metadata>, Instant)>>,
    keys: Mutex<Option<(JwkSet, Instant)>>,
}

impl Discovery {
    /// Creates the cache; nothing is fetched yet.
    pub fn new(http: reqwest::Client, issuer: String) -> Self {
        Self {
            http,
            issuer,
            meta: Mutex::new(None),
            keys: Mutex::new(None),
        }
    }

    async fn get_json(&self, url: &Url) -> Result<Value, String> {
        let resp = self
            .http
            .get(url.clone())
            .send()
            .await
            .map_err(|e| format!("{url}: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("{url}: HTTP {}", resp.status()));
        }
        let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
        if bytes.len() > MAX_BODY {
            return Err(format!("{url}: response is too large"));
        }
        serde_json::from_slice(&bytes).map_err(|e| format!("{url}: {e}"))
    }

    /// The provider's endpoints, discovered once an hour.
    pub async fn metadata(&self) -> Result<std::sync::Arc<Metadata>, String> {
        let mut slot = self.meta.lock().await;
        if let Some((m, at)) = slot.as_ref() {
            if at.elapsed() < CACHE_TTL {
                return Ok(m.clone());
            }
        }
        let url = Url::parse(&format!("{}/.well-known/openid-configuration", self.issuer))
            .map_err(|e| e.to_string())?;
        let doc = self.get_json(&url).await?;
        if doc["issuer"].as_str().map(|i| i.trim_end_matches('/')) != Some(self.issuer.as_str()) {
            return Err("discovery document names a different issuer".into());
        }
        let endpoint = |key: &str| -> Result<Url, String> {
            let u = doc[key]
                .as_str()
                .and_then(|s| Url::parse(s).ok())
                .ok_or(format!("discovery has no {key}"))?;
            if url_allowed(&u) {
                Ok(u)
            } else {
                Err(format!("{key} must use https"))
            }
        };
        let methods = doc["token_endpoint_auth_methods_supported"].as_array();
        let post_only = methods.is_some_and(|m| {
            !m.iter().any(|v| v == "client_secret_basic")
                && m.iter().any(|v| v == "client_secret_post")
        });
        let meta = std::sync::Arc::new(Metadata {
            authorization_endpoint: endpoint("authorization_endpoint")?,
            token_endpoint: endpoint("token_endpoint")?,
            jwks_uri: endpoint("jwks_uri")?,
            basic_auth: !post_only,
        });
        *slot = Some((meta.clone(), Instant::now()));
        Ok(meta)
    }

    /// The provider's signing keys; `force` re-fetches (at most every 30 seconds).
    pub async fn key_set(&self, meta: &Metadata, force: bool) -> Result<JwkSet, String> {
        let mut slot = self.keys.lock().await;
        if let Some((set, at)) = slot.as_ref() {
            let age = at.elapsed();
            if age < CACHE_TTL && (!force || age < KEY_REFRESH_MIN) {
                return Ok(set.clone());
            }
        }
        let set: JwkSet = serde_json::from_value(self.get_json(&meta.jwks_uri).await?)
            .map_err(|e| e.to_string())?;
        *slot = Some((set.clone(), Instant::now()));
        Ok(set)
    }
}
