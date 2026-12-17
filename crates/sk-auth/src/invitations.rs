//! Separate invitation credentials from login and refresh tokens.
use super::*;
use hmac::{Hmac, Mac};

pub struct DeliveryKey(Zeroizing<[u8; 32]>);
redact!(DeliveryKey);
pub struct InvitationToken(Zeroizing<String>);
redact!(InvitationToken);

impl DeliveryKey {
    pub fn random() -> Result<Self, AuthError> {
        let mut key = Zeroizing::new([0; 32]);
        getrandom::fill(&mut *key).map_err(|_| AuthError::Entropy)?;
        Ok(Self(key))
    }

    // The development inbox can reconstruct a token without storing its plaintext.
    pub fn derive(&self, id: &[u8; 16]) -> InvitationToken {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.0[..]).expect("fixed-length HMAC key");
        mac.update(b"sk/household-invitation/v1/");
        mac.update(id);
        let bytes = Zeroizing::new(<[u8; 32]>::from(mac.finalize().into_bytes()));
        let mut wire = Zeroizing::new(String::with_capacity(48));
        wire.push_str("ski1_");
        URL_SAFE_NO_PAD.encode_string(&bytes[..], &mut wire);
        InvitationToken(wire)
    }
}

impl InvitationToken {
    pub fn parse(raw: String) -> Result<Self, AuthError> {
        let raw = Zeroizing::new(raw);
        let value = raw.strip_prefix("ski1_").ok_or(AuthError::InvalidToken)?;
        let mut bytes = Zeroizing::new([0u8; 32]);
        if value.len() != 43 || URL_SAFE_NO_PAD.decode_slice(value, &mut bytes[..]) != Ok(32) {
            return Err(AuthError::InvalidToken);
        }
        Ok(Self(raw))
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
    fn bound_to_key_and_invitation() {
        let k = DeliveryKey::random().unwrap();
        let token = k.derive(&[0; 16]);
        assert_eq!(
            token.expose_for_delivery(),
            k.derive(&[0; 16]).expose_for_delivery()
        );
        assert_ne!(
            token.expose_for_delivery(),
            k.derive(&[1; 16]).expose_for_delivery()
        );
        assert_ne!(
            token.expose_for_delivery(),
            DeliveryKey::random()
                .unwrap()
                .derive(&[0; 16])
                .expose_for_delivery()
        );
        assert_eq!(format!("{token:?}"), "InvitationToken([REDACTED])");
        assert_eq!(format!("{k:?}"), "DeliveryKey([REDACTED])");
    }
    #[test]
    fn purpose_and_canonical_encoding() {
        let t = DeliveryKey::random().unwrap().derive(&[5; 16]);
        let s = t.expose_for_delivery();
        assert_eq!(
            InvitationToken::parse(s.into())
                .unwrap()
                .digest()
                .for_storage(),
            t.digest().for_storage()
        );
        for p in [Purpose::Access, Purpose::Refresh] {
            assert!(Token::parse(p, s.into()).is_err());
            assert!(
                InvitationToken::parse(Token::issue(p).unwrap().expose_for_delivery().into())
                    .is_err()
            );
        }
        for bad in [
            format!("{s}="),
            s[..47].to_owned(),
            format!("{}B", &s[..47]),
        ] {
            assert!(InvitationToken::parse(bad).is_err())
        }
    }
}
