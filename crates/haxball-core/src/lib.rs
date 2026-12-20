//! Fundamental types, enums and constants for the Rust port of Haxball.
//!
//! This is the base crate: all other crates depend on it.

#![warn(missing_docs)]

use bitflags::bitflags;
use serde::{Deserialize, Serialize};

// =============================================================================
// OperationType
// Operation types used by Haxball.
// =============================================================================

/// Game/room operation type (host → client operations and vice versa).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum OperationType {
    /// Placeholder / unknown operation.
    Unknown = 0,
    /// A player joined the room.
    PlayerJoin = 1,
    /// A player left the room.
    PlayerLeave = 2,
    /// Chat message sent.
    SendChat = 3,
    /// Announcement sent.
    SendAnnouncement = 4,
    /// Player input event (pressed keys).
    SendInput = 5,
    /// Sets the player's headless avatar.
    SetHeadlessAvatar = 6,
    /// Kick or ban a player.
    KickBanPlayer = 7,
    /// Reorder the players.
    ReorderPlayers = 8,
    /// Start the game.
    StartGame = 9,
    /// Stop the game.
    StopGame = 10,
    /// Pause / resume the game.
    PauseResumeGame = 11,
    /// Set the score limit.
    SetScoreLimit = 12,
    /// Set the time limit.
    SetTimeLimit = 13,
    /// Set the stadium.
    SetStadium = 14,
    /// Assign a player to a team.
    SetPlayerTeam = 15,
    /// Lock/unlock the teams.
    SetTeamsLock = 16,
    /// Grant/revoke admin status to a player.
    SetPlayerAdmin = 17,
    /// Automatically assign teams.
    AutoTeams = 18,
    /// Set the player's sync state.
    SetPlayerSync = 19,
    /// Player ping values.
    Ping = 20,
    /// Set the player's avatar.
    SetAvatar = 21,
    /// Set the team colors.
    SetTeamColors = 22,
    /// Set the kick rate limit.
    SetKickRateLimit = 23,
    /// Set the properties of a disc.
    SetDiscProperties = 24,
    /// Set the properties of a player's disc.
    SetPlayerDiscProperties = 25,
    /// Custom event.
    CustomEvent = 26,
    /// Binary custom event.
    BinaryCustomEvent = 27,
    /// Set a player's identity.
    SetPlayerIdentity = 28,
    /// Set a player's chat typing indicator.
    SetPlayerChatIndicator = 29,
    /// State consistency check.
    ConsistencyCheck = 30,
}

impl OperationType {
    /// Converts a byte into the corresponding `OperationType`, if valid.
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            1 => Some(OperationType::PlayerJoin),
            2 => Some(OperationType::PlayerLeave),
            3 => Some(OperationType::SendChat),
            4 => Some(OperationType::SendAnnouncement),
            5 => Some(OperationType::SendInput),
            6 => Some(OperationType::SetHeadlessAvatar),
            7 => Some(OperationType::KickBanPlayer),
            8 => Some(OperationType::ReorderPlayers),
            9 => Some(OperationType::StartGame),
            10 => Some(OperationType::StopGame),
            11 => Some(OperationType::PauseResumeGame),
            12 => Some(OperationType::SetScoreLimit),
            13 => Some(OperationType::SetTimeLimit),
            14 => Some(OperationType::SetStadium),
            15 => Some(OperationType::SetPlayerTeam),
            16 => Some(OperationType::SetTeamsLock),
            17 => Some(OperationType::SetPlayerAdmin),
            18 => Some(OperationType::AutoTeams),
            19 => Some(OperationType::SetPlayerSync),
            20 => Some(OperationType::Ping),
            21 => Some(OperationType::SetAvatar),
            22 => Some(OperationType::SetTeamColors),
            23 => Some(OperationType::SetKickRateLimit),
            24 => Some(OperationType::SetDiscProperties),
            25 => Some(OperationType::SetPlayerDiscProperties),
            26 => Some(OperationType::CustomEvent),
            27 => Some(OperationType::BinaryCustomEvent),
            28 => Some(OperationType::SetPlayerIdentity),
            29 => Some(OperationType::SetPlayerChatIndicator),
            30 => Some(OperationType::ConsistencyCheck),
            _ => None,
        }
    }

    /// Returns the byte code of the operation.
    pub fn as_u8(self) -> u8 {
        self as u8
    }
}

impl Default for OperationType {
    fn default() -> Self {
        OperationType::Unknown
    }
}

// =============================================================================
// VariableType
// =============================================================================

/// Type of variable defined by room plugins/libraries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum VariableType {
    /// Unknown or uninitialized type.
    Unknown = 0,
    /// Number (integer or floating point).
    Number = 1,
    /// String.
    String = 2,
    /// Boolean value.
    Boolean = 3,
    /// Generic object.
    Object = 4,
    /// Array of values.
    Array = 5,
}

