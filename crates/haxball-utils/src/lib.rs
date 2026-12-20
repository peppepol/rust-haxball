//! Utility functions for the Rust port of the Haxball game protocol.

#![warn(missing_docs)]

use haxball_core::{AuthObj, ErrorCode, GeoLocation, HaxError, HaxResult, Vector2};
use rand::Rng;
use serde::{Deserialize, Serialize};

// =============================================================================
// Color
// RGB color representation (0..=16777215)
// =============================================================================

/// RGB/A color encapsulated as a number `(a << 24) | (r << 16) | (g << 8) | b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Color(pub u32);

impl Color {
    /// Builds a color from the `r`, `g`, `b`, `a` channels (0..=255).
    pub fn from_rgba(r: u32, g: u32, b: u32, a: u32) -> Self {
        Color((a << 24) | (r << 16) | (g << 8) | b)
    }

    /// Builds a color from its integer number.
    pub fn from_number(number: u32) -> Self {
        Color(number)
    }

    /// Returns the integer number of the color.
    pub fn to_number(self) -> u32 {
        self.0
    }

    /// Converts the color into a CSS string `rgba(r,g,b,a)`.
    pub fn to_rgba_string(self) -> String {
        let r = (self.0 >> 16) & 0xFF;
        let g = (self.0 >> 8) & 0xFF;
        let b = self.0 & 0xFF;
        let a = (self.0 >> 24) & 0xFF;
        format!("rgba({},{},{},{})", r, g, b, a)
    }
}

/// Result of [`key_state`]: bitmask of pressed keys.
pub type KeyState = u32;

const KEY_LEFT: u32 = 1;
const KEY_UP: u32 = 2;
const KEY_RIGHT: u32 = 4;
const KEY_DOWN: u32 = 8;
const KEY_KICK: u32 = 16;

/// Generates a new player authentication key (`player_auth_key`) together with its
/// [`AuthObj`]. Returns `(auth_key, auth_obj)`.
pub fn generate_auth() -> HaxResult<(String, AuthObj)> {
    let mut rng = rand::thread_rng();
    let auth_key: String = (0..43)
        .map(|_| {
            let idx: u32 = rng.gen_range(0..62);
            match idx {
                0..=9 => (b'0' + idx as u8) as char,
                10..=35 => (b'A' + (idx - 10) as u8) as char,
                _ => (b'a' + (idx - 36) as u8) as char,
            }
        })
        .collect();

    let auth_obj = AuthObj {
        key: auth_key.clone(),
        token: None,
    };

    Ok((auth_key, auth_obj))
}

/// Recreates the [`AuthObj`] from an `auth_key` (43 characters required).
pub fn auth_from_key(auth_key: &str) -> HaxResult<AuthObj> {
    if auth_key.len() != 43 {
        return Err(HaxError::with_code(ErrorCode::InvalidToken));
    }
    Ok(AuthObj {
        key: auth_key.to_string(),
        token: None,
    })
}

/// Gets the room list from the Haxball backend.
///
/// Note: placeholder returning an empty list until the HTTP fetch is integrated.
pub async fn get_room_list() -> HaxResult<Vec<RoomListEntry>> {
    // Placeholder: in the JS version this fetches from www.haxball.com/rs/
    Ok(Vec::new())
}

/// Computes the geographic distance (km, Haversine formula) of every room
/// in the list from `geo`, populating `RoomListEntry::dist`.
pub fn calculate_all_room_distances(geo: &GeoLocation, room_list: &mut [RoomListEntry]) {
    for room in room_list.iter_mut() {
        if let (Some(room_lat), Some(room_lon)) = (room.lat, room.lon) {
            let d_lat = (room_lat - geo.lat).to_radians();
            let d_lon = (room_lon - geo.lon).to_radians();
            let a = (d_lat / 2.0).sin().powi(2)
                + geo.lat.to_radians().cos()
                    * room_lat.to_radians().cos()
                    * (d_lon / 2.0).sin().powi(2);
            let c = 2.0 * a.sqrt().asin();
            let r = 6371.0; // Earth radius in km
            room.dist = Some(r * c);
        } else {
            room.dist = None;
        }
    }
}

/// Converts a number (`0 <= n <= 16777215`) into an HTML string `rgba(...)`.
pub fn number_to_color(number: u32) -> String {
    Color::from_number(number).to_rgba_string()
}

/// Converts a color string (`#RRGGBB` or `rgba(...)`) into the corresponding number.
pub fn color_to_number(color: &str) -> Option<u32> {
    let trimmed = color.trim();
    if trimmed.starts_with('#') {
        let hex = &trimmed[1..];
        u32::from_str_radix(hex, 16).ok()
    } else if trimmed.starts_with("rgba(") && trimmed.ends_with(')') {
        let inner = &trimmed[5..trimmed.len() - 1];
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() == 4 {
            let r: u32 = parts[0].trim().parse().ok()?;
            let g: u32 = parts[1].trim().parse().ok()?;
            let b: u32 = parts[2].trim().parse().ok()?;
            let a: u32 = parts[3].trim().parse().ok()?;
            return Some(Color::from_rgba(r, g, b, a).to_number());
        }
        None
    } else {
        None
    }
}

