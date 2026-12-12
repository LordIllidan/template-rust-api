//! Bearer JWT validation against the identity provider (`OpenID` Connect discovery + JWKS).
//! Configure `AUTH_AUTHORITY` (issuer URL) and `AUTH_AUDIENCE`. Never switch checks off: an
//! unconfigured authenticator rejects every token.

use std::time::Duration;

use async_trait::async_trait;
use jsonwebtoken::jwk::{Jwk, JwkSet};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde::Deserialize;
use tokio::sync::RwLock;
use tokio::time::Instant;

use super::auth::{Authenticator, Principal};

/// Signing algorithms identity providers use. Symmetric (HS*) algorithms are never accepted.
const ASYMMETRIC: [Algorithm; 9] = [
    Algorithm::RS256,
    Algorithm::RS384,
    Algorithm::RS512,
    Algorithm::PS256,
    Algorithm::PS384,
    Algorithm::PS512,
    Algorithm::ES256,
    Algorithm::ES384,
    Algorithm::EdDSA,
];

/// Unknown `kid` triggers a key refresh (rotation), at most this often.
const MIN_REFRESH_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JwtOptions {
    /// Issuer URL, e.g. `https://login.example.com/realms/acme`.
    pub authority: Option<String>,
    pub audience: Option<String>,
}

pub struct JwtAuthenticator {
    config: Option<Config>,
    http: reqwest::Client,
    keys: RwLock<KeyCache>,
}

struct Config {
    authority: String,
    audience: String,
    algorithms: Vec<Algorithm>,
}

#[derive(Default)]
struct KeyCache {
    issuer: Option<String>,
    keys: Option<JwkSet>,
    refreshed_at: Option<Instant>,
}

#[derive(Deserialize)]
struct Discovery {
    issuer: String,
    jwks_uri: String,
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default)]
    scp: Option<ScopeClaim>,
}

/// `scp` is a space separated string or an array, depending on the identity provider.
#[derive(Deserialize)]
#[serde(untagged)]
enum ScopeClaim {
    Text(String),
    List(Vec<String>),
}

impl Claims {
    fn scopes(self) -> Vec<String> {
        let mut scopes: Vec<String> = self
            .scope
            .iter()
            .flat_map(|value| value.split_whitespace().map(str::to_owned))
            .collect();
        match self.scp {
            Some(ScopeClaim::Text(value)) => {
                scopes.extend(value.split_whitespace().map(str::to_owned));
            }
            Some(ScopeClaim::List(values)) => scopes.extend(values),
            None => {}
        }
        scopes
    }
}

impl JwtAuthenticator {
    pub fn new(options: &JwtOptions) -> Result<Self, reqwest::Error> {
        Self::with_algorithms(options, ASYMMETRIC.to_vec())
    }

    fn with_algorithms(
        options: &JwtOptions,
        algorithms: Vec<Algorithm>,
    ) -> Result<Self, reqwest::Error> {
        let config =
            if let (Some(authority), Some(audience)) = (&options.authority, &options.audience) {
                Some(Config {
                    authority: authority.trim_end_matches('/').to_owned(),
                    audience: audience.clone(),
                    algorithms,
                })
            } else {
                tracing::warn!(
                    "AUTH_AUTHORITY/AUTH_AUDIENCE not configured: every business request gets 401"
                );
                None
            };
        Ok(Self {
            config,
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .build()?,
            keys: RwLock::new(KeyCache::default()),
        })
    }

    async fn key(&self, config: &Config, kid: &str) -> Option<(String, Jwk)> {
        {
            let cache = self.keys.read().await;
            if let (Some(issuer), Some(key)) = (&cache.issuer, find(cache.keys.as_ref(), kid)) {
                return Some((issuer.clone(), key));
            }
        }
        let mut cache = self.keys.write().await;
        let recently = cache
            .refreshed_at
            .is_some_and(|at| at.elapsed() < MIN_REFRESH_INTERVAL);
        if !recently {
            cache.refreshed_at = Some(Instant::now());
            match self.fetch_keys(config).await {
                Ok((issuer, keys)) => {
                    cache.issuer = Some(issuer);
                    cache.keys = Some(keys);
                }
                Err(error) => {
                    tracing::warn!(error = %error, "fetching the identity provider keys failed");
                }
            }
        }
        Some((cache.issuer.clone()?, find(cache.keys.as_ref(), kid)?))
    }

