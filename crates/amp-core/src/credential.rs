//! Local control-code comparison, independent of transport and access policy.
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// Compare fixed-size digests so equality does not branch on a matching prefix.
/// This neither authenticates a network peer nor limits authentication attempts.
pub fn matches(expected: &str, supplied: &str) -> bool {
    let expected: [u8; 32] = Sha256::digest(expected.as_bytes()).into();
    let supplied: [u8; 32] = Sha256::digest(supplied.as_bytes()).into();
    expected.ct_eq(&supplied).into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn preserves_exact_code_matching() {
        for code in ["", "code", "longer access code", "\u{e9}"] {
            assert!(super::matches(code, code));
            assert!(!super::matches(code, &format!("{code}x")));
        }
        assert!(!super::matches("code", "Code"));
        assert!(!super::matches("\u{e9}", "e\u{301}"));
    }
}