/// Converts a textual IP address into its numeric representation.
pub fn ip_to_number(ip: &str) -> Option<u32> {
    let parts: Vec<&str> = ip.split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    let mut result: u32 = 0;
    for (i, part) in parts.iter().enumerate() {
        let octet: u32 = part.parse().ok()?;
        if octet > 255 {
            return None;
        }
        result |= octet << (24 - i * 8);
    }
    Some(result)
}

/// Converts a numeric IP into the corresponding dotted string.
pub fn number_to_ip(number: u32) -> Option<String> {
    let octets = [
        (number >> 24) & 0xFF,
        (number >> 16) & 0xFF,
        (number >> 8) & 0xFF,
        number & 0xFF,
    ];
    Some(format!(
        "{}.{}.{}.{}",
        octets[0], octets[1], octets[2], octets[3]
    ))
}

/// Converts an authentication string (43 characters) into a `u64` number.
pub fn auth_to_number(auth: &str) -> Option<u64> {
    if auth.len() != 43 {
        return None;
    }
    let mut result: u64 = 0;
    for (i, c) in auth.chars().enumerate() {
        let val = char_to_val(c)?;
        result = result * 62 + val as u64;
        if i >= 7 {
            break;
        }
    }
    Some(result)
}

/// Converts a numeric authentication value back into a string.
///
/// Note: not implemented yet (returns `None`).
pub fn number_to_auth(_number: u64) -> Option<String> {
    None
}

/// Compares two numbers on only the bits selected by `bit_mask`.
pub fn compare_bits(value1: u32, value2: u32, bit_mask: u32) -> bool {
    (value1 & bit_mask) == (value2 & bit_mask)
}

/// Returns the integer key state value used in `Room::set_key_state`.
///
/// `dir_x`: `-1` left, `0` idle, `1` right; `dir_y`: `-1` up, `0` idle,
/// `1` down; `kick`: kick.
pub fn key_state(dir_x: i8, dir_y: i8, kick: bool) -> KeyState {
    let mut state: u32 = 0;
    match dir_x {
        -1 => state |= KEY_LEFT,
        1 => state |= KEY_RIGHT,
        _ => {}
    }
    match dir_y {
        -1 => state |= KEY_UP,
        1 => state |= KEY_DOWN,
        _ => {}
    }
    if kick {
        state |= KEY_KICK;
    }
    state
}

/// Reverses [`key_state`] returning `(dir_x, dir_y, kick)`.
pub fn reverse_key_state(state: KeyState) -> (i8, i8, bool) {
    let dir_x = if state & KEY_LEFT != 0 {
        -1
    } else if state & KEY_RIGHT != 0 {
        1
    } else {
        0
    };
    let dir_y = if state & KEY_UP != 0 {
        -1
    } else if state & KEY_DOWN != 0 {
        1
    } else {
        0
    };
    let kick = state & KEY_KICK != 0;
    (dir_x, dir_y, kick)
}

/// Runs a callback after `ticks` game ticks.
///
/// Note: placeholder, to be wired to the game loop.
pub fn run_after_game_tick<F>(_callback: F, _ticks: u32)
where
    F: FnOnce() + Send + 'static,
{
    // Placeholder: wired to the game loop later.
}

/// Gets the geolocation via the Haxball geo API.
pub async fn get_geo() -> HaxResult<GeoLocation> {
    Ok(GeoLocation::default())
}

/// Parses a string or a JSON object as a [`GeoLocation`].
///
/// If parsing fails it returns `None` (when `ret_null`) or `fallback`.
pub fn parse_geo(
    geo_str: &str,
    fallback: Option<GeoLocation>,
    ret_null: bool,
) -> Option<GeoLocation> {
    if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(geo_str) {
        let lat = parsed.get("lat")?.as_f64()?;
        let lon = parsed.get("lon")?.as_f64()?;
        let flag = parsed.get("flag")?.as_str()?.to_string();
        return Some(GeoLocation { lat, lon, flag });
    }
    let parts: Vec<&str> = geo_str.split(',').collect();
    if parts.len() >= 3 {
        let lat = parts[0].trim().parse().ok()?;
        let lon = parts[1].trim().parse().ok()?;
        let flag = parts[2].trim().to_string();
        return Some(GeoLocation { lat, lon, flag });
    }
    if ret_null {
        None
    } else {
        fallback
    }
}

/// Returns the list of default stadiums.
///
/// Note: placeholder with an empty list until the default stadiums are imported.
pub fn get_default_stadiums() -> Vec<Stadium> {
    Vec::new()
}

/// Parses a text as a [`Stadium`] object and returns it.
///
/// Note: not implemented yet (returns `None`).
pub fn parse_stadium(_text_data: &str) -> Option<Stadium> {
    None
}

