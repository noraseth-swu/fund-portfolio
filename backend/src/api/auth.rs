use axum::{
    extract::FromRequestParts,
    http::{StatusCode, request::Parts},
};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: String,
}

#[derive(Debug, Deserialize, serde::Serialize)]
struct JwtPayload {
    sub: Option<String>,
    exp: Option<u64>,
    iss: Option<String>,
    azp: Option<String>,
}

struct CachedJwks {
    keys: HashMap<String, DecodingKey>,
    fetched_at: Instant,
}

static JWKS_CACHE: OnceLock<RwLock<Option<CachedJwks>>> = OnceLock::new();
static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn jwks_cache() -> &'static RwLock<Option<CachedJwks>> {
    JWKS_CACHE.get_or_init(|| RwLock::new(None))
}

fn http_client() -> &'static reqwest::Client {
    HTTP_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

pub fn allow_insecure_dev_auth() -> bool {
    matches!(
        std::env::var("ALLOW_INSECURE_DEV_AUTH")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "true" | "1" | "yes"
    )
}

fn resolve_jwks_url() -> Option<String> {
    if let Ok(url) = std::env::var("CLERK_JWKS_URL") {
        let trimmed = url.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Ok(iss) = std::env::var("CLERK_ISSUER") {
        let trimmed = iss.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return Some(format!("{}/.well-known/jwks.json", trimmed));
        }
    }
    None
}

async fn fetch_jwks_keys(jwks_url: &str) -> Result<HashMap<String, DecodingKey>, String> {
    let resp = http_client()
        .get(jwks_url)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch JWKS: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("JWKS endpoint returned status {}", resp.status()));
    }
    let jwk_set: JwkSet = resp
        .json()
        .await
        .map_err(|e| format!("Invalid JWKS payload: {}", e))?;

    let mut keys = HashMap::new();
    for jwk in jwk_set.keys {
        if let Some(kid) = jwk.common.key_id.clone()
            && let Ok(dk) = DecodingKey::from_jwk(&jwk)
        {
            keys.insert(kid, dk);
        }
    }
    Ok(keys)
}

async fn get_decoding_key(jwks_url: &str, kid: &str) -> Result<DecodingKey, (StatusCode, String)> {
    const TTL: Duration = Duration::from_secs(3600);
    {
        let guard = jwks_cache().read().await;
        if let Some(cached) = guard.as_ref()
            && cached.fetched_at.elapsed() < TTL
            && let Some(key) = cached.keys.get(kid)
        {
            return Ok(key.clone());
        }
    }

    // Refresh cache on miss or expiry
    let fresh_keys = fetch_jwks_keys(jwks_url)
        .await
        .map_err(|e| (StatusCode::UNAUTHORIZED, e))?;
    let found = fresh_keys.get(kid).cloned();
    {
        let mut guard = jwks_cache().write().await;
        *guard = Some(CachedJwks {
            keys: fresh_keys,
            fetched_at: Instant::now(),
        });
    }
    found.ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            "Unknown JWT key id (kid)".to_string(),
        )
    })
}

fn verify_jwt_with_key(
    token: &str,
    decoding_key: &DecodingKey,
    expected_issuer: Option<&str>,
    authorized_parties: Option<&[String]>,
) -> Result<AuthUser, (StatusCode, String)> {
    let mut validation = Validation::new(Algorithm::RS256);
    validation.validate_exp = true;
    validation.leeway = 60;
    if let Some(iss) = expected_issuer
        && !iss.trim().is_empty()
    {
        validation.set_issuer(&[iss.trim()]);
    }

    let token_data = decode::<JwtPayload>(token, decoding_key, &validation)
        .map_err(|e| (StatusCode::UNAUTHORIZED, format!("Invalid JWT: {}", e)))?;

    if let Some(azps) = authorized_parties
        && !azps.is_empty()
    {
        let ok = token_data
            .claims
            .azp
            .as_deref()
            .is_some_and(|azp| azps.iter().any(|allowed| allowed == azp));
        if !ok {
            return Err((
                StatusCode::UNAUTHORIZED,
                "JWT authorized party (azp) not permitted".to_string(),
            ));
        }
    }

    let sub = token_data
        .claims
        .sub
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| (StatusCode::UNAUTHORIZED, "JWT missing sub claim".to_string()))?;

    Ok(AuthUser { user_id: sub })
}

