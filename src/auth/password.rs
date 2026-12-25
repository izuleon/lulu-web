//! Password rules and argon2id hashing.

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;

use crate::error::ValidationError;

/// Minimum password length.
pub const MIN_LEN: usize = 8;
/// Maximum password length (keeps hashing cheap enough to not be a DoS).
pub const MAX_LEN: usize = 256;

/// Checks the password rules. `field` is used in the error.
///
/// ```
/// use hoopoe_cms::auth::password::check_rules;
/// assert!(check_rules("new_password", "short").is_err());
/// assert!(check_rules("new_password", "long-enough-pass").is_ok());
/// ```
pub fn check_rules(field: &str, password: &str) -> Result<(), ValidationError> {
    let n = password.chars().count();
    if n < MIN_LEN {
        return Err(ValidationError::single(
            field,
            format!("Password must be at least {MIN_LEN} characters."),
        ));
    }
    if n > MAX_LEN {
        return Err(ValidationError::single(
            field,
            format!("Password must be at most {MAX_LEN} characters."),
        ));
    }
    Ok(())
}

/// Hashes with argon2id and a random salt. Returns a PHC string.
pub fn hash(password: &str) -> anyhow::Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| anyhow::anyhow!("argon2 hashing failed: {e}"))
}

/// Constant-time verification against a stored PHC string. A malformed hash
/// verifies as `false` (and is logged by the caller), never as `true`.
pub fn verify(password: &str, phc: &str) -> bool {
    match PasswordHash::new(phc) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

/// A valid hash of a random string. Verifying against it when the user does
/// not exist keeps login timing the same for unknown usernames.
pub fn dummy_hash() -> &'static str {
    static DUMMY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DUMMY.get_or_init(|| {
        // Hashing a constant cannot fail in practice; if it somehow does, an
        // unparsable string still makes `verify` return false.
        hash("dummy-password-for-timing").unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_verify_round_trip() {
        let h = hash("correct horse battery").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify("correct horse battery", &h));
        assert!(!verify("wrong", &h));
    }

    #[test]
    fn hashes_are_salted() {
        assert_ne!(
            hash("same-password").unwrap(),
            hash("same-password").unwrap()
        );
    }

    #[test]
    fn malformed_hash_never_verifies() {
        assert!(!verify("anything", "plaintext-password"));
        assert!(!verify("", ""));
        assert!(!verify("x", dummy_hash()));
    }

    #[test]
    fn rules() {
        assert!(check_rules("p", "1234567").is_err());
        assert!(check_rules("p", "12345678").is_ok());
        assert!(check_rules("p", &"x".repeat(MAX_LEN + 1)).is_err());
        let err = check_rules("new_password", "x").unwrap_err();
        assert_eq!(err.fields[0].field, "new_password");
    }
}
