//! Single sign-on routes: `/api/auth-config`, `/auth/oidc/login`, and `/auth/oidc/callback`.
//!
//! Login sets a short-lived cookie holding the `state`, and the callback accepts only a request
//! that carries the same value, which ties the sign-in to the browser that started it. Failures
//! redirect to `/?sso_error=<code>` with a fixed code, never provider-supplied text. The
//! provider's account is matched by subject, so it can never take over a local account.

use crate::core::appdb::sso::OIDC_PROVIDER;
use crate::core::appdb::{AuditActor, AuditEvent, AuditKind};
use crate::web::auth::{session_cookie, source_ip};
use crate::web::oidc_identity::map_identity;
use crate::web::oidc_settings::PasswordLogin;
use crate::web::WebApp;
use axum::extract::{ConnectInfo, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Json, Redirect, Response};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use serde_json::json;
use std::net::SocketAddr;
use std::sync::Arc;

const STATE_COOKIE: &str = "rust_sql_oidc";

/// The SSO routes, to be merged into the main router.
pub fn routes() -> Router<Arc<WebApp>> {
    Router::new()
        .route("/api/auth-config", get(auth_config))
        .route("/auth/oidc/login", get(login))
        .route("/auth/oidc/callback", get(callback))
}

fn state_cookie(value: &str, max_age: u64) -> HeaderValue {
    HeaderValue::from_str(&format!(
        "{STATE_COOKIE}={value}; HttpOnly; Secure; SameSite=Lax; Path=/auth/oidc; Max-Age={max_age}"
    ))
    .unwrap_or_else(|_| HeaderValue::from_static(""))
}

fn failure(code: &str) -> Response {
    let mut resp = Redirect::to(&format!("/?sso_error={code}")).into_response();
    resp.headers_mut()
        .append(header::SET_COOKIE, state_cookie("", 0));
    resp
}

/// What the login page needs to know before anyone is signed in.
async fn auth_config(State(app): State<Arc<WebApp>>) -> Json<serde_json::Value> {
    let (sso, password) = match app.oidc.as_ref().map(|c| &c.settings) {
        Some(s) => (
            json!({ "enabled": true, "label": s.button_label, "loginUrl": "/auth/oidc/login" }),
            match s.password_login {
                PasswordLogin::Enabled => "enabled",
                PasswordLogin::AdminsOnly => "admins",
                PasswordLogin::Disabled => "disabled",
            },
        ),
        None => (json!({ "enabled": false }), "enabled"),
    };
    Json(json!({ "sso": sso, "passwordLogin": password }))
}

async fn login(State(app): State<Arc<WebApp>>) -> Response {
    let Some(client) = app.oidc.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match client.begin().await {
        Ok((url, state)) => {
            let mut resp = Redirect::to(&url).into_response();
            resp.headers_mut()
                .append(header::SET_COOKIE, state_cookie(&state, 600));
            resp
        }
        Err(e) => {
            log::warn!("SSO sign-in could not start: {e}");
            failure("idp")
        }
    }
}

#[derive(Deserialize)]
struct CallbackParams {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

fn cookie_state(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|p| p.trim().split_once('='))
        .find(|(n, _)| *n == STATE_COOKIE)
        .map(|(_, v)| v.to_string())
        .filter(|v| !v.is_empty())
}

async fn callback(
    State(app): State<Arc<WebApp>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<CallbackParams>,
) -> Response {
    let Some(client) = app.oidc.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let ip = source_ip(&addr);
    let anonymous = AuditActor {
        user_id: None,
        username: None,
        source_ip: Some(ip.clone()),
    };
    let refuse = |code: &str, detail: String| {
        app.audit(
            AuditEvent::new(AuditKind::LoginFailed, &anonymous)
                .outcome("failure")
                .detail(format!("sso: {detail}")),
        );
        failure(code)
    };
    if let Some(e) = q.error {
        return refuse(
            "denied",
            format!(
                "provider returned {}",
                e.chars().take(40).collect::<String>()
            ),
        );
    }
    let (Some(code), Some(state)) = (q.code, q.state) else {
        return refuse("state", "callback without code or state".into());
    };
    if cookie_state(&headers).as_deref() != Some(state.as_str()) {
        return refuse("state", "state does not match this browser".into());
    }
    let claims = match client.finish(&code, &state).await {
        Ok(c) => c,
        Err(e) => return refuse(e.code(), e.detail()),
    };
    let identity = match map_identity(&client.settings, &claims) {
        Ok(i) => i,
        Err(code) => return refuse(code, format!("identity refused ({code})")),
    };

    let db = app.db.clone();
    let user = match db.find_sso_user(OIDC_PROVIDER, &identity.subject) {
        Ok(Some(u)) => u,
        Ok(None) => match db.create_sso_user(
            OIDC_PROVIDER,
            &identity.subject,
            &identity.username,
            identity.admin.unwrap_or(false),
        ) {
            Ok(u) => u,
            Err(e) => return refuse("account", e.to_string()),
        },
        Err(e) => return refuse("account", e.to_string()),
    };
    // Group membership decides admin rights on every sign-in; the last admin is never demoted.
    let user = match identity.admin {
        Some(admin) if admin != user.is_admin && db.set_admin(user.id, admin).is_ok() => {
            db.user_by_id(user.id).ok().flatten().unwrap_or(user)
        }
        _ => user,
    };

    let ttl = app.settings.session_ttl;
    let session = match db.create_session(user.id, ttl) {
        Ok(s) => s,
        Err(e) => return refuse("account", e.to_string()),
    };
    let actor = AuditActor {
        user_id: Some(user.id),
        username: Some(user.username.clone()),
        source_ip: Some(ip),
    };
    app.audit(AuditEvent::new(AuditKind::Login, &actor).detail("single sign-on"));
    let mut resp = Redirect::to("/").into_response();
    resp.headers_mut().append(
        header::SET_COOKIE,
        session_cookie(&session.token, ttl.as_secs()),
    );
    resp.headers_mut()
        .append(header::SET_COOKIE, state_cookie("", 0));
    resp
}
