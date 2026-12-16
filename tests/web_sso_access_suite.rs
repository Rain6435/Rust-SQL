//! Single sign-on access rules: groups, email domains, admin rights, password policy.

mod support;

use axum::http::StatusCode;
use rust_sql::web::WebIpcState;
use serde_json::json;
use support::oidc::{cookie_pair, failed_with, http_get, sign_in, MockIdp};
use support::{login, send, TestApp, PASSWORD};

#[tokio::test]
async fn group_and_domain_rules_gate_sign_in_and_decide_admin_rights() {
    let _g = support::lock().await;
    let idp = MockIdp::start().await;
    let t = idp
        .app(|c| {
            c.allowed_groups = Some(vec!["staff".into()]);
            c.admin_groups = Some(vec!["db-admins".into()]);
            c.allowed_email_domains = Some(vec!["corp.com".into()]);
        })
        .await;
    failed_with(
        &sign_in(
            &t,
            &idp,
            json!({ "sub": "a", "email": "a@corp.com", "groups": ["other"] }),
        )
        .await,
        "group",
    );
    failed_with(
        &sign_in(
            &t,
            &idp,
            json!({ "sub": "b", "email": "b@evil.io", "groups": ["staff"] }),
        )
        .await,
        "domain",
    );
    let local_admin = t.user("keeper", true);

    let r = sign_in(&t, &idp, json!({ "sub": "c", "preferred_username": "carol", "email": "c@corp.com", "groups": ["staff", "db-admins"] })).await;
    let me = send(
        &t.router(),
        http_get(
            "/api/session",
            cookie_pair(&r, "rust_sql_session").as_deref(),
        ),
    )
    .await;
    assert_eq!(me.body["data"]["isAdmin"], true);
    // Losing the group removes admin rights at the next sign-in.
    let r = sign_in(
        &t,
        &idp,
        json!({ "sub": "c", "email": "c@corp.com", "groups": ["staff"] }),
    )
    .await;
    let me = send(
        &t.router(),
        http_get(
            "/api/session",
            cookie_pair(&r, "rust_sql_session").as_deref(),
        ),
    )
    .await;
    assert_eq!(me.body["data"]["isAdmin"], false);
    assert!(
        t.app
            .db
            .user_by_id(local_admin.id)
            .unwrap()
            .unwrap()
            .is_admin
    );
}

#[tokio::test]
async fn password_sign_in_follows_the_configured_policy() {
    let _g = support::lock().await;
    let idp = MockIdp::start().await;
    for (policy, admin_ok, user_ok) in [
        ("enabled", true, true),
        ("admins", true, false),
        ("disabled", false, false),
    ] {
        let t = idp.app(|c| c.password_login = Some(policy.into())).await;
        t.user("root", true);
        t.user("bob", false);
        let router = t.router();
        assert_eq!(
            login(&router, "root", PASSWORD).await.status == StatusCode::OK,
            admin_ok,
            "{policy} admin"
        );
        assert_eq!(
            login(&router, "bob", PASSWORD).await.status == StatusCode::OK,
            user_ok,
            "{policy} user"
        );
        let cfg = send(&router, http_get("/api/auth-config", None)).await;
        assert_eq!(cfg.body["passwordLogin"], policy);
        assert_eq!(cfg.body["sso"]["enabled"], true);
        assert_eq!(cfg.body["sso"]["loginUrl"], "/auth/oidc/login");
    }
}

#[tokio::test]
async fn without_configuration_there_is_no_sso() {
    let _g = support::lock().await;
    let t = TestApp::new();
    let router = t.router();
    assert_eq!(
        send(&router, http_get("/auth/oidc/login", None))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(
            &router,
            http_get("/auth/oidc/callback?code=x&state=y", None)
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    let cfg = send(&router, http_get("/api/auth-config", None)).await;
    assert_eq!(
        (
            cfg.body["sso"]["enabled"].clone(),
            cfg.body["passwordLogin"].clone()
        ),
        (json!(false), json!("enabled"))
    );
}

#[tokio::test]
async fn admins_cannot_set_a_password_on_an_sso_account() {
    let _g = support::lock().await;
    let idp = MockIdp::start().await;
    let t = idp.app(|_| {}).await;
    let admin = t.user("root", true);
    sign_in(&t, &idp, json!({ "sub": "s", "preferred_username": "sam" })).await;
    let sam = t
        .app
        .db
        .list_users()
        .unwrap()
        .into_iter()
        .find(|u| u.username == "sam")
        .unwrap();
    let s = WebIpcState::new(4);
    let r = t
        .ipc_as(
            &admin,
            &s,
            rust_sql::common::event::USERS_SET_PASSWORD,
            vec![json!(sam.id), json!("a long enough password")],
        )
        .await;
    assert!(
        r["error"].as_str().unwrap().contains("single sign-on"),
        "{r}"
    );
}
