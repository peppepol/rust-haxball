//! `deflate-raw` compression used by the Haxball protocol.
//!
//! Synchronous variants accept `&[u8]`; asynchronous variants (parity with
//! `deflateRawAsync`/`inflateRawAsync`) take the buffer by value and run
//! on a Tokio blocking pool thread.

use haxball_core::{ErrorCode, HaxError, HaxResult};

/// Compresses a buffer with deflate-raw.
pub fn deflate_raw(data: &[u8]) -> HaxResult<Vec<u8>> {
    haxball_network::deflate_raw(data)
}

/// Decompresses a deflate-raw buffer.
pub fn inflate_raw(data: &[u8]) -> HaxResult<Vec<u8>> {
    haxball_network::inflate_raw(data)
}

/// Asynchronous version of [`deflate_raw`] (does not block the Tokio runtime).
pub async fn deflate_raw_async(data: Vec<u8>) -> HaxResult<Vec<u8>> {
    tokio::task::spawn_blocking(move || deflate_raw(&data))
        .await
        .map_err(|_| HaxError::with_code(ErrorCode::Unknown))?
}

/// Asynchronous version of [`inflate_raw`] (does not block the Tokio runtime).
pub async fn inflate_raw_async(data: Vec<u8>) -> HaxResult<Vec<u8>> {
    tokio::task::spawn_blocking(move || inflate_raw(&data))
        .await
        .map_err(|_| HaxError::with_code(ErrorCode::Unknown))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compression_roundtrip() {
        let data = b"haxball rust library: compress me repeatedly!";
        let compressed = deflate_raw(data).unwrap();
        let decompressed = inflate_raw(&compressed).unwrap();
        assert_eq!(decompressed, data);
    }

    #[tokio::test]
    async fn compression_roundtrip_async() {
        let data = b"async deflate/inflate roundtrip".to_vec();
        let compressed = deflate_raw_async(data.clone()).await.unwrap();
        let decompressed = inflate_raw_async(compressed).await.unwrap();
        assert_eq!(decompressed, data);
    }

    #[test]
    fn inflate_invalid_data_fails() {
        assert!(inflate_raw(&[0xff, 0xff, 0xff]).is_err());
    }
}
