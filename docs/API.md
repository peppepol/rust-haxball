# Public API of the `haxball-api` library

Rust crate: **`haxball_api`**.
The library mirrors the public surface of the Haxball game protocol API.

The library exposes:

- **free functions** at the crate root for the most common use cases;
- **thematic modules** covering each area of the protocol;
- **utility functions** from `haxball-utils` re-exported at the root;
- the **prelude** (`haxball_api::prelude::*`) for typical usage.

---

## Root functions and types

### Initialization / room

| Function | Signature | Description |
|---|---|---|
| `init` | `fn init() -> HaxballAPI` | Initializes the library with `ApiConfig::default()` |
| `create_room` | `async fn create_room(CreateParams, Option<CommonParams>, Option<Arc<dyn RoomConfig>>) -> HaxResult<Arc<Room>>` | Creates a room (host) |
| `join_room` | `async fn join_room(JoinParams, Option<CommonParams>, Option<Arc<dyn RoomConfig>>) -> HaxResult<Arc<Room>>` | Joins a room (client) and answers the challenge |
| `create_params` | `fn create_params(name: impl Into<String>, token: Option<String>) -> CreateParams` | Builds `CreateParams` from `CreateParams::default()` with the room name and the backend token; the other fields keep their defaults (`max_player_count = 8`, room hidden from the public list) |
| `join_params` | `fn join_params(id: impl Into<String>, identity: Option<Identity>) -> JoinParams` | Builds `JoinParams` from the defaults with the room id and an optional ECDSA identity (`None` = anonymous join) |
| `common_params` | `fn common_params(player_name: impl Into<String>, country: impl Into<String>, avatar: Option<&str>) -> CommonParams` | Builds `CommonParams` from `CommonParams::default()` filling the local player data (`storage.player_name`, `storage.geo.flag`, `storage.avatar`); the protocol version stays `9` |

### Identity (`mod identity`)

| Function / type | Description |
|---|---|
| `generate_identity() -> HaxResult<Identity>` | Generates a new ECDSA P-256 identity (`Identity.generate`) |
| `identity_from_idkey(&str) -> HaxResult<Identity>` | Reloads an identity from `idkey.<x>.<y>.<d>` |
| `sign_challenge(&Identity, &[u8]) -> HaxResult<Vec<u8>>` | Signs the challenge: `auth` blob |
| `build_auth_reply(Option<&Identity>, &[u8], name, country, Option<&str>) -> HaxResult<Vec<u8>>` | Builds the full `ro` payload (`[0][auth][info]`) |
| `Identity` | `generate()`, `from_string()`, `to_idkey()`, `sign_challenge()`, fields `x`, `y`, `d` |
| `ID_KEY_PREFIX` | `"idkey"` |

### Compression (`mod compression`)

| Function | Description |
|---|---|
| `deflate_raw(&[u8]) -> HaxResult<Vec<u8>>` | Compresses with deflate-raw |
| `inflate_raw(&[u8]) -> HaxResult<Vec<u8>>` | Decompresses deflate-raw |
| `deflate_raw_async(Vec<u8>) -> HaxResult<Vec<u8>>` | Asynchronous version on the Tokio thread pool |
| `inflate_raw_async(Vec<u8>) -> HaxResult<Vec<u8>>` | Asynchronous version on the Tokio thread pool |

### Utilities (also re-exported at the root from `haxball-utils`)

`generate_auth`, `auth_from_key`, `get_room_list`, `calculate_all_room_distances`,
`number_to_color`, `color_to_number`, `ip_to_number`, `number_to_ip`,
`auth_to_number`, `number_to_auth`, `compare_bits`, `key_state`,
`reverse_key_state`, `run_after_game_tick`, `get_geo`, `parse_geo`,
`get_default_stadiums`, `parse_stadium`, `export_stadium`,
`promise_with_timeout`, `hex_str_to_number`, `byte_array_to_ip`,
`refresh_room_token`, `generate_room_id`; types `Color`, `KeyState`,
`RoomListEntry`, `Stadium`, `Segment`, `Goal`, `Plane`.

### Root types

`ApiConfig`, `HaxballAPI`, `RoomApi`, `UtilsApi`, `EventFactoryApi`,
`AddonContainer`, `Library`, `Plugin`, `Renderer`, `RoomConfig`,
`AllowFlags`, `AuthKey`, `AuthObj`, `BanEntryType`, `CameraFollow`,
`CollisionFlags`, `ConnectionState`, `Direction`, `ErrorCode`, `GamePlayState`,
`GeoLocation`, `HaxError`, `HaxResult`, `OperationType`,
`PlayerPositionInGame`, `TeamId`, `VariableType`, `HBError`, `Language`,
`CommonParams`, `CreateParams`, `JoinParams`, `Room`, `RoomStorage`,
`Identity`.

---

## Modules

### `codec`

