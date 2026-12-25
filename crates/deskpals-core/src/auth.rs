//! Compile-time salted PBKDF2-HMAC-SHA256 verification for personal pet codes.

use crate::pet::PetId;
use pbkdf2::pbkdf2_hmac;
use sha2::Sha256;
use subtle::ConstantTimeEq;

#[derive(Debug, Clone, Copy)]
pub(crate) struct CodeHashEntry {
    pub(crate) salt: [u8; 16],
    pub(crate) hash: [u8; 32],
    pub(crate) pet_id: PetId,
}

include!(concat!(env!("OUT_DIR"), "/code_hashes.rs"));

/// Derives a 32-byte PBKDF2-HMAC-SHA256 digest for `code` using `salt` and `iterations`.
pub fn derive_code_hash(code: &str, salt: &[u8; 16], iterations: u32) -> [u8; 32] {
    let mut derived = [0u8; 32];
    pbkdf2_hmac::<Sha256>(code.as_bytes(), salt, iterations, &mut derived);
    derived
}

/// Verifies a personal pet code using exact case-sensitive, constant-time comparison.
pub fn verify_personal_code(input: &str) -> Option<PetId> {
    if input.is_empty() {
        return None;
    }

    let mut matched: Option<PetId> = None;
    for entry in CODE_HASH_ENTRIES {
        let derived = derive_code_hash(input, &entry.salt, CODE_HASH_ITERATIONS);
        if bool::from(derived.ct_eq(&entry.hash)) && matched.is_none() {
            matched = Some(entry.pet_id);
        }
    }
    matched
}

/// Returns `true` when compiled without `DESKPALS_CODE_MAP` using public demo codes.
pub const fn is_using_demo_codes() -> bool {
    USING_DEMO_CODES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_unknown_codes_are_rejected() {
        assert_eq!(verify_personal_code(""), None);
        assert_eq!(verify_personal_code("   "), None);
        assert_eq!(verify_personal_code("unknown_test_code"), None);
    }

    #[test]
    fn demo_codes_verify_exact_case_only() {
        if !is_using_demo_codes() {
            return;
        }
        assert_eq!(
            verify_personal_code("demo_black_dog"),
            Some(PetId::BlackDog)
        );
        assert_eq!(
            verify_personal_code("demo_black_cat"),
            Some(PetId::BlackCat)
        );
        assert_eq!(
            verify_personal_code("demo_brazil_turtle"),
            Some(PetId::BrazilTurtle)
        );
        assert_eq!(verify_personal_code("demo_nemo"), Some(PetId::Nemo));
        assert_eq!(verify_personal_code("demo_fat_cat"), Some(PetId::FatCat));
        assert_eq!(verify_personal_code("demo_kitten"), Some(PetId::Kitten));
        assert_eq!(verify_personal_code("demo_tepig"), Some(PetId::Tepig));
        assert_eq!(verify_personal_code("demo_oshawott"), Some(PetId::Oshawott));

        // Exact case-sensitivity check: altered casing or extra whitespace must fail.
        assert_eq!(verify_personal_code("DEMO_KITTEN"), None);
        assert_eq!(verify_personal_code("Demo_Kitten"), None);
        assert_eq!(verify_personal_code(" demo_kitten"), None);
        assert_eq!(verify_personal_code("DEMO_TEPIG"), None);
        assert_eq!(verify_personal_code("Demo_Oshawott"), None);
    }

    #[test]
    fn derive_code_hash_is_case_sensitive() {
        let salt = [0x42u8; 16];
        let lower = derive_code_hash("casecheck", &salt, 1_000);
        let mixed = derive_code_hash("caseCheck", &salt, 1_000);
        assert_ne!(lower, mixed);
        assert_eq!(mixed, derive_code_hash("caseCheck", &salt, 1_000));
    }
}
