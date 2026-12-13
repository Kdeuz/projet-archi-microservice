//! Billets de média (AD-10, AD-27) : JWT EdDSA avec `kid`, `aud` = `media`. Le `jti` de `upload` est à usage unique ; le billet `read` reste réutilisable jusqu'à `exp`.
//! Deux actions : `upload` (avatar, story 1.5) et `read` (export, story 1.9).

use std::{collections::HashMap, sync::Arc};

use jsonwebtoken::{
    Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, decode_header, encode,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    auth::parse_keys,
    error::{Problem, ProblemCode},
};

pub const TICKET_AUDIENCE: &str = "media";
pub const PURPOSE_AVATAR: &str = "avatar";
pub const PURPOSE_SPACE_ICON: &str = "space_icon";
pub const PURPOSE_SPACE_BACKGROUND: &str = "space_background";
pub const ISSUER_IDENTITY: &str = "identity";
pub const ISSUER_CORE: &str = "core";

/// Finalités qu'un émetteur peut signer (AD-10 amendé) : `identity` l'avatar, `core` les images d'espace.
pub fn purpose_allowed(issuer: &str, purpose: &str) -> bool {
    match issuer {
        ISSUER_IDENTITY => purpose == PURPOSE_AVATAR,
        ISSUER_CORE => purpose == PURPOSE_SPACE_ICON || purpose == PURPOSE_SPACE_BACKGROUND,
        _ => false,
    }
}

/// Action du billet et ses champs propres (`contract.yaml`, `media_ticket`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "lowercase")]
pub enum TicketAct {
    Upload {
        purpose: String,
        owner_id: Uuid,
        max_bytes: u64,
        types: Vec<String>,
    },
    Read {
        file_id: Uuid,
    },
}

/// Revendications d'un billet de média : champs communs et action.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TicketClaims {
    pub iss: String,
    pub aud: String,
    pub jti: Uuid,
    pub iat: u64,
    pub exp: u64,
    #[serde(flatten)]
    pub act: TicketAct,
}

fn sign(
    kid: &str,
    key: &EncodingKey,
    issuer: &str,
    act: TicketAct,
    ttl_seconds: u64,
) -> Result<(String, TicketClaims), Problem> {
    let iat = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(Problem::internal)?
        .as_secs();
    let claims = TicketClaims {
        iss: issuer.to_owned(),
        aud: TICKET_AUDIENCE.into(),
        jti: Uuid::now_v7(),
        iat,
        exp: iat + ttl_seconds,
        act,
    };
    let mut header = Header::new(Algorithm::EdDSA);
    header.kid = Some(kid.to_owned());
    let token = encode(&header, &claims, key).map_err(Problem::internal)?;
    Ok((token, claims))
}

/// Signe un billet `upload` ; retourne le jeton et ses revendications (pour `exp`).
#[allow(clippy::too_many_arguments)]
pub fn sign_upload(
    kid: &str,
    key: &EncodingKey,
    issuer: &str,
    purpose: &str,
    owner_id: Uuid,
    max_bytes: u64,
    types: Vec<String>,
    ttl_seconds: u64,
) -> Result<(String, TicketClaims), Problem> {
    sign(
        kid,
        key,
        issuer,
        TicketAct::Upload {
            purpose: purpose.to_owned(),
            owner_id,
            max_bytes,
            types,
        },
        ttl_seconds,
    )
}

/// Signe un billet `read` pour un fichier.
pub fn sign_read(
    kid: &str,
    key: &EncodingKey,
    issuer: &str,
    file_id: Uuid,
    ttl_seconds: u64,
) -> Result<(String, TicketClaims), Problem> {
    sign(kid, key, issuer, TicketAct::Read { file_id }, ttl_seconds)
}

/// Clé de signature d'un émetteur de billets (`CORE_MEDIA_TICKET_PRIVATE_KEY`, PKCS#8 DER en base64).
#[derive(Clone)]
pub struct TicketSigner {
    kid: String,
    key: Arc<EncodingKey>,
}

impl TicketSigner {
    pub fn new(kid: String, pkcs8_der_base64: &str) -> Result<Self, String> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let der = STANDARD
            .decode(pkcs8_der_base64.trim())
            .map_err(|_| "clé de billet : base64 invalide".to_owned())?;
        Ok(Self {
            kid,
            key: Arc::new(EncodingKey::from_ed_der(&der)),
        })
    }

    /// Billet `upload` signé par `issuer`.
    pub fn sign_upload(
        &self,
        issuer: &str,
        purpose: &str,
        owner_id: Uuid,
        max_bytes: u64,
        types: Vec<String>,
        ttl_seconds: u64,
    ) -> Result<(String, TicketClaims), Problem> {
        sign_upload(
            &self.kid,
            &self.key,
            issuer,
            purpose,
            owner_id,
            max_bytes,
            types,
            ttl_seconds,
        )
    }
}

