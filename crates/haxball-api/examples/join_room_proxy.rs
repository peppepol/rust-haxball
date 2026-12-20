//! Example: joining a real room through a proxy (HTTP CONNECT or SOCKS5).
//!
//! Environment variables:
//! - `HAXBALL_ROOM_ID` (required): id of the room to join.
//! - `HAXBALL_PROXY` (required): proxy URL, e.g. `http://127.0.0.1:8080` or
//!   `socks5://127.0.0.1:1080` (optional `user:password` credentials).
//! - `HAXBALL_ROOM_TOKEN` (optional): room access token.
//! - `HAXBALL_IDENTITY` (optional): existing identity (`idkey.x.y.d`), otherwise a
//!   new ECDSA P-256 identity is generated.
//! - `HAXBALL_PLAYER_NAME` / `HAXBALL_COUNTRY` (optional): player name and country.
#![allow(missing_docs)]

use haxball_addons::{RoomConfig, RoomConfigMetadata};
use haxball_api::{
    common_params, generate_identity, identity_from_idkey, join_params, network::ProxyConfig,
    ApiConfig, ErrorCode, HaxError, HaxResult, HaxballAPI,
};
use std::sync::Arc;

struct JoinRoomProxyConfig;

impl RoomConfig for JoinRoomProxyConfig {
    fn name(&self) -> &str {
        "JoinRoomProxyConfig"
    }

    fn metadata(&self) -> RoomConfigMetadata {
        RoomConfigMetadata {
            name: self.name().to_string(),
            version: "1.0.0".to_string(),
            author: "rust-haxball".to_string(),
            description: "Room join example through a proxy".to_string(),
        }
    }

    fn on_open(&self) -> HaxResult<()> {
        println!("Room WebSocket connected through the proxy");
        Ok(())
    }

    fn on_close(&self, error: Option<HaxError>) -> HaxResult<()> {
        if let Some(error) = error {
            eprintln!("Room closed with error: {error}");
        }
        Ok(())
    }
}

#[tokio::main]
async fn main() -> HaxResult<()> {
    let room_id = std::env::var("HAXBALL_ROOM_ID")
        .map_err(|_| HaxError::new(ErrorCode::InvalidState, vec!["HAXBALL_ROOM_ID".to_string()]))?;
    let proxy_url = std::env::var("HAXBALL_PROXY")
        .map_err(|_| HaxError::new(ErrorCode::InvalidState, vec!["HAXBALL_PROXY".to_string()]))?;
    let token = std::env::var("HAXBALL_ROOM_TOKEN").ok();
    let identity = match std::env::var("HAXBALL_IDENTITY") {
        Ok(value) => identity_from_idkey(&value)?,
        Err(_) => generate_identity()?,
    };
    println!("Client identity x={}", identity.x);

    let player_name =
        std::env::var("HAXBALL_PLAYER_NAME").unwrap_or_else(|_| "rust-client".to_string());
    let country = std::env::var("HAXBALL_COUNTRY").unwrap_or_else(|_| "tr".to_string());

    // Configure the proxy: both the WebSocket connection and the backend HTTP
    // requests go through it.
    let mut config = ApiConfig::default();
    config.proxy = Some(ProxyConfig::from_url(&proxy_url)?);
    println!("Using proxy: {proxy_url}");

    let mut params = join_params(room_id, Some(identity));
    params.token = token;

    let api = HaxballAPI::init(config);
    let room = api
        .room()
        .join(
            params,
            Some(common_params(player_name, country, None)),
            Some(Arc::new(JoinRoomProxyConfig)),
        )
        .await?;

    println!("Joined room: {}", room.id);
    println!("Peer state: {:?}", room.peer_state().await);
    tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;
    room.leave().await?;
    Ok(())
}
