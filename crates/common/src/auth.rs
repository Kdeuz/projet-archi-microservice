//! Vérification du jeton d'accès EdDSA (AD-20) et extracteur axum.

use std::{collections::HashMap, sync::Arc};

use axum::{
    extract::{FromRef, FromRequestParts},
    http::{HeaderMap, header, request::Parts},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{Problem, ProblemCode};

pub const ISSUER: &str = "identity";
pub const AUDIENCE: &str = "messagerie";
pub const ACCESS_COOKIE: &str = "access_token";

/// Revendications du jeton d'accès (`contract.yaml`, `access_token.claims`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub iss: String,
    pub aud: String,
    pub sub: Uuid,
    pub sid: Uuid,
    pub iat: u64,
    pub exp: u64,
}

/// Clés publiques par `kid`, lues de `IDENTITY_JWT_PUBLIC_KEYS` (`kid1=<base64>,kid2=...`).
#[derive(Clone)]
pub struct TokenVerifier {
    keys: Arc<HashMap<String, DecodingKey>>,
}

impl TokenVerifier {
    /// `list` : `kid=<clé publique Ed25519 brute de 32 octets, base64>`, séparés par des virgules.
    pub fn from_env_value(list: &str) -> Result<Self, String> {
        let keys = parse_keys(list)?;
        if keys.is_empty() {
            return Err("IDENTITY_JWT_PUBLIC_KEYS est vide".into());
        }
        Ok(Self {
            keys: Arc::new(keys),
        })
    }

    /// Vérifie signature (par `kid`), `iss`, `aud` et `exp`, sans marge.
    pub fn verify(&self, token: &str) -> Result<Claims, Problem> {
        self.verify_with(token, true)
    }

    /// Mêmes contrôles que `verify`, sauf `exp` : l'appelant compare `exp` à l'heure. Sert à
    /// distinguer un jeton expiré (`4001`) d'un jeton invalide (`401`) à l'ouverture d'un WebSocket.
    pub fn verify_ignoring_expiry(&self, token: &str) -> Result<Claims, Problem> {
        self.verify_with(token, false)
    }

    fn verify_with(&self, token: &str, check_exp: bool) -> Result<Claims, Problem> {
        let unauth = || Problem::new(ProblemCode::Unauthenticated);
        let header = decode_header(token).map_err(|_| unauth())?;
        if header.alg != Algorithm::EdDSA {
            return Err(unauth());
        }
        let key = header
            .kid
            .as_deref()
            .and_then(|k| self.keys.get(k))
            .ok_or_else(unauth)?;
        let mut validation = Validation::new(Algorithm::EdDSA);
        validation.leeway = 0;
        validation.validate_exp = check_exp;
        validation.set_audience(&[AUDIENCE]);
        validation.set_issuer(&[ISSUER]);
        validation.set_required_spec_claims(&["exp", "aud", "iss", "sub"]);
        decode::<Claims>(token, key, &validation)
            .map(|d| d.claims)
            .map_err(|_| unauth())
    }
}

/// Parse `kid=<clé publique brute en base64>,...` ; partagé avec les billets de média.
pub(crate) fn parse_keys(list: &str) -> Result<HashMap<String, DecodingKey>, String> {
    let mut keys = HashMap::new();
    for entry in list.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        let (kid, key) = entry
            .split_once('=')
            .ok_or("entrée de la liste de clés sans '='")?;
        let raw = STANDARD
            .decode(key.trim())
            .map_err(|_| "clé publique non base64")?;
        if raw.len() != 32 {
            return Err("clé publique Ed25519 : 32 octets attendus".into());
        }
        keys.insert(kid.trim().to_owned(), DecodingKey::from_ed_der(&raw));
    }
    Ok(keys)
}

/// Utilisateur authentifié par le cookie `access_token`.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: Uuid,
    pub session_id: Uuid,
}

impl<S> FromRequestParts<S> for AuthUser
where
    S: Send + Sync,
    TokenVerifier: FromRef<S>,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let verifier = TokenVerifier::from_ref(state);
        let token = cookie_value(&parts.headers, ACCESS_COOKIE)
            .ok_or_else(|| Problem::new(ProblemCode::Unauthenticated).into_response())?;
        let claims = verifier
            .verify(&token)
            .map_err(IntoResponse::into_response)?;
        Ok(Self {
            user_id: claims.sub,
            session_id: claims.sid,
        })
    }
}