    async fn fetch_keys(&self, config: &Config) -> Result<(String, JwkSet), reqwest::Error> {
        let discovery_url = format!("{}/.well-known/openid-configuration", config.authority);
        let discovery: Discovery = self
            .http
            .get(discovery_url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let keys: JwkSet = self
            .http
            .get(discovery.jwks_uri)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok((discovery.issuer, keys))
    }
}

fn find(keys: Option<&JwkSet>, kid: &str) -> Option<Jwk> {
    keys?.find(kid).cloned()
}

#[async_trait]
impl Authenticator for JwtAuthenticator {
    async fn authenticate(&self, authorization: &str) -> Option<Principal> {
        let config = self.config.as_ref()?;
        let token = authorization.strip_prefix("Bearer ")?.trim();
        let header = decode_header(token).ok()?;
        if !config.algorithms.contains(&header.alg) {
            return None;
        }
        let (issuer, jwk) = self.key(config, header.kid.as_deref()?).await?;
        let key = DecodingKey::from_jwk(&jwk).ok()?;

        let mut validation = Validation::new(header.alg);
        validation.set_issuer(&[issuer]);
        validation.set_audience(&[&config.audience]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        match decode::<Claims>(token, &key, &validation) {
            Ok(data) => Some(Principal {
                subject: data.claims.sub.clone(),
                scopes: data.claims.scopes(),
            }),
            Err(error) => {
                tracing::debug!(error = %error, "bearer token rejected");
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::Json;
    use axum::Router;
    use axum::routing::get;
    use jsonwebtoken::{EncodingKey, Header, encode};
    use serde_json::{Value, json};

    use super::*;

    // Test-only symmetric key (low entropy on purpose); production accepts asymmetric keys only.
    const SECRET: &[u8] = b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const SECRET_BASE64URL: &str = "YWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWE";
    const AUDIENCE: &str = "svc-test";
    const FAR_FUTURE: i64 = 4_102_444_800;
    const PAST: i64 = 1_000_000_000;

    /// Starts a fake identity provider (discovery + JWKS) and returns its issuer URL.
    async fn identity_provider() -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let issuer = format!("http://{}", listener.local_addr().unwrap());
        let discovery = json!({ "issuer": issuer, "jwks_uri": format!("{issuer}/jwks") });
        let jwks = json!({ "keys": [{ "kty": "oct", "kid": "test", "alg": "HS256", "k": SECRET_BASE64URL }] });
        let app = Router::new()
            .route(
                "/.well-known/openid-configuration",
                get(move || std::future::ready(Json(discovery.clone()))),
            )
            .route("/jwks", get(move || std::future::ready(Json(jwks.clone()))));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        issuer
    }

    fn token(claims: &Value, kid: &str) -> String {
        let mut header = Header::new(Algorithm::HS256);
        header.kid = Some(kid.to_owned());
        format!(
            "Bearer {}",
            encode(&header, claims, &EncodingKey::from_secret(SECRET).unwrap()).unwrap()
        )
    }

    fn authenticator(issuer: &str) -> JwtAuthenticator {
        let options = JwtOptions {
            authority: Some(issuer.to_owned()),
            audience: Some(AUDIENCE.to_owned()),
        };
        JwtAuthenticator::with_algorithms(&options, vec![Algorithm::HS256]).unwrap()
    }

    fn claims(issuer: &str, exp: i64) -> Value {
        json!({ "sub": "user-1", "iss": issuer, "aud": AUDIENCE, "exp": exp,
                "scope": "example-items.read", "scp": ["example-items.write"] })
    }

    #[tokio::test]
    async fn valid_token_gives_principal_with_scopes() {
        let issuer = identity_provider().await;

        let principal = authenticator(&issuer)
            .authenticate(&token(&claims(&issuer, FAR_FUTURE), "test"))
            .await
            .unwrap();

        assert_eq!(principal.subject, "user-1");
        assert!(principal.has_scope("example-items.read"));
        assert!(principal.has_scope("example-items.write"));
    }

    #[tokio::test]
    async fn rejects_expired_wrong_audience_unknown_key_and_garbage() {
        let issuer = identity_provider().await;
        let auth = authenticator(&issuer);
        let mut wrong_audience = claims(&issuer, FAR_FUTURE);
        wrong_audience["aud"] = json!("someone-else");

        assert!(
            auth.authenticate(&token(&claims(&issuer, PAST), "test"))
                .await
                .is_none()
        );
        assert!(
            auth.authenticate(&token(&wrong_audience, "test"))
                .await
                .is_none()
        );
        assert!(
            auth.authenticate(&token(&claims(&issuer, FAR_FUTURE), "other"))
                .await
                .is_none()
        );
        assert!(auth.authenticate("Bearer not-a-jwt").await.is_none());
        assert!(auth.authenticate("Basic dXNlcjpwYXNz").await.is_none());
    }

    #[tokio::test]
    async fn symmetric_tokens_are_rejected_by_default() {
        let issuer = identity_provider().await;
        let options = JwtOptions {
            authority: Some(issuer.clone()),
            audience: Some(AUDIENCE.to_owned()),
        };

        let auth = JwtAuthenticator::new(&options).unwrap();

        assert!(
            auth.authenticate(&token(&claims(&issuer, FAR_FUTURE), "test"))
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn unconfigured_authenticator_rejects_everything() {
        let auth = JwtAuthenticator::new(&JwtOptions::default()).unwrap();

        assert!(auth.authenticate("Bearer x.y.z").await.is_none());
    }

    #[test]
    fn scp_as_text_is_split() {
        let claims = Claims {
            sub: "u".to_owned(),
            scope: None,
            scp: Some(ScopeClaim::Text("a b".to_owned())),
        };

        assert_eq!(claims.scopes(), ["a", "b"]);
    }
}
