//! # haxball-api — Rust library for Haxball
//!
//! Public facade of the Rust port of the Haxball game protocol.
//! The library exposes both **free functions** and the types/structures of the
//! high-level facade.
//!
//! ## Main modules
//!
//! - [`codec`] — frames and binary codec (`Frame`, `FrameReader`, `FrameWriter`, JSON)
//! - [`compression`] — `deflate_raw` / `inflate_raw` (including async)
//! - [`identity`] — ECDSA P-256 identity (`Identity`) and challenge response
//! - [`signaling`] — WebSocket/WebRTC framing (offer, answer, ICE, room id, ...)
//! - [`protocol`] — game protocol over the data channels (`ro`/`ru`/`uu`)
//! - [`peer`] — WebRTC peer abstraction and SDP/ICE types
//! - [`network`] — `HaxWebSocket`, `NetworkConfig`, `ProxyConfig`
//! - [`room`] — `Room`, create/join parameters and storage
//! - [`utils`] — utility functions (key state, colors, IP, auth, ...)
//! - [`language`] — language and errors
//! - [`addons`] — `Plugin`, `Renderer`, `Library`, `RoomConfig`
//! - [`core`] — core types and enums (`OperationType`, `TeamId`, `HaxError`, ...)
//! - [`api`] — object-based facade (`HaxballAPI`, `RoomApi`, `UtilsApi`,
//!   `EventFactoryApi`)
//! - [`prelude`] — convenient imports for typical usage.
//!
//! ## Quick example
//!
//! ```no_run
//! use haxball_api::{join_room, common_params, join_params, generate_identity};
//! use std::sync::Arc;
//!
//! # async fn run() -> haxball_api::HaxResult<()> {
//! let identity = generate_identity()?;
//! let room = join_room(
//!     join_params("ROOM_ID", Some(identity)),
//!     Some(common_params("rust-client", "it", None)),
//!     None, // default RoomConfig
//! )
//! .await?;
//! println!("Collegato a {}", room.id);
//! room.leave().await?;
//! # Ok(())
//! # }
//! ```

#![warn(missing_docs)]

use std::sync::Arc;

// =============================================================================
// Modules with their own implementation
// =============================================================================

pub mod api;
pub mod compression;
pub mod identity;

// =============================================================================
// Re-export modules
// =============================================================================

/// Binary codec: frames and reader/writer.
pub mod codec {
    pub use haxball_network::{decode_json, encode_json, Frame, FrameReader, FrameWriter};
}

/// WebSocket/WebRTC signaling (offer/answer/ICE, protocol constants).
pub mod signaling {
    pub use haxball_network::{
        // Client and room offer/answer
        decode_client_answer_frame,
        decode_client_answer_payload,
        // Offer extra
        decode_client_extra,
        // ICE
        decode_client_ice_frame,
        // Ready / error / ping / room id / token / hello / setCf
        decode_error_frame,
        decode_room_ice_frame,
        decode_room_id_frame,
        decode_room_offer_frame,
        decode_set_cf_frame,
        decode_token_frame,
        encode_client_extra,
        encode_client_ice_frame,
        encode_client_offer_body,
        encode_client_offer_frame,
        encode_error_frame,
        encode_hello_frame,
        encode_ping_frame,
        encode_ready_frame,
        encode_room_answer_frame,
        encode_room_ice_frame,
        encode_room_id_frame,
        encode_set_cf_frame,
        encode_token_frame,
        RoomOfferReceived,
        // Mode
        SignalingMode,
        // Signaling opcodes
        OP_ERROR,
        OP_HELLO,
        OP_ICE,
        OP_PING,
        OP_ROOM_ID,
        OP_ROOM_TOKEN,
        OP_SDP,
        OP_SET_CF,
        // Protocol and reconnection constants
        PING_INTERVAL_MS,
        PROTOCOL_VERSION,
        RECONNECT_DELAY_MS,
        RECONNECT_JITTER_MS,
        // WS close codes
        WS_CLOSE_BANNED,
        WS_CLOSE_RECAPTCHA_REQUIRED,
        WS_CLOSE_ROOM_CLOSED,
        WS_CLOSE_ROOM_FULL,
        WS_CLOSE_VERSION_MISMATCH,
        WS_CLOSE_WRONG_PASSWORD,
    };
}

/// Game protocol over the `ro`/`ru`/`uu` data channels.
pub mod protocol {
    pub use haxball_network::{
        decode_auth_reply, decode_challenge, decode_chat, decode_client_ping, decode_game_state,
        decode_kick, decode_ping_reply, encode_auth_reply_frame, encode_client_info, AuthReply,
        ChatMessage, KickInfo, CLIENT_OP_INPUT, CLIENT_OP_PING, GAME_OP_CHALLENGE, GAME_OP_CHAT,
        GAME_OP_FRAME_SYNC, GAME_OP_KICK, GAME_OP_PING_REPLY, GAME_OP_PLAYER_INPUT, GAME_OP_STATE,
    };
}

