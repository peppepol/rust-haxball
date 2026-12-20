# AGENTS.md

## Project scope

This workspace implements a **pure Rust port of the Haxball game protocol**: host, client and
standalone applications for **Haxball** (www.haxball.com). Main features:

- Room creation and join (`Room.create`, `Room.join`)
- Player, team, score, time, stadium and ban list management
- Game physics and sandbox mode with frame-by-frame simulation
- Replay file reading, writing and trimming (`.hbr`, version 3)
- Plugin, renderer and library system (`Plugin`, `Renderer`, `Library`)
- Real-time communication over WebSocket and WebRTC
- User authentication generation and room token management
- Geometric map queries (`Query`)
- Event factory for every game operation type (`EventFactory`)

## Working conventions

1. Rust code lives at the root of this workspace (`rust-haxball`), organized as a Cargo
   workspace with one crate per area (`haxball-core`, `haxball-language`, `haxball-utils`,
   `haxball-network`, `haxball-room`, `haxball-addons`, `haxball-api`).
2. Before implementing a new module, consult `docs/PROTOCOL.md` (protocol, signaling,
   opcodes, authentication) and keep the implementation aligned with it.
3. Keep functional parity with the Haxball protocol: every feature exposed by the protocol
   must have a Rust counterpart.
4. Document intentional divergences (e.g. Node libraries replaced by equivalent Rust crates).
5. All documentation (rustdoc comments, `README.md`, files in `docs/`) must be written in
   **English**.
6. Every public item must keep a doc comment: the workspace enables `#![warn(missing_docs)]`
   and `cargo doc --workspace --no-deps` must build without rustdoc warnings.

## Commit conventions

Commit messages must be written in **English** and follow this format:

- `feat(type): <message>` — new feature
- `fix(type): <message>` — bug fix
- `docs(type): <message>` - documentation
- `release: <message>` — release commit

`type` can be one of: `core`, `protocol`, `network`.

Examples:

- `feat(network): align client signaling with the verified protocol format`
- `fix(protocol): decode the challenge frame payload correctly`
- `release: v0.1.0`

## Current state (verified)

Detailed operational documentation:

- `docs/PROTOCOL.md` — WebSocket/WebRTC signaling protocol and game opcodes, with the real
  test outcome.
- `docs/WORK_STATUS.md` — current state, verification steps, what is missing.

### Completed verification (WebRTC client signaling)

- The client flow was implemented and verified end-to-end against a real Haxball room.
- Confirmed outcome: WS open -> offer (`msg=1`, deflate-raw) + end candidates (`msg=0`) ->
  answer (`msg=1`) -> ICE/PC connected -> `ro/ru/uu` datachannel OPEN -> data received on
  `ro`.
- Client endpoint: `wss://p2p.haxball.com/client?id=<ROOM_ID>[&token=...]`.
- Browser environment limitation: a direct WS handshake can fail with `520` (Origin). When
  testing from a browser, route the connection through a local WebSocket proxy that sets
  `Origin: https://www.haxball.com`. The Rust client handles headers/context correctly.

### Rust state (workspace)

- `cargo test --workspace` passes (last verification: 61 unit tests + 1 doc-test, 0 failed).
- The Rust client signaling is aligned with the verified client protocol format
  (offer/answer/candidates/ready, deflate-raw, `ro/ru/uu` channels).
- The public library crate `haxball-api` (`haxball_api`) exposes free functions and thematic
  modules; all public items are documented and the workspace has zero `missing_docs` warnings.
- Live join of a real room works (`cargo run -p haxball-api --example join_room`): ECDSA
  P-256 auth reply, room state received.

### What is missing (priority)

1. **Game ping every 500 ms** on `uu` (opcode 2: `[f64 now][varint latency]`) and latency
   measurement from the reply (opcode 4 on `uu`).
2. **Input sending** (opcode 1 on `ru`) and **full state parsing** (opcode 1, deflate:
   hostPlayerId, time, frame, players, events).
3. **Event handling**: chat (opcode 6), kick (opcode 5), frame sync/events on `ru`, wired to
   `Room`/API.
4. **Protocol parity** for the remaining areas (room, physics, replay, plugins), incremental
   work module by module.
5. **Local artifacts**: `node_modules/` and `target/` are local artifacts and are Git-ignored;
   remove them when no longer in use.