/// Clés publiques des émetteurs par `kid`, lues de `MEDIA_TICKET_PUBLIC_KEYS`.
#[derive(Clone)]
pub struct TicketVerifier {
    keys: Arc<HashMap<String, DecodingKey>>,
}

impl TicketVerifier {
    pub fn from_env_value(list: &str) -> Result<Self, String> {
        let keys = parse_keys(list)?;
        if keys.is_empty() {
            return Err("MEDIA_TICKET_PUBLIC_KEYS est vide".into());
        }
        Ok(Self {
            keys: Arc::new(keys),
        })
    }

    /// Vérifie signature (par `kid`), audience, émetteur et expiration, sans marge.
    /// Tout défaut répond `403 ticket_invalid`.
    pub fn verify(&self, token: &str) -> Result<TicketClaims, Problem> {
        let invalid = || Problem::new(ProblemCode::TicketInvalid);
        let header = decode_header(token).map_err(|_| invalid())?;
        if header.alg != Algorithm::EdDSA {
            return Err(invalid());
        }
        let key = header
            .kid
            .as_deref()
            .and_then(|k| self.keys.get(k))
            .ok_or_else(invalid)?;
        let mut validation = Validation::new(Algorithm::EdDSA);
        validation.leeway = 0;
        validation.set_audience(&[TICKET_AUDIENCE]);
        validation.set_issuer(&["identity", "core"]);
        validation.set_required_spec_claims(&["exp", "aud", "iss", "jti"]);
        decode::<TicketClaims>(token, key, &validation)
            .map(|d| d.claims)
            .map_err(|_| invalid())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use ed25519_dalek::SigningKey;

    fn pair(seed: u8) -> (EncodingKey, String) {
        let key = SigningKey::from_bytes(&[seed; 32]);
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

    fn sign(enc: &EncodingKey, kid: &str, ttl: u64) -> String {
        sign_upload(
            kid,
            enc,
            "identity",
            "avatar",
            Uuid::now_v7(),
            10,
            vec!["image/png".into()],
            ttl,
        )
        .unwrap()
        .0
    }

    fn expired(enc: &EncodingKey, kid: &str) -> String {
        let (_, mut claims) = sign_upload(
            kid,
            enc,
            "identity",
            "avatar",
            Uuid::now_v7(),
            10,
            vec![],
            300,
        )
        .unwrap();
        claims.exp = claims.iat - 10;
        let mut header = Header::new(Algorithm::EdDSA);
        header.kid = Some(kid.to_owned());
        encode(&header, &claims, enc).unwrap()
    }

    #[test]
    fn purposes_follow_the_issuer() {
        assert!(purpose_allowed("identity", "avatar"));
        assert!(!purpose_allowed("identity", "space_icon"));
        assert!(purpose_allowed("core", "space_icon"));
        assert!(purpose_allowed("core", "space_background"));
        assert!(!purpose_allowed("core", "avatar"));
        assert!(!purpose_allowed("core", "export"));
        assert!(!purpose_allowed("other", "avatar"));
    }

    #[test]
    fn accepts_a_valid_ticket() {
        let (enc, public) = pair(1);
        let v = TicketVerifier::from_env_value(&format!("k1={public}")).unwrap();
        let claims = v.verify(&sign(&enc, "k1", 300)).unwrap();
        assert!(matches!(claims.act, TicketAct::Upload { .. }));
        assert_eq!(claims.aud, "media");
    }

    #[test]
    fn read_ticket_round_trips_and_upload_stays_guarded() {
        let (enc, public) = pair(1);
        let v = TicketVerifier::from_env_value(&format!("k1={public}")).unwrap();
        let file_id = Uuid::now_v7();
        let (token, signed) = sign_read("k1", &enc, "identity", file_id, 900).unwrap();
        assert_eq!(signed.exp - signed.iat, 900);
        let claims = v.verify(&token).unwrap();
        assert!(matches!(claims.act, TicketAct::Read { file_id: f } if f == file_id));
        let upload = v.verify(&sign(&enc, "k1", 300)).unwrap();
        assert!(!matches!(upload.act, TicketAct::Read { .. }));
        // Un billet `read` n'est pas un billet `upload` : les champs d'envoi manquent.
        let raw = token.split('.').nth(1).unwrap();
        let json = String::from_utf8(
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(raw)
                .unwrap(),
        )
        .unwrap();
        assert!(json.contains("\"act\":\"read\""));
        assert!(!json.contains("max_bytes"));
    }

    #[test]
    fn rejects_expired_unknown_kid_and_foreign_key() {
        let (enc, public) = pair(1);
        let (other, _) = pair(2);
        let v = TicketVerifier::from_env_value(&format!("k1={public}")).unwrap();
        assert_eq!(
            v.verify(&expired(&enc, "k1")).unwrap_err().code(),
            ProblemCode::TicketInvalid
        );
        assert!(v.verify(&sign(&enc, "k9", 300)).is_err());
        assert!(v.verify(&sign(&other, "k1", 300)).is_err());
    }
}
