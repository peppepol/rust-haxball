use crate::webrtc::SdpType;
use crate::{FrameReader, FrameWriter, IceCandidate, SessionDescription};
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use haxball_core::{ErrorCode, HaxError, HaxResult};
use std::io::{Read, Write};

// =============================================================================
// HaxBall WebSocket signaling protocol.
//
// Binary frame: [u8 opcode][payload...]
// Opcode 1 and 4 payloads compressed with deflateRaw.
//
// Everything big-endian.
//
// Protocol version: 9.
// STUN: stun:stun.l.google.com:19302.
//
// =============================================================================
// SIGNALING OPCODES (WebSocket relay)
// =============================================================================

/// Signaling frame opcode.
pub const OP_ERROR: u8 = 0; // also used for READY (client→room, no payload)
/// SDP offer/answer (deflate-raw compressed payload).
pub const OP_SDP: u8 = 1;
/// ICE candidate (deflate-raw compressed payload).
pub const OP_ICE: u8 = 4;
/// Room identifier sent by the relay to the host.
pub const OP_ROOM_ID: u8 = 5;
/// Room token sent by the relay to the host.
pub const OP_ROOM_TOKEN: u8 = 6;
/// Hello message host→relay.
pub const OP_HELLO: u8 = 7;
/// WebSocket ping (room→relay).
pub const OP_PING: u8 = 8;
/// setCf frame (host→relay).
pub const OP_SET_CF: u8 = 9;

// =============================================================================
// GAME PROTOCOL OPCODES (data channels ro/ru/uu)
// =============================================================================

/// Room→client opcode (class Ia.er).
pub const GAME_OP_CHALLENGE: u8 = 0;
/// Room→client opcode: room/match state (deflate-raw).
pub const GAME_OP_STATE: u8 = 1;
/// Room→client opcode: player input.
pub const GAME_OP_PLAYER_INPUT: u8 = 2;
/// Room→client opcode: frame synchronization.
pub const GAME_OP_FRAME_SYNC: u8 = 3;
/// Room→client opcode: ping reply.
pub const GAME_OP_PING_REPLY: u8 = 4;
/// Room→client opcode: kick/ban.
pub const GAME_OP_KICK: u8 = 5;
/// Room→client opcode: chat message.
pub const GAME_OP_CHAT: u8 = 6;

/// Client→room opcode (class Ia.ta / Ia.Oi).
pub const CLIENT_OP_INPUT: u8 = 1;
/// Client→room opcode: ping.
pub const CLIENT_OP_PING: u8 = 2;

// =============================================================================
// Protocol constants
// =============================================================================

/// Supported Haxball protocol version.
pub const PROTOCOL_VERSION: u16 = 9;

/// Room WebSocket ping interval (qb.Ap: setInterval(..., 4E4)).
pub const PING_INTERVAL_MS: u64 = 40_000;

/// Minimum reconnect delay (qb.Kr).
pub const RECONNECT_DELAY_MS: u64 = 10_000;

/// Additional reconnect jitter (qb.Lr).
pub const RECONNECT_JITTER_MS: u64 = 50_000;

// =============================================================================
// WebSocket close codes
// =============================================================================

/// The room has been closed.
pub const WS_CLOSE_ROOM_CLOSED: u16 = 4001;
/// The room is full.
pub const WS_CLOSE_ROOM_FULL: u16 = 4100;
/// Wrong room password.
pub const WS_CLOSE_WRONG_PASSWORD: u16 = 4101;
/// The player is banned from the room.
pub const WS_CLOSE_BANNED: u16 = 4102;
/// Protocol version mismatch.
pub const WS_CLOSE_VERSION_MISMATCH: u16 = 4103;
/// reCAPTCHA request to join the room.
pub const WS_CLOSE_RECAPTCHA_REQUIRED: u16 = 4004;

// =============================================================================
// Deflate-raw compression
// =============================================================================

/// Compresses `data` with deflate-raw (without zlib/gzip header).
pub fn deflate_raw(data: &[u8]) -> HaxResult<Vec<u8>> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(data)
        .map_err(|_| HaxError::with_code(ErrorCode::SerializationError))?;
    encoder
        .finish()
        .map_err(|_| HaxError::with_code(ErrorCode::SerializationError))
}

/// Decompresses `data` from deflate-raw.
pub fn inflate_raw(data: &[u8]) -> HaxResult<Vec<u8>> {
    let mut decoder = DeflateDecoder::new(data);
    let mut decoded = Vec::new();
    decoder
        .read_to_end(&mut decoded)
        .map_err(|_| HaxError::with_code(ErrorCode::SerializationError))?;
    Ok(decoded)
}

// =============================================================================
// Connection modes
// =============================================================================