| Item | Description |
|---|---|
| `Frame` | Global frame `[raw_op][len][payload]` (`encode`, `decode`, `from_raw_op`, `new`) |
| `FrameReader` | Big-endian binary reader (`read_u8`, `read_u16_be`, `read_u32_be`, `read_f64_be`, `read_varint`, `read_varint_string`, `read_nullable_string`, `read_bytes`, `read_string_u8`, ...) |
| `FrameWriter` | Binary writer (`write_u8`, `write_u16_be`, `write_u32_be`, `write_f64_be`, `write_varint`, `write_varint_string`, `write_nullable_string`, `write_bytes`, ...) |
| `encode_json`, `decode_json` | JSON frames for `OperationType` |

### `compression`

See above: `deflate_raw`, `inflate_raw`, `deflate_raw_async`, `inflate_raw_async`.

### `identity`

See above: `Identity`, `ID_KEY_PREFIX`, `generate_identity`, `identity_from_idkey`,
`sign_challenge`, `build_auth_reply`.

### `signaling`

Constants: `OP_ERROR`, `OP_SDP`, `OP_ICE`, `OP_ROOM_ID`, `OP_ROOM_TOKEN`,
`OP_HELLO`, `OP_PING`, `OP_SET_CF`, `PROTOCOL_VERSION`, `PING_INTERVAL_MS`,
`RECONNECT_DELAY_MS`, `RECONNECT_JITTER_MS`, `WS_CLOSE_*`, `SignalingMode`.

Functions:

- offer/answer: `encode_client_offer_body`, `encode_client_offer_frame`,
  `decode_client_answer_payload`, `decode_client_answer_frame`,
  `encode_room_answer_frame`, `decode_room_offer_frame`
- ICE: `encode_client_ice_frame`, `decode_client_ice_frame`,
  `encode_room_ice_frame`, `decode_room_ice_frame`
- extra: `encode_client_extra`, `decode_client_extra`
- control: `encode_ready_frame`, `encode_error_frame`, `decode_error_frame`,
  `encode_ping_frame`, `encode_room_id_frame`, `decode_room_id_frame`,
  `encode_token_frame`, `decode_token_frame`, `encode_hello_frame`,
  `encode_set_cf_frame`, `decode_set_cf_frame`
- types: `RoomOfferReceived`

### `protocol`

Game opcodes: `GAME_OP_CHALLENGE` (0), `GAME_OP_STATE` (1),
`GAME_OP_PLAYER_INPUT` (2), `GAME_OP_FRAME_SYNC` (3), `GAME_OP_PING_REPLY` (4),
`GAME_OP_KICK` (5), `GAME_OP_CHAT` (6), `CLIENT_OP_INPUT` (1),
`CLIENT_OP_PING` (2).

Functions: `decode_challenge`, `decode_game_state`, `decode_ping_reply`,
`decode_kick`, `decode_chat`, `decode_client_ping`, `decode_auth_reply`,
`encode_auth_reply_frame`, `encode_client_info`.
Types: `AuthReply`, `ChatMessage`, `KickInfo`.

### `peer`

`WebRtcPeer` (trait), `WebRtcPeerImpl`, `StubWebRtcPeer`, `create_default_peer`,
`decode_signaling`, `send_signaling`, `SdpType`, `SessionDescription`,
`IceCandidate`, `SignalingMessage`, `PeerConnectionState`, `OnMessageCallback`,
`OnDataChannelCallback`, `OnIceCandidateCallback`, `OnStateChangeCallback`.

### `network`

`HaxWebSocket` (`new`, `connect`, `send_op`, `send_raw`, `send_json`,
`send_signaling_frame`, `send_bytes`, `disconnect`, `state`, `client_websocket_url`,
`host_websocket_url`, `request_host_connection`), `NetworkConfig` (with the `proxy`
field), `ProxyConfig` (`from_url`, `parts`; HTTP `CONNECT` and SOCKS5 proxies),
`HostConnectionInfo`, `SdpInfo`.

### `room`

`Room` (`create`, `join`, `leave`, `send_chat`, `send_announcement`,
`set_properties`, `set_avatar`, `set_team_colors`, `set_kick_rate_limit`,
`clear_bans`, `execute_event`, `process_incoming_ops`, `recv_operation`,
`connection_state`, `peer_state`, ...), `CreateParams`, `JoinParams`,
`CommonParams`, `RoomStorage`, `RoomState`, `Player`, `BanEntry`,
`DefaultRoomConfig`.

### `utils`

`pub use haxball_utils::*;` — all the functions and types listed above.

### `language`

`Language`, `LanguageMetadata`, `LanguageApi`, `ErrorTextMap`, `english_language`,
`set_current`, `current`, `HBError`, `EventMetadata`, `Callback`,
`ErrorCodes`.

### `addons`

`Library`, `LibraryMetadata`, `Plugin`, `PluginMetadata`, `Renderer`,
`RendererMetadata`, `RoomConfig`, `RoomConfigMetadata`, `AddonContainer`.

### `core`

`pub use haxball_core::*;` — fundamental types and enums.

### `api`

Object-oriented facade: `ApiConfig` (includes `proxy: Option<ProxyConfig>` for
WebSocket/HTTP proxying), `HaxballAPI` (`init`, `default_config`,
`room`, `utils`, `event_factory`, `config`, `language`, `set_language`,
`callback`), `RoomApi` (`create`, `join`), `UtilsApi`, `EventFactoryApi`.
