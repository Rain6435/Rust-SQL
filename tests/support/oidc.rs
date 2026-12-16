//! A mock OpenID Connect provider for the single sign-on suites: discovery, key set, and a token
//! endpoint that checks the client secret, redirect URI, and PKCE verifier like a real one.

use super::{send, Resp, TestApp, HOST};
use axum::body::Body;
use axum::extract::State;
use axum::http::Request;
use axum::http::{header, HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD as B64};
use base64::Engine;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use rcgen::{KeyPair, PKCS_ECDSA_P256_SHA256};
use rust_sql::common::types::{OidcConfig, WebConfig};
use rust_sql::web::{WebLaunchOptions, WebSettings};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use url::Url;

pub const CLIENT_ID: &str = "rust-sql";
pub const CLIENT_SECRET: &str = "test-client-secret";
pub const REDIRECT: &str = "http://127.0.0.1:8080/auth/oidc/callback";

/// How the provider misbehaves for the next token response.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tamper {
    None,
    WrongAudience,
    WrongNonce,
    WrongIssuer,
    Expired,
    WrongKey,
}

struct Grant {
    nonce: String,
    challenge: String,
    claims: Value,
}

pub struct Inner {
    pem: String,
    other_pem: String,
    jwks: Value,
    base: Mutex<String>,
    grants: Mutex<HashMap<String, Grant>>,
    pub tamper: Mutex<Tamper>,
}

#[derive(Clone)]
pub struct MockIdp(pub Arc<Inner>);

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