/// Signaling connection mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalingMode {
    /// Client joining a room (class `dc`).
    Client,
    /// Room/host side (class `qb`).
    Room,
}

// =============================================================================
// Offer extra payload (class Ia.Za): [version u16][password nullable str].
// =============================================================================

/// Encodes the client offer extra payload: [u16 BE version][str? password].
pub fn encode_client_extra(version: u16, password: Option<&str>) -> HaxResult<Vec<u8>> {
    let mut writer = FrameWriter::new();
    writer.write_u16_be(version);
    writer.write_nullable_string(password);
    Ok(writer.into_inner())
}

/// Decodes the room-side extra payload: [u16 BE version][str? password].
pub fn decode_client_extra(data: &[u8]) -> HaxResult<(u16, Option<String>)> {
    let mut reader = FrameReader::new(data);
    let version = reader.read_u16_be()?;
    let password = reader.read_nullable_string()?;
    Ok((version, password))
}

// =============================================================================
// Client → room offer (frame opcode 1, CLIENT mode).
//
// Frame payload (after the opcode 1 byte):
//   [deflateRaw: [u8 initiator][str sdp][json candidates][extra?]]
//
// where:
//   initiator: 0 for a normal joiner (dc.yh = false)
//   extra: [u16 version=9][str? password]
// =============================================================================

/// Encodes the client offer body (before compression).
/// `[u8 initiator][str sdp][json candidates][extra?]`
pub fn encode_client_offer_body(
    is_initiator: bool,
    description: &SessionDescription,
    candidates: &[IceCandidate],
    extra: Option<&[u8]>,
) -> HaxResult<Vec<u8>> {
    let mut writer = FrameWriter::new();
    writer.write_u8(if is_initiator { 1 } else { 0 });
    writer.write_varint_string(&description.sdp);

    let candidates_json = serde_json::to_string(candidates)
        .map_err(|_| HaxError::with_code(ErrorCode::SerializationError))?;
    writer.write_varint_string(&candidates_json);

    if let Some(extra_data) = extra {
        writer.write_bytes(extra_data);
    }

    Ok(writer.into_inner())
}

/// Encodes the entire client offer frame (opcode 1 + compressed payload).
/// Frame: `[1][deflateRaw([u8 initiator][str sdp][json candidates][extra?])]`
pub fn encode_client_offer_frame(
    is_initiator: bool,
    description: &SessionDescription,
    candidates: &[IceCandidate],
    version: u16,
    password: Option<&str>,
) -> HaxResult<Vec<u8>> {
    let extra = encode_client_extra(version, password)?;
    let body = encode_client_offer_body(is_initiator, description, candidates, Some(&extra))?;
    let compressed_body = deflate_raw(&body)?;

    let mut frame = FrameWriter::new();
    frame.write_u8(OP_SDP);
    frame.write_bytes(&compressed_body);

    Ok(frame.into_inner())
}

// =============================================================================
// Room → client answer (frame opcode 1, CLIENT mode).
//
// Frame payload (after the opcode 1 byte):
//   [deflateRaw: [str sdp][json candidates]]
//
// NOTE: WITHOUT peerId, WITHOUT sid, WITHOUT initiator byte.
// =============================================================================

/// Decodes the answer body (after decompression).
/// [str sdp][json candidates]
pub fn decode_client_answer_payload(
    decoded: &[u8],
) -> HaxResult<(SessionDescription, Vec<IceCandidate>)> {
    let mut reader = FrameReader::new(decoded);
    let sdp = reader.read_varint_string()?;
    let candidates_json = reader.read_varint_string()?;
    let mut candidates = serde_json::from_str::<Vec<IceCandidate>>(&candidates_json)
        .map_err(|_| HaxError::with_code(ErrorCode::SerializationError))?;
    for candidate in &mut candidates {
        if let Some(normalized) = candidate.candidate.strip_prefix("a=") {
            candidate.candidate = normalized.to_string();
        }
    }
    Ok((
        SessionDescription {
            r#type: SdpType::Answer,
            sdp,
        },
        candidates,
    ))
}

/// Decodes a room→client answer frame (opcode 1).
/// Frame: `[1][deflateRaw([str sdp][json candidates])]`
pub fn decode_client_answer_frame(
    bytes: &[u8],
) -> HaxResult<(SessionDescription, Vec<IceCandidate>)> {
    if bytes.is_empty() {
        return Err(HaxError::with_code(ErrorCode::SerializationError));
    }
    let opcode = bytes[0];
    if opcode != OP_SDP {
        return Err(HaxError::new(
            ErrorCode::SerializationError,
            vec![format!("expected opcode {}, found {}", OP_SDP, opcode)],
        ));
    }
    let compressed = &bytes[1..];
    let decoded = inflate_raw(&compressed)?;
    decode_client_answer_payload(&decoded)
}

