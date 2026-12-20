//! Haxball WebSocket frame protocol.
//!
//! The protocol encodes/decodes messages with DataView-like primitives:
//!   - getUint8 / getInt8        -> single bytes
//!   - getUint16 / getInt16      -> 2-byte integers (little endian)
//!   - getUint32 / getInt32      -> 4-byte integers
//!   - getFloat32 / getFloat64   -> 4- and 8-byte floats
//!   - varint                    -> variable-length read (0x80 mask)
//!   - strings                   -> varint-prefixed length
//!
//! Frame format (outer encapsulation):
//!   [0]       : operation type (u8)
//!   [1..]     : payload bytes
//!
//! The payload is interpreted by FrameReader/FrameWriter, which support the
//! protocol types (varint, 8/16/32-bit int/uint, 32/64-bit float,
//! varint-prefixed strings).

use haxball_core::{HaxError, HaxResult, OperationType};

const HEADER_LEN: usize = 1;
const MAX_PAYLOAD_LEN: usize = 16 * 1024 * 1024; // 16 MB safety limit
const FLAG_COMPRESSED: u8 = 0x80;

// =============================================================================
// Frame (outer encapsulation)
// =============================================================================

/// Encoded Haxball frame ready to be sent over the WebSocket.
#[derive(Debug, Clone)]
pub struct Frame {
    /// Raw opcode byte (without compression flag).
    pub raw_op: u8,
    /// Interpreted operation type (or `Unknown`).
    pub op: OperationType,
    /// Whether the payload is compressed with deflate-raw.
    pub compressed: bool,
    /// Binary payload of the frame.
    pub payload: Vec<u8>,
}

impl Frame {
    /// Creates an uncompressed frame from the operation type and payload.
    pub fn new(op: OperationType, payload: Vec<u8>) -> Self {
        Frame {
            raw_op: op.as_u8(),
            op,
            compressed: false,
            payload,
        }
    }

    /// Creates a frame from a raw opcode byte and a payload, reading the
    /// compression flag (`0x80`) from the byte.
    pub fn from_raw_op(raw_op: u8, payload: Vec<u8>) -> Self {
        Frame {
            raw_op,
            op: OperationType::from_u8(raw_op & !FLAG_COMPRESSED).unwrap_or(OperationType::Unknown),
            compressed: (raw_op & FLAG_COMPRESSED) != 0,
            payload,
        }
    }

    /// Serializes the frame into raw bytes (binary WebSocket message).
    ///
    /// Format: `[opcode (with compression flag)][payload...]`.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(HEADER_LEN + self.payload.len());
        let mut op_byte = self.raw_op;
        if self.compressed {
            op_byte |= FLAG_COMPRESSED;
        }
        buf.push(op_byte);
        buf.extend_from_slice(&self.payload);
        buf
    }

    /// Deserialize a raw byte vector into a Frame.
    pub fn decode(bytes: &[u8]) -> HaxResult<Self> {
        if bytes.len() < HEADER_LEN {
            return Err(HaxError::with_code(
                haxball_core::ErrorCode::SerializationError,
            ));
        }
        let op_byte = bytes[0];
        let compressed = (op_byte & FLAG_COMPRESSED) != 0;
        let op_raw = op_byte & !FLAG_COMPRESSED;
        let op = OperationType::from_u8(op_raw).unwrap_or(OperationType::Unknown);
        if bytes.len() - HEADER_LEN > MAX_PAYLOAD_LEN {
            return Err(HaxError::with_code(
                haxball_core::ErrorCode::SerializationError,
            ));
        }
        let payload = bytes[HEADER_LEN..].to_vec();
        Ok(Frame {
            raw_op: op_raw,
            op,
            compressed,
            payload,
        })
    }
}

// =============================================================================
// FrameReader — reading primitive types from a payload (like DataView in JS)
// =============================================================================

