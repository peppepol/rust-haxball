# Operational status - Haxball Rust port

Verification date: 2026-12-19

## PUBLIC LIBRARY EXPOSED (`haxball-api`)

The project is usable as a Rust library (`haxball_api`) with exposed functions
and thematic modules, documented in `README.md` and `docs/API.md`:

- Free functions at the root: `init`, `create_room`, `join_room`,
  `create_params`, `join_params`, `common_params`, `generate_identity`,
  `identity_from_idkey`, `sign_challenge`, `build_auth_reply`,
  `deflate_raw`/`inflate_raw` (also async) + all `haxball-utils` utilities
  (`key_state`, `number_to_color`, `ip_to_number`, `parse_geo`,
  `generate_auth`, ...).
- Modules: `api`, `codec`, `compression`, `identity`, `signaling`, `protocol`,
  `peer`, `network`, `room`, `utils`, `language`, `addons`, `core`, `prelude`.
- Files: `crates/haxball-api/src/{lib.rs,api.rs,identity.rs,compression.rs}`.
- Examples updated to the function API (`create_room`, `host_room`, `join_room`).
- Live verification with the updated example: join of `ROOM_ID` succeeded
  (`Peer state: Some(Connected)`).
- Tests: `cargo test --workspace` → 61 unit tests + 1 doc-test passing
  (10 in `haxball-api`, including compression, identity/auth reply and builders).

## COMPLETE LIBRARY DOCUMENTATION (rustdoc)

- Every workspace crate has `#![warn(missing_docs)]` and **0 `missing_docs`
  warnings**.
- All public items are documented with `///`: types, enums and variants, struct
  fields, traits and methods, constants, free functions and modules.
  Files involved: `haxball-core`, `haxball-language`, `haxball-utils`,
  `haxball-addons`, `haxball-network` (`lib.rs`, `protocol.rs`, `signaling.rs`,
  `webrtc.rs`), `haxball-room`, `haxball-api` (`lib.rs`, `api.rs`) and examples.
- All documentation is written in English.
- `cargo doc --workspace --no-deps`: docs build OK, no rustdoc warnings
  (only the pre-existing dead_code warning on `handle_signaling_binary` remains).
- To browse the documentation: `cargo doc --workspace --no-deps --open`.
- Text guides: `README.md`, `docs/API.md`, `docs/PROTOCOL.md`, this file.

## SUCCESSFUL JOIN OF ROOM `ROOM_ID`

Command: `HAXBALL_ROOM_ID=ROOM_ID cargo run -p haxball-api --example join_room`
(with `HAXBALL_DEBUG_LOG=<file>`).

Verified outcome:

1. ECDSA P-256 identity generated (`Identity::generate`), `idkey.x.y.d` format.
2. WS signaling + WebRTC as before (`Connected`, `ro/ru/uu` channels open).
3. Challenge received on `ro` (`00 08 3fed8e9826e3e000`).
4. Auth reply sent on `ro`: `[0][varint 163][auth][varint 16][info]` with
   `auth = [1][u16 96][x][y][challenge][64B signature]` and
   `info = [str "rust-client"][str "tr"][str? avatar=null]`.
5. The room **accepts** the player and sends the state on `ro` (opcode 1, deflate):
   decompressed 142 bytes, `player_name_present=true` → the client is in the room.
6. Frame sync (opcode 3) received on `uu` and player event (opcode 2) on `ru`.
7. Cross-check of the signature: verification of `auth` against the challenge
   returns `OK` with the same `x`.

### Added/modified modules

- `crates/haxball-network/src/identity.rs`: `Identity` (generate / from_string /
  to_idkey / sign_challenge) based on `p256` + `base64`.
- `crates/haxball-network/src/signaling.rs`: `encode_auth_reply_frame`,
  `encode_client_info`.
- `crates/haxball-room`: `JoinParams.identity`, `spawn_game_handshake` that
  answers the challenge and logs incoming messages; diagnostic log
  `[AUTH]` / `[STATE]` with `HAXBALL_DEBUG_LOG`.
- `crates/haxball-api/examples/join_room.rs`: identity (env `HAXBALL_IDENTITY`
  or generated), `HAXBALL_PLAYER_NAME`, `HAXBALL_COUNTRY`, 3s wait.

## Git status

- Branch: `dev`
- See `git log` for the commit history.

## Real verification performed (room `ROOM_ID`)

Command:
```
HAXBALL_ROOM_ID=ROOM_ID cargo run -p haxball-api --example join_room
```
(with `HAXBALL_DEBUG_LOG=<file>` for the frame trace)

Outcome (reproduced twice, exit code 0):

1. WebSocket `wss://p2p.haxball.com/client?id=ROOM_ID` opened.
2. Offer (opcode 1, deflate-raw) + ready (opcode 0) sent.
3. Answer (opcode 1) received and decoded; `set_remote_description` OK.
4. Answer candidates added, WebRTC peer `Connected`, `ro`/`ru`/`uu` channels open (direct path, no reverse).
5. First real message received on `ro`:
   `[DATA ro] len=10 hex=00083fe7f64296aff23e`
   = `[opcode 0 = GAME_OP_CHALLENGE][varint len=8][8 random challenge bytes]`
   → `decode_challenge` decodes it correctly.

### Bug found and fixed during this verification

`HaxWebSocket` decodes every WS message with `Frame::decode`, which **consumes the
first byte as `raw_op`**. The join code, however, checked `frame.payload[0]` as
the signaling opcode: the first byte of the answer (the start of the deflate
stream) was not `OP_SDP`, so the answer was ignored and the join went into
`answer_timeout` after 30s (even though the reply arrived immediately).

Fix: in `crates/haxball-room/src/lib.rs` the frame is rebuilt with
`signaling_bytes(&frame)` (= `frame.encode()`) before passing it to
`decode_client_answer_frame` / `decode_client_ice_frame`, and `frame.raw_op` is
used for dispatching (both in the normal and in the reverse path).

### Data channel receive support

`WebRtcPeer` now exposes `on_message(OnMessageCallback)` with callback
`(label, Vec<u8>)`; `WebRtcPeerImpl` attaches `channel.on_message` both to
locally created channels and to those received from the remote side. In the join
path a diagnostic logger is registered, active only with `HAXBALL_DEBUG_LOG`.

## What is missing (next steps)

1. **500 ms game ping** on `uu` (opcode 2: `[f64 now][varint latency]`) and
   latency measurement from the reply (opcode 4 on `uu`).
2. **Input sending** (opcode 1 on the `ru` channel) and **full state parsing**
   (opcode 1, deflate: hostPlayerId, time, frame, players, events).
3. **Event handling**: chat (opcode 6), kick (opcode 5), frame sync/events on
   `ru`, wired to `Room`/API.
4. **Protocol parity** for the remaining areas (room, physics, replay, plugins).

## Tests

- `cargo test --workspace`: 61 unit tests + 1 doc-test passing, 0 failed
  (including identity tests, `auth_reply_roundtrip`, compression and library API).
- `cargo build --workspace --all-targets`: succeeded (1 dead_code warning on
  `handle_signaling_binary` remains).
