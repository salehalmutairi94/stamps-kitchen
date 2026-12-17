//! Separate operator credential for the opt-in development mailbox.
use super::*;
use hmac::{Hmac, Mac};

pub struct MailboxKey(Zeroizing<[u8; 32]>);
redact!(MailboxKey);

impl MailboxKey {
    pub fn parse(input: String) -> Option<Self> {
        let text = Zeroizing::new(input);
        let mut bytes = Zeroizing::new([0; 32]);
        if text.len() != 43
            || URL_SAFE_NO_PAD.decode_slice(text.as_bytes(), &mut bytes[..]) != Ok(32)
        {
            return None;
        }
        Some(Self(bytes))
    }

    pub fn accepts(&self, candidate: &str) -> bool {
        let Some(other) = Self::parse(candidate.to_owned()) else {
            return false;
        };
        let tag = |key: &Self| {
            let mut mac = Hmac::<Sha256>::new_from_slice(&key.0[..]).expect("fixed key size");
            mac.update(b"sk/dev-mailbox/v1");
            mac
        };
        tag(self)
            .verify_slice(&tag(&other).finalize().into_bytes())
            .is_ok()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn operator_key_is_separate() {
        let valid = URL_SAFE_NO_PAD.encode([1; 32]);
        let key = MailboxKey::parse(valid.clone()).unwrap();
        assert!(key.accepts(&valid));
        assert!(!key.accepts(&URL_SAFE_NO_PAD.encode([2; 32])));
        assert!(!key.accepts(&format!("{valid}=")));
        assert!(!key.accepts(""));
        assert_eq!(format!("{key:?}"), "MailboxKey([REDACTED])");
    }
}
