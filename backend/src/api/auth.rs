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

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
struct JwtPayload {
    sub: Option<String>,
    exp: Option<u64>,
    nbf: Option<u64>,
    iss: Option<String>,
    azp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    aud: Option<String>,
}

struct CachedJwks {
    keys: HashMap<String, DecodingKey>,
    fetched_at: Option<Instant>,
    last_attempt_at: Instant,
}

static JWKS_CACHE: OnceLock<RwLock<Option<CachedJwks>>> = OnceLock::new();
static JWKS_REFRESH_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn jwks_cache() -> &'static RwLock<Option<CachedJwks>> {
    JWKS_CACHE.get_or_init(|| RwLock::new(None))
}

fn jwks_refresh_lock() -> &'static tokio::sync::Mutex<()> {
    JWKS_REFRESH_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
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

fn normalize_origin(s: &str) -> String {
    s.trim().trim_end_matches('/').to_string()
}

fn parse_authorized_parties() -> Vec<String> {
    std::env::var("CLERK_AUTHORIZED_PARTIES")
        .unwrap_or_default()
        .split(',')
        .map(normalize_origin)
        .filter(|s| !s.is_empty())
        .collect()
}

/// ตรวจค่า env ที่จำเป็นเมื่อเปิดใช้งาน JWKS ก่อนเริ่มรับ request (fail-fast ตอน startup)
pub fn validate_auth_startup_config() -> Result<(), String> {
    if resolve_jwks_url().is_none() {
        return Ok(());
    }
    if allow_insecure_dev_auth() {
        return Err(
            "ALLOW_INSECURE_DEV_AUTH must not be enabled when JWKS authentication is active"
                .to_string(),
        );
    }
    let issuer = normalize_origin(&std::env::var("CLERK_ISSUER").unwrap_or_default());
    if issuer.is_empty() {
        return Err("CLERK_ISSUER must be set when JWKS authentication is enabled".to_string());
    }
    if parse_authorized_parties().is_empty() {
        return Err(
            "CLERK_AUTHORIZED_PARTIES must be set when JWKS authentication is enabled".to_string(),
        );
    }
    Ok(())
}

/// ตรวจ iss และ azp จาก payload ก่อนเรียก JWKS เพื่อกรอง token ขยะโดยไม่ให้กระทบ cooldown ของผู้ใช้จริง
fn prefilter_unverified_jwt_claims(
    token: &str,
    expected_issuer: &str,
    authorized_parties: &[String],
) -> Result<(), (StatusCode, String)> {
    let expected_iss = normalize_origin(expected_issuer);
    if expected_iss.is_empty() || authorized_parties.is_empty() {
        return Err((
            StatusCode::UNAUTHORIZED,
            "Server JWT issuer or authorized parties not configured".to_string(),
        ));
    }

    let segments: Vec<&str> = token.split('.').collect();
    if segments.len() != 3 {
        return Err((StatusCode::UNAUTHORIZED, "Malformed JWT".to_string()));
    }

    use base64::prelude::*;
    let decoded = BASE64_URL_SAFE_NO_PAD
        .decode(segments[1])
        .map_err(|_| (StatusCode::UNAUTHORIZED, "Malformed JWT payload".to_string()))?;
    let claims: JwtPayload = serde_json::from_slice(&decoded)
        .map_err(|_| (StatusCode::UNAUTHORIZED, "Malformed JWT claims".to_string()))?;

    let iss_ok = claims
        .iss
        .as_deref()
        .map(normalize_origin)
        .is_some_and(|iss| iss == expected_iss);
    if !iss_ok {
        return Err((StatusCode::UNAUTHORIZED, "Invalid JWT issuer".to_string()));
    }

    let azp_ok = claims
        .azp
        .as_deref()
        .map(normalize_origin)
        .filter(|a| !a.is_empty())
        .is_some_and(|azp| authorized_parties.iter().any(|allowed| allowed == &azp));
    if !azp_ok {
        return Err((
            StatusCode::UNAUTHORIZED,
            "JWT authorized party (azp) not permitted".to_string(),
        ));
    }

    Ok(())
}

