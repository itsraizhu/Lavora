use argon2::password_hash::SaltString;
use argon2::{Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier, Version};
use sha2::{Digest, Sha256};

use lavora_application::{
    ApplicationError, BoxFuture, GeneratedSessionToken, PasswordHasherPort, SessionTokenPort,
};
use lavora_domain::SessionId;

use crate::InfrastructureError;

const MIN_SESSION_SECRET_LEN: usize = 32;
const SESSION_TOKEN_BYTES: usize = 32;
const ARGON2_SALT_BYTES: usize = 16;

#[derive(Clone)]
pub struct Argon2PasswordHasher {
    dummy_hash: String,
}

impl Argon2PasswordHasher {
    pub fn new() -> Result<Self, InfrastructureError> {
        let dummy_hash = hash_password_sync("lavora-dummy-timing-guard-password")
            .map_err(InfrastructureError::Security)?;
        Ok(Self { dummy_hash })
    }
}

fn argon2_instance() -> Argon2<'static> {
    Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::default())
}

fn hash_password_sync(plain_password: &str) -> Result<String, String> {
    let mut salt_bytes = [0u8; ARGON2_SALT_BYTES];
    getrandom::fill(&mut salt_bytes).map_err(|err| format!("salt RNG failed: {err}"))?;
    let salt = SaltString::encode_b64(&salt_bytes)
        .map_err(|err| format!("salt encoding failed: {err}"))?;

    argon2_instance()
        .hash_password(plain_password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|err| format!("argon2id hash failed: {err}"))
}

fn verify_password_sync(plain_password: &str, password_hash: &str) -> Result<bool, String> {
    let parsed = PasswordHash::new(password_hash)
        .map_err(|err| format!("stored password hash parse failed: {err}"))?;

    match argon2_instance().verify_password(plain_password.as_bytes(), &parsed) {
        Ok(()) => Ok(true),
        Err(argon2::password_hash::Error::Password) => Ok(false),
        Err(err) => Err(format!("argon2id verify failed: {err}")),
    }
}

impl PasswordHasherPort for Argon2PasswordHasher {
    fn hash_password<'a>(
        &'a self,
        plain_password: &'a str,
    ) -> BoxFuture<'a, Result<String, ApplicationError>> {
        let password = plain_password.to_owned();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || hash_password_sync(&password))
                .await
                .map_err(|err| ApplicationError::Internal(format!("hash worker failed: {err}")))?
                .map_err(ApplicationError::Internal)
        })
    }

    fn verify_password<'a>(
        &'a self,
        plain_password: &'a str,
        password_hash: &'a str,
    ) -> BoxFuture<'a, Result<bool, ApplicationError>> {
        let password = plain_password.to_owned();
        let stored_hash = password_hash.to_owned();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || verify_password_sync(&password, &stored_hash))
                .await
                .map_err(|err| ApplicationError::Internal(format!("verify worker failed: {err}")))?
                .map_err(ApplicationError::Internal)
        })
    }

    fn verify_dummy<'a>(
        &'a self,
        plain_password: &'a str,
    ) -> BoxFuture<'a, Result<(), ApplicationError>> {
        let password = plain_password.to_owned();
        let dummy = self.dummy_hash.clone();
        Box::pin(async move {
            let _ =
                tokio::task::spawn_blocking(move || verify_password_sync(&password, &dummy)).await;
            Ok(())
        })
    }
}

#[derive(Clone)]
pub struct HmacSessionTokenService {
    secret: Vec<u8>,
}

impl HmacSessionTokenService {
    pub fn new(secret: &str) -> Result<Self, InfrastructureError> {
        if secret.len() < MIN_SESSION_SECRET_LEN {
            return Err(InfrastructureError::Security(format!(
                "SESSION_SECRET must be at least {MIN_SESSION_SECRET_LEN} bytes"
            )));
        }
        Ok(Self {
            secret: secret.as_bytes().to_vec(),
        })
    }
}

