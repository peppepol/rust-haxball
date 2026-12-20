# Haxball protocol — verified state

Document describing the Haxball game protocol as implemented and verified in this workspace:
WebSocket/WebRTC signaling, data channels, game opcodes and authentication.

Goal: connect a client to a Haxball room via WebSocket + WebRTC signaling.

## 1. Endpoints and transport

| Role | Endpoint | Notes |
|---|---|---|
| Host | `wss://p2p2.haxball.com/host?token=<ROOM_TOKEN>` | creates/manages the room |
| Client | `wss://p2p.haxball.com/client?id=<ROOM_ID>[&token=<ROOM_TOKEN>]` | joins the room |

- Signaling travels over a binary WebSocket (`binaryType = arraybuffer` on the browser side).
- The real game connection goes over a WebRTC DataChannel after the offer/answer/ICE exchange.
- The p2p server may reject the WS handshake from a browser with `520` (Origin/handshake
  context). From a client that sets the header `Origin: https://www.haxball.com` the
  connection opens.

## 2. Client signaling (verified)

This is the **client -> master** format used by the client and confirmed working.

### 2.1 WS frames (client)

`[msgType:u8][payload_deflate_raw]` (no `connId` in the client frame).

Payload compression: **deflate-raw**.

| msgType | Direction | Meaning | Payload (before deflate-raw) |
|---:|---|---|---|
| 1 | client -> server | offer | `[reverse:u8][sdp:varint_string][candidates:varint_string(JSON array)][extra]` |
| 4 | client -> server | ICE candidate (trickle) | `[candidate:varint_string(JSON object)]` |
| 0 | client -> server | end of candidates | none |
| 8 | server -> client | heartbeat | none |
| 1 | server -> client | answer | `[sdp:varint_string][candidates:varint_string(JSON array)]` |
| 4 | server -> client | remote ICE candidate | `[candidate:varint_string(JSON object)]` |

### 2.2 Offer payload details (msg 1, client)

Payload (then compressed with deflate-raw):

- `reverse: u8` = `0` first attempt, `1` reverse/retry
- `sdp: string` (varint-len + UTF-8)
- `candidates: string` JSON array (varint-len + UTF-8)
- `extra`:
  - `version: u16 BE` = `9`
  - `password: nullable string` (`varint(0)` = null, otherwise `varint(len+1)+bytes`)

Verified notes:

- **No `connection_id`** and **no `player_name`** in the client frame (the format with the
  connId prefix belongs to the host/multiplexing side).
- Candidates are also sent as trickle (`msg 4`) after the offer; the client also sends
  `msg 0` (end of candidates).

### 2.3 Answer (msg 1, server -> client)

deflate-raw payload: `[sdp:varint_string][candidates:varint_string(JSON array)]`.
The client sets `setRemoteDescription(answer)` and adds the received candidates.

### 2.4 WebRTC / DataChannel (verified)

- STUN: `stun:stun.l.google.com:19302`
- Negotiated DataChannels (created before `createOffer`, `negotiated: true`, fixed ids):
  - `ro` id `0`, reliable, ordered (main channel)
  - `ru` id `1`, reliable, unordered
  - `uu` id `2`, unreliable, unordered (`maxRetransmits: 0`)
- `OfferToReceiveAudio/Video`: false.
- When `ro` opens, the original client closes the signaling WS.

### 2.5 Observed/expected WS close codes

| Code | Meaning |
|---:|---|
| 4001 | room closed/unavailable |
| 4100 | room full |
| 4101 | wrong password |
| 4102 | ban |
| 4103 | incompatible version |
| 4004 | recaptcha required |

## 3. Host/multiplexing format

The host side uses a different multiplexed format (it includes the connection id) to forward
offers/candidates between the master and the host peers. **It must not be confused with the
client frame above.**

## 4. Verified state (real tests)

### End-to-end test against a real room — WORKING

Test run against a real room:

- Room host (Node, headless token `ROOM_TOKEN`, obtainable from
  https://www.haxball.com/headlesstoken): room `ROOM_ID`
  (`https://www.haxball.com/play?c=ROOM_ID`).
- Browser -> local WebSocket proxy -> p2p:
  - `ws://127.0.0.1:8081/client` (local proxy that adds the header
    `Origin: https://www.haxball.com`) -> `wss://p2p.haxball.com/client`
- Confirmed result:
  - WS OPEN
  - OFFER sent (msg 1) + end of candidates (msg 0)
  - ANSWER received (msg 1) + `setRemoteDescription(answer)` OK
  - ICE/PC `connected`
  - DataChannel `ro`, `ru`, `uu` **OPEN**
  - `*** CONNECTED (ro channel open) ***`
  - message received on `ro` (`len=10`, first byte `0`)

### Browser/environment limitation

- A direct WS connection from the browser to `wss://p2p.haxball.com/client?...` fails with
  handshake `520` / WS error 1006 (local page).
- The same destination opens correctly from a client that sets the header
  `Origin: https://www.haxball.com`.
- Test workaround: a local proxy that forwards the connection and sets the Origin header.

### Rust

- **Verified state 2026-12-19 (successful join of room `ROOM_ID`)**:
  the Rust client (`examples/join_room`) completes WS open → offer/ready → answer →
  ICE → peer `Connected` → `ro/ru/uu` channels open → challenge received →
  **ECDSA P-256 signed auth reply** (`Identity` in `haxball-network/src/identity.rs`,
  `idkey.x.y.d` format, blob `[1][u16 len][str x][str y][challenge][64B signature]`)
  → `STATE` received (opcode 1, deflate) with `player_name_present=true` → frame
  sync/events received. The signature was also cross-checked against the reference
  verification of the same key.
- Required fix: `Frame::decode` consumes the first byte as `raw_op`, so in
  `Room::join` the frame must be rebuilt with `frame.encode()` before passing it to
  `decode_client_*_frame`, and dispatching must use `frame.raw_op`.
- `WebRtcPeer` exposes `on_message` to receive messages from the data channels.
- Still missing: 500 ms ping on `uu`, input sending on `ru`, full state/event parsing.
  Details in `WORK_STATUS.md`.
