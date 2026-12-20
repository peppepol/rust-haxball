//! Plugin, Renderer, Library and RoomConfig for the Rust port of the Haxball API.

#![warn(missing_docs)]

use haxball_core::{HaxError as CoreHaxError, HaxResult, OperationType, TeamId, VariableType};
use serde::{Deserialize, Serialize};
use std::any::Any;
use std::collections::HashMap;

// =============================================================================
// Library
// =============================================================================

/// Descriptive metadata of a [`Library`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryMetadata {
    /// Library name.
    pub name: String,
    /// Library version.
    pub version: String,
    /// Library author.
    pub author: String,
    /// Library description.
    pub description: String,
}

impl Default for LibraryMetadata {
    fn default() -> Self {
        LibraryMetadata {
            name: "UnnamedLibrary".to_string(),
            version: "1.0.0".to_string(),
            author: "unknown".to_string(),
            description: "A library".to_string(),
        }
    }
}

/// Library of reusable features associated with a room.
pub trait Library: Send + Sync {
    /// Library name.
    fn name(&self) -> &str;
    /// Descriptive metadata of the library.
    fn metadata(&self) -> LibraryMetadata;
    /// Called when the library is added to a room.
    fn on_add(&self) {}
    /// Called when the library is removed from a room.
    fn on_remove(&self) {}
    /// Defines a variable in this library.
    fn define_variable(
        &self,
        _name: &str,
        _var_type: VariableType,
        _default_value: Box<dyn Any>,
    ) -> HaxResult<()> {
        Ok(())
    }
}

// =============================================================================
// Plugin
// =============================================================================

/// Descriptive metadata of a [`Plugin`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginMetadata {
    /// Plugin name.
    pub name: String,
    /// Plugin version.
    pub version: String,
    /// Plugin author.
    pub author: String,
    /// Plugin description.
    pub description: String,
}

impl Default for PluginMetadata {
    fn default() -> Self {
        PluginMetadata {
            name: "UnnamedPlugin".to_string(),
            version: "1.0.0".to_string(),
            author: "unknown".to_string(),
            description: "A plugin".to_string(),
        }
    }
}

/// Plugin that intercepts room operations.
pub trait Plugin: Send + Sync {
    /// Plugin name.
    fn name(&self) -> &str;
    /// Descriptive metadata of the plugin.
    fn metadata(&self) -> PluginMetadata;
    /// Called when the plugin is activated.
    fn on_activate(&self) -> HaxResult<()> {
        Ok(())
    }
    /// Called when the plugin is deactivated.
    fn on_deactivate(&self) -> HaxResult<()> {
        Ok(())
    }
    /// Called when an operation is received from the room.
    fn on_operation_received(&self, _op: OperationType, _msg: &[u8]) -> HaxResult<()> {
        Ok(())
    }
    /// Defines a variable exposed by the plugin.
    fn define_variable(
        &self,
        _name: &str,
        _var_type: VariableType,
        _default_value: Box<dyn Any>,
    ) -> HaxResult<()> {
        Ok(())
    }
}

// =============================================================================
// Renderer
// =============================================================================

/// Descriptive metadata of a [`Renderer`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RendererMetadata {
    /// Renderer name.
    pub name: String,
    /// Renderer version.
    pub version: String,
    /// Renderer author.
    pub author: String,
    /// Renderer description.
    pub description: String,
}

impl Default for RendererMetadata {
    fn default() -> Self {
        RendererMetadata {
            name: "UnnamedRenderer".to_string(),
            version: "1.0.0".to_string(),
            author: "unknown".to_string(),
            description: "A renderer".to_string(),
        }
    }
}

/// Renderer of a game frame.
pub trait Renderer: Send + Sync {
    /// Renderer name.
    fn name(&self) -> &str;
    /// Descriptive metadata of the renderer.
    fn metadata(&self) -> RendererMetadata;
    /// Called when the renderer is initialized with the room state.
    fn init(&self) -> HaxResult<()> {
        Ok(())
    }
    /// Called on every frame for rendering.
    fn on_render(&self) -> HaxResult<()> {
        Ok(())
    }
    /// Called when the renderer is destroyed.
    fn on_destroy(&self) -> HaxResult<()> {
        Ok(())
    }
}

// =============================================================================
// RoomConfig
// =============================================================================

/// Descriptive metadata of a [`RoomConfig`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomConfigMetadata {
    /// Configuration name.
    pub name: String,
    /// Configuration version.
    pub version: String,
    /// Configuration author.
    pub author: String,
    /// Configuration description.
    pub description: String,
}

