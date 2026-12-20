//! Example: creating a Haxball room as host.
#![allow(missing_docs)]

use haxball_addons::{RoomConfig, RoomConfigMetadata};
use haxball_api::{common_params, create_params, create_room, HaxError, HaxResult};
use std::sync::Arc;

struct ExampleRoomConfig;

impl RoomConfig for ExampleRoomConfig {
    fn name(&self) -> &str {
        "ExampleRoomConfig"
    }

    fn metadata(&self) -> RoomConfigMetadata {
        RoomConfigMetadata {
            name: self.name().to_string(),
            version: "1.0.0".to_string(),
            author: "rust-haxball".to_string(),
            description: "Minimal room creation example".to_string(),
        }
    }

    fn on_open(&self) -> HaxResult<()> {
        println!("Room WebSocket connected");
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
    let token = std::env::var("HAXBALL_TOKEN").map_err(|_| {
        HaxError::new(
            haxball_api::ErrorCode::InvalidToken,
            vec!["HAXBALL_TOKEN".to_string()],
        )
    })?;
    let room = create_room(
        create_params("Rust-Haxball-Test", Some(token)),
        Some(common_params("rust-host", "tr", None)),
        Some(Arc::new(ExampleRoomConfig)),
    )
    .await?;

    println!("Room opened: {}", room.id);
    println!("Room link: {}", room.link());
    tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
    room.leave().await?;
    Ok(())
}