/// Encodes the room-side answer frame (opcode 1 + peerId + compressed payload).
/// Room→relay frame: [1][u32 BE peerId][deflateRaw([str sdp][json candidates])]
pub fn encode_room_answer_frame(
    peer_id: u32,
    description: &SessionDescription,
    candidates: &[IceCandidate],
) -> HaxResult<Vec<u8>> {
    let mut body_writer = FrameWriter::new();
    body_writer.write_varint_string(&description.sdp);
    let candidates_json = serde_json::to_string(candidates)
        .map_err(|_| HaxError::with_code(ErrorCode::SerializationError))?;
    body_writer.write_varint_string(&candidates_json);
    let body = body_writer.into_inner();
    let compressed_body = deflate_raw(&body)?;

    let mut frame = FrameWriter::new();
    frame.write_u8(OP_SDP);
    frame.write_u32_be(peer_id);
    frame.write_bytes(&compressed_body);

    Ok(frame.into_inner())
}

// =============================================================================
// ICE candidate (opcode 4).
//
// CLIENT sends:    [4][deflateRaw(json candidate)]
// CLIENT receives: [4][deflateRaw(json candidate)]
// ROOM sends:      [4][u32 BE peerId][deflateRaw(json candidate)]
// ROOM receives:   [4][u32 BE peerId][deflateRaw(json candidate)]
// =============================================================================

/// Encodes a client-side ICE candidate.
/// Frame: [4][deflateRaw(json candidate)]
pub fn encode_client_ice_frame(candidate: &IceCandidate) -> HaxResult<Vec<u8>> {
    let candidate_json = serde_json::to_string(candidate)
        .map_err(|_| HaxError::with_code(ErrorCode::SerializationError))?;
    let compressed = deflate_raw(candidate_json.as_bytes())?;

    let mut frame = FrameWriter::new();
    frame.write_u8(OP_ICE);
    frame.write_bytes(&compressed);

    Ok(frame.into_inner())
}

/// Encodes a room-side ICE candidate.
/// Frame: [4][u32 BE peerId][deflateRaw(json candidate)]
pub fn encode_room_ice_frame(peer_id: u32, candidate: &IceCandidate) -> HaxResult<Vec<u8>> {
    let candidate_json = serde_json::to_string(candidate)
        .map_err(|_| HaxError::with_code(ErrorCode::SerializationError))?;
    let compressed = deflate_raw(candidate_json.as_bytes())?;

    let mut frame = FrameWriter::new();
    frame.write_u8(OP_ICE);
    frame.write_u32_be(peer_id);
    frame.write_bytes(&compressed);

    Ok(frame.into_inner())
}

/// Decodes an ICE candidate received from the client (without peerId).
/// Frame: [4][deflateRaw(json candidate)]
pub fn decode_client_ice_frame(bytes: &[u8]) -> HaxResult<IceCandidate> {
    if bytes.is_empty() {
        return Err(HaxError::with_code(ErrorCode::SerializationError));
    }
    let opcode = bytes[0];
    if opcode != OP_ICE {
        return Err(HaxError::new(
            ErrorCode::SerializationError,
            vec![format!("expected opcode {}, found {}", OP_ICE, opcode)],
        ));
    }
    let compressed = &bytes[1..];
    let decoded = inflate_raw(&compressed)?;
    let candidate: IceCandidate = serde_json::from_slice(&decoded)
        .map_err(|_| HaxError::with_code(ErrorCode::SerializationError))?;
    Ok(candidate)
}

/// Decodes an ICE candidate received from the room (with peerId).
/// Frame: [4][u32 BE peerId][deflateRaw(json candidate)]
pub fn decode_room_ice_frame(bytes: &[u8]) -> HaxResult<(u32, IceCandidate)> {
    if bytes.len() < 5 {
        return Err(HaxError::with_code(ErrorCode::SerializationError));
    }
    let opcode = bytes[0];
    if opcode != OP_ICE {
        return Err(HaxError::new(
            ErrorCode::SerializationError,
            vec![format!("expected opcode {}, found {}", OP_ICE, opcode)],
        ));
    }
    let mut reader = FrameReader::new(&bytes[1..]);
    let peer_id = reader.read_u32_be()?;
    let compressed = reader.read_bytes(reader.remaining())?;
    let decoded = inflate_raw(&compressed)?;
    let candidate: IceCandidate = serde_json::from_slice(&decoded)
        .map_err(|_| HaxError::with_code(ErrorCode::SerializationError))?;
    Ok((peer_id, candidate))
}

// =============================================================================
// Ready (opcode 0, client→room, no payload)
// =============================================================================

