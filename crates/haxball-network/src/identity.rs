//! HaxBall identity (ECDSA P-256) and challenge signing.
//!
//! The key is serialized as `idkey.<x>.<y>.<d>` where `x`, `y` and `d` are
//! the JWK coordinates encoded in base64url without padding, exactly like
//! `crypto.subtle.exportKey('jwk', ...)` in the web client.
//!
//! To the room challenge `[varint len][challenge]` the client responds
//! with the `auth` blob:
//!
//! ```text
//! auth = [u8 1][u16 BE len(signed)][signed][raw 64-byte signature]
//! signed = [str x][str y][challenge]
//! ```

use crate::FrameWriter;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use haxball_core::{ErrorCode, HaxError, HaxResult};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::elliptic_curve::Generate;
use std::sync::Arc;

/// Prefix of the serialized key.
pub const ID_KEY_PREFIX: &str = "idkey";

/// HaxBall identity (ECDSA P-256 key).
#[derive(Clone)]
pub struct Identity {
    /// Public x coordinate (base64url, 32 bytes).
    pub x: String,
    /// Public y coordinate (base64url, 32 bytes).
    pub y: String,
    /// Private scalar d (base64url, 32 bytes).
    pub d: String,
    signing_key: Arc<SigningKey>,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Identity")
            .field("x", &self.x)
            .field("y", &self.y)
            .finish_non_exhaustive()
    }
}

impl Identity {
    /// Generates a new random identity (`V.xh`).
    pub fn generate() -> HaxResult<Self> {
        let signing_key = SigningKey::generate();
        Self::from_signing_key(signing_key)
    }

    fn from_signing_key(signing_key: SigningKey) -> HaxResult<Self> {
        let d_bytes = signing_key.to_bytes();
        let verifying = signing_key.verifying_key();
        let point = verifying.to_sec1_point(false);
        let bytes: &[u8] = point.as_ref();
        if bytes.len() != 65 || bytes[0] != 0x04 {
            return Err(HaxError::with_code(ErrorCode::SerializationError));
        }
        let x = URL_SAFE_NO_PAD.encode(&bytes[1..33]);
        let y = URL_SAFE_NO_PAD.encode(&bytes[33..65]);
        let d_slice: &[u8] = d_bytes.as_ref();
        let d = URL_SAFE_NO_PAD.encode(d_slice);
        Ok(Identity {
            x,
            y,
            d,
            signing_key: Arc::new(signing_key),
        })
    }

    /// Reloads an identity from the string `idkey.<x>.<y>.<d>`.
    pub fn from_string(value: &str) -> HaxResult<Self> {
        let parts: Vec<&str> = value.split('.').collect();
        if parts.len() != 4 || parts[0] != ID_KEY_PREFIX {
            return Err(HaxError::with_code(ErrorCode::InvalidToken));
        }
        let d_bytes = URL_SAFE_NO_PAD
            .decode(parts[3])
            .map_err(|_| HaxError::with_code(ErrorCode::InvalidToken))?;
        let signing_key = SigningKey::from_slice(&d_bytes)
            .map_err(|_| HaxError::with_code(ErrorCode::InvalidToken))?;
        Ok(Identity {
            x: parts[1].to_string(),
            y: parts[2].to_string(),
            d: parts[3].to_string(),
            signing_key: Arc::new(signing_key),
        })
    }

    /// Serializes the identity as `idkey.<x>.<y>.<d>`.
    pub fn to_idkey(&self) -> String {
        format!("{}.{}.{}.{}", ID_KEY_PREFIX, self.x, self.y, self.d)
    }

    /// Signs the room challenge (`V.ks`) and returns the `auth` blob.
    pub fn sign_challenge(&self, challenge: &[u8]) -> HaxResult<Vec<u8>> {
        // Signed content: [str x][str y][challenge]
        let mut signed = FrameWriter::new();
        signed.write_varint_string(&self.x);
        signed.write_varint_string(&self.y);
        signed.write_bytes(challenge);
        let signed_bytes = signed.into_inner();

        let signature: Signature = self.signing_key.sign(&signed_bytes);
        let signature_bytes = signature.to_bytes();
        let signature_slice: &[u8] = signature_bytes.as_ref();

        let mut out = FrameWriter::new();
        out.write_u8(1); // auth format version
        out.write_u16_be(signed_bytes.len() as u16);
        out.write_bytes(&signed_bytes);
        out.write_bytes(signature_slice);
        Ok(out.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;
    use p256::ecdsa::VerifyingKey;

    fn verify_blob(auth: &[u8], challenge: &[u8]) -> bool {
        if auth.len() < 3 + 64 || auth[0] != 1 {
            return false;
        }
        let signed_len = u16::from_be_bytes([auth[1], auth[2]]) as usize;
        if auth.len() < 3 + signed_len + 64 {
            return false;
        }
        let signed = &auth[3..3 + signed_len];
        let sig = &auth[3 + signed_len..];
        let sig = Signature::from_slice(sig).unwrap();
        // extract x, y from the signed content
        let mut r = crate::FrameReader::new(signed);
        let x = r.read_varint_string().unwrap();
        let y = r.read_varint_string().unwrap();
        let nonce = r.read_bytes(r.remaining()).unwrap();
        if nonce.as_slice() != challenge {
            return false;
        }
        let xb = URL_SAFE_NO_PAD.decode(x).unwrap();
        let yb = URL_SAFE_NO_PAD.decode(y).unwrap();
        let mut sec1 = vec![0x04];
        sec1.extend_from_slice(&xb);
        sec1.extend_from_slice(&yb);
        let vk = VerifyingKey::from_sec1_bytes(&sec1).unwrap();
        vk.verify(signed, &sig).is_ok()
    }

    #[test]
    fn identity_generate_sign_and_verify() {
        let identity = Identity::generate().unwrap();
        assert!(identity.x.len() >= 42);
        let challenge = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let auth = identity.sign_challenge(&challenge).unwrap();
        assert_eq!(auth[0], 1);
        let signed_len = u16::from_be_bytes([auth[1], auth[2]]) as usize;
        assert_eq!(auth.len(), 3 + signed_len + 64);
        assert!(verify_blob(&auth, &challenge));
        assert!(!verify_blob(&auth, &[8, 7, 6, 5, 4, 3, 2, 1]));
    }

    #[test]
    fn identity_idkey_roundtrip() {
        let identity = Identity::generate().unwrap();
        let serialized = identity.to_idkey();
        let reloaded = Identity::from_string(&serialized).unwrap();
        assert_eq!(reloaded.x, identity.x);
        assert_eq!(reloaded.y, identity.y);
        assert_eq!(reloaded.d, identity.d);
        let challenge = [9u8, 8, 7, 6, 5, 4, 3, 2];
        let auth = reloaded.sign_challenge(&challenge).unwrap();
        assert!(verify_blob(&auth, &challenge));
        assert!(Identity::from_string("invalid").is_err());
    }

    #[test]
    fn fixed_idkey_from_js() {
        // Fixed key string (base64url JWK coordinates) used as test input.
        let value = "idkey.AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA.AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA.AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
        // Invalid key (all zeros): must be rejected, not panic.
        assert!(Identity::from_string(value).is_err());
    }
}
