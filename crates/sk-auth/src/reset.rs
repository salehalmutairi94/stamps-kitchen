//! Domain-separated local recovery credentials.
use super::email::EmailKey;
use super::*;
use hmac::{Hmac, Mac};
pub struct ResetToken(Zeroizing<String>);
redact!(ResetToken);

impl EmailKey {
    // Pending delivery can be reconstructed only with the local secret.
    pub fn derive_reset(&self, account: &[u8; 16], nonce: &[u8; 16]) -> ResetToken {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.0[..]).expect("fixed HMAC key");
        mac.update(b"sk/password-reset/v1/");
        mac.update(account);
        mac.update(nonce);
        let value = Zeroizing::new(<[u8; 32]>::from(mac.finalize().into_bytes()));
        let mut wire = Zeroizing::new(String::with_capacity(48));
        wire.push_str("skp1_");
        URL_SAFE_NO_PAD.encode_string(&value[..], &mut wire);
        ResetToken(wire)
    }
}
impl ResetToken {
    pub fn parse(input: String) -> Result<Self, AuthError> {
        let wire = Zeroizing::new(input);
        let value = wire.strip_prefix("skp1_").ok_or(AuthError::InvalidToken)?;
        let mut decoded = Zeroizing::new([0u8; 32]);
        if value.len() != 43 || URL_SAFE_NO_PAD.decode_slice(value, &mut decoded[..]) != Ok(32) {
            return Err(AuthError::InvalidToken);
        }
        Ok(Self(wire))
    }
    pub fn digest(&self) -> TokenDigest {
        TokenDigest(Sha256::digest(self.0.as_bytes()).into())
    }
    pub fn expose_for_delivery(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reset_domain() {
        let key = EmailKey::random().unwrap();
        let reset = key.derive_reset(&[1; 16], &[2; 16]);
        let verify = key.derive(&[1; 16], &[2; 16]);
        let wire = reset.expose_for_delivery();
        assert!(ResetToken::parse(wire.into()).is_ok());
        for purpose in [Purpose::Access, Purpose::Refresh] {
            assert!(Token::parse(purpose, wire.into()).is_err());
        }
        assert!(email::EmailToken::parse(wire.into()).is_err());
        assert!(ResetToken::parse(verify.expose_for_delivery().into()).is_err());
        assert!(wire[5..] != verify.expose_for_delivery()[5..]);
        assert_eq!(format!("{reset:?}"), "ResetToken([REDACTED])");
    }
}