/// Encodes the "ready" frame (opcode 0, no payload).
/// The client sends it right after the offer (dc: g.ua.jg.then(() => g.Uc(0, null))).
pub fn encode_ready_frame() -> Vec<u8> {
    vec![OP_ERROR] // opcode 0 without payload
}

// =============================================================================
// Error (opcode 0, room→client): [0][u32 BE peerId][u16 BE code]
// =============================================================================

/// Encodes an error frame (opcode 0).
/// Frame: [0][u32 BE peerId][u16 BE code]
pub fn encode_error_frame(peer_id: u32, code: u16) -> HaxResult<Vec<u8>> {
    let mut frame = FrameWriter::new();
    frame.write_u8(OP_ERROR);
    frame.write_u32_be(peer_id);
    frame.write_u16_be(code);
    Ok(frame.into_inner())
}

/// Decodes an error frame.
pub fn decode_error_frame(bytes: &[u8]) -> HaxResult<(u32, u16)> {
    if bytes.len() < 7 {
        return Err(HaxError::with_code(ErrorCode::SerializationError));
    }
    let mut reader = FrameReader::new(&bytes[1..]);
    let peer_id = reader.read_u32_be()?;
    let code = reader.read_u16_be()?;
    Ok((peer_id, code))
}

// =============================================================================
// WS ping (opcode 8, room→relay, every 40s)
// =============================================================================

/// Encodes a WebSocket ping frame (opcode 8).
pub fn encode_ping_frame() -> Vec<u8> {
    vec![OP_PING]
}

// =============================================================================
// Room ID (opcode 5, relay→host): [5][u8 len][roomId]
// =============================================================================

/// Encodes a room ID frame (opcode 5).
pub fn encode_room_id_frame(room_id: &str) -> HaxResult<Vec<u8>> {
    let bytes = room_id.as_bytes();
    if bytes.len() > 255 {
        return Err(HaxError::with_code(ErrorCode::SerializationError));
    }
    let mut frame = FrameWriter::new();
    frame.write_u8(OP_ROOM_ID);
    frame.write_u8(bytes.len() as u8);
    frame.write_bytes(bytes);
    Ok(frame.into_inner())
}

/// Decodes a room ID frame.
pub fn decode_room_id_frame(bytes: &[u8]) -> HaxResult<String> {
    if bytes.len() < 2 {
        return Err(HaxError::with_code(ErrorCode::SerializationError));
    }
    let mut reader = FrameReader::new(&bytes[1..]);
    reader.read_string_u8()
}

// =============================================================================
// Room token (opcode 6, relay→host): [6][token UTF-8 until end of frame]
// =============================================================================

/// Encodes a token frame (opcode 6).
pub fn encode_token_frame(token: &str) -> HaxResult<Vec<u8>> {
    let mut frame = FrameWriter::new();
    frame.write_u8(OP_ROOM_TOKEN);
    frame.write_bytes(token.as_bytes());
    Ok(frame.into_inner())
}

/// Decodes a token frame (rest of the frame as UTF-8).
pub fn decode_token_frame(bytes: &[u8]) -> HaxResult<String> {
    if bytes.is_empty() {
        return Err(HaxError::with_code(ErrorCode::SerializationError));
    }
    String::from_utf8(bytes[1..].to_vec())
        .map_err(|_| HaxError::with_code(ErrorCode::SerializationError))
}

// =============================================================================
// Hello (opcode 7, host→relay): [7][raw data]
// =============================================================================

/// Encodes a hello frame (opcode 7).
pub fn encode_hello_frame(data: &[u8]) -> HaxResult<Vec<u8>> {
    let mut frame = FrameWriter::new();
    frame.write_u8(OP_HELLO);
    frame.write_bytes(data);
    Ok(frame.into_inner())
}

// =============================================================================
// SetCf (opcode 9, host→relay): [9][cf u8]
// =============================================================================

/// Encodes a setCf frame (opcode 9).
pub fn encode_set_cf_frame(cf: bool) -> HaxResult<Vec<u8>> {
    let mut frame = FrameWriter::new();
    frame.write_u8(OP_SET_CF);
    frame.write_u8(if cf { 1 } else { 0 });
    Ok(frame.into_inner())
}

/// Decodes a setCf frame.
pub fn decode_set_cf_frame(bytes: &[u8]) -> HaxResult<bool> {
    if bytes.len() < 2 {
        return Err(HaxError::with_code(ErrorCode::SerializationError));
    }
    Ok(bytes[1] != 0)
}

// =============================================================================
// Offer received on the room side (relay → host).
//
// Frame payload (after opcode 1):
//   [u32 BE peerId][u8 sidLen][sid bytes][deflateRaw: offer_body]
//
// offer_body (after inflate):
//   [u8 initiator][str sdp][json candidates][extra?]
// =============================================================================