impl VariableType {
    /// Converts a byte into the corresponding `VariableType`, if valid.
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            1 => Some(VariableType::Number),
            2 => Some(VariableType::String),
            3 => Some(VariableType::Boolean),
            4 => Some(VariableType::Object),
            5 => Some(VariableType::Array),
            _ => None,
        }
    }

    /// Returns the byte code of the variable type.
    pub fn as_u8(self) -> u8 {
        self as u8
    }
}

impl Default for VariableType {
    fn default() -> Self {
        VariableType::Unknown
    }
}

// =============================================================================
// ConnectionState
// =============================================================================

/// Connection state of the room or peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ConnectionState {
    /// Disconnected.
    Disconnected = 0,
    /// Connecting.
    Connecting = 1,
    /// Connected.
    Connected = 2,
    /// Connecting to the peer.
    ConnectingToPeer = 3,
    /// Waiting for the initial state from the room.
    AwaitingState = 4,
    /// Connection failed.
    ConnectionFailed = 5,
}

impl ConnectionState {
    /// Converts a byte into the corresponding `ConnectionState`, if valid.
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(ConnectionState::Disconnected),
            1 => Some(ConnectionState::Connecting),
            2 => Some(ConnectionState::Connected),
            3 => Some(ConnectionState::ConnectingToPeer),
            4 => Some(ConnectionState::AwaitingState),
            5 => Some(ConnectionState::ConnectionFailed),
            _ => None,
        }
    }

    /// Returns the byte code of the connection state.
    pub fn as_u8(self) -> u8 {
        self as u8
    }
}

impl Default for ConnectionState {
    fn default() -> Self {
        ConnectionState::Disconnected
    }
}

// =============================================================================
// AllowFlags
// =============================================================================

bitflags! {
    /// Authorization flags for plugins, renderers, libraries and the room.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct AllowFlags: u32 {
        /// Allows plugins.
        const PLUGIN   = 0b0000_0001;
        /// Allows renderers.
        const RENDERER = 0b0000_0010;
        /// Allows libraries.
        const LIBRARY  = 0b0000_0100;
        /// Allows the room.
        const ROOM     = 0b0000_1000;
        /// Allows everything.
        const ALL      = 0b1111_1111;
    }
}

// =============================================================================
// Direction
// =============================================================================

/// Horizontal direction of movement/input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i8)]
pub enum Direction {
    /// Left (`-1`).
    Left = -1,
    /// Still (`0`).
    Still = 0,
    /// Right (`1`).
    Right = 1,
}

impl Direction {
    /// Converts a signed integer into the corresponding `Direction`, if valid.
    pub fn from_i8(value: i8) -> Option<Self> {
        match value {
            -1 => Some(Direction::Left),
            0 => Some(Direction::Still),
            1 => Some(Direction::Right),
            _ => None,
        }
    }

    /// Returns the signed integer value of the direction.
    pub fn as_i8(self) -> i8 {
        self as i8
    }
}

impl Default for Direction {
    fn default() -> Self {
        Direction::Still
    }
}

// =============================================================================
// CollisionFlags
// =============================================================================

bitflags! {
    /// Collision flags for discs/physics objects.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct CollisionFlags: u32 {
        /// Disc-disc collision.
        const DISC_DISC    = 0b0000_0001;
        /// Disc-segment collision.
        const DISC_SEGMENT = 0b0000_0010;
        /// Disc-plane collision.
        const DISC_PLANE   = 0b0000_0100;
        /// Disc-goal collision.
        const DISC_GOAL    = 0b0000_1000;
        /// All collisions.
        const ALL          = 0b1111_1111;
    }
}

// =============================================================================
// CameraFollow
// =============================================================================

/// Camera follow mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum CameraFollow {
    /// No target.
    None = 0,
    /// Follows the ball.
    Ball = 1,
    /// Follows a player.
    Player = 2,
}

impl Default for CameraFollow {
    fn default() -> Self {
        CameraFollow::Ball
    }
}

// =============================================================================
// BackgroundType
// =============================================================================

/// Stadium background type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum BackgroundType {
    /// Grass.
    Grass = 0,
    /// Wood.
    Wood = 1,
    /// Ice.
    Ice = 2,
    /// Sand.
    Sand = 3,
}

impl Default for BackgroundType {
    fn default() -> Self {
        BackgroundType::Grass
    }
}

// =============================================================================
// GamePlayState
// =============================================================================

/// State of the game in progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum GamePlayState {
    /// Game not active.
    NotActive = 0,
    /// Game active.
    Active = 1,
    /// Game paused.
    Paused = 2,
    /// Game ended.
    Ended = 3,
}

impl Default for GamePlayState {
    fn default() -> Self {
        GamePlayState::NotActive
    }
}

// =============================================================================
// BanEntryType
// =============================================================================

/// Type of entry in the ban list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum BanEntryType {
    /// Ban by IP address.
    Ip = 0,
    /// Ban by player auth/identity.
    Auth = 1,
}

impl Default for BanEntryType {
    fn default() -> Self {
        BanEntryType::Ip
    }
}

// =============================================================================
// PlayerPositionInGame
// =============================================================================

