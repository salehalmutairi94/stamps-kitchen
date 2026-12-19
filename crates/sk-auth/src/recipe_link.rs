//! Independent key for replaying a share response without persisting its bearer secret.
use super::*;
use hmac::{Hmac, Mac};
pub struct LinkKey(Zeroizing<[u8; 32]>);
redact!(LinkKey);
impl LinkKey {
    pub fn load() -> Result<Self, AuthError> {
        let mut bytes = Zeroizing::new([0u8; 32]);
        match std::env::var("SK_RECIPE_SHARE_KEY") {
            Ok(s) => {
                let s = Zeroizing::new(s);
                if s.len() != 43
                    || URL_SAFE_NO_PAD.decode_slice(s.as_bytes(), &mut bytes[..]) != Ok(32)
                {
                    return Err(AuthError::InvalidToken);
                }
            }
            Err(std::env::VarError::NotPresent) => {
                getrandom::fill(&mut *bytes).map_err(|_| AuthError::Entropy)?
            }
            Err(_) => return Err(AuthError::InvalidToken),
        }
        Ok(Self(bytes))
    }
    pub fn issue(&self, nonce: &[u8; 16]) -> Zeroizing<String> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.0[..]).expect("fixed length");
        mac.update(b"sk/recipe-link/v1/");
        mac.update(nonce);
        let mut token = Zeroizing::new(String::from("skrl1_"));
        URL_SAFE_NO_PAD.encode_string(mac.finalize().into_bytes(), &mut token);
        token
    }
}
pub fn digest(raw: &str) -> [u8; 32] {
    Sha256::digest(raw.as_bytes()).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_and_scoped() {
        let secret = LinkKey(Zeroizing::new([1; 32]));
        let other = LinkKey(Zeroizing::new([2; 32]));
        let token = secret.issue(&[9; 16]);
        assert_eq!(token.len(), 49);
        assert!(token.starts_with("skrl1_"));
        assert_eq!(digest(&token), digest(&secret.issue(&[9; 16])));
        assert_ne!(digest(&token), digest(&secret.issue(&[8; 16])));
        assert_ne!(digest(&token), digest(&other.issue(&[9; 16])));
        assert_eq!(format!("{secret:?}"), "LinkKey([REDACTED])");
    }
}
