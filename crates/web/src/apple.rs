//! Sign in with Apple (iPhone) and in-app account deletion — both asked by
//! Apple for the App Store (guidelines 4.8 and 5.1.1(v)).
//!
//! The app shows Apple's own sheet (`crates/client/ios/TempestApple.swift`)
//! and sends the identity token here: `POST /api/auth/apple
//! {identity_token, nome}`. It is a JWT signed (RS256) by Apple; we check it
//! against Apple's published keys (`appleid.apple.com/auth/keys`, cached an
//! hour, re-fetched at most once a minute on an unknown `kid`), with issuer
//! `https://appleid.apple.com` and our bundle id as audience. The account is
//! the one linked to Apple's `sub` (or a new one, `db::conta_apple`) and the
//! answer is a game session token, exactly like the Google login.
//!
//! `POST /api/account/delete {username, password}` or `{token}` deletes the
//! account (`db::excluir_conta`).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::{extract::State, http::StatusCode, response::IntoResponse, routing::post, Json, Router};
use serde::Deserialize;
use serde_json::json;
use sqlx::postgres::PgPool;

use crate::db;
use crate::google::{aleatorio, hash_do_token, Jwk};

const URL_JWKS: &str = "https://appleid.apple.com/auth/keys";
const EMISSOR: &str = "https://appleid.apple.com";
const JWKS_VALIDADE: Duration = Duration::from_secs(60 * 60);
/// Same as the Google login's session.
const VALIDADE_SESSAO_HORAS: i64 = 12;

#[derive(Clone)]
pub struct AppleState {
    pool: Arc<PgPool>,
    http: reqwest::Client,
    jwks: Arc<Mutex<Option<(Instant, Vec<Jwk>)>>>,
    /// Bundle ids accepted as audience (`APPLE_BUNDLE_IDS`, comma list).
    bundles: Vec<String>,
}

impl AppleState {
    pub fn from_env(pool: Arc<PgPool>) -> Self {
        let bundles = std::env::var("APPLE_BUNDLE_IDS")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(|v| v.split(',').map(|s| s.trim().to_string()).collect())
            .unwrap_or_else(|| vec!["com.brunji.tempest".into(), "com.brunji.tempest.teste".into()]);
        AppleState {
            pool,
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .expect("reqwest"),
            jwks: Arc::new(Mutex::new(None)),
            bundles,
        }
    }

