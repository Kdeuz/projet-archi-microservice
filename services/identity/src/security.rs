//! Hachage Argon2id, jetons aléatoires, jeton d'accès (INV-12, AD-20, AD-22).

use argon2::{
    Algorithm as Argon2Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier,
    Version,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use common::{Claims, Problem};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Argon2id v19, m=19456 KiB, t=2, p=1 (AD-7).
fn argon2() -> Argon2<'static> {
    let params = Params::new(19456, 2, 1, None).expect("paramètres Argon2 valides");
    Argon2::new(Argon2Algorithm::Argon2id, Version::V0x13, params)
}

/// Hache en Argon2id (chaîne PHC `$argon2id$...`), hors du fil asynchrone.
pub async fn hash_password(password: String) -> Result<String, Problem> {
    tokio::task::spawn_blocking(move || {
        argon2()
            .hash_password(password.as_bytes())
            .map(|h| h.to_string())
            .map_err(|e| Problem::internal(format!("argon2: {e}")))
    })
    .await
    .map_err(Problem::internal)?
}

/// Vérifie un mot de passe contre une chaîne PHC. Faux si la chaîne est illisible.
pub async fn verify_password(password: String, phc: String) -> Result<bool, Problem> {
    tokio::task::spawn_blocking(move || {
        let Ok(parsed) = PasswordHash::new(&phc) else {
            return false;
        };
        argon2()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
    })
    .await
    .map_err(Problem::internal)
}

/// 32 octets aléatoires : (valeur envoyée en base64url, SHA-256 stocké).
pub fn random_token() -> (String, Vec<u8>) {
    let bytes: [u8; 32] = rand::random();
    (
        URL_SAFE_NO_PAD.encode(bytes),
        Sha256::digest(bytes).to_vec(),
    )
}

/// SHA-256 d'un jeton présenté en base64url ; `None` si le texte n'est pas un jeton valide.
pub fn hash_presented_token(token: &str) -> Option<Vec<u8>> {
    let bytes = URL_SAFE_NO_PAD.decode(token.trim()).ok()?;
    if bytes.len() != 32 {
        return None;
    }
    Some(Sha256::digest(bytes).to_vec())
}

pub struct TokenSigner {
    kid: String,
    key: EncodingKey,
    ttl_seconds: u64,
}

impl TokenSigner {
    pub fn new(kid: String, pkcs8_der_base64: &str, ttl_seconds: u64) -> Result<Self, String> {
        let der = base64::engine::general_purpose::STANDARD
            .decode(pkcs8_der_base64.trim())
            .map_err(|_| "IDENTITY_JWT_PRIVATE_KEY : base64 invalide")?;
        Ok(Self {
            kid,
            key: EncodingKey::from_ed_der(&der),
            ttl_seconds,
        })
    }

    pub fn sign(&self, user_id: Uuid, session_id: Uuid) -> Result<String, Problem> {
        let iat = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(Problem::internal)?
            .as_secs();
        let claims = Claims {
            iss: common::auth::ISSUER.into(),
            aud: common::auth::AUDIENCE.into(),
            sub: user_id,
            sid: session_id,
            iat,
            exp: iat + self.ttl_seconds,
        };
        let mut header = Header::new(Algorithm::EdDSA);
        header.kid = Some(self.kid.clone());
        encode(&header, &claims, &self.key).map_err(Problem::internal)
    }

    /// Billet `upload` d'avatar (AD-10) : signé par la même clé, audience `media`.
    pub fn sign_upload_ticket(
        &self,
        owner_id: Uuid,
        max_bytes: u64,
        types: Vec<String>,
        ttl_seconds: u64,
    ) -> Result<(String, common::ticket::TicketClaims), Problem> {
        common::ticket::sign_upload(
            &self.kid,
            &self.key,
            common::auth::ISSUER,
            common::ticket::PURPOSE_AVATAR,
            owner_id,
            max_bytes,
            types,
            ttl_seconds,
        )
    }

    /// Billet `read` d'un fichier (AD-10, export) : même clé, audience `media`.
    pub fn sign_read_ticket(
        &self,
        file_id: Uuid,
        ttl_seconds: u64,
    ) -> Result<(String, common::ticket::TicketClaims), Problem> {
        common::ticket::sign_read(
            &self.kid,
            &self.key,
            common::auth::ISSUER,
            file_id,
            ttl_seconds,
        )
    }
}
