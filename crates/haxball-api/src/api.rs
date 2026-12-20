//! High-level facade of the Haxball API.

use std::sync::Arc;

// =============================================================================
// API config
// =============================================================================

/// Haxball API configuration (backend, proxy, STUN, version).
#[derive(Debug, Clone)]
pub struct ApiConfig {
    /// Haxball backend hostname (default `www.haxball.com`).
    pub backend_hostname: String,
    /// Host WebSocket hostname (`p2p.haxball.com`).
    pub backend_hostname_ws_host: String,
    /// Client WebSocket hostname (`p2p2.haxball.com`).
    pub backend_hostname_ws_client: String,
    /// Whether to use secure connections (`wss`/`https`).
    pub backend_secure: bool,
    /// Whether the WebSocket proxy may change the `Origin` header.
    pub proxy_websocket_change_origin_allowed: bool,
    /// Optional WebSocket proxy URL.
    pub proxy_websocket_url: Option<String>,
    /// Optional HTTP proxy URL.
    pub proxy_http_url: Option<String>,
    /// STUN server for WebRTC.
    pub stun_server: String,
    /// Optional proxy User-Agent.
    pub proxy_agent: Option<String>,
    /// Optional proxy used for the WebSocket and HTTP connections
    /// (HTTP `CONNECT` or SOCKS5).
    pub proxy: Option<haxball_network::ProxyConfig>,
    /// Protocol version (default `9`).
    pub version: u8,
    /// Whether to suppress the variable value change event.
    pub no_variable_value_change_event: bool,
    /// Optional identity token.
    pub identity_token: Option<String>,
}

impl Default for ApiConfig {
    fn default() -> Self {
        ApiConfig {
            backend_hostname: "www.haxball.com".to_string(),
            backend_hostname_ws_host: "p2p.haxball.com".to_string(),
            backend_hostname_ws_client: "p2p2.haxball.com".to_string(),
            backend_secure: true,
            proxy_websocket_change_origin_allowed: true,
            proxy_websocket_url: None,
            proxy_http_url: None,
            stun_server: "stun:stun.l.google.com:19302".to_string(),
            proxy_agent: None,
            proxy: None,
            version: 9,
            no_variable_value_change_event: false,
            identity_token: None,
        }
    }
}

impl ApiConfig {
    pub(crate) fn network_config(&self) -> haxball_network::NetworkConfig {
        haxball_network::NetworkConfig {
            hostname: self.backend_hostname.clone(),
            hostname_ws_host: self.backend_hostname_ws_host.clone(),
            hostname_ws_client: self.backend_hostname_ws_client.clone(),
            secure: self.backend_secure,
            websocket_change_origin_allowed: self.proxy_websocket_change_origin_allowed,
            websocket_url: self.proxy_websocket_url.clone(),
            http_url: self.proxy_http_url.clone(),
            stun_server: self.stun_server.clone(),
            proxy_agent: self.proxy_agent.clone(),
            proxy: self.proxy.clone(),
            identity_token: self.identity_token.clone(),
            version: self.version,
        }
    }
}

// =============================================================================
// HaxballAPI (main entry point)
// =============================================================================

/// Main entry point of the object-based API.
pub struct HaxballAPI {
    config: ApiConfig,
    language: haxball_language::Language,
    callback: haxball_language::Callback,
}

impl HaxballAPI {
    /// Initializes the API with a configuration (equivalent to
    /// `module.exports = (window, config) => ...`).
    pub fn init(config: ApiConfig) -> Self {
        let language = haxball_language::english_language();
        haxball_language::set_current(language.clone());
        HaxballAPI {
            config,
            language,
            callback: haxball_language::Callback::new(),
        }
    }

    /// Initializes the API with [`ApiConfig::default`].
    pub fn default_config() -> Self {
        Self::init(ApiConfig::default())
    }

    /// Access to room operations (create / join).
    pub fn room(&self) -> RoomApi {
        RoomApi {
            config: self.config.clone(),
        }
    }

    /// Access to utility functions.
    pub fn utils(&self) -> UtilsApi {
        UtilsApi
    }

    /// Access to the event factory.
    pub fn event_factory(&self) -> EventFactoryApi {
        EventFactoryApi
    }

    /// Current configuration.
    pub fn config(&self) -> &ApiConfig {
        &self.config
    }

    /// Current language.
    pub fn language(&self) -> &haxball_language::Language {
        &self.language
    }

    /// Sets the current language.
    pub fn set_language(&mut self, language: haxball_language::Language) {
        haxball_language::set_current(language.clone());
        self.language = language;
    }

    /// Global callback handler.
    pub fn callback(&self) -> &haxball_language::Callback {
        &self.callback
    }
}