/// RFC 2104 HMAC-SHA256 implemented directly over `sha2::Sha256`.
fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK_SIZE: usize = 64;
    let mut key_block = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let hashed_key = Sha256::digest(key);
        key_block[..32].copy_from_slice(&hashed_key);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; BLOCK_SIZE];
    let mut opad = [0x5cu8; BLOCK_SIZE];
    for idx in 0..BLOCK_SIZE {
        ipad[idx] ^= key_block[idx];
        opad[idx] ^= key_block[idx];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(message);
    let inner_digest = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_digest);
    let result = outer.finalize();

    let mut out = [0u8; 32];
    out.copy_from_slice(&result);
    out
}

fn constant_time_eq_32(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for idx in 0..32 {
        diff |= a[idx] ^ b[idx];
    }
    diff == 0
}

impl SessionTokenPort for HmacSessionTokenService {
    fn generate_token(&self) -> Result<GeneratedSessionToken, ApplicationError> {
        let mut bytes = [0u8; SESSION_TOKEN_BYTES];
        getrandom::fill(&mut bytes)
            .map_err(|err| ApplicationError::Internal(format!("session RNG failed: {err}")))?;
        let raw_token = hex::encode(bytes);
        let token_hash = self.hash_token(&raw_token);
        Ok(GeneratedSessionToken {
            raw_token,
            token_hash,
        })
    }

    fn hash_token(&self, raw_token: &str) -> String {
        hex::encode(Sha256::digest(raw_token.as_bytes()))
    }

    fn derive_csrf_token(&self, session_id: SessionId, token_hash: &str) -> String {
        let payload = format!("{session_id}:{token_hash}");
        hex::encode(hmac_sha256(&self.secret, payload.as_bytes()))
    }

    fn verify_csrf_token(&self, session_id: SessionId, token_hash: &str, candidate: &str) -> bool {
        let Ok(candidate_bytes) = hex::decode(candidate) else {
            return false;
        };
        let Ok(candidate_arr): Result<[u8; 32], _> = candidate_bytes.try_into() else {
            return false;
        };
        let payload = format!("{session_id}:{token_hash}");
        let expected = hmac_sha256(&self.secret, payload.as_bytes());
        constant_time_eq_32(&expected, &candidate_arr)
    }
}

#[cfg(test)]
mod tests {
    use lavora_application::{PasswordHasherPort, SessionTokenPort};
    use lavora_domain::SessionId;

    use super::{Argon2PasswordHasher, HmacSessionTokenService, hmac_sha256};

    #[test]
    fn hmac_sha256_matches_rfc_4231_test_vector_2() {
        let digest = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            hex::encode(digest),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[tokio::test]
    async fn argon2id_hashes_with_unique_salts_and_verifies()
    -> Result<(), Box<dyn std::error::Error>> {
        let hasher = Argon2PasswordHasher::new()?;
        let hash_1 = hasher.hash_password("LavoraSecret123!").await?;
        let hash_2 = hasher.hash_password("LavoraSecret123!").await?;

        assert!(hash_1.starts_with("$argon2id$v=19$"));
        assert_ne!(hash_1, hash_2);
        assert!(hasher.verify_password("LavoraSecret123!", &hash_1).await?);
        assert!(!hasher.verify_password("WrongPassword!", &hash_1).await?);
        hasher.verify_dummy("any-password").await?;
        Ok(())
    }

    #[test]
    fn session_token_and_csrf_verification_work() -> Result<(), Box<dyn std::error::Error>> {
        assert!(HmacSessionTokenService::new("too-short").is_err());

        let service = HmacSessionTokenService::new("0123456789abcdef0123456789abcdef")?;
        let generated = service.generate_token()?;
        assert_eq!(generated.raw_token.len(), 64);
        assert_eq!(generated.token_hash.len(), 64);
        assert_ne!(generated.raw_token, generated.token_hash);
        assert_eq!(
            service.hash_token(&generated.raw_token),
            generated.token_hash
        );

        let sid = SessionId::new();
        let csrf = service.derive_csrf_token(sid, &generated.token_hash);
        assert!(service.verify_csrf_token(sid, &generated.token_hash, &csrf));
        assert!(!service.verify_csrf_token(sid, &generated.token_hash, "00".repeat(32).as_str()));
        assert!(!service.verify_csrf_token(SessionId::new(), &generated.token_hash, &csrf));
        Ok(())
    }
}
