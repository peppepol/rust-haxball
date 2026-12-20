//! Example: hosting a room kept alive for join tests.
#![allow(missing_docs)]

use haxball_addons::{RoomConfig, RoomConfigMetadata};
use haxball_api::{common_params, create_params, create_room, HaxError, HaxResult};
use std::sync::Arc;

struct HostRoomConfig;

impl RoomConfig for HostRoomConfig {
    fn name(&self) -> &str {
        "HostRoomConfig"
    }

    fn metadata(&self) -> RoomConfigMetadata {
        RoomConfigMetadata {
            name: self.name().to_string(),
            version: "1.0.0".to_string(),
            author: "rust-haxball".to_string(),
            description: "Host room kept alive for client join testing".to_string(),
        }
    }

    fn on_open(&self) -> HaxResult<()> {
        println!("HOST: Room WebSocket connected");
        Ok(())
    }

    fn on_close(&self, error: Option<HaxError>) -> HaxResult<()> {
        if let Some(error) = error {
            eprintln!("HOST: Room closed with error: {error}");
        }
        Ok(())
    }
}

#[tokio::main]
async fn main() -> HaxResult<()> {
    let token = std::env::var("HAXBALL_TOKEN").map_err(|_| {
        HaxError::new(
            haxball_api::ErrorCode::InvalidToken,
            vec!["HAXBALL_TOKEN".to_string()],
        )
    })?;
    let room = create_room(
        create_params("Rust-Host-Room", Some(token)),
        Some(common_params("rust-host", "tr", None)),
        Some(Arc::new(HostRoomConfig)),
    )
    .await?;

    println!("HOST_ROOM_ID={}", room.id);
    println!("HOST_ROOM_LINK={}", room.link());

    // Keep the room alive until Ctrl+C is pressed
    tokio::signal::ctrl_c().await.unwrap();
    room.leave().await?;
    println!("HOST: Room left");
    Ok(())
}