async fn authenticate_parts(parts: &Parts) -> Result<AuthUser, (StatusCode, String)> {
    let dev_auth = allow_insecure_dev_auth();

    // Only allow X-User-Id header when explicit dev auth flag is enabled
    if dev_auth
        && let Some(user_id_hdr) = parts.headers.get("x-user-id")
        && let Ok(uid) = user_id_hdr.to_str()
        && !uid.trim().is_empty()
    {
        return Ok(AuthUser {
            user_id: uid.trim().to_string(),
        });
    }

    if let Some(auth_header) = parts.headers.get("authorization")
        && let Ok(auth_str) = auth_header.to_str()
        && let Some(token) = auth_str.strip_prefix("Bearer ")
    {
        let token = token.trim();
        if let Some(jwks_url) = resolve_jwks_url() {
            let header = decode_header(token)
                .map_err(|e| (StatusCode::UNAUTHORIZED, format!("Malformed JWT header: {}", e)))?;
            let kid = header.kid.ok_or_else(|| {
                (
                    StatusCode::UNAUTHORIZED,
                    "JWT header missing kid".to_string(),
                )
            })?;
            let decoding_key = get_decoding_key(&jwks_url, &kid).await?;
            let issuer = std::env::var("CLERK_ISSUER").ok();
            let azp_list: Option<Vec<String>> = std::env::var("CLERK_AUTHORIZED_PARTIES")
                .ok()
                .map(|raw| {
                    raw.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                });
            return verify_jwt_with_key(
                token,
                &decoding_key,
                issuer.as_deref(),
                azp_list.as_deref(),
            );
        } else if dev_auth {
            // In explicit dev mode without JWKS configured, fall back to base64 payload sub only
            let segments: Vec<&str> = token.split('.').collect();
            if segments.len() >= 2 {
                use base64::prelude::*;
                let decoded = BASE64_URL_SAFE_NO_PAD
                    .decode(segments[1])
                    .or_else(|_| BASE64_STANDARD.decode(segments[1]));
                if let Ok(bytes) = decoded
                    && let Ok(payload) = serde_json::from_slice::<JwtPayload>(&bytes)
                    && let Some(sub) = payload.sub.filter(|s| !s.trim().is_empty())
                {
                    return Ok(AuthUser { user_id: sub });
                }
            }
        } else {
            return Err((
                StatusCode::UNAUTHORIZED,
                "Server JWT verification is not configured (set CLERK_JWKS_URL or CLERK_ISSUER)"
                    .to_string(),
            ));
        }
    }

    if dev_auth {
        return Ok(AuthUser {
            user_id: "default_user".to_string(),
        });
    }

    Err((
        StatusCode::UNAUTHORIZED,
        "Missing or invalid authentication credentials".to_string(),
    ))
}

impl<S> FromRequestParts<S> for AuthUser
where
    S: Send + Sync,
{
    type Rejection = (StatusCode, String);

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        authenticate_parts(parts).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;
    use base64::Engine;
    use jsonwebtoken::{EncodingKey, Header, encode};

    #[tokio::test]
    async fn test_rejects_x_user_id_and_missing_auth_when_dev_mode_disabled() {
        // Ensure dev bypass is NOT enabled
        unsafe {
            std::env::remove_var("ALLOW_INSECURE_DEV_AUTH");
        }

        let req_x_user = Request::builder()
            .header("x-user-id", "victim_user")
            .body(())
            .unwrap();
        let (parts, _) = req_x_user.into_parts();
        let res = authenticate_parts(&parts).await;
        assert_eq!(res.unwrap_err().0, StatusCode::UNAUTHORIZED);

        let req_empty = Request::builder().body(()).unwrap();
        let (parts_empty, _) = req_empty.into_parts();
        let res_empty = authenticate_parts(&parts_empty).await;
        assert_eq!(res_empty.unwrap_err().0, StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn test_jwt_validation_rejects_expired_and_bad_signature() {
        // Use HS256-like mismatched/forged token with RS256 DecodingKey from test JWK
        // Construct a minimal RSA public JWK (2048-bit modulus not needed just for rejecting forged token)
        let n = base64::prelude::BASE64_URL_SAFE_NO_PAD.encode([0x11u8; 256]);
        let e = base64::prelude::BASE64_URL_SAFE_NO_PAD.encode([0x01, 0x00, 0x01]);
        let jwk: jsonwebtoken::jwk::Jwk = serde_json::from_value(serde_json::json!({
            "kty": "RSA",
            "kid": "test-kid",
            "use": "sig",
            "alg": "RS256",
            "n": n,
            "e": e
        }))
        .unwrap();
        let dk = DecodingKey::from_jwk(&jwk).unwrap();

        // Forged HS256 token pretending to be RS256 -> must fail signature verification
        let claims = JwtPayload {
            sub: Some("attacker".to_string()),
            exp: Some(9_999_999_999),
            iss: Some("https://clerk.example.com".to_string()),
            azp: None,
        };
        let forged = encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(b"wrong"),
        )
        .unwrap();
        let err = verify_jwt_with_key(&forged, &dk, Some("https://clerk.example.com"), None)
            .unwrap_err();
        assert_eq!(err.0, StatusCode::UNAUTHORIZED);

        // Expired token -> must fail
        let expired_claims = JwtPayload {
            sub: Some("user_123".to_string()),
            exp: Some(1_000_000),
            iss: None,
            azp: None,
        };
        let expired = encode(
            &Header::new(Algorithm::HS256),
            &expired_claims,
            &EncodingKey::from_secret(b"wrong"),
        )
        .unwrap();
        let err2 = verify_jwt_with_key(&expired, &dk, None, None).unwrap_err();
        assert_eq!(err2.0, StatusCode::UNAUTHORIZED);
    }
}