    async fn chaves(&self, forcar: bool) -> Result<Vec<Jwk>, String> {
        {
            let cache = self.jwks.lock().unwrap();
            if let Some((quando, chaves)) = cache.as_ref() {
                let idade = quando.elapsed();
                if idade < JWKS_VALIDADE && !(forcar && idade > Duration::from_secs(60)) {
                    return Ok(chaves.clone());
                }
            }
        }
        #[derive(Deserialize)]
        struct Jwks {
            keys: Vec<Jwk>,
        }
        let jwks: Jwks = self
            .http
            .get(URL_JWKS)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("jwks: {e}"))?
            .json()
            .await
            .map_err(|e| format!("jwks: {e}"))?;
        *self.jwks.lock().unwrap() = Some((Instant::now(), jwks.keys.clone()));
        Ok(jwks.keys)
    }

    async fn valida(&self, token: &str) -> Result<Identidade, String> {
        match valida_token(token, &self.chaves(false).await?, &self.bundles) {
            Err(Erro::ChaveDesconhecida) => {
                valida_token(token, &self.chaves(true).await?, &self.bundles).map_err(|e| format!("{e:?}"))
            }
            r => r.map_err(|e| format!("{e:?}")),
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Identidade {
    pub sub: String,
    pub email: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Erro {
    ChaveDesconhecida,
    Invalido(String),
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    email: Option<String>,
}

/// Signature (RS256 with Apple's key), `iss`, `aud` (one of our bundles) and `exp`.
pub fn valida_token(token: &str, chaves: &[Jwk], bundles: &[String]) -> Result<Identidade, Erro> {
    use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
    let cab = decode_header(token).map_err(|e| Erro::Invalido(format!("cabecalho: {e}")))?;
    if cab.alg != Algorithm::RS256 {
        return Err(Erro::Invalido("alg".into()));
    }
    let kid = cab.kid.ok_or_else(|| Erro::Invalido("sem kid".into()))?;
    let jwk = chaves.iter().find(|k| k.kid == kid).ok_or(Erro::ChaveDesconhecida)?;
    let chave = DecodingKey::from_rsa_components(&jwk.n, &jwk.e).map_err(|e| Erro::Invalido(format!("jwk: {e}")))?;
    let mut v = Validation::new(Algorithm::RS256);
    v.set_audience(bundles);
    v.set_issuer(&[EMISSOR]);
    v.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    v.leeway = 60;
    let c = decode::<Claims>(token, &chave, &v)
        .map_err(|e| Erro::Invalido(format!("{e}")))?
        .claims;
    if c.sub.is_empty() || c.sub.len() > 255 {
        return Err(Erro::Invalido("sub".into()));
    }
    Ok(Identidade { sub: c.sub, email: c.email })
}

pub fn router(state: AppleState) -> Router {
    Router::new()
        .route("/auth/apple", post(entrar))
        .route("/account/delete", post(excluir))
        .with_state(state)
}

#[derive(Deserialize)]
struct PedidoEntrar {
    identity_token: String,
    #[serde(default)]
    nome: String,
}

fn erro(status: StatusCode, msg: &str) -> axum::response::Response {
    (status, Json(json!({ "error": msg }))).into_response()
}

async fn entrar(State(st): State<AppleState>, Json(p): Json<PedidoEntrar>) -> axum::response::Response {
    if p.identity_token.is_empty() || p.identity_token.len() > 8192 {
        return erro(StatusCode::BAD_REQUEST, "invalid token");
    }
    let ident = match st.valida(&p.identity_token).await {
        Ok(i) => i,
        Err(e) => {
            tracing::warn!("login apple recusado: {e}");
            return erro(StatusCode::UNAUTHORIZED, "Could not confirm your Apple account.");
        }
    };
    let nome = Some(p.nome.trim()).filter(|n| !n.is_empty() && n.len() <= 64);
    let (account_id, username) = match db::conta_apple(&st.pool, &ident.sub, ident.email.as_deref(), nome).await {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("login apple: conta: {e:?}");
            return erro(StatusCode::INTERNAL_SERVER_ERROR, "internal error");
        }
    };
    let token = aleatorio(32);
    if let Err(e) = db::grava_token_de_login(&st.pool, account_id, &hash_do_token(&token), VALIDADE_SESSAO_HORAS).await {
        tracing::error!("login apple: token: {e:?}");
        return erro(StatusCode::INTERNAL_SERVER_ERROR, "internal error");
    }
    tracing::info!("login apple ok: conta {account_id} ({username})");
    Json(json!({ "username": username, "token": token })).into_response()
}

#[derive(Deserialize)]
struct PedidoExcluir {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    token: String,
}

async fn excluir(State(st): State<AppleState>, Json(p): Json<PedidoExcluir>) -> axum::response::Response {
    // Who: a live session token (Google/Apple/"remember me"), or the password.
    let conta = if !p.token.is_empty() {
        match db::conta_do_token(&st.pool, &hash_do_token(&p.token)).await {
            Ok(c) => c,
            Err(e) => {
                tracing::error!("excluir conta: {e:?}");
                return erro(StatusCode::INTERNAL_SERVER_ERROR, "internal error");
            }
        }
    } else {
        match db::find_account_by_username(&st.pool, &p.username).await {
            Ok(Some(r)) if crate::auth::verify_password(&r.password_hash, &p.password).unwrap_or(false) => {
                Some((r.id, r.username))
            }
            Ok(_) => None,
            Err(e) => {
                tracing::error!("excluir conta: {e:?}");
                return erro(StatusCode::INTERNAL_SERVER_ERROR, "internal error");
            }
        }
    };
    let Some((id, username)) = conta else {
        return erro(StatusCode::UNAUTHORIZED, "Sign in again to delete your account.");
    };
    if let Err(e) = db::excluir_conta(&st.pool, id).await {
        tracing::error!("excluir conta {id}: {e:?}");
        return erro(StatusCode::INTERNAL_SERVER_ERROR, "internal error");
    }
    tracing::info!("conta excluida a pedido do jogador: {id} ({username})");
    Json(json!({ "ok": true })).into_response()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn token_sem_chave_conhecida_ou_lixo_e_recusado() {
        let bundles = vec!["com.brunji.tempest".to_string()];
        assert!(matches!(valida_token("a.b.c", &[], &bundles), Err(Erro::Invalido(_))));
        // A well-formed RS256 header whose kid we do not have.
        let cab = base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, br#"{"alg":"RS256","kid":"X"}"#);
        let t = format!("{cab}.e30.c2ln");
        assert_eq!(valida_token(&t, &[], &bundles), Err(Erro::ChaveDesconhecida));
    }
}