/// Reader for decoding fields of a Haxball payload.
/// Reference: functions `s`, `ta`, `ok`, `ZM`, `Y`, `qM`, `Nk`, `d`, `vM` in api.js.
#[derive(Debug, Clone)]
pub struct FrameReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> FrameReader<'a> {
    /// Creates a reader positioned at the start of `data`.
    pub fn new(data: &'a [u8]) -> Self {
        FrameReader { data, pos: 0 }
    }

    /// Current position in the buffer (in bytes).
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// Number of bytes still to read.
    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    /// Reads a single unsigned byte (u8).
    pub fn read_u8(&mut self) -> HaxResult<u8> {
        self.check(1)?;
        let v = self.data[self.pos];
        self.pos += 1;
        Ok(v)
    }

    /// Reads a single signed byte (i8).
    pub fn read_i8(&mut self) -> HaxResult<i8> {
        self.read_u8().map(|v| v as i8)
    }

    /// Reads a 2-byte unsigned integer, little-endian (u16).
    pub fn read_u16_le(&mut self) -> HaxResult<u16> {
        self.check(2)?;
        let v = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    /// Reads a 2-byte unsigned integer, big-endian (u16).
    pub fn read_u16_be(&mut self) -> HaxResult<u16> {
        self.check(2)?;
        let v = u16::from_be_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    /// Reads a 4-byte unsigned integer, big-endian (u32).
    pub fn read_u32_be(&mut self) -> HaxResult<u32> {
        self.check(4)?;
        let v = u32::from_be_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(v)
    }

    /// Reads a 2-byte signed integer, little-endian (i16).
    pub fn read_i16_le(&mut self) -> HaxResult<i16> {
        self.read_u16_le().map(|v| v as i16)
    }

    /// Reads a 4-byte unsigned integer, little-endian (u32).
    pub fn read_u32_le(&mut self) -> HaxResult<u32> {
        self.check(4)?;
        let v = u32::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(v)
    }

    /// Reads a 4-byte signed integer, little-endian (i32).
    pub fn read_i32_le(&mut self) -> HaxResult<i32> {
        self.read_u32_le().map(|v| v as i32)
    }

    /// Reads a 4-byte float, little-endian (f32).
    pub fn read_f32_le(&mut self) -> HaxResult<f32> {
        self.read_u32_le().map(|bits| f32::from_bits(bits))
    }

    /// Reads an 8-byte float, little-endian (f64).
    pub fn read_f64_le(&mut self) -> HaxResult<f64> {
        self.check(8)?;
        let bits = u64::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
            self.data[self.pos + 4],
            self.data[self.pos + 5],
            self.data[self.pos + 6],
            self.data[self.pos + 7],
        ]);
        self.pos += 8;
        Ok(f64::from_bits(bits))
    }

    /// Reads a big-endian int32 (i32).
    pub fn read_i32_be(&mut self) -> HaxResult<i32> {
        self.check(4)?;
        let v = i32::from_be_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(v)
    }

    /// Reads an 8-byte float, big-endian (f64).
    pub fn read_f64_be(&mut self) -> HaxResult<f64> {
        self.check(8)?;
        let bits = u64::from_be_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
            self.data[self.pos + 4],
            self.data[self.pos + 5],
            self.data[self.pos + 6],
            self.data[self.pos + 7],
        ]);
        self.pos += 8;
        Ok(f64::from_bits(bits))
    }

    /// Reads a varint (variable length, 0x80 mask).
    /// Reference: function `vM` in api.js.
    pub fn read_varint(&mut self) -> HaxResult<u64> {
        let mut result: u64 = 0;
        let mut shift = 0;
        loop {
            if self.pos >= self.data.len() {
                return Err(HaxError::with_code(
                    haxball_core::ErrorCode::SerializationError,
                ));
            }
            let byte = self.data[self.pos];
            self.pos += 1;
            result |= ((byte & 0x7F) as u64) << shift;
            if byte & 0x80 == 0 {
                break;
            }
            shift += 7;
            if shift > 63 {
                return Err(HaxError::with_code(
                    haxball_core::ErrorCode::SerializationError,
                ));
            }
        }
        Ok(result)
    }

    /// Reads a string with a varint-prefixed length (like `kG` in api.js).
    pub fn read_varint_string(&mut self) -> HaxResult<String> {
        let len = self.read_varint()? as usize;
        self.check(len)?;
        let s = std::str::from_utf8(&self.data[self.pos..self.pos + len])
            .map_err(|_| HaxError::with_code(haxball_core::ErrorCode::SerializationError))?;
        self.pos += len;
        Ok(s.to_string())
    }

    /// Reads an optional string: varint `0` = `None`, otherwise
    /// `len = n + 1` followed by `n` UTF-8 bytes.
    pub fn read_nullable_string(&mut self) -> HaxResult<Option<String>> {
        let len = self.read_varint()? as usize;
        if len == 0 {
            return Ok(None);
        }
        self.check(len - 1)?;
        let s = std::str::from_utf8(&self.data[self.pos..self.pos + len - 1])
            .map_err(|_| HaxError::with_code(haxball_core::ErrorCode::SerializationError))?;
        self.pos += len - 1;
        Ok(Some(s.to_string()))
    }

    /// Reads a string with a single-byte length, used by handshake op 5.
    pub fn read_string_u8(&mut self) -> HaxResult<String> {
        let len = self.read_u8()? as usize;
        self.check(len)?;
        let s = std::str::from_utf8(&self.data[self.pos..self.pos + len])
            .map_err(|_| HaxError::with_code(haxball_core::ErrorCode::SerializationError))?;
        self.pos += len;
        Ok(s.to_string())
    }

    /// Reads `n` raw bytes.
    pub fn read_bytes(&mut self, n: usize) -> HaxResult<Vec<u8>> {
        self.check(n)?;
        let v = self.data[self.pos..self.pos + n].to_vec();
        self.pos += n;
        Ok(v)
    }

    /// Reads a bool (1 byte: 0=false, non-zero=true).
    pub fn read_bool(&mut self) -> HaxResult<bool> {
        self.read_u8().map(|v| v != 0)
    }

    fn check(&self, n: usize) -> HaxResult<()> {
        if self.pos + n > self.data.len() {
            return Err(HaxError::with_code(
                haxball_core::ErrorCode::SerializationError,
            ));
        }
        Ok(())
    }
}

