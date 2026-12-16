//! ID token verification for OpenID Connect sign-in.
//!
//! Only asymmetric algorithms (RS256, PS256, ES256) are accepted, so a token cannot be passed
//! off as HMAC-signed with a public key, and `none` is never valid. Signature, issuer, audience,
//! expiry, not-before, and the login's nonce are all checked; a token with several audiences
//! must name this client as its authorized party.

use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
use serde_json::{Map, Value};

/// Why a token was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum JwtError {
    /// No key in the set matches the token's `kid`; refreshing the key set may help.
    UnknownKey,
    /// Anything else: bad signature, wrong issuer or audience, expired, wrong nonce, malformed.
    Invalid(String),
}

const ALGORITHMS: [Algorithm; 3] = [Algorithm::RS256, Algorithm::PS256, Algorithm::ES256];
/// Clock skew tolerated between this server and the identity provider.
const LEEWAY_SECS: u64 = 60;

/// Verifies `token` and returns its claims.
pub fn verify_id_token(
    token: &str,
    keys: &JwkSet,
    issuer: &str,
    client_id: &str,
    nonce: &str,
) -> Result<Map<String, Value>, JwtError> {
    let header = decode_header(token).map_err(|e| JwtError::Invalid(e.to_string()))?;
    if !ALGORITHMS.contains(&header.alg) {
        return Err(JwtError::Invalid(format!(
            "unsupported signing algorithm {:?}",
            header.alg
        )));
    }
    let jwk = match header.kid.as_deref() {
        Some(kid) => keys.find(kid),
        None if keys.keys.len() == 1 => keys.keys.first(),
        None => None,
    }
    .ok_or(JwtError::UnknownKey)?;
    let key = DecodingKey::from_jwk(jwk).map_err(|e| JwtError::Invalid(e.to_string()))?;

    let mut validation = Validation::new(header.alg);
    validation.algorithms = vec![header.alg];
    validation.set_issuer(&[issuer]);
    validation.set_audience(&[client_id]);
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    validation.validate_nbf = true;
    validation.leeway = LEEWAY_SECS;
    let claims = decode::<Map<String, Value>>(token, &key, &validation)
        .map_err(|e| JwtError::Invalid(e.to_string()))?
        .claims;

    if claims.get("nonce").and_then(Value::as_str) != Some(nonce) {
        return Err(JwtError::Invalid("nonce does not match this login".into()));
    }
    let many_audiences = claims
        .get("aud")
        .and_then(Value::as_array)
        .is_some_and(|a| a.len() > 1);
    if many_audiences && claims.get("azp").and_then(Value::as_str) != Some(client_id) {
        return Err(JwtError::Invalid(
            "authorized party is not this client".into(),
        ));
    }
    if claims
        .get("sub")
        .and_then(Value::as_str)
        .is_none_or(str::is_empty)
    {
        return Err(JwtError::Invalid("token has no subject".into()));
    }
    Ok(claims)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
    use base64::Engine;
    use jsonwebtoken::{encode, EncodingKey, Header};
    use rcgen::{KeyPair, PKCS_ECDSA_P256_SHA256};
    use serde_json::json;

    const ISS: &str = "https://idp.example.com";
    const CLIENT: &str = "rust-sql";

    struct Idp {
        pem: String,
        jwks: JwkSet,
    }

    fn idp(kid: &str) -> Idp {
        let kp = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
        let raw = kp.public_key_raw();
        let jwk = json!({ "kty": "EC", "crv": "P-256", "kid": kid, "alg": "ES256", "use": "sig",
            "x": B64.encode(&raw[1..33]), "y": B64.encode(&raw[33..65]) });
        Idp {
            pem: kp.serialize_pem(),
            jwks: serde_json::from_value(json!({ "keys": [jwk] })).unwrap(),
        }
    }

    fn now() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    fn token(idp: &Idp, kid: Option<&str>, claims: Value) -> String {
        let mut h = Header::new(Algorithm::ES256);
        h.kid = kid.map(str::to_string);
        encode(
            &h,
            &claims,
            &EncodingKey::from_ec_pem(idp.pem.as_bytes()).unwrap(),
        )
        .unwrap()
    }

    fn good() -> Value {
        json!({ "iss": ISS, "aud": CLIENT, "sub": "u1", "exp": now() + 300, "nonce": "n1", "email": "a@b.c" })
    }

    fn check(idp: &Idp, t: &str) -> Result<Map<String, Value>, JwtError> {
        verify_id_token(t, &idp.jwks, ISS, CLIENT, "n1")
    }

    #[test]
    fn accepts_a_valid_token() {
        let i = idp("k1");
        let claims = check(&i, &token(&i, Some("k1"), good())).unwrap();
        assert_eq!(claims["email"], "a@b.c");
        // A key set with one key also serves tokens that carry no kid.
        assert!(check(&i, &token(&i, None, good())).is_ok());
    }

    #[test]
    fn refuses_wrong_issuer_audience_nonce_expiry_and_signer() {
        let i = idp("k1");
        let with = |k: &str, v: Value| {
            let mut c = good();
            c[k] = v;
            check(&i, &token(&i, Some("k1"), c))
        };
        assert!(with("iss", json!("https://evil.example.com")).is_err());
        assert!(with("aud", json!("someone-else")).is_err());
        assert!(with("nonce", json!("replayed")).is_err());
        assert!(with("exp", json!(now() - 3600)).is_err());
        assert!(with("nbf", json!(now() + 3600)).is_err());
        assert!(with("sub", json!("")).is_err());
        // A token signed by a different key is refused even with the right kid.
        let other = idp("k1");
        assert!(matches!(
            check(&i, &token(&other, Some("k1"), good())),
            Err(JwtError::Invalid(_))
        ));
        // Missing nonce and missing claims.
        let mut c = good();
        c.as_object_mut().unwrap().remove("nonce");
        assert!(check(&i, &token(&i, Some("k1"), c)).is_err());
    }

    #[test]
    fn several_audiences_need_this_client_as_authorized_party() {
        let i = idp("k1");
        let mut c = good();
        c["aud"] = json!([CLIENT, "other"]);
        assert!(check(&i, &token(&i, Some("k1"), c.clone())).is_err());
        c["azp"] = json!(CLIENT);
        assert!(check(&i, &token(&i, Some("k1"), c)).is_ok());
    }

    #[test]
    fn unknown_kid_is_reported_so_keys_can_be_refreshed() {
        let i = idp("k1");
        assert_eq!(
            check(&i, &token(&i, Some("rotated"), good())).unwrap_err(),
            JwtError::UnknownKey
        );
    }

    #[test]
    fn hmac_and_unsigned_tokens_are_never_accepted() {
        let i = idp("k1");
        // HS256 signed with the (public) JWK coordinates as the secret: the classic confusion attack.
        let hs = encode(
            &Header::new(Algorithm::HS256),
            &good(),
            &EncodingKey::from_secret(b"public-material"),
        )
        .unwrap();
        assert!(matches!(check(&i, &hs), Err(JwtError::Invalid(m)) if m.contains("unsupported")));
        let none = format!(
            "{}.{}.",
            B64.encode(br#"{"alg":"none","typ":"JWT"}"#),
            B64.encode(good().to_string())
        );
        assert!(check(&i, &none).is_err());
        assert!(check(&i, "garbage").is_err());
    }
}