/// WebRTC peer: trait, stub and SDP/ICE types.
pub mod peer {
    pub use haxball_network::{
        create_default_peer, decode_signaling, send_signaling, IceCandidate, OnDataChannelCallback,
        OnIceCandidateCallback, OnMessageCallback, OnStateChangeCallback, PeerConnectionState,
        SdpType, SessionDescription, SignalingMessage, StubWebRtcPeer, WebRtcPeer, WebRtcPeerImpl,
    };
}

/// Networking WebSocket.
pub mod network {
    pub use haxball_network::{
        HaxWebSocket, HostConnectionInfo, NetworkConfig, ProxyConfig, SdpInfo,
    };
}

/// Room, players and create/join parameters.
pub mod room {
    pub use haxball_room::{
        BanEntry, CommonParams, CreateParams, DefaultRoomConfig, JoinParams, Player, Room,
        RoomState, RoomStorage,
    };
}

/// Utility functions.
pub mod utils {
    pub use haxball_utils::*;
}

/// Language, callbacks and errors.
pub mod language {
    pub use haxball_language::*;
}

/// Addons: plugin, renderer, library and room config.
pub mod addons {
    pub use haxball_addons::*;
}

/// Core types and enums.
pub mod core {
    pub use haxball_core::*;
}

// =============================================================================
// Root re-exports
// =============================================================================

pub use api::{ApiConfig, EventFactoryApi, HaxballAPI, RoomApi, UtilsApi};
pub use compression::{deflate_raw, deflate_raw_async, inflate_raw, inflate_raw_async};
pub use identity::{
    build_auth_reply, generate_identity, identity_from_idkey, sign_challenge, Identity,
    ID_KEY_PREFIX,
};

pub use haxball_addons::{AddonContainer, Library, Plugin, Renderer, RoomConfig};
pub use haxball_core::{
    AllowFlags, AuthKey, AuthObj, BanEntryType, CameraFollow, CollisionFlags, ConnectionState,
    Direction, ErrorCode, GamePlayState, GeoLocation, HaxError, HaxResult, OperationType,
    PlayerPositionInGame, TeamId, VariableType,
};
pub use haxball_language::{HBError, Language};
pub use haxball_room::{CommonParams, CreateParams, JoinParams, Room, RoomStorage};
pub use haxball_utils::*;

// =============================================================================
// High-level free functions
// =============================================================================

/// Initializes the library with the default configuration.
pub fn init() -> HaxballAPI {
    HaxballAPI::init(ApiConfig::default())
}

/// Builds [`CreateParams`] for creating a room (host).
///
/// The room name and the backend token are set; every other field keeps the
/// [`CreateParams::default`] value (no password, host player created immediately,
/// `max_player_count = 8`, room hidden from the public list) and can be customized on
/// the returned value before passing it to [`create_room`].
///
/// # Arguments
///
/// * `name` — name of the room, shown in the room list and in the room link.
/// * `token` — backend (headless) token used to create the room; it can be obtained
///   from `https://www.haxball.com/headlesstoken`. Pass `None` to run without a token.
///
/// # Returns
///
/// A [`CreateParams`] value ready to be passed to [`create_room`].
///
/// # Example
///
/// ```
/// use haxball_api::create_params;
///
/// let params = create_params("Rust-Host-Room", Some("ROOM_TOKEN".to_string()));
/// assert_eq!(params.name, "Rust-Host-Room");
/// assert_eq!(params.max_player_count, 8);
/// assert!(!params.show_in_room_list);
/// ```
pub fn create_params(name: impl Into<String>, token: Option<String>) -> CreateParams {
    CreateParams {
        name: name.into(),
        token,
        ..CreateParams::default()
    }
}

/// Builds [`JoinParams`] for joining an existing room (client).
///
/// The room id is set and the identity is optional; the other fields keep their
/// default value (no password, no access token, no auth object) and can be customized
/// on the returned value before passing it to [`join_room`].
///
/// # Arguments
///
/// * `id` — id of the room to join (the `ROOM_ID` in
///   `https://www.haxball.com/play?c=<ROOM_ID>`).
/// * `identity` — optional Haxball identity (ECDSA P-256) used to sign the room
///   challenge; build it with [`generate_identity`] (new key) or [`identity_from_idkey`]
///   (existing `idkey.<x>.<y>.<d>`). With `None` the client joins anonymously
///   (no signed auth reply).
///
/// # Returns
///
/// A [`JoinParams`] value ready to be passed to [`join_room`].
///
/// # Example
///
/// ```
/// use haxball_api::join_params;
///
/// let params = join_params("ROOM_ID", None);
/// assert_eq!(params.id, "ROOM_ID");
/// assert!(params.identity.is_none());
/// assert!(params.password.is_none());
/// ```
pub fn join_params(id: impl Into<String>, identity: Option<Identity>) -> JoinParams {
    JoinParams {
        id: id.into(),
        password: None,
        token: None,
        auth_obj: None,
        identity,
    }
}