/// SDP offer received by the room (host side).
#[derive(Debug, Clone)]
pub struct RoomOfferReceived {
    /// ID of the peer that sent the offer.
    pub peer_id: u32,
    /// Hex session ID of the peer.
    pub sid: String,
    /// Whether the peer declared itself as initiator.
    pub is_initiator: bool,
    /// SDP description of the offer.
    pub description: SessionDescription,
    /// ICE candidates included in the offer.
    pub candidates: Vec<IceCandidate>,
    /// Protocol version of the client.
    pub version: u16,
    /// Room password (if present).
    pub password: Option<String>,
}

/// Decodes an offer received by the room (relay → host).
/// Frame: `[1][u32 BE peerId][u8 sidLen][sid][deflateRaw([u8 initiator][str sdp][json candidates][extra?])]`
pub fn decode_room_offer_frame(bytes: &[u8]) -> HaxResult<RoomOfferReceived> {
    if bytes.len() < 6 {
        return Err(HaxError::with_code(ErrorCode::SerializationError));
    }
    let mut reader = FrameReader::new(&bytes[1..]);
    let peer_id = reader.read_u32_be()?;
    let sid_len = reader.read_u8()? as usize;
    let sid_bytes = reader.read_bytes(sid_len)?;
    let sid = hex::encode(sid_bytes);

    let compressed = reader.read_bytes(reader.remaining())?;
    let decoded = inflate_raw(&compressed)?;
    let mut inner = FrameReader::new(&decoded);

    let is_initiator = inner.read_u8()? != 0;
    let sdp = inner.read_varint_string()?;
    let candidates_json = inner.read_varint_string()?;
    let mut candidates = serde_json::from_str::<Vec<IceCandidate>>(&candidates_json)
        .map_err(|_| HaxError::with_code(ErrorCode::SerializationError))?;
    for candidate in &mut candidates {
        if let Some(normalized) = candidate.candidate.strip_prefix("a=") {
            candidate.candidate = normalized.to_string();
        }
    }

    // Extra: [u16 version][str? password] (if present)
    let (version, password) = if inner.remaining() >= 2 {
        decode_client_extra(&inner.read_bytes(inner.remaining())?)?
    } else {
        (PROTOCOL_VERSION, None)
    };

    Ok(RoomOfferReceived {
        peer_id,
        sid,
        is_initiator,
        description: SessionDescription {
            r#type: SdpType::Offer,
            sdp,
        },
        candidates,
        version,
        password,
    })
}

// =============================================================================
// Game protocol — decoding messages from the data channels
// =============================================================================

/// Challenge received from the room (opcode 0 on channel ro).
/// Payload: [varint len][challenge bytes]
pub fn decode_challenge(payload: &[u8]) -> HaxResult<Vec<u8>> {
    let mut reader = FrameReader::new(payload);
    let len = reader.read_varint()? as usize;
    reader.read_bytes(len)
}

/// Room state (opcode 1 on channel ro, deflateRaw).
/// Returns the decompressed bytes (full parsing is up to the caller).
pub fn decode_game_state(compressed: &[u8]) -> HaxResult<Vec<u8>> {
    inflate_raw(&compressed)
}

/// Ping reply (opcode 4 on channel uu).
/// Payload: [f64 BE hostTime][f64 BE echoedTime]
pub fn decode_ping_reply(payload: &[u8]) -> HaxResult<(f64, f64)> {
    let mut reader = FrameReader::new(payload);
    let host_time = reader.read_f64_be()?;
    let echoed_time = reader.read_f64_be()?;
    Ok((host_time, echoed_time))
}

/// Kick/ban (opcode 5 on channel ro).
/// Payload: [u8 banned][str reason][str? by]
pub fn decode_kick(payload: &[u8]) -> HaxResult<KickInfo> {
    let mut reader = FrameReader::new(payload);
    let banned = reader.read_u8()? != 0;
    let reason = reader.read_varint_string()?;
    let by = if reader.remaining() > 0 {
        reader.read_varint_string()?
    } else {
        String::new()
    };
    Ok(KickInfo { banned, reason, by })
}

/// Kick/ban information.
#[derive(Debug, Clone)]
pub struct KickInfo {
    /// Whether the player was banned (in addition to being kicked).
    pub banned: bool,
    /// Kick/ban reason.
    pub reason: String,
    /// Author of the kick/ban.
    pub by: String,
}

