//! Single sign-on (OpenID Connect): sign-in, account matching, replay protection, bad tokens.

mod support;

use axum::http::{header, StatusCode};
use serde_json::json;
use support::oidc::{cookie_pair, failed_with, http_get, location, sign_in, MockIdp, Tamper};
use support::{login, send, PASSWORD};

#[tokio::test]
async fn sign_in_creates_an_account_and_a_working_session() {
    let _g = support::lock().await;
    let idp = MockIdp::start().await;
    let t = idp.app(|_| {}).await;
    let claims =
        json!({ "sub": "subject-1", "preferred_username": "jane", "email": "jane@corp.com" });
    let r = sign_in(&t, &idp, claims.clone()).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(location(&r), "/");
    let session = cookie_pair(&r, "rust_sql_session").expect("session cookie");
    assert!(r.headers[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .contains("HttpOnly"));
    let me = send(&t.router(), http_get("/api/session", Some(&session))).await;
    assert_eq!(me.body["data"]["username"], "jane", "{}", me.body);
    assert_eq!(me.body["data"]["isAdmin"], false);

    // The same subject returns to the same account, even with a different name claim.
    let again = sign_in(
        &t,
        &idp,
        json!({ "sub": "subject-1", "preferred_username": "renamed" }),
    )
    .await;
    assert!(cookie_pair(&again, "rust_sql_session").is_some());
    let users = t.app.db.list_users().unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(
        (users[0].username.as_str(), users[0].auth_provider.as_str()),
        ("jane", "oidc")
    );
    let audit = t.app.db.list_audit(10).unwrap();
    assert!(audit
        .iter()
        .any(|a| a.event_type == "login" && a.detail.as_deref() == Some("single sign-on")));
}

#[tokio::test]
async fn a_provider_cannot_take_over_a_local_account_by_name() {
    let _g = support::lock().await;
    let idp = MockIdp::start().await;
    let t = idp.app(|_| {}).await;
    let local = t.user("alice", true);
    let r = sign_in(
        &t,
        &idp,
        json!({ "sub": "attacker", "preferred_username": "alice" }),
    )
    .await;
    let session = cookie_pair(&r, "rust_sql_session").expect("signed in as a new account");
    let me = send(&t.router(), http_get("/api/session", Some(&session))).await;
    assert_eq!(me.body["data"]["username"], "alice-2");
    assert_eq!(
        me.body["data"]["isAdmin"], false,
        "the local admin's rights must not carry over"
    );
    assert!(t.app.db.user_by_id(local.id).unwrap().unwrap().is_admin);
    // SSO accounts have no password, so the name cannot be used with one.
    assert_eq!(
        login(&t.router(), "alice-2", PASSWORD).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        login(&t.router(), "alice-2", "!").await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn state_is_bound_to_the_browser_and_cannot_be_replayed() {
    let _g = support::lock().await;
    let idp = MockIdp::start().await;
    let t = idp.app(|_| {}).await;
    let router = t.router();
    let start = send(&router, http_get("/auth/oidc/login", None)).await;
    let cookie = cookie_pair(&start, "rust_sql_oidc").unwrap();
    let callback = idp.authorize(&location(&start), json!({ "sub": "s1" }));
    // Another browser (no cookie, or somebody else's) is refused.
    failed_with(&send(&router, http_get(&callback, None)).await, "state");
    failed_with(
        &send(&router, http_get(&callback, Some("rust_sql_oidc=forged"))).await,
        "state",
    );
    // The real browser still works once, then the state is spent.
    assert!(cookie_pair(
        &send(&router, http_get(&callback, Some(&cookie))).await,
        "rust_sql_session"
    )
    .is_some());
    failed_with(
        &send(&router, http_get(&callback, Some(&cookie))).await,
        "state",
    );
    // Missing parameters and provider errors.
    failed_with(
        &send(&router, http_get("/auth/oidc/callback", Some(&cookie))).await,
        "state",
    );
    failed_with(
        &send(
            &router,
            http_get("/auth/oidc/callback?error=access_denied", None),
        )
        .await,
        "denied",
    );
    let failures = t
        .app
        .db
        .list_audit(50)
        .unwrap()
        .into_iter()
        .filter(|a| a.event_type == "login_failed")
        .count();
    assert_eq!(failures, 5);
}

#[tokio::test]
async fn every_kind_of_bad_id_token_is_refused() {
    let _g = support::lock().await;
    let idp = MockIdp::start().await;
    let t = idp.app(|_| {}).await;
    for tamper in [
        Tamper::WrongAudience,
        Tamper::WrongNonce,
        Tamper::WrongIssuer,
        Tamper::Expired,
        Tamper::WrongKey,
    ] {
        idp.set_tamper(tamper);
        failed_with(&sign_in(&t, &idp, json!({ "sub": "s1" })).await, "token");
    }
    idp.set_tamper(Tamper::None);
    assert!(cookie_pair(
        &sign_in(&t, &idp, json!({ "sub": "s1" })).await,
        "rust_sql_session"
    )
    .is_some());
    assert_eq!(
        t.app.db.list_users().unwrap().len(),
        1,
        "failed attempts create no accounts"
    );
}
