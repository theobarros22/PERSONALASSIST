//! The owner proof (public #958). The app that started the brain hands it a
//! random token in FREEFALL_OWNER_TOKEN and keeps it. The token never crosses
//! the socket: session.create carries a fresh nonce and
//! HMAC-SHA256(token, "freefall owner app\n" + nonce), and the brain answers
//! HMAC-SHA256(token, "freefall owner brain\n" + nonce) in session.created, so
//! each side proves it holds the token. Same labels as the Python brain
//! (freefall.server.OWNER_APP_ROLE / OWNER_BRAIN_ROLE).

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

pub const APP_ROLE: &[u8] = b"freefall owner app\n";
pub const BRAIN_ROLE: &[u8] = b"freefall owner brain\n";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn mac(token: &str, role: &[u8], nonce: &str) -> Hmac<Sha256> {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(token.as_bytes()).expect("HMAC takes any key length");
    mac.update(role);
    mac.update(nonce.as_bytes());
    mac
}

/// A fresh nonce: 32 random bytes as 64 hex characters (the brain takes
/// 32 to 128 ASCII letters and digits).
pub fn nonce() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("no random owner nonce: {e}"))?;
    Ok(hex(&bytes))
}

/// Lowercase hex HMAC-SHA256(token, role + nonce).
pub fn proof(token: &str, role: &[u8], nonce: &str) -> String {
    hex(&mac(token, role, nonce).finalize().into_bytes())
}

/// Whether `answer` is the brain's half for `nonce`, compared in constant time.
pub fn brain_answered(token: &str, nonce: &str, answer: Option<&str>) -> bool {
    let Some(answer) = answer.filter(|a| a.len() == 64 && a.is_ascii()) else {
        return false;
    };
    let raw: Option<Vec<u8>> = (0..64)
        .step_by(2)
        .map(|i| u8::from_str_radix(&answer[i..i + 2], 16).ok())
        .collect();
    raw.is_some_and(|raw| mac(token, BRAIN_ROLE, nonce).verify_slice(&raw).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proof_matches_the_python_brain() {
        // freefall.server.owner_proof("k" * 32, OWNER_APP_ROLE, "n" * 32)
        assert_eq!(
            proof(&"k".repeat(32), APP_ROLE, &"n".repeat(32)),
            "3890ee4c32465ed50628986a4f559e53dcce93894c371aa25e5736ab29614326"
        );
    }

    #[test]
    fn the_brains_answer_is_checked_and_roles_do_not_swap() {
        let (t, n) = ("k".repeat(32), "n".repeat(32));
        let brain = proof(&t, BRAIN_ROLE, &n);
        assert!(brain_answered(&t, &n, Some(&brain)));
        assert!(
            !brain_answered(&t, &n, Some(&proof(&t, APP_ROLE, &n))),
            "the app's own proof replayed"
        );
        assert!(!brain_answered(&t, &n, None));
        assert!(!brain_answered(&t, &n, Some("zz")));
        assert!(!brain_answered(&t, &n, Some(&"é".repeat(32))));
        assert!(!brain_answered(&"j".repeat(32), &n, Some(&brain)));
    }

    #[test]
    fn nonces_are_fresh_hex() {
        let (a, b) = (nonce().unwrap(), nonce().unwrap());
        assert_eq!(a.len(), 64);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }
}
