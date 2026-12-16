//! Turns verified ID-token claims into a local identity, applying the provider's access rules.

use crate::core::appdb::sso::sanitize_username;
use crate::web::oidc_settings::OidcSettings;
use serde_json::{Map, Value};

/// Who signed in, as far as this server is concerned.
#[derive(Debug, PartialEq, Eq)]
pub struct Identity {
    /// Stable provider subject (`sub`).
    pub subject: String,
    /// Username to use if an account must be created.
    pub username: String,
    /// Whether the groups claim makes this user an administrator.
    /// `None` when no admin groups are configured, so the local flag stays authoritative.
    pub admin: Option<bool>,
}

fn groups(claims: &Map<String, Value>, claim: &str) -> Vec<String> {
    match claims.get(claim) {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        Some(Value::String(s)) => s
            .split([' ', ','])
            .filter(|g| !g.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// Applies the email-domain and group rules. Errors are short codes for the login page.
pub fn map_identity(
    s: &OidcSettings,
    claims: &Map<String, Value>,
) -> Result<Identity, &'static str> {
    let text = |k: &str| {
        claims
            .get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
    };
    let subject = text("sub").ok_or("token")?.to_string();

    if !s.allowed_email_domains.is_empty() {
        let email = text("email").ok_or("domain")?.to_ascii_lowercase();
        let unverified = claims.get("email_verified").and_then(Value::as_bool) == Some(false);
        let domain = email
            .rsplit_once('@')
            .map(|(_, d)| d.to_string())
            .unwrap_or_default();
        if unverified || !s.allowed_email_domains.contains(&domain) {
            return Err("domain");
        }
    }
    let member = groups(claims, &s.groups_claim);
    if !s.allowed_groups.is_empty() && !s.allowed_groups.iter().any(|g| member.contains(g)) {
        return Err("group");
    }
    let admin =
        (!s.admin_groups.is_empty()).then(|| s.admin_groups.iter().any(|g| member.contains(g)));
    let username = text(&s.username_claim)
        .or_else(|| text("email"))
        .unwrap_or(subject.as_str());
    Ok(Identity {
        username: sanitize_username(username),
        subject,
        admin,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::types::OidcConfig;
    use serde_json::json;

    fn settings(f: impl FnOnce(&mut OidcConfig)) -> OidcSettings {
        let mut c = OidcConfig {
            issuer: "https://idp.example.com".into(),
            client_id: "c".into(),
            redirect_url: "https://sql.example.com/auth/oidc/callback".into(),
            ..Default::default()
        };
        f(&mut c);
        OidcSettings::resolve(&c, |_| None).unwrap()
    }
    fn claims(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn username_falls_back_from_claim_to_email_to_subject() {
        let s = settings(|_| {});
        let who = |v: Value| map_identity(&s, &claims(v)).unwrap().username;
        assert_eq!(
            who(json!({ "sub": "1", "preferred_username": "jane", "email": "j@x.io" })),
            "jane"
        );
        assert_eq!(who(json!({ "sub": "1", "email": "j@x.io" })), "j@x.io");
        assert_eq!(who(json!({ "sub": "abc 1" })), "abc_1");
        assert!(map_identity(&s, &claims(json!({ "preferred_username": "x" }))).is_err());
    }

    #[test]
    fn email_domain_rule_needs_a_verified_matching_address() {
        let s = settings(|c| c.allowed_email_domains = Some(vec!["Corp.COM".into()]));
        let go = |v: Value| map_identity(&s, &claims(v));
        assert!(go(json!({ "sub": "1", "email": "a@corp.com" })).is_ok());
        assert_eq!(
            go(json!({ "sub": "1", "email": "a@corp.com.evil.io" })),
            Err("domain")
        );
        assert_eq!(
            go(json!({ "sub": "1", "email": "a@evil.io" })),
            Err("domain")
        );
        assert_eq!(go(json!({ "sub": "1" })), Err("domain"));
        assert_eq!(
            go(json!({ "sub": "1", "email": "a@corp.com", "email_verified": false })),
            Err("domain")
        );
    }

    #[test]
    fn group_rules_gate_sign_in_and_decide_admin() {
        let s = settings(|c| {
            c.allowed_groups = Some(vec!["staff".into()]);
            c.admin_groups = Some(vec!["db-admins".into()]);
        });
        let go = |v: Value| map_identity(&s, &claims(v));
        assert_eq!(go(json!({ "sub": "1" })), Err("group"));
        assert_eq!(go(json!({ "sub": "1", "groups": ["other"] })), Err("group"));
        assert_eq!(
            go(json!({ "sub": "1", "groups": ["staff"] }))
                .unwrap()
                .admin,
            Some(false)
        );
        assert_eq!(
            go(json!({ "sub": "1", "groups": ["staff", "db-admins"] }))
                .unwrap()
                .admin,
            Some(true)
        );
        // Some providers send a space-separated string.
        assert_eq!(
            go(json!({ "sub": "1", "groups": "staff db-admins" }))
                .unwrap()
                .admin,
            Some(true)
        );
        // Without configured admin groups the local flag stays in charge.
        assert_eq!(
            map_identity(&settings(|_| {}), &claims(json!({ "sub": "1" })))
                .unwrap()
                .admin,
            None
        );
    }
}