/// Valeur d'un cookie de la requête.
pub fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use ed25519_dalek::SigningKey;
    use jsonwebtoken::{EncodingKey, Header, encode};

    const KID: &str = "k1";

    fn signing(seed: u8) -> (EncodingKey, String) {
        let key = SigningKey::from_bytes(&[seed; 32]);
        // PKCS#8 v1 d'une clé Ed25519 : préfixe fixe + graine de 32 octets.
        let mut der = vec![
            0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22,
            0x04, 0x20,
        ];
        der.extend_from_slice(&[seed; 32]);
        (
            EncodingKey::from_ed_der(&der),
            STANDARD.encode(key.verifying_key().to_bytes()),
        )
    }

    fn now() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    fn claims(aud: &str, exp_offset: i64) -> Claims {
        Claims {
            iss: ISSUER.into(),
            aud: aud.into(),
            sub: Uuid::now_v7(),
            sid: Uuid::now_v7(),
            iat: now(),
            exp: (now() as i64 + exp_offset) as u64,
        }
    }

    fn token(enc: &EncodingKey, kid: &str, c: &Claims) -> String {
        let mut h = Header::new(Algorithm::EdDSA);
        h.kid = Some(kid.into());
        encode(&h, c, enc).unwrap()
    }

    fn verifier(pub_b64: &str) -> TokenVerifier {
        TokenVerifier::from_env_value(&format!("{KID}={pub_b64}")).unwrap()
    }

    #[test]
    fn accepts_a_valid_token() {
        let (enc, public) = signing(7);
        let c = claims(AUDIENCE, 900);
        let got = verifier(&public).verify(&token(&enc, KID, &c)).unwrap();
        assert_eq!(got.sub, c.sub);
        assert_eq!(got.sid, c.sid);
    }

    #[test]
    fn rejects_an_expired_token() {
        let (enc, public) = signing(7);
        let t = token(&enc, KID, &claims(AUDIENCE, -1));
        let err = verifier(&public).verify(&t).unwrap_err();
        assert_eq!(err.code(), ProblemCode::Unauthenticated);
    }

    #[test]
    fn ignoring_expiry_accepts_an_expired_token_but_nothing_else() {
        let (enc, public) = signing(7);
        let v = verifier(&public);
        let expired = claims(AUDIENCE, -60);
        let got = v
            .verify_ignoring_expiry(&token(&enc, KID, &expired))
            .unwrap();
        assert_eq!(got.exp, expired.exp);
        assert!(
            v.verify_ignoring_expiry(&token(&enc, "autre", &expired))
                .is_err()
        );
        assert!(
            v.verify_ignoring_expiry(&token(&enc, KID, &claims("media", -60)))
                .is_err()
        );
    }

    #[test]
    fn rejects_an_unknown_kid() {
        let (enc, public) = signing(7);
        let t = token(&enc, "autre", &claims(AUDIENCE, 900));
        let err = verifier(&public).verify(&t).unwrap_err();
        assert_eq!(err.code(), ProblemCode::Unauthenticated);
    }

    #[test]
    fn rejects_a_wrong_audience() {
        let (enc, public) = signing(7);
        let t = token(&enc, KID, &claims("media", 900));
        let err = verifier(&public).verify(&t).unwrap_err();
        assert_eq!(err.code(), ProblemCode::Unauthenticated);
    }

    #[test]
    fn rejects_a_signature_from_another_key() {
        let (enc, _) = signing(7);
        let (_, other_public) = signing(9);
        let t = token(&enc, KID, &claims(AUDIENCE, 900));
        assert!(verifier(&other_public).verify(&t).is_err());
    }

    #[test]
    fn selects_the_key_by_kid_among_several() {
        let (enc, public) = signing(7);
        let (_, other_public) = signing(9);
        let v =
            TokenVerifier::from_env_value(&format!("old={other_public},{KID}={public}")).unwrap();
        assert!(v.verify(&token(&enc, KID, &claims(AUDIENCE, 900))).is_ok());
    }
}
