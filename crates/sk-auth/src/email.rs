//! Email credentials are distinct from invitation, access and refresh credentials.
use super::*;
use hmac::{Hmac, Mac};

pub struct EmailKey(pub(crate) Zeroizing<[u8; 32]>);
redact!(EmailKey);
pub struct EmailToken(Zeroizing<String>);
redact!(EmailToken);

impl EmailKey {
    /// Stable local key for restart tests. Never use the pickup credential here.
    pub fn from_local_secret(input: String) -> Option<Self> {
        let value = Zeroizing::new(input);
        let mut bytes = Zeroizing::new([0; 32]);
        if value.len() != 43
            || URL_SAFE_NO_PAD.decode_slice(value.as_bytes(), &mut bytes[..]) != Ok(32)
        {
            return None;
        }
        Some(Self(bytes))
    }

    pub fn random() -> Result<Self, AuthError> {
        let mut bytes = Zeroizing::new([0; 32]);
        getrandom::fill(&mut *bytes).map_err(|_| AuthError::Entropy)?;
        Ok(Self(bytes))
    }

    // Pending delivery can be reconstructed only with the local secret.
    pub fn derive(&self, account: &[u8; 16], nonce: &[u8; 16]) -> EmailToken {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.0[..]).expect("fixed HMAC key");
        mac.update(b"sk/email-verification/v1/");
        mac.update(account);
        mac.update(nonce);
        let value = Zeroizing::new(<[u8; 32]>::from(mac.finalize().into_bytes()));
        let mut wire = Zeroizing::new(String::with_capacity(48));
        wire.push_str("ske1_");
        URL_SAFE_NO_PAD.encode_string(&value[..], &mut wire);
        EmailToken(wire)
    }
}
impl EmailToken {
    pub fn parse(input: String) -> Result<Self, AuthError> {
        let wire = Zeroizing::new(input);
        let value = wire.strip_prefix("ske1_").ok_or(AuthError::InvalidToken)?;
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
    fn local_restart_key() {
        let load = || EmailKey::from_local_secret(URL_SAFE_NO_PAD.encode([42; 32])).unwrap();
        let token = || load().derive(&[1; 16], &[2; 16]).digest();
        assert!(token().for_storage() == token().for_storage());
        assert!(EmailKey::from_local_secret("bad".into()).is_none());
    }
    #[test]
    fn binding_and_redaction() {
        let key = EmailKey::random().unwrap();
        let token = key.derive(&[1; 16], &[2; 16]);
        assert_eq!(format!("{key:?}"), "EmailKey([REDACTED])");
        assert_eq!(format!("{token:?}"), "EmailToken([REDACTED])");
        let same = |other: EmailToken| token.expose_for_delivery() == other.expose_for_delivery();
        assert!(same(key.derive(&[1; 16], &[2; 16])));
        assert!(!same(key.derive(&[0; 16], &[2; 16])));
        assert!(!same(key.derive(&[1; 16], &[0; 16])));
        assert!(!same(
            EmailKey::random().unwrap().derive(&[1; 16], &[2; 16])
        ));
    }
    #[test]
    fn email_wire_format() {
        let t = EmailKey::random().unwrap().derive(&[0; 16], &[1; 16]);
        let s = t.expose_for_delivery();
        let parsed = EmailToken::parse(s.into()).unwrap();
        assert!(parsed.digest().for_storage() == t.digest().for_storage());
        for p in [Purpose::Access, Purpose::Refresh] {
            assert!(Token::parse(p, s.into()).is_err());
            assert!(
                EmailToken::parse(Token::issue(p).unwrap().expose_for_delivery().into()).is_err()
            );
        }
        assert!(invitations::InvitationToken::parse(s.into()).is_err());
        for bad in [
            format!("{s}="),
            s[..47].to_owned(),
            format!("{}B", &s[..47]),
            s.replace("ske1_", "ski1_"),
        ] {
            assert!(EmailToken::parse(bad).is_err());
        }
    }
}