// =============================================================================
// FrameWriter — writing primitive types into a payload
// =============================================================================

/// Writer for encoding fields of a Haxball payload.
#[derive(Debug, Clone, Default)]
pub struct FrameWriter {
    buf: Vec<u8>,
}

impl FrameWriter {
    /// Creates an empty writer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a writer with an initial capacity of `cap` bytes.
    pub fn with_capacity(cap: usize) -> Self {
        FrameWriter {
            buf: Vec::with_capacity(cap),
        }
    }

    /// Writes an unsigned byte.
    pub fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    /// Writes a signed byte.
    pub fn write_i8(&mut self, v: i8) {
        self.buf.push(v as u8);
    }

    /// Writes a little-endian `u16`.
    pub fn write_u16_le(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// Writes a big-endian `u16`.
    pub fn write_u16_be(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    /// Writes a big-endian `u32`.
    pub fn write_u32_be(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    /// Writes a little-endian `i16`.
    pub fn write_i16_le(&mut self, v: i16) {
        self.write_u16_le(v as u16);
    }

    /// Writes a little-endian `u32`.
    pub fn write_u32_le(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// Writes a little-endian `i32`.
    pub fn write_i32_le(&mut self, v: i32) {
        self.write_u32_le(v as u32);
    }

    /// Writes a little-endian `f32`.
    pub fn write_f32_le(&mut self, v: f32) {
        self.write_u32_le(v.to_bits());
    }

    /// Writes a little-endian `f64`.
    pub fn write_f64_le(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_bits().to_le_bytes());
    }

    /// Writes a big-endian `i32`.
    pub fn write_i32_be(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    /// Writes a big-endian `f64`.
    pub fn write_f64_be(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_bits().to_be_bytes());
    }

    /// Writes a varint.
    pub fn write_varint(&mut self, mut v: u64) {
        loop {
            let mut byte = (v & 0x7F) as u8;
            v >>= 7;
            if v != 0 {
                byte |= 0x80;
            }
            self.buf.push(byte);
            if v == 0 {
                break;
            }
        }
    }

    /// Writes a string with a varint-prefixed length.
    pub fn write_varint_string(&mut self, s: &str) {
        self.write_varint(s.len() as u64);
        self.buf.extend_from_slice(s.as_bytes());
    }

    /// Writes an optional string: `None` as varint `0`, otherwise
    /// `len + 1` followed by the UTF-8 bytes.
    pub fn write_nullable_string(&mut self, s: Option<&str>) {
        let Some(s) = s else {
            self.write_varint(0);
            return;
        };
        self.write_varint(s.len() as u64 + 1);
        self.buf.extend_from_slice(s.as_bytes());
    }

    /// Writes raw bytes.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// Writes a boolean (1=true, 0=false).
    pub fn write_bool(&mut self, v: bool) {
        self.buf.push(if v { 1 } else { 0 });
    }

    /// Consumes the writer and returns the accumulated buffer.
    pub fn into_inner(self) -> Vec<u8> {
        self.buf
    }

    /// Number of bytes written so far.
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// Whether the buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }
}

// =============================================================================
// JSON control messages (op 111)
// =============================================================================

/// Encode a JSON/text control message as a frame.
pub fn encode_json(op: OperationType, value: &serde_json::Value) -> HaxResult<Vec<u8>> {
    let payload = serde_json::to_vec(value)
        .map_err(|_| HaxError::with_code(haxball_core::ErrorCode::SerializationError))?;
    let frame = Frame {
        raw_op: 111,
        op,
        compressed: false,
        payload,
    };
    Ok(frame.encode())
}

/// Decode a JSON/text control message from a frame payload.
pub fn decode_json<T: serde::de::DeserializeOwned>(payload: &[u8]) -> HaxResult<T> {
    serde_json::from_slice(payload)
        .map_err(|_| HaxError::with_code(haxball_core::ErrorCode::SerializationError))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_frame_encode_decode() {
        let payload = vec![1, 2, 3, 4];
        let frame = Frame::new(OperationType::SendChat, payload.clone());
        let encoded = frame.encode();
        assert_eq!(encoded, vec![3, 1, 2, 3, 4]);
        let decoded = Frame::decode(&encoded).unwrap();
        assert_eq!(decoded.raw_op, 3);
        assert_eq!(decoded.op, OperationType::SendChat);
        assert!(!decoded.compressed);
        assert_eq!(decoded.payload, payload);
    }

    #[test]
    fn test_frame_compressed_flag() {
        let payload = vec![9; 10];
        let mut frame = Frame::new(OperationType::SetStadium, payload.clone());
        frame.compressed = true;
        let encoded = frame.encode();
        assert_eq!(encoded, vec![0x80 | 14, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9]);
        let decoded = Frame::decode(&encoded).unwrap();
        assert!(decoded.compressed);
        assert_eq!(decoded.payload, payload);
    }

    #[test]
    fn test_json_encode_decode() {
        let value = serde_json::json!({ "type": "chat", "msg": "hello" });
        let encoded = encode_json(OperationType::SendChat, &value).unwrap();
        let frame = Frame::decode(&encoded).unwrap();
        assert_eq!(frame.raw_op, 111);
        let decoded: serde_json::Value = decode_json(&frame.payload).unwrap();
        assert_eq!(decoded, value);
    }

    #[test]
    fn test_reader_writer_roundtrip() {
        let mut w = FrameWriter::new();
        w.write_u8(42);
        w.write_i8(-5);
        w.write_u16_le(0x1234);
        w.write_i16_le(-100);
        w.write_u32_le(0xDEADBEEF);
        w.write_i32_le(-1);
        w.write_f32_le(3.14);
        w.write_f64_le(2.718281828459045);
        w.write_varint(300);
        w.write_varint_string("hello");
        w.write_u8(5);
        w.write_varint_string("room");
        w.write_bytes(&[10, 20, 30]);
        w.write_bool(true);

        let buf = w.into_inner();
        let mut r = FrameReader::new(&buf);
        assert_eq!(r.read_u8().unwrap(), 42);
        assert_eq!(r.read_i8().unwrap(), -5);
        assert_eq!(r.read_u16_le().unwrap(), 0x1234);
        assert_eq!(r.read_i16_le().unwrap(), -100);
        assert_eq!(r.read_u32_le().unwrap(), 0xDEADBEEF);
        assert_eq!(r.read_i32_le().unwrap(), -1);
        assert!((r.read_f32_le().unwrap() - 3.14).abs() < 0.001);
        assert!((r.read_f64_le().unwrap() - 2.718281828459045).abs() < 0.000001);
        assert_eq!(r.read_varint().unwrap(), 300);
        assert_eq!(r.read_varint_string().unwrap(), "hello");
        assert_eq!(r.read_u8().unwrap(), 5);
        assert_eq!(r.read_varint_string().unwrap(), "room");
        assert_eq!(r.read_bytes(3).unwrap(), vec![10, 20, 30]);
        assert!(r.read_bool().unwrap());
        assert_eq!(r.pos(), buf.len());
    }

    #[test]
    fn test_varint_encoding() {
        let mut w = FrameWriter::new();
        w.write_varint(0);
        w.write_varint(127);
        w.write_varint(128);
        w.write_varint(300);
        w.write_varint(u64::MAX);

        let buf = w.into_inner();
        let mut r = FrameReader::new(&buf);
        assert_eq!(r.read_varint().unwrap(), 0);
        assert_eq!(r.read_varint().unwrap(), 127);
        assert_eq!(r.read_varint().unwrap(), 128);
        assert_eq!(r.read_varint().unwrap(), 300);
        assert_eq!(r.read_varint().unwrap(), u64::MAX);
    }

    #[test]
    fn test_reader_bounds() {
        let mut r = FrameReader::new(&[1, 2, 3]);
        assert!(r.read_u8().is_ok());
        assert!(r.read_u8().is_ok());
        assert!(r.read_u8().is_ok());
        assert!(r.read_u8().is_err());
        assert!(r.read_u16_le().is_err());
        assert!(r.read_varint().is_err());
    }

    #[test]
    fn test_frame_invalid() {
        assert!(Frame::decode(&[]).is_err());
        assert!(Frame::decode(&[0x80]).is_ok());
    }
}