/// Chat (opcode 6 on channel ro).
/// Payload: [u8 type][event fields]
/// Type 0 (class Jb): [str message][i32 color][u8 style][u8 flag]
pub fn decode_chat(payload: &[u8]) -> HaxResult<ChatMessage> {
    let mut reader = FrameReader::new(payload);
    let msg_type = reader.read_u8()?;
    if msg_type != 0 {
        return Err(HaxError::new(
            ErrorCode::SerializationError,
            vec![format!("unsupported chat type: {}", msg_type)],
        ));
    }
    let text = reader.read_varint_string()?;
    let color = if reader.remaining() >= 4 {
        reader.read_i32_be()?
    } else {
        0
    };
    let style = if reader.remaining() >= 1 {
        reader.read_u8()?
    } else {
        0
    };
    Ok(ChatMessage { text, color, style })
}

/// Decoded chat message.
#[derive(Debug, Clone)]
pub struct ChatMessage {
    /// Message text.
    pub text: String,
    /// Message color (RGB/A integer).
    pub color: i32,
    /// Message style.
    pub style: u8,
}

/// Client→room auth reply (opcode 0 on channel `ro`).
/// Payload: `[varint len auth][auth][varint len info][info]`
/// where auth = `Identity::sign_challenge` (optional: len 0 if anonymous) and
/// info = `encode_client_info`.
pub fn encode_auth_reply_frame(auth: Option<&[u8]>, info: &[u8]) -> HaxResult<Vec<u8>> {
    let mut writer = FrameWriter::new();
    writer.write_u8(GAME_OP_CHALLENGE);
    match auth {
        Some(auth) => {
            writer.write_varint(auth.len() as u64);
            writer.write_bytes(auth);
        }
        None => writer.write_varint(0),
    }
    writer.write_varint(info.len() as u64);
    writer.write_bytes(info);
    Ok(writer.into_inner())
}

/// Client info for the challenge reply (`Ia.Ur` → info):
/// `[str name][str country][str? avatar]`.
pub fn encode_client_info(name: &str, country: &str, avatar: Option<&str>) -> HaxResult<Vec<u8>> {
    let mut writer = FrameWriter::new();
    writer.write_varint_string(name);
    writer.write_varint_string(country);
    writer.write_nullable_string(avatar);
    Ok(writer.into_inner())
}

/// Client→room auth reply (opcode 0 on channel ro).
/// Payload: `[varint len auth][auth][varint len info][info]`
/// where auth = [u8 1][u16 len][str x][str y][challenge][64-byte raw signature]
///       info = [str name][str country][str? avatar]
pub fn decode_auth_reply(payload: &[u8]) -> HaxResult<AuthReply> {
    let mut reader = FrameReader::new(payload);
    let auth_len = reader.read_varint()? as usize;
    let auth = if auth_len > 0 {
        Some(reader.read_bytes(auth_len)?)
    } else {
        None
    };
    let info_len = reader.read_varint()? as usize;
    let info = reader.read_bytes(info_len)?;

    // Parsing info: [str name][str country][str? avatar]
    let mut info_reader = FrameReader::new(&info);
    let name = info_reader.read_varint_string()?;
    let country = info_reader.read_varint_string()?;
    let avatar = if info_reader.remaining() > 0 {
        info_reader.read_nullable_string()?
    } else {
        None
    };

    Ok(AuthReply {
        auth,
        name,
        country,
        avatar,
    })
}

/// Decoded auth reply.
#[derive(Debug, Clone)]
pub struct AuthReply {
    /// `auth` blob (challenge signature) or `None` if anonymous.
    pub auth: Option<Vec<u8>>,
    /// Player name.
    pub name: String,
    /// Player country code.
    pub country: String,
    /// Optional player avatar.
    pub avatar: Option<String>,
}

/// Client→room ping (opcode 2 on channel uu).
/// Payload: [f64 BE timestamp][varint average latency]
pub fn decode_client_ping(payload: &[u8]) -> HaxResult<(f64, u32)> {
    let mut reader = FrameReader::new(payload);
    let timestamp = reader.read_f64_be()?;
    let latency = reader.read_varint()? as u32;
    Ok((timestamp, latency))
}