impl Default for RoomConfigMetadata {
    fn default() -> Self {
        RoomConfigMetadata {
            name: "UnnamedRoomConfig".to_string(),
            version: "1.0.0".to_string(),
            author: "unknown".to_string(),
            description: "A room config".to_string(),
        }
    }
}

/// Room configuration with callbacks for the main events.
pub trait RoomConfig: Send + Sync {
    /// Configuration name.
    fn name(&self) -> &str;
    /// Descriptive metadata of the configuration.
    fn metadata(&self) -> RoomConfigMetadata;

    // --- Event callbacks ---

    /// Called when the room opens.
    fn on_open(&self) -> HaxResult<()> {
        Ok(())
    }
    /// Called when the room closes, with an optional error.
    fn on_close(&self, _error: Option<CoreHaxError>) -> HaxResult<()> {
        Ok(())
    }
    /// Called with the room's connection information.
    fn on_conn_info(&self, _state: u8, _extra_info: Option<String>) -> HaxResult<()> {
        Ok(())
    }
    /// Called when a player joins the room.
    fn on_player_join(&self, _player_id: u32) -> HaxResult<()> {
        Ok(())
    }
    /// Called when a player leaves the room.
    fn on_player_leave(&self, _player_id: u32) -> HaxResult<()> {
        Ok(())
    }
    /// Called when a player sends a chat message.
    fn on_player_chat(&self, _player_id: u32, _message: &str) -> HaxResult<()> {
        Ok(())
    }
    /// Called when a team scores a goal.
    fn on_team_goal(&self, _team_id: TeamId) -> HaxResult<()> {
        Ok(())
    }
    /// Called when an operation is received.
    fn on_operation_received(&self, _op: OperationType, _msg: &[u8]) -> HaxResult<()> {
        Ok(())
    }
}

// =============================================================================
// Addon container (maps addons by name)
// =============================================================================

/// Container of addons registered by name (plugins, renderers, libraries, configs).
#[derive(Default)]
pub struct AddonContainer {
    /// Registered plugins, indexed by name.
    pub plugins: HashMap<String, Box<dyn Plugin>>,
    /// Registered renderers, indexed by name.
    pub renderers: HashMap<String, Box<dyn Renderer>>,
    /// Registered libraries, indexed by name.
    pub libraries: HashMap<String, Box<dyn Library>>,
    /// Registered room configurations, indexed by name.
    pub room_configs: HashMap<String, Box<dyn RoomConfig>>,
}

impl AddonContainer {
    /// Creates an empty addon container.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a plugin with the given name.
    pub fn add_plugin(&mut self, name: String, plugin: Box<dyn Plugin>) {
        self.plugins.insert(name, plugin);
    }

    /// Registers a renderer with the given name.
    pub fn add_renderer(&mut self, name: String, renderer: Box<dyn Renderer>) {
        self.renderers.insert(name, renderer);
    }

    /// Registers a library with the given name.
    pub fn add_library(&mut self, name: String, library: Box<dyn Library>) {
        self.libraries.insert(name, library);
    }

    /// Registers a room configuration with the given name.
    pub fn add_room_config(&mut self, name: String, config: Box<dyn RoomConfig>) {
        self.room_configs.insert(name, config);
    }

    /// Returns the plugin registered with `name`, if present.
    pub fn get_plugin(&self, name: &str) -> Option<&dyn Plugin> {
        self.plugins.get(name).map(|b| b.as_ref())
    }

    /// Returns the renderer registered with `name`, if present.
    pub fn get_renderer(&self, name: &str) -> Option<&dyn Renderer> {
        self.renderers.get(name).map(|b| b.as_ref())
    }

    /// Returns the library registered with `name`, if present.
    pub fn get_library(&self, name: &str) -> Option<&dyn Library> {
        self.libraries.get(name).map(|b| b.as_ref())
    }

    /// Returns the room configuration registered with `name`, if present.
    pub fn get_room_config(&self, name: &str) -> Option<&dyn RoomConfig> {
        self.room_configs.get(name).map(|b| b.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestPlugin;
    impl Plugin for TestPlugin {
        fn name(&self) -> &str {
            "TestPlugin"
        }
        fn metadata(&self) -> PluginMetadata {
            PluginMetadata::default()
        }
    }

    #[test]
    fn test_addon_container() {
        let mut container = AddonContainer::new();
        container.add_plugin("test".to_string(), Box::new(TestPlugin));
        assert!(container.get_plugin("test").is_some());
        assert!(container.get_plugin("missing").is_none());
    }
}
