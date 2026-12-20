//! Player cryptographic identity and room challenge response.
//!
//! Exposes free functions around [`Identity`] (ECDSA P-256 key in the format
//! `idkey.<x>.<y>.<d>`) and the complete construction of the `ro` response
//! (`auth + info`) to send when the room sends the challenge.

pub use haxball_network::{Identity, ID_KEY_PREFIX};

use haxball_core::HaxResult;

/// Generates a new random identity (`Identity.generate`).
pub fn generate_identity() -> HaxResult<Identity> {
    Identity::generate()
}

/// Loads an identity from the string `idkey.<x>.<y>.<d>`.
pub fn identity_from_idkey(value: &str) -> HaxResult<Identity> {
    Identity::from_string(value)
}

/// Signs the room challenge and returns the `auth` blob
/// (`[1][u16 BE len][str x][str y][challenge][64-byte signature]`).
pub fn sign_challenge(identity: &Identity, challenge: &[u8]) -> HaxResult<Vec<u8>> {
    identity.sign_challenge(challenge)
}

/// Builds the complete challenge response payload to send on the
/// `ro` channel:
///
/// ```text
/// [0][varint len(auth)][auth][varint len(info)][info]
/// info = [str name][str country][str? avatar]
/// ```
///
/// If `identity` is `None`, the client presents itself anonymously (empty `auth`).
pub fn build_auth_reply(
    identity: Option<&Identity>,
    challenge: &[u8],
    name: &str,
    country: &str,
    avatar: Option<&str>,
) -> HaxResult<Vec<u8>> {
    let auth = match identity {
        Some(identity) => Some(identity.sign_challenge(challenge)?),
        None => None,
    };
    let info = haxball_network::encode_client_info(name, country, avatar)?;
    haxball_network::encode_auth_reply_frame(auth.as_deref(), &info)
}

#[cfg(test)]
mod tests {
    use super::*;
    use haxball_network::{decode_auth_reply, GAME_OP_CHALLENGE};

    #[test]
    fn build_auth_reply_roundtrip() {
        let identity = generate_identity().unwrap();
        let challenge = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let frame =
            build_auth_reply(Some(&identity), &challenge, "rust-client", "it", None).unwrap();
        assert_eq!(frame[0], GAME_OP_CHALLENGE);

        let parsed = decode_auth_reply(&frame[1..]).unwrap();
        assert_eq!(parsed.name, "rust-client");
        assert_eq!(parsed.country, "it");
        assert_eq!(parsed.avatar, None);
        let expected = identity.sign_challenge(&challenge).unwrap();
        assert_eq!(parsed.auth.as_deref(), Some(expected.as_slice()));
    }

    #[test]
    fn build_auth_reply_anonymous() {
        let challenge = [9u8, 8, 7, 6, 5, 4, 3, 2];
        let frame = build_auth_reply(None, &challenge, "anon", "tr", Some("avatar")).unwrap();
        let parsed = decode_auth_reply(&frame[1..]).unwrap();
        assert!(parsed.auth.is_none());
        assert_eq!(parsed.name, "anon");
        assert_eq!(parsed.avatar.as_deref(), Some("avatar"));
    }
}