/// Generates the textual content (`.hbs`) from a [`Stadium`] object.
///
/// Note: not implemented yet (returns `None`).
pub fn export_stadium(_stadium: &Stadium) -> Option<String> {
    None
}

/// Runs a future with a timeout in milliseconds.
pub async fn promise_with_timeout<F, T>(promise: F, msec: u64) -> HaxResult<T>
where
    F: std::future::Future<Output = HaxResult<T>>,
{
    match tokio::time::timeout(std::time::Duration::from_millis(msec), promise).await {
        Ok(result) => result,
        Err(_) => Err(HaxError::with_code(ErrorCode::Unknown)),
    }
}

/// Converts a hex string (`playerObject.conn`) into a readable IP address.
///
/// Note: not implemented yet (returns `None`).
pub fn hex_str_to_number(_hex_str: &str) -> Option<String> {
    None
}

/// Converts a byte array from the backend into a readable IP address.
///
/// Note: not implemented yet (returns `None`).
pub fn byte_array_to_ip(_bytes: &[u8]) -> Option<String> {
    None
}

/// Generates a new room token from an old token or an `rcr` value.
///
/// Note: not implemented yet.
pub async fn refresh_room_token(_token: &str, _rcr: Option<&str>) -> HaxResult<String> {
    Err(HaxError::with_code(ErrorCode::NotImplemented))
}

/// Generates the room id from the token.
///
/// Note: not implemented yet.
pub async fn generate_room_id(_token: &str) -> HaxResult<String> {
    Err(HaxError::with_code(ErrorCode::NotImplemented))
}

/// Entry in the room list returned by [`get_room_list`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomListEntry {
    /// Unique identifier of the room.
    pub id: String,
    /// Display name of the room.
    pub name: String,
    /// Latitude of the room, if known.
    pub lat: Option<f64>,
    /// Longitude of the room, if known.
    pub lon: Option<f64>,
    /// Country/flag code of the room.
    pub flag: Option<String>,
    /// Computed distance in km from the user (see [`calculate_all_room_distances`]).
    pub dist: Option<f64>,
}

/// Game stadium object.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stadium {
    /// Stadium name.
    pub name: String,
    /// Geometry vertices.
    pub vertices: Vec<Vector2>,
    /// Stadium segments (walls).
    pub segments: Vec<Segment>,
    /// Stadium goals.
    pub goals: Vec<Goal>,
    /// Stadium planes (surfaces).
    pub planes: Vec<Plane>,
    /// Red team spawn points.
    pub spawns_red: Vec<Vector2>,
    /// Blue team spawn points.
    pub spawns_blue: Vec<Vector2>,
    /// Background type (`BackgroundType`).
    pub background_type: u8,
}

/// Straight stadium segment (wall).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Segment {
    /// First endpoint of the segment.
    pub p1: Vector2,
    /// Second endpoint of the segment.
    pub p2: Vector2,
}

/// Stadium goal bounded by a segment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Goal {
    /// First endpoint of the goal.
    pub p1: Vector2,
    /// Second endpoint of the goal.
    pub p2: Vector2,
}

/// Stadium plane/surface.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plane {
    /// First point of the plane.
    pub p1: Vector2,
    /// Second point of the plane.
    pub p2: Vector2,
}

fn char_to_val(c: char) -> Option<u32> {
    match c {
        '0'..='9' => Some(c as u32 - b'0' as u32),
        'A'..='Z' => Some(c as u32 - b'A' as u32 + 10),
        'a'..='z' => Some(c as u32 - b'a' as u32 + 36),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_key_state() {
        let state = key_state(1, 0, true);
        assert!(state & KEY_RIGHT != 0);
        assert!(state & KEY_KICK != 0);
        assert!(state & KEY_LEFT == 0);
        assert!(state & KEY_UP == 0);

        let (dx, dy, kick) = reverse_key_state(state);
        assert_eq!(dx, 1);
        assert_eq!(dy, 0);
        assert!(kick);
    }

    #[test]
    fn test_color() {
        let c = Color::from_rgba(255, 128, 0, 255);
        assert_eq!(c.to_number(), 0xFFFF8000);
        assert_eq!(c.to_rgba_string(), "rgba(255,128,0,255)");
    }

    #[test]
    fn test_ip_conversion() {
        let num = ip_to_number("192.168.1.1").unwrap();
        assert_eq!(number_to_ip(num).unwrap(), "192.168.1.1");
    }

    #[test]
    fn test_compare_bits() {
        assert!(compare_bits(0b1010, 0b1010, 0b1111));
        assert!(!compare_bits(0b1010, 0b0101, 0b1111));
        assert!(compare_bits(0b1010, 0b1111, 0b1010));
    }

    #[test]
    fn test_generate_auth() {
        let (key, obj) = generate_auth().unwrap();
        assert_eq!(key.len(), 43);
        assert_eq!(obj.key, key);
    }
}