impl MockIdp {
    pub async fn start() -> Self {
        let kp = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
        let raw = kp.public_key_raw();
        let jwks = json!({ "keys": [{ "kty": "EC", "crv": "P-256", "kid": "k1", "alg": "ES256", "use": "sig",
            "x": B64.encode(&raw[1..33]), "y": B64.encode(&raw[33..65]) }] });
        let inner = Arc::new(Inner {
            pem: kp.serialize_pem(),
            other_pem: KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
                .unwrap()
                .serialize_pem(),
            jwks,
            base: Mutex::new(String::new()),
            grants: Mutex::new(HashMap::new()),
            tamper: Mutex::new(Tamper::None),
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        *inner.base.lock().unwrap() = format!("http://{}", listener.local_addr().unwrap());
        let app = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route(
                "/jwks",
                get(|State(i): State<Arc<Inner>>| async move { Json(i.jwks.clone()) }),
            )
            .route("/token", post(token))
            .with_state(inner.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        MockIdp(inner)
    }

    pub fn base(&self) -> String {
        self.0.base.lock().unwrap().clone()
    }

    pub fn set_tamper(&self, t: Tamper) {
        *self.0.tamper.lock().unwrap() = t;
    }

    /// The provider side of a sign-in: checks the authorization request the app redirected to and
    /// returns the callback path and query the browser would follow with `claims` as the user.
    pub fn authorize(&self, location: &str, claims: Value) -> String {
        let url = Url::parse(location).expect("authorization URL");
        assert_eq!(url.path(), "/authorize", "{location}");
        let q: HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(q["response_type"], "code");
        assert_eq!(q["client_id"], CLIENT_ID);
        assert_eq!(q["redirect_uri"], REDIRECT);
        assert_eq!(q["code_challenge_method"], "S256");
        assert!(q["scope"].split(' ').any(|s| s == "openid"));
        assert!(q["state"].len() >= 32 && q["nonce"].len() >= 32);
        let code = format!("code-{}", self.0.grants.lock().unwrap().len() + 1);
        self.0.grants.lock().unwrap().insert(
            code.clone(),
            Grant {
                nonce: q["nonce"].clone(),
                challenge: q["code_challenge"].clone(),
                claims,
            },
        );
        format!("/auth/oidc/callback?code={code}&state={}", q["state"])
    }

    /// Settings with SSO pointed at this provider.
    pub fn settings(&self, tweak: impl FnOnce(&mut OidcConfig)) -> WebSettings {
        let mut oidc = OidcConfig {
            issuer: self.base(),
            client_id: CLIENT_ID.into(),
            client_secret_env: Some("RUST_SQL_TEST_OIDC_SECRET".into()),
            redirect_url: REDIRECT.into(),
            ..Default::default()
        };
        tweak(&mut oidc);
        std::env::set_var("RUST_SQL_TEST_OIDC_SECRET", CLIENT_SECRET);
        let cfg = WebConfig {
            oidc: Some(oidc),
            ..Default::default()
        };
        let cli = WebLaunchOptions {
            port: Some(8080),
            bind: None,
            insecure_http: true,
        };
        WebSettings::resolve(&cfg, &cli).expect("settings")
    }

    pub async fn app(&self, tweak: impl FnOnce(&mut OidcConfig)) -> TestApp {
        TestApp::with_settings(self.settings(tweak))
    }
}

async fn discovery(State(i): State<Arc<Inner>>) -> Json<Value> {
    let b = i.base.lock().unwrap().clone();
    Json(
        json!({ "issuer": b, "authorization_endpoint": format!("{b}/authorize"),
        "token_endpoint": format!("{b}/token"), "jwks_uri": format!("{b}/jwks"),
        "token_endpoint_auth_methods_supported": ["client_secret_basic"] }),
    )
}

async fn token(
    State(i): State<Arc<Inner>>,
    headers: HeaderMap,
    Form(f): Form<HashMap<String, String>>,
) -> (StatusCode, Json<Value>) {
    let bad = |why: &str| (StatusCode::BAD_REQUEST, Json(json!({ "error": why })));
    let expect = format!(
        "Basic {}",
        STANDARD.encode(format!("{CLIENT_ID}:{CLIENT_SECRET}"))
    );
    if headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        != Some(expect.as_str())
    {
        return bad("invalid_client");
    }
    if f.get("redirect_uri").map(String::as_str) != Some(REDIRECT)
        || f.get("grant_type").map(String::as_str) != Some("authorization_code")
    {
        return bad("invalid_request");
    }
    // Codes are single use.
    let Some(grant) = f
        .get("code")
        .and_then(|c| i.grants.lock().unwrap().remove(c))
    else {
        return bad("invalid_grant");
    };
    let verifier = f.get("code_verifier").cloned().unwrap_or_default();
    if B64.encode(Sha256::digest(verifier.as_bytes())) != grant.challenge {
        return bad("invalid_grant");
    }
    let tamper = *i.tamper.lock().unwrap();
    let base = i.base.lock().unwrap().clone();
    let mut claims = json!({ "iss": base, "aud": CLIENT_ID, "exp": now() + 300, "iat": now(), "nonce": grant.nonce });
    for (k, v) in grant.claims.as_object().unwrap() {
        claims[k] = v.clone();
    }
    match tamper {
        Tamper::WrongAudience => claims["aud"] = json!("another-client"),
        Tamper::WrongNonce => claims["nonce"] = json!("not-the-nonce"),
        Tamper::WrongIssuer => claims["iss"] = json!("https://evil.example.com"),
        Tamper::Expired => claims["exp"] = json!(now() - 3600),
        Tamper::None | Tamper::WrongKey => {}
    }
    let pem = if tamper == Tamper::WrongKey {
        &i.other_pem
    } else {
        &i.pem
    };
    let mut h = Header::new(Algorithm::ES256);
    h.kid = Some("k1".into());
    let id_token = encode(
        &h,
        &claims,
        &EncodingKey::from_ec_pem(pem.as_bytes()).unwrap(),
    )
    .unwrap();
    (
        StatusCode::OK,
        Json(json!({ "id_token": id_token, "access_token": "unused", "token_type": "Bearer" })),
    )
}

pub fn http_get(path: &str, cookie: Option<&str>) -> Request<Body> {
    let mut b = Request::get(path).header(header::HOST, HOST);
    if let Some(c) = cookie {
        b = b.header(header::COOKIE, c);
    }
    b.body(Body::empty()).unwrap()
}

pub fn location(r: &Resp) -> String {
    r.headers[header::LOCATION].to_str().unwrap().to_string()
}

pub fn cookie_pair(r: &Resp, name: &str) -> Option<String> {
    r.headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|c| c.starts_with(&format!("{name}=")) && !c.starts_with(&format!("{name}=;")))
        .map(|c| c.split(';').next().unwrap().to_string())
}

/// Walks one sign-in through the app and the mock provider, returning the callback response.
pub async fn sign_in(t: &TestApp, idp: &MockIdp, claims: Value) -> Resp {
    let router = t.router();
    let start = send(&router, http_get("/auth/oidc/login", None)).await;
    assert_eq!(start.status, StatusCode::SEE_OTHER, "{}", start.body);
    let state_cookie = cookie_pair(&start, "rust_sql_oidc").expect("state cookie");
    let callback = idp.authorize(&location(&start), claims);
    send(&router, http_get(&callback, Some(&state_cookie))).await
}

pub fn failed_with(r: &Resp, code: &str) {
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(location(r), format!("/?sso_error={code}"));
    assert!(
        cookie_pair(r, "rust_sql_session").is_none(),
        "no session may be issued"
    );
}