/// Builds [`CommonParams`] for host and client with the local player data.
///
/// This is the shared configuration accepted by [`create_room`] and [`join_room`].
/// It starts from [`CommonParams::default`] (protocol version `9`, no libraries,
/// plugins, renderer or custom configuration) and fills only the player data, so the
/// remaining fields can be customized on the returned value before use.
///
/// # Arguments
///
/// * `player_name` — name shown for the local player in the room.
/// * `country` — country code used as the player flag (e.g. `"it"`).
/// * `avatar` — optional avatar for the local player (`None` = no avatar).
///
/// The three values are stored in [`CommonParams::storage`] ([`RoomStorage`]):
/// `player_name` and `avatar` identify the player to the room, while `geo.flag`
/// holds the country code. When joining, they are sent to the room together with
/// the identity/auth reply; when creating, they describe the local host player.
///
/// # Returns
///
/// A [`CommonParams`] value. Pass it to [`create_room`] / [`join_room`] wrapped in
/// `Some(...)`, or customize the other fields first.
///
/// # Example
///
/// ```
/// use haxball_api::common_params;
///
/// let params = common_params("rust-client", "it", None);
/// assert_eq!(params.storage.player_name, "rust-client");
/// assert_eq!(params.storage.geo.flag, "it");
/// assert_eq!(params.storage.avatar, None);
/// assert_eq!(params.version, 9);
/// ```
pub fn common_params(
    player_name: impl Into<String>,
    country: impl Into<String>,
    avatar: Option<&str>,
) -> CommonParams {
    let mut common = CommonParams::default();
    common.storage.player_name = player_name.into();
    common.storage.geo.flag = country.into();
    common.storage.avatar = avatar.map(str::to_string);
    common
}

/// Creates a room (host) with the default configuration.
pub async fn create_room(
    create_params: CreateParams,
    common_params: Option<CommonParams>,
    room_config: Option<Arc<dyn RoomConfig>>,
) -> HaxResult<Arc<Room>> {
    init()
        .room()
        .create(create_params, common_params, room_config)
        .await
}

/// Joins a room (client) with the default configuration.
pub async fn join_room(
    join_params: JoinParams,
    common_params: Option<CommonParams>,
    room_config: Option<Arc<dyn RoomConfig>>,
) -> HaxResult<Arc<Room>> {
    init()
        .room()
        .join(join_params, common_params, room_config)
        .await
}

// =============================================================================
// Prelude
// =============================================================================

/// Convenient imports for typical library usage.
pub mod prelude {
    pub use crate::api::{ApiConfig, HaxballAPI};
    pub use crate::compression::{deflate_raw, inflate_raw};
    pub use crate::identity::{
        build_auth_reply, generate_identity, identity_from_idkey, sign_challenge, Identity,
    };
    pub use crate::room::{CommonParams, CreateParams, JoinParams, Room};
    pub use crate::{
        common_params, create_params, create_room, join_params, join_room, ErrorCode, HaxError,
        HaxResult, RoomConfig,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_api_init() {
        let api = HaxballAPI::init(ApiConfig::default());
        assert_eq!(api.config().version, 9);
    }

    #[test]
    fn test_utils_key_state() {
        let api = HaxballAPI::init(ApiConfig::default());
        let state = api.utils().key_state(1, 0, true);
        assert!(state & 4 != 0); // right
        assert!(state & 16 != 0); // kick

        // Free function exposed at the root
        let free_state = key_state(1, 0, true);
        assert_eq!(state, free_state);
    }

    #[test]
    fn test_event_factory_chat() {
        let ef = EventFactoryApi;
        let msg = ef.send_chat("hello");
        assert!(!msg.is_empty());
    }

    #[test]
    fn test_param_builders() {
        let create = create_params("my-room", Some("tok".to_string()));
        assert_eq!(create.name, "my-room");
        assert_eq!(create.token.as_deref(), Some("tok"));

        let common = common_params("alice", "it", Some("av"));
        assert_eq!(common.storage.player_name, "alice");
        assert_eq!(common.storage.geo.flag, "it");
        assert_eq!(common.storage.avatar.as_deref(), Some("av"));

        let join = join_params("ROOM_ID", Some(generate_identity().unwrap()));
        assert_eq!(join.id, "ROOM_ID");
        assert!(join.identity.is_some());
    }

    #[test]
    fn test_exposed_modules() {
        // codec / signaling / protocol / peer / utils accessible from the modules
        let frame = codec::Frame::from_raw_op(signaling::OP_PING, Vec::new());
        assert_eq!(frame.raw_op, signaling::OP_PING);
        assert_eq!(protocol::GAME_OP_CHALLENGE, 0);
        assert_eq!(protocol::GAME_OP_STATE, 1);
        assert_eq!(utils::key_state(0, 1, false), 8);
        assert_eq!(peer::SdpType::Offer, peer::SdpType::Offer);
    }
}