// =============================================================================
// RoomApi (create / join)
// =============================================================================

/// Room operations exposed by the facade ([`create`](RoomApi::create),
/// [`join`](RoomApi::join)).
pub struct RoomApi {
    config: ApiConfig,
}

impl RoomApi {
    /// Creates a room (host).
    pub async fn create(
        &self,
        create_params: haxball_room::CreateParams,
        common_params: Option<haxball_room::CommonParams>,
        room_config: Option<Arc<dyn haxball_addons::RoomConfig>>,
    ) -> haxball_core::HaxResult<Arc<haxball_room::Room>> {
        let common = common_params.unwrap_or_default();
        let config = room_config.unwrap_or_else(|| {
            Arc::new(haxball_room::DefaultRoomConfig) as Arc<dyn haxball_addons::RoomConfig>
        });
        haxball_room::Room::create(create_params, common, config, self.config.network_config())
            .await
    }

    /// Joins a room (client).
    pub async fn join(
        &self,
        join_params: haxball_room::JoinParams,
        common_params: Option<haxball_room::CommonParams>,
        room_config: Option<Arc<dyn haxball_addons::RoomConfig>>,
    ) -> haxball_core::HaxResult<Arc<haxball_room::Room>> {
        let common = common_params.unwrap_or_default();
        let config = room_config.unwrap_or_else(|| {
            Arc::new(haxball_room::DefaultRoomConfig) as Arc<dyn haxball_addons::RoomConfig>
        });
        haxball_room::Room::join(join_params, common, config, self.config.network_config()).await
    }
}

// =============================================================================
// UtilsApi
// =============================================================================

/// Facade of the utility functions (delegates to `haxball-utils`).
pub struct UtilsApi;

impl UtilsApi {
    /// Generates a new player authentication key with an `AuthObj` object.
    pub async fn generate_auth(&self) -> haxball_core::HaxResult<(String, haxball_core::AuthObj)> {
        haxball_utils::generate_auth()
    }

    /// Recreates an `AuthObj` from the authentication key (43 characters).
    pub fn auth_from_key(&self, auth_key: &str) -> haxball_core::HaxResult<haxball_core::AuthObj> {
        haxball_utils::auth_from_key(auth_key)
    }

    /// Gets the room list from the Haxball backend.
    pub async fn get_room_list(
        &self,
    ) -> haxball_core::HaxResult<Vec<haxball_utils::RoomListEntry>> {
        haxball_utils::get_room_list().await
    }

    /// Computes the distance of each room in the list relative to `geo` (km).
    pub fn calculate_all_room_distances(
        &self,
        geo: &haxball_core::GeoLocation,
        room_list: &mut [haxball_utils::RoomListEntry],
    ) {
        haxball_utils::calculate_all_room_distances(geo, room_list);
    }

    /// Converts a number (`0..=16777215`) into an HTML `rgba(...)` string.
    pub fn number_to_color(&self, number: u32) -> String {
        haxball_utils::number_to_color(number)
    }

    /// Converts a color string (`#RRGGBB` or `rgba(...)`) into a number.
    pub fn color_to_number(&self, color: &str) -> Option<u32> {
        haxball_utils::color_to_number(color)
    }

    /// Converts a textual IP into its numeric representation.
    pub fn ip_to_number(&self, ip: &str) -> Option<u32> {
        haxball_utils::ip_to_number(ip)
    }

    /// Converts a numeric IP into the corresponding dotted string.
    pub fn number_to_ip(&self, number: u32) -> Option<String> {
        haxball_utils::number_to_ip(number)
    }

    /// Converts an authentication string (43 characters) into a `u64`.
    pub fn auth_to_number(&self, auth: &str) -> Option<u64> {
        haxball_utils::auth_to_number(auth)
    }

    /// Converts an authentication numeric value back into a string.
    pub fn number_to_auth(&self, number: u64) -> Option<String> {
        haxball_utils::number_to_auth(number)
    }

    /// Compares two numbers on only the bits selected by `bit_mask`.
    pub fn compare_bits(&self, value1: u32, value2: u32, bit_mask: u32) -> bool {
        haxball_utils::compare_bits(value1, value2, bit_mask)
    }

    /// Returns the integer key state value (`dir_x`, `dir_y`, `kick`).
    pub fn key_state(&self, dir_x: i8, dir_y: i8, kick: bool) -> u32 {
        haxball_utils::key_state(dir_x, dir_y, kick)
    }

    /// Reverses a key state, returning `(dir_x, dir_y, kick)`.
    pub fn reverse_key_state(&self, state: u32) -> (i8, i8, bool) {
        haxball_utils::reverse_key_state(state)
    }