async fn get_decoding_key(jwks_url: &str, kid: &str) -> Result<DecodingKey, (StatusCode, String)> {
    const TTL: Duration = Duration::from_secs(3600);
    const REFRESH_COOLDOWN: Duration = Duration::from_secs(8);
    const EMPTY_CACHE_BACKOFF: Duration = Duration::from_secs(3);
    get_decoding_key_with_timings(jwks_url, kid, TTL, REFRESH_COOLDOWN, EMPTY_CACHE_BACKOFF).await
}

async fn get_decoding_key_with_timings(
    jwks_url: &str,
    kid: &str,
    ttl: Duration,
    refresh_cooldown: Duration,
    empty_cache_backoff: Duration,
) -> Result<DecodingKey, (StatusCode, String)> {
    let check_cached = |cached: &CachedJwks| -> Option<Result<DecodingKey, (StatusCode, String)>> {
        if cached.fetched_at.is_some_and(|t| t.elapsed() < ttl)
            && let Some(key) = cached.keys.get(kid)
        {
            return Some(Ok(key.clone()));
        }
        let cooldown = if cached.keys.is_empty() {
            empty_cache_backoff
        } else {
            refresh_cooldown
        };
        if cached.last_attempt_at.elapsed() < cooldown {
            if let Some(key) = cached.keys.get(kid) {
                return Some(Ok(key.clone()));
            }
            return Some(Err((
                StatusCode::UNAUTHORIZED,
                "Unknown JWT key id (kid)".to_string(),
            )));
        }
        None
    };

    {
        let guard = jwks_cache().read().await;
        if let Some(cached) = guard.as_ref()
            && let Some(res) = check_cached(cached)
        {
            return res;
        }
    }

    // Single-flight lock เพื่อไม่ให้หลาย request ยิง JWKS พร้อมกัน
    let _refresh_guard = jwks_refresh_lock().lock().await;
    {
        let guard = jwks_cache().read().await;
        if let Some(cached) = guard.as_ref()
            && let Some(res) = check_cached(cached)
        {
            return res;
        }
    }

    match fetch_jwks_keys(jwks_url).await {
        Ok(fresh_keys) => {
            let found = fresh_keys.get(kid).cloned();
            let now = Instant::now();
            let mut guard = jwks_cache().write().await;
            *guard = Some(CachedJwks {
                keys: fresh_keys,
                fetched_at: Some(now),
                last_attempt_at: now,
            });
            found.ok_or_else(|| {
                (
                    StatusCode::UNAUTHORIZED,
                    "Unknown JWT key id (kid)".to_string(),
                )
            })
        }
        Err(e) => {
            // อัปเดตเฉพาะ last_attempt_at (ไม่ทับ fetched_at) และคงกุญแจเดิมไว้ใช้ต่อได้หากมี kid อยู่
            let mut guard = jwks_cache().write().await;
            let (prev_keys, prev_fetched_at) = guard
                .as_ref()
                .map(|c| (c.keys.clone(), c.fetched_at))
                .unwrap_or_default();
            let fallback_key = prev_keys.get(kid).cloned();
            *guard = Some(CachedJwks {
                keys: prev_keys,
                fetched_at: prev_fetched_at,
                last_attempt_at: Instant::now(),
            });
            if let Some(key) = fallback_key {
                Ok(key)
            } else {
                Err((StatusCode::UNAUTHORIZED, e))
            }
        }
    }
}