/// Tactical role of a player in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum PlayerPositionInGame {
    /// Goalkeeper.
    Goalkeeper = 0,
    /// Defender.
    Defender = 1,
    /// Midfielder.
    Midfielder = 2,
    /// Forward.
    Forward = 3,
}

impl Default for PlayerPositionInGame {
    fn default() -> Self {
        PlayerPositionInGame::Forward
    }
}

// =============================================================================
// TeamId
// =============================================================================

/// Identifier of a player's team.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum TeamId {
    /// Spectator (no team).
    Spectator = 0,
    /// Red team.
    Red = 1,
    /// Blue team.
    Blue = 2,
}

impl Default for TeamId {
    fn default() -> Self {
        TeamId::Spectator
    }
}

// =============================================================================
// ErrorCode
// =============================================================================

/// Error code returned by the Haxball APIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u32)]
pub enum ErrorCode {
    /// No error.
    Success = 0,
    /// Unknown error.
    Unknown = 1,
    /// Connection failed.
    ConnectionFailed = 2,
    /// Room full.
    RoomFull = 3,
    /// Room not found.
    RoomNotFound = 4,
    /// Password required.
    PasswordRequired = 5,
    /// Wrong password.
    WrongPassword = 6,
    /// Recaptcha required.
    RecaptchaRequired = 7,
    /// Invalid token.
    InvalidToken = 8,
    /// Player banned.
    Banned = 9,
    /// Desync detected.
    Desync = 10,
    /// Invalid state for the requested operation.
    InvalidState = 11,
    /// Feature not implemented yet.
    NotImplemented = 12,
    /// I/O error.
    IoError = 13,
    /// Serialization/deserialization error.
    SerializationError = 14,
}

impl Default for ErrorCode {
    fn default() -> Self {
        ErrorCode::Success
    }
}

// =============================================================================
// GeoLocation
// =============================================================================

/// Geographic location associated with a player or a room.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeoLocation {
    /// Latitude in degrees.
    pub lat: f64,
    /// Longitude in degrees.
    pub lon: f64,
    /// Country/flag code (e.g. `"it"`, `"tr"`).
    pub flag: String,
}

impl Default for GeoLocation {
    fn default() -> Self {
        GeoLocation {
            lat: 40.0,
            lon: 40.0,
            flag: "tr".to_string(),
        }
    }
}

// =============================================================================
// Vector2
// =============================================================================

/// Two-dimensional vector with floating-point coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vector2 {
    /// X coordinate.
    pub x: f64,
    /// Y coordinate.
    pub y: f64,
}

impl Vector2 {
    /// Creates a new vector `(x, y)`.
    pub fn new(x: f64, y: f64) -> Self {
        Vector2 { x, y }
    }

    /// Zero vector `(0, 0)`.
    pub fn zero() -> Self {
        Vector2 { x: 0.0, y: 0.0 }
    }

    /// Euclidean distance between this vector and `other`.
    pub fn distance_to(&self, other: &Vector2) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        (dx * dx + dy * dy).sqrt()
    }

    /// Vector sum `self + other`.
    pub fn add(&self, other: &Vector2) -> Vector2 {
        Vector2 {
            x: self.x + other.x,
            y: self.y + other.y,
        }
    }

    /// Vector difference `self - other`.
    pub fn sub(&self, other: &Vector2) -> Vector2 {
        Vector2 {
            x: self.x - other.x,
            y: self.y - other.y,
        }
    }

    /// Multiplies the vector by a scalar.
    pub fn mul(&self, scalar: f64) -> Vector2 {
        Vector2 {
            x: self.x * scalar,
            y: self.y * scalar,
        }
    }
}

impl Default for Vector2 {
    fn default() -> Self {
        Vector2::zero()
    }
}

// =============================================================================
// AuthKey / AuthObj
// =============================================================================

/// Player authentication object (key + optional token).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthObj {
    /// Authentication key.
    pub key: String,
    /// Optional authentication token.
    pub token: Option<String>,
}

/// Pair of authentication key and its corresponding object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthKey {
    /// Textual authentication key.
    pub auth_key: String,
    /// Associated authentication object.
    pub auth_obj: AuthObj,
}

// =============================================================================
// Result type alias
// =============================================================================

/// Result alias used by all Haxball APIs.
pub type HaxResult<T> = Result<T, HaxError>;

/// Haxball error with code and textual parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HaxError {
    /// Error code.
    pub code: ErrorCode,
    /// Parameters associated with the error (e.g. room/player name).
    pub params: Vec<String>,
}

impl HaxError {
    /// Creates an error with code and parameters.
    pub fn new(code: ErrorCode, params: Vec<String>) -> Self {
        HaxError { code, params }
    }

    /// Creates an error with only the code and no parameters.
    pub fn with_code(code: ErrorCode) -> Self {
        HaxError {
            code,
            params: Vec::new(),
        }
    }
}

impl std::fmt::Display for HaxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HaxError({:?}) params={:?}", self.code, self.params)
    }
}

impl std::error::Error for HaxError {}

impl From<std::io::Error> for HaxError {
    fn from(_err: std::io::Error) -> Self {
        HaxError::with_code(ErrorCode::IoError)
    }
}