    /// Executes a callback after `ticks` game ticks.
    pub fn run_after_game_tick<F>(&self, callback: F, ticks: u32)
    where
        F: FnOnce() + Send + 'static,
    {
        haxball_utils::run_after_game_tick(callback, ticks);
    }

    /// Gets the geolocation via the Haxball geo API.
    pub async fn get_geo(&self) -> haxball_core::HaxResult<haxball_core::GeoLocation> {
        haxball_utils::get_geo().await
    }

    /// Parses a string or JSON object as a `GeoLocation`.
    pub fn parse_geo(
        &self,
        geo_str: &str,
        fallback: Option<haxball_core::GeoLocation>,
        ret_null: bool,
    ) -> Option<haxball_core::GeoLocation> {
        haxball_utils::parse_geo(geo_str, fallback, ret_null)
    }

    /// Returns the list of default stadiums.
    pub fn get_default_stadiums(&self) -> Vec<haxball_utils::Stadium> {
        haxball_utils::get_default_stadiums()
    }

    /// Runs a future with a timeout in milliseconds.
    pub async fn promise_with_timeout<F, T>(
        &self,
        promise: F,
        msec: u64,
    ) -> haxball_core::HaxResult<T>
    where
        F: std::future::Future<Output = haxball_core::HaxResult<T>> + Send,
        T: Send,
    {
        haxball_utils::promise_with_timeout(promise, msec).await
    }

    /// Converts a hex string (`playerObject.conn`) into a readable IP address.
    pub fn hex_str_to_number(&self, hex_str: &str) -> Option<String> {
        haxball_utils::hex_str_to_number(hex_str)
    }

    /// Converts a byte array into a readable IP address.
    pub fn byte_array_to_ip(&self, bytes: &[u8]) -> Option<String> {
        haxball_utils::byte_array_to_ip(bytes)
    }

    /// Generates a new room token from an old token or an `rcr` value.
    pub async fn refresh_room_token(
        &self,
        token: &str,
        rcr: Option<&str>,
    ) -> haxball_core::HaxResult<String> {
        haxball_utils::refresh_room_token(token, rcr).await
    }

    /// Generates the room id from the token.
    pub async fn generate_room_id(&self, token: &str) -> haxball_core::HaxResult<String> {
        haxball_utils::generate_room_id(token).await
    }
}

// =============================================================================
// EventFactoryApi
// =============================================================================

/// API event factory (serialized as JSON).
pub struct EventFactoryApi;

impl EventFactoryApi {
    /// Creates a generic event by type (placeholder, returns `None`).
    pub fn create(&self, _type: u8) -> Option<Vec<u8>> {
        None
    }

    /// Creates an announcement event.
    pub fn send_announcement(&self, msg: &str, color: i32, style: &str, sound: u32) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "type": "announcement",
            "msg": msg,
            "color": color,
            "style": style,
            "sound": sound
        }))
        .unwrap_or_default()
    }

    /// Creates a chat event.
    pub fn send_chat(&self, msg: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "type": "chat",
            "msg": msg
        }))
        .unwrap_or_default()
    }

    /// Creates a player input event.
    pub fn send_input(&self, input: u32) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "type": "input",
            "input": input
        }))
        .unwrap_or_default()
    }

    /// Creates a room join event.
    pub fn join_room(
        &self,
        id: &str,
        name: &str,
        flag: &str,
        avatar: Option<&str>,
        conn: Option<&str>,
        auth: Option<&str>,
    ) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "type": "joinRoom",
            "id": id,
            "name": name,
            "flag": flag,
            "avatar": avatar,
            "conn": conn,
            "auth": auth
        }))
        .unwrap_or_default()
    }

    /// Creates the game start event.
    pub fn start_game(&self) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({ "type": "startGame" })).unwrap_or_default()
    }

    /// Creates the game stop event.
    pub fn stop_game(&self) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({ "type": "stopGame" })).unwrap_or_default()
    }

    /// Creates the score limit setting event.
    pub fn set_score_limit(&self, value: u32) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({ "type": "setScoreLimit", "value": value }))
            .unwrap_or_default()
    }

    /// Creates the time limit setting event.
    pub fn set_time_limit(&self, value: u32) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({ "type": "setTimeLimit", "value": value }))
            .unwrap_or_default()
    }

    /// Creates the kick/ban event for a player.
    pub fn kick_ban_player(&self, id: u32, reason: &str, ban: bool) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "type": "kickBanPlayer",
            "id": id,
            "reason": reason,
            "ban": ban
        }))
        .unwrap_or_default()
    }
}