fn verify_jwt_with_key(
    token: &str,
    decoding_key: &DecodingKey,
    expected_issuer: &str,
    authorized_parties: &[String],
    expected_audience: Option<&str>,
) -> Result<AuthUser, (StatusCode, String)> {
    let iss_trimmed = normalize_origin(expected_issuer);
    if iss_trimmed.is_empty() {
        return Err((
            StatusCode::UNAUTHORIZED,
            "Server CLERK_ISSUER is not configured".to_string(),
        ));
    }
    let normalized_parties: Vec<String> = authorized_parties
        .iter()
        .map(|s| normalize_origin(s))
        .filter(|s| !s.is_empty())
        .collect();
    if normalized_parties.is_empty() {
        return Err((
            StatusCode::UNAUTHORIZED,
            "Server CLERK_AUTHORIZED_PARTIES is not configured".to_string(),
        ));
    }

    let mut validation = Validation::new(Algorithm::RS256);
    validation.validate_exp = true;
    validation.validate_nbf = true;
    validation.leeway = 10;
    validation.set_issuer(&[iss_trimmed.as_str()]);

    if let Some(aud) = expected_audience
        && !aud.trim().is_empty()
    {
        validation.validate_aud = true;
        validation.set_audience(&[aud.trim()]);
        validation.set_required_spec_claims(&["exp", "iss", "aud"]);
    } else {
        // Clerk session token มาตรฐานไม่มี claim aud (ใช้ azp + iss แทน)
        validation.validate_aud = false;
        validation.set_required_spec_claims(&["exp", "iss"]);
    }

    let token_data = decode::<JwtPayload>(token, decoding_key, &validation)
        .map_err(|e| (StatusCode::UNAUTHORIZED, format!("Invalid JWT: {}", e)))?;

    let azp_ok = token_data
        .claims
        .azp
        .as_deref()
        .map(normalize_origin)
        .filter(|a| !a.is_empty())
        .is_some_and(|azp| normalized_parties.iter().any(|allowed| allowed == &azp));
    if !azp_ok {
        return Err((
            StatusCode::UNAUTHORIZED,
            "JWT authorized party (azp) not permitted".to_string(),
        ));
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
            let issuer = std::env::var("CLERK_ISSUER").unwrap_or_default();
            let azp_list = parse_authorized_parties();
            prefilter_unverified_jwt_claims(token, &issuer, &azp_list)?;

            let header = decode_header(token)
                .map_err(|e| (StatusCode::UNAUTHORIZED, format!("Malformed JWT header: {}", e)))?;
            let kid = header.kid.ok_or_else(|| {
                (
                    StatusCode::UNAUTHORIZED,
                    "JWT header missing kid".to_string(),
                )
            })?;
            let decoding_key = get_decoding_key(&jwks_url, &kid).await?;
            let audience = std::env::var("CLERK_AUDIENCE")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            return verify_jwt_with_key(
                token,
                &decoding_key,
                &issuer,
                &azp_list,
                audience.as_deref(),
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
    use jsonwebtoken::{EncodingKey, Header, encode};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    static TEST_ENV_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

    fn test_env_lock() -> &'static tokio::sync::Mutex<()> {
        TEST_ENV_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
    }

    const KEY_A_N: &str = "p2ad9r2oLO9yiOlymcYpxK5-Bu6i_TJIBircskHij2_f5B9sLmWxeIzzeCG3-VKripooz35eleuIWqk0I7gEgCczLkzy6J1QIQcnPh4EhavvqIrs35fqgKqWfvZFJO66hJsvIiryFd2EH-ijldwNUVzWRH7Gcf2nGwp9WKuCSuWiydqWW1fSVduZqdGRsXpFv7C6eIxfWGJzUeJYi0hhv-S5GIi5woM8gtcwBtl0hD1rO04BdV2wHm-FKM1m0qKWCsMs5KQ1m8_pULdYzTBKvRXUI-_B2uvyxjZpggjIH60GKxyKLc0Pl_OC7043VapGvoTqZL23qysqObp94dQdpQ";
    const KEY_A_E: &str = "AQAB";
    const KEY_A_PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\n\
MIIEvwIBADANBgkqhkiG9w0BAQEFAASCBKkwggSlAgEAAoIBAQCnZp32vags73KI\n\
6XKZxinErn4G7qL9MkgGKtyyQeKPb9/kH2wuZbF4jPN4Ibf5UquKmijPfl6V64ha\n\
qTQjuASAJzMuTPLonVAhByc+HgSFq++oiuzfl+qAqpZ+9kUk7rqEmy8iKvIV3YQf\n\
6KOV3A1RXNZEfsZx/acbCn1Yq4JK5aLJ2pZbV9JV25mp0ZGxekW/sLp4jF9YYnNR\n\
4liLSGG/5LkYiLnCgzyC1zAG2XSEPWs7TgF1XbAeb4UozWbSopYKwyzkpDWbz+lQ\n\
t1jNMEq9FdQj78Ha6/LGNmmCCMgfrQYrHIotzQ+X84LvTjdVqka+hOpkvberKyo5\n\
un3h1B2lAgMBAAECggEABWmc++hf8qv/UQvzR6OPoCtgKcs3e+ZPS9vA7QaSU77z\n\
R0X40ns5RMOR77VvZGFW6JFZdnQIjOJjs0K7S9hcVORvlDSqufi0KY04qJqB3OyV\n\
QCbVx9j6nRRm7035KFuLrlPyLzGiSDC0X+++sk6+I35T8z0CH5dq+sXZDa/l85Px\n\
vWwhA/RNRdo+Wit2ELpuvRbT8bePONGoq/DUQx5fCast2Cq2uTsTGiWmJr/ZL1DF\n\
E1ajllCKDOBoQ0gPVvxKv+dNRCQ5thCY4y560rof0aDoIFFeJz4mP9uowwhnBSUj\n\
A/D3Q3bldrBHOy32J4Wc0WiQP7DtQ5SM6+iRGC8wIQKBgQDlYApW4DG1Uh7s+7yu\n\
oBkntyfufIXJ72S7g44ctvhMu2gQQMSOf5ewK5P9ywD4pDcJntgGVAvb8hPIkmIl\n\
WwrAQ+eDQdLYVkl+nlaWGe5tAhgJK7IqfH8ttQkH2exIdYh2ycTdgc6oSEHUE/ti\n\
X4Gkpu+ghWnxsqimfe2we503fQKBgQC61P1CAg6l/xVyRyws3GdX1s/zbI+2WJM5\n\
PmG9d3PxvFYPAfuigl7iFyQ7fPaS7ipWAAtQL+wunGqUZRa7uR4Wv/cv7NDmHb2i\n\
LRQLZ2TV6FQz7YyqgQ+vcN8FRd8etR4jPo0MbG1wLkKqsZ7IN8miVMniEHn0ivS9\n\
6M3EuxxnSQKBgQCQJ7/Xwab78dSF0+BNT0j/8Ngjxha/RrjkMFXMLiH294D7Vfky\n\
JXZLvdeQlVjS60G7xhy2PXQGkylj0LvmBkXHd+W0VFYSqIggD5sTUtDJqZs5iEC8\n\
+uli7Hf0ez1IfLV7EmurWr1qfZ8Bjl1bAfMUa+YF2FMxF7tuh44ucEHqcQKBgQCx\n\
WyEzeQp4z+aG/kNULsI3o2byuNrQCdNwYuSb3HqHPvce9g3vHf1+eONfSWg04Lv1\n\
ucMDkwqM0NVoG3JyL+/9PqwjpZZE7HSpMEu366XQXeUZCmcfMLc4H1jHA6Yj22FJ\n\
qcZxxbg55uBIc6a8gCD75atj26o513MvmIFFQS5caQKBgQC0/ovoq1K/RTNLEQIH\n\
3qUzXmEFHrzhc41DM9iBGtGCh62QD6JJHENLGZ5zJxGwkIpX+BP2a4wItaEq597m\n\
RETaMRYDkjf8wxY96jO/FNBsWMz06vbrU6ZNnPC7NJ7Dwf88s7Ui+rK/cO4mwqhJ\n\
mv1o5Py1I0IEiq+7qIH8a706Sg==\n\
-----END PRIVATE KEY-----";

    const KEY_B_PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\n\
MIIEvAIBADANBgkqhkiG9w0BAQEFAASCBKYwggSiAgEAAoIBAQCJS56xDPIUB7pr\n\
Bo2aISFatg4wml+9aES0tkneiNPJPJMK407n7XOsXcX/pNPNxjA48EGw/mIxwsgR\n\
90Ah+7+7tyx3Rz8eYKeTmhSPUSw/yi97cz2u1aiqUkv8O+Arj2RHOAn0y52NmJo9\n\
DLvq3ZazfzVvguAaw/1yGjz9oegZshjln11xuF32Ku53Wap3cC7KH/1cI0CJyVGC\n\
OeQXHxEGvfrkv4EhVZcvgts3RhpJKFG2nsRI2vDwwmjH3+69G1bppwTwUzVXD/BZ\n\
UTngLgErYzikjKD7brpq/IamqqBr4rotWhqIL4VxzbHV8hvtzgFNMgIuHvy9gNvp\n\
Bf17IfqvAgMBAAECggEAP/84OvY6VvzdN+snkTs1NXfcOGqVCxBxyjyYRTtJYSmz\n\
ruUS0EgeXa+eThIySl5B9yCCtnJ1KhXNtZYnVk/naSQyfWz/7nSGWGZ/g+iF9DwW\n\
Evi+PWNJig7vbWUpkpR13T6xYWKSD8Ec0C1B4PImP4ghy9dZCBDocEnruRxBuMvd\n\
SCa8QdAIshyfV+UIP1S5TsNlwAiERNWmEwBa/wiRmvovz6AquiMq7CaWKVRBYHZ+\n\
GktXf9eMXB8s1Qtn5EDmFBJcrILCSrKAQv4oyjOpIk/hhec7rs5zSBguUJuSgD39\n\
sycJaXkMMGnOW65qOmak1ucWf2c6UKZlIU+PUIAauQKBgQC8fl5p5tTLBVPtW5hP\n\
67nxNDWqcdLVpFDcgotxtFiKYYgjRv3aJ/qIuGsI2nYRe5HMcAln77O2FOwNmsFH\n\
jSUPCb3U/Lo6rlSK2Mz3TUzRgGExBFJx3GUJuM89Y6hxyQXVOie3bjjEwfXddIpx\n\
u+RhTDZ64zLpe4WBvep9fdC96QKBgQC6d0BPn3OKRkbUOF21bvbRC+OOjHz0kgN+\n\
CADj8y5d9I8ntfVax4uPZADJTvxzk5YJx5u+ccHB8Muzg27VpkqBrC0+jyVLFErk\n\
ze7NcAkX/Guu+XTk+lLNQ3E9xj36QxLyUs24bX0krLE0EJSjMeaue/pl47xj+d6C\n\
e8B7goUc1wKBgG9K0aYHo6aHa8leZmzxyqTO5czQTeLUlOXNslWdXRW/hmkF1oaD\n\
SlqFQLVGf6XM5wXlNLiIf/xHGCTkNbBwduwNHWdvHOne2o3segCeRHgCK+CMI72U\n\
mpeF5d7iQ6eDQI1oO+EDFEOgHfH2iHOks7B7FkOyd/IBe49iOdyEd8ZZAoGAK4O0\n\
0GAHmJc55ECbLcINe09o9VU3u+NvSTQY8RlJEsgFuGCwN1Ul7nqJ7HCwXVBtzS51\n\
3AW0D8xf3S6o6Nb7wDMsA9NoApNjvu2H8w1YMe7IOncgnmcEd75raN0gjYylmUNV\n\
mtqCP9LFL79G0KbOjJ2GG8z/o90l3hF/I9ObuNUCgYAmIclG4Wcpcp9+Sfmc8A8J\n\
56tXlz6LAv3NWu3+5Do/B6mYhTOw6GmcBU9k2nBlYa72T8w5GxIno1Mwf0ozdJ8i\n\
gZK+rFgowMeBHZc99nMpq2++FVeX35cQJskONSJy8PFg2SXPqPl6aHEk/vOelMHK\n\
XUm5khZ/eH3HkDq2Kmu0ow==\n\
-----END PRIVATE KEY-----";

    fn test_decoding_key_a() -> DecodingKey {
        let jwk: jsonwebtoken::jwk::Jwk = serde_json::from_value(serde_json::json!({
            "kty": "RSA",
            "kid": "key-a",
            "use": "sig",
            "alg": "RS256",
            "n": KEY_A_N,
            "e": KEY_A_E
        }))
        .unwrap();
        DecodingKey::from_jwk(&jwk).unwrap()
    }

    fn sign_rs256(pem: &str, claims: &JwtPayload) -> String {
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some("key-a".to_string());
        encode(&header, claims, &EncodingKey::from_rsa_pem(pem.as_bytes()).unwrap()).unwrap()
    }

    struct EnvGuard {
        saved: Vec<(&'static str, Option<String>)>,
    }

    impl EnvGuard {
        fn new(keys: &[&'static str]) -> Self {
            let saved = keys
                .iter()
                .map(|&k| (k, std::env::var(k).ok()))
                .collect();
            Self { saved }
        }
        fn set(&self, key: &'static str, val: &str) {
            unsafe { std::env::set_var(key, val); }
        }
        fn remove(&self, key: &'static str) {
            unsafe { std::env::remove_var(key); }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            for (k, orig) in &self.saved {
                unsafe {
                    match orig {
                        Some(v) => std::env::set_var(k, v),
                        None => std::env::remove_var(k),
                    }
                }
            }
        }
    }

    #[tokio::test]
    async fn test_rejects_x_user_id_and_missing_auth_when_dev_mode_disabled() {
        let _lock = test_env_lock().lock().await;
        let env = EnvGuard::new(&["ALLOW_INSECURE_DEV_AUTH"]);
        env.remove("ALLOW_INSECURE_DEV_AUTH");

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

    #[tokio::test]
    async fn test_validate_auth_startup_config_requires_issuer_and_azp() {
        let _lock = test_env_lock().lock().await;
        let env = EnvGuard::new(&[
            "CLERK_JWKS_URL",
            "CLERK_ISSUER",
            "CLERK_AUTHORIZED_PARTIES",
            "ALLOW_INSECURE_DEV_AUTH",
        ]);
        env.set("CLERK_JWKS_URL", "https://clerk.example.com/.well-known/jwks.json");
        env.remove("CLERK_ISSUER");
        env.remove("CLERK_AUTHORIZED_PARTIES");
        env.remove("ALLOW_INSECURE_DEV_AUTH");
        assert!(validate_auth_startup_config().is_err());

        env.set("CLERK_ISSUER", "https://clerk.example.com/");
        assert!(validate_auth_startup_config().is_err());

        env.set("CLERK_AUTHORIZED_PARTIES", "https://app.example.com/");
        assert!(validate_auth_startup_config().is_ok());

        // Mutual exclusion: ALLOW_INSECURE_DEV_AUTH + JWKS must fail startup
        env.set("ALLOW_INSECURE_DEV_AUTH", "true");
        assert!(validate_auth_startup_config().is_err());
    }

    #[test]
    fn test_rs256_jwt_validation_exhaustive() {
        let dk = test_decoding_key_a();
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let issuer = "https://clerk.example.com";
        let allowed_azps = vec!["https://app.example.com".to_string()];

        // 1. Valid token signed by KEY_A without aud when CLERK_AUDIENCE is unset -> passes
        let valid_claims = JwtPayload {
            sub: Some("user_123".to_string()),
            exp: Some(now_secs + 300),
            nbf: Some(now_secs.saturating_sub(5)),
            iss: Some(issuer.to_string()),
            azp: Some("https://app.example.com".to_string()),
            aud: None,
        };
        let valid_tok = sign_rs256(KEY_A_PRIV_PEM, &valid_claims);
        let auth_ok = verify_jwt_with_key(&valid_tok, &dk, issuer, &allowed_azps, None).unwrap();
        assert_eq!(auth_ok.user_id, "user_123");

        // 2. Same token when CLERK_AUDIENCE is set -> 401
        let err_aud =
            verify_jwt_with_key(&valid_tok, &dk, issuer, &allowed_azps, Some("my-api"))
                .unwrap_err();
        assert_eq!(err_aud.0, StatusCode::UNAUTHORIZED);

        // 3. Signed by wrong RSA key (KEY_B) -> 401
        let wrong_key_tok = sign_rs256(KEY_B_PRIV_PEM, &valid_claims);
        let err_sig =
            verify_jwt_with_key(&wrong_key_tok, &dk, issuer, &allowed_azps, None).unwrap_err();
        assert_eq!(err_sig.0, StatusCode::UNAUTHORIZED);

        // 4. Signed by KEY_A, but exp in the past -> 401 (fails if validate_exp were disabled)
        let expired_claims = JwtPayload {
            exp: Some(now_secs.saturating_sub(120)),
            ..valid_claims.clone()
        };
        let expired_tok = sign_rs256(KEY_A_PRIV_PEM, &expired_claims);
        let err_exp =
            verify_jwt_with_key(&expired_tok, &dk, issuer, &allowed_azps, None).unwrap_err();
        assert_eq!(err_exp.0, StatusCode::UNAUTHORIZED);

        // 5. Wrong azp -> 401
        let wrong_azp_claims = JwtPayload {
            azp: Some("https://evil.example.com".to_string()),
            ..valid_claims.clone()
        };
        let wrong_azp_tok = sign_rs256(KEY_A_PRIV_PEM, &wrong_azp_claims);
        assert_eq!(
            verify_jwt_with_key(&wrong_azp_tok, &dk, issuer, &allowed_azps, None)
                .unwrap_err()
                .0,
            StatusCode::UNAUTHORIZED
        );

        // 6. Missing azp -> 401
        let missing_azp_claims = JwtPayload {
            azp: None,
            ..valid_claims.clone()
        };
        let missing_azp_tok = sign_rs256(KEY_A_PRIV_PEM, &missing_azp_claims);
        assert_eq!(
            verify_jwt_with_key(&missing_azp_tok, &dk, issuer, &allowed_azps, None)
                .unwrap_err()
                .0,
            StatusCode::UNAUTHORIZED
        );

        // 7. Wrong iss -> 401
        let wrong_iss_claims = JwtPayload {
            iss: Some("https://other-clerk.example.com".to_string()),
            ..valid_claims
        };
        let wrong_iss_tok = sign_rs256(KEY_A_PRIV_PEM, &wrong_iss_claims);
        assert_eq!(
            verify_jwt_with_key(&wrong_iss_tok, &dk, issuer, &allowed_azps, None)
                .unwrap_err()
                .0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn test_jwks_rate_limit_single_flight_blocks_random_kid_flood() {
        let _lock = test_env_lock().lock().await;
        {
            let mut guard = jwks_cache().write().await;
            *guard = None;
        }

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let fetch_count = std::sync::Arc::new(AtomicUsize::new(0));
        let fetch_count_srv = fetch_count.clone();

        let body = serde_json::json!({
            "keys": [{
                "kty": "RSA",
                "kid": "key-a",
                "use": "sig",
                "alg": "RS256",
                "n": KEY_A_N,
                "e": KEY_A_E
            }]
        })
        .to_string();

        let srv_handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                fetch_count_srv.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(resp.as_bytes()).await;
            }
        });

        let jwks_url = format!("http://{}/jwks.json", addr);
        for i in 0..100 {
            let err = match get_decoding_key(&jwks_url, &format!("random-kid-{}", i)).await {
                Ok(_) => panic!("expected error for random kid"),
                Err(e) => e,
            };
            assert_eq!(err.0, StatusCode::UNAUTHORIZED);
        }

        assert_eq!(
            fetch_count.load(Ordering::SeqCst),
            1,
            "100 random kids must trigger at most 1 JWKS HTTP fetch"
        );
        srv_handle.abort();
    }

    #[tokio::test]
    async fn test_jwks_failure_preserves_stale_keys_and_short_empty_backoff() {
        let _lock = test_env_lock().lock().await;
        {
            let mut guard = jwks_cache().write().await;
            *guard = None;
        }

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let should_fail = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let should_fail_srv = should_fail.clone();
        let fetch_count = std::sync::Arc::new(AtomicUsize::new(0));
        let fetch_count_srv = fetch_count.clone();

        let ok_body = serde_json::json!({
            "keys": [{
                "kty": "RSA",
                "kid": "key-a",
                "use": "sig",
                "alg": "RS256",
                "n": KEY_A_N,
                "e": KEY_A_E
            }]
        })
        .to_string();

        let srv_handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                fetch_count_srv.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf).await;
                let resp = if should_fail_srv.load(Ordering::SeqCst) {
                    "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        .to_string()
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        ok_body.len(),
                        ok_body
                    )
                };
                let _ = socket.write_all(resp.as_bytes()).await;
            }
        });

        let jwks_url = format!("http://{}/jwks.json", addr);
        let ttl = Duration::from_millis(30);
        let refresh_cooldown = Duration::from_millis(50);
        let empty_backoff = Duration::from_millis(20);

        // 1. Initial boot failure with empty cache -> 401, fetched_at stays None
        assert!(get_decoding_key_with_timings(&jwks_url, "key-a", ttl, refresh_cooldown, empty_backoff).await.is_err());
        {
            let guard = jwks_cache().read().await;
            assert!(guard.as_ref().unwrap().fetched_at.is_none());
        }
        assert_eq!(fetch_count.load(Ordering::SeqCst), 1);

        // 2. Immediate retry within empty_backoff does not hit network
        assert!(get_decoding_key_with_timings(&jwks_url, "key-a", ttl, refresh_cooldown, empty_backoff).await.is_err());
        assert_eq!(fetch_count.load(Ordering::SeqCst), 1);

        // 3. After short empty_backoff, Clerk recovers -> succeeds
        tokio::time::sleep(Duration::from_millis(25)).await;
        should_fail.store(false, Ordering::SeqCst);
        assert!(get_decoding_key_with_timings(&jwks_url, "key-a", ttl, refresh_cooldown, empty_backoff).await.is_ok());
        assert_eq!(fetch_count.load(Ordering::SeqCst), 2);

        // 4. TTL expires + Clerk fails -> existing key-a MUST still work from stale cache
        tokio::time::sleep(Duration::from_millis(60)).await;
        should_fail.store(true, Ordering::SeqCst);
        assert!(get_decoding_key_with_timings(&jwks_url, "key-a", ttl, refresh_cooldown, empty_backoff).await.is_ok());
        assert_eq!(fetch_count.load(Ordering::SeqCst), 3);

        srv_handle.abort();
    }

    #[tokio::test]
    async fn test_prefilter_blocks_bogus_iss_azp_before_jwks_fetch_and_trailing_slash() {
        let _lock = test_env_lock().lock().await;
        {
            let mut guard = jwks_cache().write().await;
            *guard = None;
        }

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let fetch_count = std::sync::Arc::new(AtomicUsize::new(0));
        let fetch_count_srv = fetch_count.clone();

        let ok_body = serde_json::json!({
            "keys": [{
                "kty": "RSA",
                "kid": "key-a",
                "use": "sig",
                "alg": "RS256",
                "n": KEY_A_N,
                "e": KEY_A_E
            }]
        })
        .to_string();

        let srv_handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                fetch_count_srv.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    ok_body.len(),
                    ok_body
                );
                let _ = socket.write_all(resp.as_bytes()).await;
            }
        });

        let env = EnvGuard::new(&[
            "CLERK_JWKS_URL",
            "CLERK_ISSUER",
            "CLERK_AUTHORIZED_PARTIES",
            "CLERK_AUDIENCE",
            "ALLOW_INSECURE_DEV_AUTH",
        ]);
        env.set("CLERK_JWKS_URL", &format!("http://{}/jwks.json", addr));
        // Trailing slashes in env must still match JWT iss/azp without trailing slashes
        env.set("CLERK_ISSUER", "https://clerk.example.com/");
        env.set("CLERK_AUTHORIZED_PARTIES", "https://app.example.com/");
        env.remove("CLERK_AUDIENCE");
        env.remove("ALLOW_INSECURE_DEV_AUTH");

        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();

        // 100 bogus tokens with random kids and wrong iss/azp -> 0 JWKS fetches
        for i in 0..100 {
            let mut header = Header::new(Algorithm::RS256);
            header.kid = Some(format!("attacker-kid-{}", i));
            let claims = JwtPayload {
                sub: Some("attacker".to_string()),
                exp: Some(now_secs + 300),
                nbf: Some(now_secs.saturating_sub(5)),
                iss: Some("https://evil.example.com".to_string()),
                azp: Some("https://evil-app.example.com".to_string()),
                aud: None,
            };
            let tok = encode(&header, &claims, &EncodingKey::from_rsa_pem(KEY_A_PRIV_PEM.as_bytes()).unwrap()).unwrap();
            let req = Request::builder()
                .header("authorization", format!("Bearer {}", tok))
                .body(())
                .unwrap();
            let (parts, _) = req.into_parts();
            assert_eq!(authenticate_parts(&parts).await.unwrap_err().0, StatusCode::UNAUTHORIZED);
        }
        assert_eq!(fetch_count.load(Ordering::SeqCst), 0);

        // Legitimate user token immediately succeeds on first JWKS fetch
        let valid_claims = JwtPayload {
            sub: Some("user_real".to_string()),
            exp: Some(now_secs + 300),
            nbf: Some(now_secs.saturating_sub(5)),
            iss: Some("https://clerk.example.com".to_string()),
            azp: Some("https://app.example.com".to_string()),
            aud: None,
        };
        let valid_tok = sign_rs256(KEY_A_PRIV_PEM, &valid_claims);
        let req_ok = Request::builder()
            .header("authorization", format!("Bearer {}", valid_tok))
            .body(())
            .unwrap();
        let (parts_ok, _) = req_ok.into_parts();
        let auth_user = authenticate_parts(&parts_ok).await.unwrap();
        assert_eq!(auth_user.user_id, "user_real");
        assert_eq!(fetch_count.load(Ordering::SeqCst), 1);

        srv_handle.abort();
    }
}