// =============================================================================
// Test
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate() -> IceCandidate {
        IceCandidate {
            candidate: "candidate:1 1 udp 2122260223 127.0.0.1 12345 typ host".to_string(),
            sdp_mid: Some("0".to_string()),
            sdp_mline_index: Some(0),
            username_fragment: None,
        }
    }

    #[test]
    fn client_offer_frame_format() {
        let offer = SessionDescription::offer("v=0\r\no=rtc 1 0 IN IP4 127.0.0.1\r\n".to_string());
        let encoded = encode_client_offer_frame(false, &offer, &[candidate()], 9, None).unwrap();

        // Opcode 1
        assert_eq!(encoded[0], OP_SDP);
        // Compressed payload
        let decoded = inflate_raw(&encoded[1..]).unwrap();
        let mut reader = FrameReader::new(&decoded);
        assert_eq!(reader.read_u8().unwrap(), 0); // initiator = false
        assert_eq!(reader.read_varint_string().unwrap(), offer.sdp);
        let candidates_json = reader.read_varint_string().unwrap();
        let candidates: Vec<IceCandidate> = serde_json::from_str(&candidates_json).unwrap();
        assert_eq!(candidates.len(), 1);
        // Extra: [u16 version][str? password]
        assert_eq!(reader.read_u16_be().unwrap(), 9);
        assert_eq!(reader.read_varint().unwrap(), 0); // password = null
    }

    #[test]
    fn client_offer_frame_with_password() {
        let offer = SessionDescription::offer("v=0\r\n".to_string());
        let encoded = encode_client_offer_frame(false, &offer, &[], 9, Some("secret")).unwrap();
        let decoded = inflate_raw(&encoded[1..]).unwrap();
        let mut reader = FrameReader::new(&decoded);
        assert_eq!(reader.read_u8().unwrap(), 0); // initiator
        let _sdp = reader.read_varint_string().unwrap();
        let _cand_json = reader.read_varint_string().unwrap();
        assert_eq!(reader.read_u16_be().unwrap(), 9);
        let pw_len = reader.read_varint().unwrap();
        assert_eq!(pw_len, 7); // len("secret")+1
        let pw_bytes = reader.read_bytes(6).unwrap();
        assert_eq!(pw_bytes, b"secret");
    }

    #[test]
    fn client_answer_frame_roundtrip() {
        let answer =
            SessionDescription::answer("v=0\r\no=rtc 2 0 IN IP4 127.0.0.1\r\n".to_string());

        // Encode the way the room would do it (opcode 1 + compressed payload, without peerId for the client)
        let mut body_writer = FrameWriter::new();
        body_writer.write_varint_string(&answer.sdp);
        let candidates_json = serde_json::to_string(&[candidate()]).unwrap();
        body_writer.write_varint_string(&candidates_json);
        let body = body_writer.into_inner();
        let compressed = deflate_raw(&body).unwrap();

        let mut frame = FrameWriter::new();
        frame.write_u8(OP_SDP);
        frame.write_bytes(&compressed);
        let encoded = frame.into_inner();

        // Decode on the client side
        let (desc, cands) = decode_client_answer_frame(&encoded).unwrap();
        assert_eq!(desc.r#type, SdpType::Answer);
        assert_eq!(desc.sdp, answer.sdp);
        assert_eq!(cands.len(), 1);
    }

    #[test]
    fn client_ice_frame_roundtrip() {
        let cand = candidate();
        let encoded = encode_client_ice_frame(&cand).unwrap();
        let decoded = decode_client_ice_frame(&encoded).unwrap();
        assert_eq!(decoded.candidate, cand.candidate);
    }

    #[test]
    fn room_ice_frame_roundtrip() {
        let cand = candidate();
        let encoded = encode_room_ice_frame(42, &cand).unwrap();
        let (peer_id, decoded) = decode_room_ice_frame(&encoded).unwrap();
        assert_eq!(peer_id, 42);
        assert_eq!(decoded.candidate, cand.candidate);
    }

    #[test]
    fn ready_frame() {
        let encoded = encode_ready_frame();
        assert_eq!(encoded, vec![OP_ERROR]);
        assert_eq!(encoded.len(), 1);
    }

    #[test]
    fn error_frame_roundtrip() {
        let encoded = encode_error_frame(42, 0).unwrap();
        let (peer_id, code) = decode_error_frame(&encoded).unwrap();
        assert_eq!(peer_id, 42);
        assert_eq!(code, 0);
    }

    #[test]
    fn room_id_frame_roundtrip() {
        let encoded = encode_room_id_frame("ROOM_ID").unwrap();
        let decoded = decode_room_id_frame(&encoded).unwrap();
        assert_eq!(decoded, "ROOM_ID");
    }

    #[test]
    fn token_frame_roundtrip() {
        let encoded = encode_token_frame("ROOM_TOKEN").unwrap();
        let decoded = decode_token_frame(&encoded).unwrap();
        assert_eq!(decoded, "ROOM_TOKEN");
    }

    #[test]
    fn set_cf_frame_roundtrip() {
        let encoded = encode_set_cf_frame(true).unwrap();
        let decoded = decode_set_cf_frame(&encoded).unwrap();
        assert!(decoded);
    }

    #[test]
    fn ping_frame() {
        let encoded = encode_ping_frame();
        assert_eq!(encoded, vec![OP_PING]);
    }

    #[test]
    fn client_extra_roundtrip() {
        let extra = encode_client_extra(9, Some("pass")).unwrap();
        let (version, password) = decode_client_extra(&extra).unwrap();
        assert_eq!(version, 9);
        assert_eq!(password, Some("pass".to_string()));
    }

    #[test]
    fn room_offer_frame_decode() {
        // Build an offer the way the relay would send it to the room
        let offer = SessionDescription::offer("v=0\r\n".to_string());
        let extra = encode_client_extra(9, None).unwrap();
        let mut body_writer = FrameWriter::new();
        body_writer.write_u8(0); // initiator = false
        body_writer.write_varint_string(&offer.sdp);
        let candidates_json = serde_json::to_string(&[candidate()]).unwrap();
        body_writer.write_varint_string(&candidates_json);
        body_writer.write_bytes(&extra);
        let body = body_writer.into_inner();
        let compressed = deflate_raw(&body).unwrap();

        let mut frame = FrameWriter::new();
        frame.write_u8(OP_SDP);
        frame.write_u32_be(42); // peerId
        frame.write_u8(4); // sidLen
        frame.write_bytes(&[0x01, 0x02, 0x03, 0x04]); // sid
        frame.write_bytes(&compressed);
        let encoded = frame.into_inner();

        let received = decode_room_offer_frame(&encoded).unwrap();
        assert_eq!(received.peer_id, 42);
        assert_eq!(received.sid, "01020304");
        assert!(!received.is_initiator);
        assert_eq!(received.version, 9);
        assert_eq!(received.password, None);
        assert_eq!(received.description.sdp, offer.sdp);
        assert_eq!(received.candidates.len(), 1);
    }

    #[test]
    fn kick_decode() {
        let mut writer = FrameWriter::new();
        writer.write_u8(1); // banned
        writer.write_varint_string("bad name");
        writer.write_varint_string("admin");
        let payload = writer.into_inner();

        let kick = decode_kick(&payload).unwrap();
        assert!(kick.banned);
        assert_eq!(kick.reason, "bad name");
        assert_eq!(kick.by, "admin");
    }

    #[test]
    fn chat_decode() {
        let mut writer = FrameWriter::new();
        writer.write_u8(0); // type
        writer.write_varint_string("Hello!");
        writer.write_i32_be(0xFF0000); // red color
        writer.write_u8(1); // style
        let payload = writer.into_inner();

        let chat = decode_chat(&payload).unwrap();
        assert_eq!(chat.text, "Hello!");
        assert_eq!(chat.color, 0xFF0000);
        assert_eq!(chat.style, 1);
    }

    #[test]
    fn challenge_decode_from_ro_message() {
        // First real message received on the `ro` channel from the room:
        // [opcode 0 = challenge][varint len=8][8 challenge bytes]
        let data = [0x00, 0x08, 0x3f, 0xe7, 0xf6, 0x42, 0x96, 0xaf, 0xf2, 0x3e];
        let challenge = decode_challenge(&data[1..]).unwrap();
        assert_eq!(
            challenge,
            vec![0x3f, 0xe7, 0xf6, 0x42, 0x96, 0xaf, 0xf2, 0x3e]
        );
    }

    #[test]
    fn auth_reply_roundtrip() {
        let identity = crate::Identity::generate().unwrap();
        let challenge = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let auth = identity.sign_challenge(&challenge).unwrap();
        let info = encode_client_info("rust-client", "it", None).unwrap();
        let frame = encode_auth_reply_frame(Some(&auth), &info).unwrap();
        assert_eq!(frame[0], GAME_OP_CHALLENGE);

        let parsed = decode_auth_reply(&frame[1..]).unwrap();
        assert_eq!(parsed.auth.unwrap(), auth);
        assert_eq!(parsed.name, "rust-client");
        assert_eq!(parsed.country, "it");
        assert_eq!(parsed.avatar, None);

        // Anonymous client: auth len = 0
        let anon = encode_auth_reply_frame(None, &info).unwrap();
        let parsed_anon = decode_auth_reply(&anon[1..]).unwrap();
        assert!(parsed_anon.auth.is_none());
        assert_eq!(parsed_anon.name, "rust-client");
    }

    #[test]
    fn ws_close_code_constants() {
        assert_eq!(WS_CLOSE_ROOM_CLOSED, 4001);
        assert_eq!(WS_CLOSE_ROOM_FULL, 4100);
        assert_eq!(WS_CLOSE_WRONG_PASSWORD, 4101);
        assert_eq!(WS_CLOSE_BANNED, 4102);
        assert_eq!(WS_CLOSE_VERSION_MISMATCH, 4103);
        assert_eq!(WS_CLOSE_RECAPTCHA_REQUIRED, 4004);
        assert_eq!(PROTOCOL_VERSION, 9);
    }
}
