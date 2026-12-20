//! Example: joining a real room with an ECDSA identity and challenge response.
#![allow(missing_docs)]

use haxball_addons::{RoomConfig, RoomConfigMetadata};
use haxball_api::{
    common_params, generate_identity, identity_from_idkey, join_params, join_room, ErrorCode,
    HaxError, HaxResult,
};
use std::sync::Arc;

struct JoinRoomConfig;

impl RoomConfig for JoinRoomConfig {
    fn name(&self) -> &str {
        "JoinRoomConfig"
    }

    fn metadata(&self) -> RoomConfigMetadata {
        RoomConfigMetadata {
            name: self.name().to_string(),
            version: "1.0.0".to_string(),
            author: "rust-haxball".to_string(),
            description: "Real room join example".to_string(),
        }
    }

    fn on_open(&self) -> HaxResult<()> {
        println!("Room WebSocket and WebRTC signaling connected");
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
    let token = std::env::var("HAXBALL_ROOM_TOKEN").ok();
    let identity = match std::env::var("HAXBALL_IDENTITY") {
        Ok(value) => identity_from_idkey(&value)?,
        Err(_) => generate_identity()?,
    };
    println!("Client identity x={}", identity.x);

    let player_name =
        std::env::var("HAXBALL_PLAYER_NAME").unwrap_or_else(|_| "rust-client".to_string());
    let country = std::env::var("HAXBALL_COUNTRY").unwrap_or_else(|_| "tr".to_string());

    let mut params = join_params(room_id, Some(identity));
    params.token = token;

    let room = join_room(
        params,
        Some(common_params(player_name, country, None)),
        Some(Arc::new(JoinRoomConfig)),
    )
    .await?;

    println!("Joined room: {}", room.id);
    println!("Peer state: {:?}", room.peer_state().await);
    tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;
    room.leave().await?;
    Ok(())
}
