//! Room logic (host/client, state, players, events) for the Haxball game protocol Rust port.

#![warn(missing_docs)]

use haxball_addons::{
    AddonContainer, Library, Plugin, Renderer, RoomConfig as RoomConfigTrait, RoomConfigMetadata,
};
use haxball_core::{
    BanEntryType, ConnectionState, ErrorCode, GeoLocation, HaxError, HaxResult, OperationType,
    TeamId,
};
use haxball_network::{
    encode_auth_reply_frame, encode_client_info, encode_client_offer_frame,
    encode_room_answer_frame, HaxWebSocket, Identity, NetworkConfig, RoomOfferReceived, SdpType,
    SessionDescription, WebRtcPeer, GAME_OP_CHALLENGE, GAME_OP_STATE, OP_ICE, OP_SDP,
};

/// Rebuilds the raw bytes of a WebSocket signaling frame.
///
/// `Frame::decode` consumes the first byte as `raw_op`, while the
/// `decode_client_*` functions expect the complete frame `[opcode][payload]`.
fn signaling_bytes(frame: &haxball_network::Frame) -> Vec<u8> {
    frame.encode()
}

/// Attaches game protocol handling to the peer's data channels:
/// logs received messages (if `HAXBALL_DEBUG_LOG` is set) and answers
/// the room challenge (opcode 0 on `ro`) with a signed auth + client info.
fn spawn_game_handshake(
    peer: &Arc<dyn WebRtcPeer>,
    identity: Option<Identity>,
    name: String,
    country: String,
    avatar: Option<String>,
) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(String, Vec<u8>)>();
    peer.on_message(Box::new(move |label, data| {
        let _ = tx.send((label, data));
    }));
    let peer = Arc::clone(peer);
    let log_path = std::env::var("HAXBALL_DEBUG_LOG").ok();
    tokio::spawn(async move {
        while let Some((label, data)) = rx.recv().await {
            let hex: String = data.iter().map(|b| format!("{:02x}", b)).collect();
            let debug_line = |line: String| {
                if let Some(path) = &log_path {
                    use std::io::Write;
                    let _ = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(path)
                        .and_then(|mut f| writeln!(f, "{}", line));
                    println!("{}", line);
                }
            };
            debug_line(format!(
                "[DATA {}] len={} head={}",
                label,
                data.len(),
                &hex[..hex.len().min(32)]
            ));
            if label != "ro" || data.is_empty() {
                continue;
            }
            match data[0] {
                GAME_OP_CHALLENGE => {
                    // Challenge: [0][varint len][bytes] -> reply with auth+info
                    let challenge = match haxball_network::decode_challenge(&data[1..]) {
                        Ok(challenge) => challenge,
                        Err(_) => continue,
                    };
                    let auth = match &identity {
                        Some(identity) => match identity.sign_challenge(&challenge) {
                            Ok(auth) => Some(auth),
                            Err(_) => None,
                        },
                        None => None,
                    };
                    let info = match encode_client_info(&name, &country, avatar.as_deref()) {
                        Ok(info) => info,
                        Err(_) => continue,
                    };
                    let frame = match encode_auth_reply_frame(auth.as_deref(), &info) {
                        Ok(frame) => frame,
                        Err(_) => continue,
                    };
                    debug_line(format!(
                        "[AUTH] reply ro len={} signed={} hex={}",
                        frame.len(),
                        auth.is_some(),
                        frame
                            .iter()
                            .map(|b| format!("{:02x}", b))
                            .collect::<String>()
                    ));
                    if peer.send_data_on_channel("ro", &frame).await.is_err() {
                        debug_line("[AUTH] send failed".to_string());
                    }
                }
                GAME_OP_STATE => {
                    // Room state: [1][deflateRaw(...)]
                    if let Ok(state) = haxball_network::decode_game_state(&data[1..]) {
                        let present = !name.is_empty()
                            && state
                                .windows(name.len())
                                .any(|window| window == name.as_bytes());
                        debug_line(format!(
                            "[STATE] payload={} decompressed={} player_name_present={}",
                            data.len() - 1,
                            state.len(),
                            present
                        ));
                    }
                }
                _ => {}
            }
        }
    });
}
use serde::{Deserialize, Serialize};
use serde_json;
use std::collections::VecDeque;
use std::sync::Arc;
use tokio::sync::RwLock;

// =============================================================================
// Player
// =============================================================================

/// Player present in a room.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Player {
    /// Unique player id within the room.
    pub id: u32,
    /// Display name.
    pub name: String,
    /// Country/flag code (e.g. `"it"`).
    pub flag: String,
    /// Optional avatar (data URL/string).
    pub avatar: Option<String>,
    /// Player's team.
    pub team: TeamId,
    /// Whether the player is a room administrator.
    pub admin: bool,
    /// Whether the player is a spectator.
    pub spec: bool,
    /// Player ping in ms.
    pub ping: u32,
    /// Optional connection information (IP/hex).
    pub conn: Option<String>,
    /// Optional authentication/identity key.
    pub auth: Option<String>,
}

// =============================================================================
// Room state (lightweight)
// =============================================================================

/// Synthetic room state (name, players, scores, limits, stadium).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RoomState {
    /// Room name.
    pub name: String,
    /// List of present players.
    pub players: Vec<Player>,
    /// Red team score, if known.
    pub red_score: Option<u32>,
    /// Blue team score, if known.
    pub blue_score: Option<u32>,
    /// Game time limit, if set.
    pub time_limit: Option<u32>,
    /// Game score limit, if set.
    pub score_limit: Option<u32>,
    /// Elapsed time, if known.
    pub time_elapsed: Option<u32>,
    /// Name of the current stadium, if set.
    pub stadium: Option<String>,
    /// Whether a game is active.
    pub game_active: bool,
    /// Number of the last current frame.
    pub current_frame_no: u64,
}

// =============================================================================
// Ban entry
// =============================================================================

/// Entry in the room ban list.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BanEntry {
    /// Ban entry id.
    pub id: u32,
    /// Ban type (IP or auth).
    pub r#type: BanEntryType,
    /// Banned value (IP or auth key).
    pub value: String,
    /// Ban reason, if present.
    pub reason: Option<String>,
    /// Ban expiration (timestamp), if present.
    pub expires: Option<u64>,
}

// =============================================================================
// Room storage
// =============================================================================

/// Persistent player/room data (name, avatar, geolocation).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomStorage {
    /// Whether the router is "crappy" (slow network).
    pub crappy_router: bool,
    /// Local player name.
    pub player_name: String,
    /// Local player avatar, if present.
    pub avatar: Option<String>,
    /// Player geographic location.
    pub geo: GeoLocation,
}

impl Default for RoomStorage {
    fn default() -> Self {
        RoomStorage {
            crappy_router: false,
            player_name: "abc".to_string(),
            avatar: None,
            geo: GeoLocation::default(),
        }
    }
}

// =============================================================================
// Room
// =============================================================================

/// A Haxball room (host or client) with state, players, network and callbacks.
pub struct Room {
    /// Room id (assigned by the backend/host).
    pub id: String,
    /// Whether this instance is the room host.
    pub is_host: bool,
    /// Current room connection state.
    pub connection_state: RwLock<ConnectionState>,
    /// Synthetic room state (scores, limits, ...).
    pub state: RwLock<RoomState>,
    /// List of present players.
    pub players: RwLock<Vec<Player>>,
    /// List of banned players.
    pub ban_list: RwLock<Vec<BanEntry>>,
    /// Room configuration (callbacks and events).
    pub config: Arc<dyn RoomConfigTrait>,
    /// Container of registered addons (plugins, renderers, libraries).
    pub addons: AddonContainer,
    /// WebSocket connection to the backend/relay, if active.
    pub network: Option<Arc<HaxWebSocket>>,
    /// Active WebRTC peer for real-time communication.
    pub peer: Option<Arc<dyn WebRtcPeer>>,
    /// Local player id.
    pub current_player_id: u32,
    /// Room name.
    pub name: String,
    /// Shareable link to join the room.
    pub link: String,
    /// Room token (host/client).
    pub token: Option<String>,
    /// Room password, if set.
    pub password: Option<String>,
    /// Geographic location of the room/player.
    pub geo: GeoLocation,
    /// Maximum number of allowed players.
    pub max_player_count: u32,
    /// Whether the room appears in the public list.
    pub show_in_room_list: bool,
    /// Whether recaptcha is required to join.
    pub require_recaptcha: bool,
    /// Queue of operations incoming from the WebSocket.
    pub incoming_ops: RwLock<VecDeque<(OperationType, Vec<u8>)>>,
}

impl Room {
    /// Create a new room (host).
    pub async fn create(
        create_params: CreateParams,
        common_params: CommonParams,
        config: Arc<dyn RoomConfigTrait>,
        network_config: NetworkConfig,
    ) -> HaxResult<Arc<Room>> {
        let mut room = Arc::new(Room {
            id: String::new(),
            is_host: true,
            connection_state: RwLock::new(ConnectionState::Disconnected),
            state: RwLock::new(RoomState::default()),
            players: RwLock::new(Vec::new()),
            ban_list: RwLock::new(Vec::new()),
            config,
            addons: AddonContainer::new(),
            network: None,
            peer: None,
            current_player_id: 0,
            name: create_params.name.clone(),
            link: String::new(),
            token: create_params.token.clone(),
            password: create_params.password.clone(),
            geo: common_params.storage.geo.clone(),
            max_player_count: create_params.max_player_count,
            show_in_room_list: create_params.show_in_room_list,
            require_recaptcha: false,
            incoming_ops: RwLock::new(VecDeque::new()),
        });

        let ws = Arc::new(HaxWebSocket::new(network_config.clone()));
        let host_info = ws
            .request_host_connection(create_params.token.as_deref().unwrap_or_default(), None)
            .await?;
        let endpoint = network_config
            .websocket_url
            .as_deref()
            .unwrap_or(&host_info.url);
        let ws_url = ws.host_websocket_url(endpoint, &host_info.token)?;
        let mut rx_frame = ws.connect(ws_url.as_str()).await.map_err(|_| {
            HaxError::new(
                ErrorCode::ConnectionFailed,
                vec!["client_websocket_connect".to_string()],
            )
        })?;

        let room_id = tokio::time::timeout(tokio::time::Duration::from_secs(10), async {
            while let Some(frame) = rx_frame.recv().await {
                if frame.raw_op == 5 {
                    let mut reader = haxball_network::FrameReader::new(&frame.payload);
                    return reader.read_string_u8();
                }
            }
            Err(HaxError::with_code(ErrorCode::ConnectionFailed))
        })
        .await
        .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))??;

        {
            let mut cs = room.connection_state.write().await;
            *cs = ConnectionState::Connected;
        }
        let room_mut =
            Arc::get_mut(&mut room).ok_or_else(|| HaxError::with_code(ErrorCode::InvalidState))?;
        room_mut.id = room_id.clone();
        room_mut.link = format!("https://www.haxball.com/play?c={}", room_id);
        room_mut.token = Some(host_info.token);
        room_mut.attach_network(Arc::clone(&ws));

        room.config.on_open()?;

        // Spawn a task that drains incoming Haxball frames into the room's operation queue.
        let room_ops = Arc::clone(&room);
        tokio::spawn(async move {
            while let Some(frame) = rx_frame.recv().await {
                room_ops
                    .incoming_ops
                    .write()
                    .await
                    .push_back((frame.op, frame.payload));
            }
        });

        // Spawn a task that dispatches incoming operations to the room config callbacks.
        let room_proc = Arc::clone(&room);
        tokio::spawn(async move {
            loop {
                let _ = room_proc.process_incoming_ops().await;
                tokio::time::sleep(tokio::time::Duration::from_millis(5)).await;
            }
        });

        Ok(room)
    }

    /// Join an existing room (client).
    pub async fn join(
        join_params: JoinParams,
        common_params: CommonParams,
        config: Arc<dyn RoomConfigTrait>,
        network_config: NetworkConfig,
    ) -> HaxResult<Arc<Room>> {
        let mut room = Arc::new(Room {
            id: join_params.id.clone(),
            is_host: false,
            connection_state: RwLock::new(ConnectionState::Disconnected),
            state: RwLock::new(RoomState::default()),
            players: RwLock::new(Vec::new()),
            ban_list: RwLock::new(Vec::new()),
            config,
            addons: AddonContainer::new(),
            network: None,
            peer: None,
            current_player_id: 0,
            name: String::new(),
            link: format!("https://www.haxball.com/play?c={}", join_params.id),
            token: join_params.token.clone(),
            password: join_params.password.clone(),
            geo: common_params.storage.geo.clone(),
            max_player_count: 8,
            show_in_room_list: false,
            require_recaptcha: false,
            incoming_ops: RwLock::new(VecDeque::new()),
        });

        let ws = Arc::new(HaxWebSocket::new(network_config.clone()));
        let ws_url = ws.client_websocket_url(&join_params.id, join_params.token.as_deref())?;
        let mut rx_frame = ws.connect(ws_url.as_str()).await?;

        let identity = join_params.identity.clone();
        let player_name = common_params.storage.player_name.clone();
        let player_country = common_params.storage.geo.flag.clone();
        let player_avatar = common_params.storage.avatar.clone();

        // The client does NOT send JoinRoom (op 5): it is an event the host sends to
        // already connected clients. The client just creates the WebRTC peer and
        // sends the SDP offer; the host will reply with the answer.
        let peer = {
            let room_mut = Arc::get_mut(&mut room)
                .ok_or_else(|| HaxError::with_code(ErrorCode::InvalidState))?;
            room_mut.attach_network(Arc::clone(&ws));
            room_mut.create_peer().await.map_err(|_| {
                HaxError::new(ErrorCode::ConnectionFailed, vec!["create_peer".to_string()])
            })?
        };
        spawn_game_handshake(
            &peer,
            identity.clone(),
            player_name.clone(),
            player_country.clone(),
            player_avatar.clone(),
        );
        peer.create_data_channel("ro").await.map_err(|_| {
            HaxError::new(
                ErrorCode::ConnectionFailed,
                vec!["create_data_channel_ro".to_string()],
            )
        })?;
        peer.create_data_channel("ru").await.map_err(|_| {
            HaxError::new(
                ErrorCode::ConnectionFailed,
                vec!["create_data_channel_ru".to_string()],
            )
        })?;
        peer.create_data_channel("uu").await.map_err(|_| {
            HaxError::new(
                ErrorCode::ConnectionFailed,
                vec!["create_data_channel_uu".to_string()],
            )
        })?;
        let offer = peer.create_offer().await.map_err(|_| {
            HaxError::new(
                ErrorCode::ConnectionFailed,
                vec!["create_offer".to_string()],
            )
        })?;
        peer.set_local_description(&offer).await.map_err(|_| {
            HaxError::new(
                ErrorCode::ConnectionFailed,
                vec!["set_local_description".to_string()],
            )
        })?;
        peer.wait_for_ice_gathering(std::time::Duration::from_secs(5))
            .await
            .map_err(|_| {
                HaxError::new(
                    ErrorCode::ConnectionFailed,
                    vec!["ice_gathering_timeout".to_string()],
                )
            })?;
        let ice_candidates = peer.drain_ice_candidates();
        let offer_frame = encode_client_offer_frame(
            false, // is_initiator (normal joiner)
            &offer,
            &ice_candidates,
            common_params.version as u16,
            join_params.password.as_deref(),
        )
        .map_err(|_| {
            HaxError::new(
                ErrorCode::SerializationError,
                vec!["encode_client_offer".to_string()],
            )
        })?;
        ws.send_bytes(offer_frame).await.map_err(|_| {
            HaxError::new(ErrorCode::ConnectionFailed, vec!["send_offer".to_string()])
        })?;

        // Send ready (opcode 0) after the offer
        ws.send_bytes(haxball_network::encode_ready_frame())
            .await
            .map_err(|_| {
                HaxError::new(ErrorCode::ConnectionFailed, vec!["send_ready".to_string()])
            })?;

        let answer = tokio::time::timeout(tokio::time::Duration::from_secs(30), async {
            let log_file = std::env::var("HAXBALL_DEBUG_LOG").ok();
            while let Some(frame) = rx_frame.recv().await {
                if let Some(path) = &log_file {
                    let _ = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(path)
                        .and_then(|mut f| {
                            use std::io::Write;
                            writeln!(
                                f,
                                "[JOIN DEBUG] Received frame: raw_op={} op={:?} compressed={} payload_len={} payload_hex={}",
                                frame.raw_op, frame.op, frame.compressed, frame.payload.len(),
                                frame.payload.iter().map(|b| format!("{:02x}", b)).collect::<String>()
                            )
                        });
                }
                // The frame was decoded by HaxWebSocket: the original first byte
                // is in `raw_op` and the rest (payload, possibly deflate-raw) is
                // in `payload`. The `decode_client_*` functions want the complete
                // frame, so we rebuild it.
                // Opcode 1 = SDP (answer), 4 = ICE, 0 = ready/error
                let bytes = signaling_bytes(&frame);
                match frame.raw_op {
                    OP_SDP => {
                        // Room→client answer: [1][deflateRaw([str sdp][json candidates])]
                        return haxball_network::decode_client_answer_frame(&bytes).map_err(|_| {
                            HaxError::new(
                                ErrorCode::SerializationError,
                                vec!["decode_client_answer".to_string()],
                            )
                        });
                    }
                    OP_ICE => {
                        // ICE candidate: [4][deflateRaw(json candidate)]
                        let candidate =
                            haxball_network::decode_client_ice_frame(&bytes).map_err(|_| {
                                HaxError::new(
                                    ErrorCode::SerializationError,
                                    vec!["decode_client_ice".to_string()],
                                )
                            })?;
                        let _ = peer.add_ice_candidate(&candidate).await;
                    }
                    _ => {
                        // Other frames (opcode 0 ready/error, 8 ping, etc.)
                        // Not handled at this stage of the join
                    }
                }
            }
            Err(HaxError::with_code(ErrorCode::ConnectionFailed))
        })
        .await
        .map_err(|_| {
            HaxError::new(
                ErrorCode::ConnectionFailed,
                vec!["answer_timeout".to_string()],
            )
        })??;
        let (answer, answer_candidates) = answer;
        peer.set_remote_description(&answer).await.map_err(|_| {
            HaxError::new(
                ErrorCode::ConnectionFailed,
                vec!["set_remote_description".to_string()],
            )
        })?;
        for candidate in answer_candidates {
            peer.add_ice_candidate(&candidate).await.map_err(|_| {
                HaxError::new(
                    ErrorCode::ConnectionFailed,
                    vec!["add_ice_candidate".to_string()],
                )
            })?;
        }
        // After the answer, max 4 s for channel 0 (ro) to open.
        // If it times out, retry with reverse = 1.
        let ro_opened = peer
            .wait_for_data_channel("ro", std::time::Duration::from_secs(4))
            .await
            .is_ok();
        if !ro_opened {
            // Reverse connection: repeat everything with reverse = 1
            let peer2 = {
                let room_mut = Arc::get_mut(&mut room)
                    .ok_or_else(|| HaxError::with_code(ErrorCode::InvalidState))?;
                room_mut.create_peer().await.map_err(|_| {
                    HaxError::new(
                        ErrorCode::ConnectionFailed,
                        vec!["create_peer_reverse".to_string()],
                    )
                })?
            };
            spawn_game_handshake(
                &peer2,
                identity.clone(),
                player_name.clone(),
                player_country.clone(),
                player_avatar.clone(),
            );
            peer2.create_data_channel("ro").await.map_err(|_| {
                HaxError::new(
                    ErrorCode::ConnectionFailed,
                    vec!["create_data_channel_ro_reverse".to_string()],
                )
            })?;
            peer2.create_data_channel("ru").await.map_err(|_| {
                HaxError::new(
                    ErrorCode::ConnectionFailed,
                    vec!["create_data_channel_ru_reverse".to_string()],
                )
            })?;
            peer2.create_data_channel("uu").await.map_err(|_| {
                HaxError::new(
                    ErrorCode::ConnectionFailed,
                    vec!["create_data_channel_uu_reverse".to_string()],
                )
            })?;
            let offer2 = peer2.create_offer().await.map_err(|_| {
                HaxError::new(
                    ErrorCode::ConnectionFailed,
                    vec!["create_offer_reverse".to_string()],
                )
            })?;
            peer2.set_local_description(&offer2).await.map_err(|_| {
                HaxError::new(
                    ErrorCode::ConnectionFailed,
                    vec!["set_local_description_reverse".to_string()],
                )
            })?;
            peer2
                .wait_for_ice_gathering(std::time::Duration::from_secs(1))
                .await
                .map_err(|_| {
                    HaxError::new(
                        ErrorCode::ConnectionFailed,
                        vec!["ice_gathering_timeout_reverse".to_string()],
                    )
                })?;
            let ice_candidates2 = peer2.drain_ice_candidates();
            let offer_frame2 = encode_client_offer_frame(
                true, // is_initiator (reverse connection)
                &offer2,
                &ice_candidates2,
                common_params.version as u16,
                join_params.password.as_deref(),
            )
            .map_err(|_| {
                HaxError::new(
                    ErrorCode::SerializationError,
                    vec!["encode_client_offer_reverse".to_string()],
                )
            })?;
            ws.send_bytes(offer_frame2).await.map_err(|_| {
                HaxError::new(
                    ErrorCode::ConnectionFailed,
                    vec!["send_offer_reverse".to_string()],
                )
            })?;

            // Send ready also for reverse
            ws.send_bytes(haxball_network::encode_ready_frame())
                .await
                .map_err(|_| {
                    HaxError::new(
                        ErrorCode::ConnectionFailed,
                        vec!["send_ready_reverse".to_string()],
                    )
                })?;
            let answer2 = tokio::time::timeout(tokio::time::Duration::from_secs(10), async {
                while let Some(frame) = rx_frame.recv().await {
                    if frame.raw_op == OP_SDP {
                        // Room→client answer (reverse)
                        let bytes = signaling_bytes(&frame);
                        return haxball_network::decode_client_answer_frame(&bytes).map_err(|_| {
                            HaxError::new(
                                ErrorCode::SerializationError,
                                vec!["decode_client_answer_reverse".to_string()],
                            )
                        });
                    }
                }
                Err(HaxError::with_code(ErrorCode::ConnectionFailed))
            })
            .await
            .map_err(|_| {
                HaxError::new(
                    ErrorCode::ConnectionFailed,
                    vec!["answer_timeout_reverse".to_string()],
                )
            })??;
            let (answer2, answer_candidates2) = answer2;
            peer2.set_remote_description(&answer2).await.map_err(|_| {
                HaxError::new(
                    ErrorCode::ConnectionFailed,
                    vec!["set_remote_description_reverse".to_string()],
                )
            })?;
            for candidate in answer_candidates2 {
                peer2.add_ice_candidate(&candidate).await.map_err(|_| {
                    HaxError::new(
                        ErrorCode::ConnectionFailed,
                        vec!["add_ice_candidate_reverse".to_string()],
                    )
                })?;
            }
            peer2
                .wait_for_data_channel("ro", std::time::Duration::from_secs(10))
                .await
                .map_err(|_| {
                    HaxError::new(
                        ErrorCode::ConnectionFailed,
                        vec!["data_channel_ro_timeout_reverse".to_string()],
                    )
                })?;
            // Replace the original peer with the reverse one
            let room_mut = Arc::get_mut(&mut room)
                .ok_or_else(|| HaxError::with_code(ErrorCode::InvalidState))?;
            room_mut.peer = Some(Arc::clone(&peer2));
        }

        {
            let mut cs = room.connection_state.write().await;
            *cs = ConnectionState::Connected;
        }
        room.config.on_open()?;

        let room_ops = Arc::clone(&room);
        tokio::spawn(async move {
            while let Some(frame) = rx_frame.recv().await {
                room_ops
                    .incoming_ops
                    .write()
                    .await
                    .push_back((frame.op, frame.payload));
            }
        });

        // Spawn a task that dispatches incoming operations to the room config callbacks.
        let room_proc = Arc::clone(&room);
        tokio::spawn(async move {
            loop {
                let _ = room_proc.process_incoming_ops().await;
                tokio::time::sleep(tokio::time::Duration::from_millis(5)).await;
            }
        });

        Ok(room)
    }

    /// Leave the room.
    pub async fn leave(&self) -> HaxResult<()> {
        if let Some(net) = &self.network {
            net.disconnect().await?;
        }
        {
            let mut cs = self.connection_state.write().await;
            *cs = ConnectionState::Disconnected;
        }
        self.config.on_close(None)?;
        Ok(())
    }

    /// Set room properties (host only).
    pub async fn set_properties(
        &mut self,
        name: Option<String>,
        password: Option<String>,
        max_player_count: Option<u32>,
        show_in_room_list: Option<bool>,
    ) -> HaxResult<()> {
        if !self.is_host {
            return Err(HaxError::with_code(ErrorCode::InvalidState));
        }
        if let Some(n) = name {
            self.name = n;
        }
        self.password = password;
        if let Some(mpc) = max_player_count {
            self.max_player_count = mpc;
        }
        if let Some(sirl) = show_in_room_list {
            self.show_in_room_list = sirl;
        }
        Ok(())
    }

    /// Send chat message.
    pub async fn send_chat(&self, msg: &str, target_id: Option<u32>) -> HaxResult<()> {
        if let Some(net) = &self.network {
            let payload = serde_json::to_vec(&serde_json::json!({
                "type": "chat",
                "msg": msg,
                "target": target_id
            }))
            .map_err(|_e| HaxError::with_code(ErrorCode::SerializationError))?;
            net.send_op(OperationType::SendChat, payload).await?;
        }
        Ok(())
    }

    /// Send announcement.
    pub async fn send_announcement(
        &self,
        msg: &str,
        target_id: Option<u32>,
        color: i32,
        style: &str,
        sound: u32,
    ) -> HaxResult<()> {
        if let Some(net) = &self.network {
            let payload = serde_json::to_vec(&serde_json::json!({
                "type": "announcement",
                "msg": msg,
                "target": target_id,
                "color": color,
                "style": style,
                "sound": sound
            }))
            .map_err(|_e| HaxError::with_code(ErrorCode::SerializationError))?;
            net.send_op(OperationType::SendAnnouncement, payload)
                .await?;
        }
        Ok(())
    }

    /// Set player avatar.
    pub async fn set_avatar(&self, avatar: &str) -> HaxResult<()> {
        if let Some(net) = &self.network {
            let payload = serde_json::to_vec(&serde_json::json!({
                "type": "avatar",
                "value": avatar
            }))
            .map_err(|_e| HaxError::with_code(ErrorCode::SerializationError))?;
            net.send_op(OperationType::SetAvatar, payload).await?;
        }
        Ok(())
    }

    /// Set team colors.
    pub async fn set_team_colors(&self, team_id: u32, colors: &[u32]) -> HaxResult<()> {
        if let Some(net) = &self.network {
            let payload = serde_json::to_vec(&serde_json::json!({
                "type": "teamColors",
                "team": team_id,
                "colors": colors
            }))
            .map_err(|_e| HaxError::with_code(ErrorCode::SerializationError))?;
            net.send_op(OperationType::SetTeamColors, payload).await?;
        }
        Ok(())
    }

    /// Set kick rate limit.
    pub async fn set_kick_rate_limit(&self, min: u32, rate: u32, burst: u32) -> HaxResult<()> {
        if let Some(net) = &self.network {
            let payload = serde_json::to_vec(&serde_json::json!({
                "type": "kickRateLimit",
                "min": min,
                "rate": rate,
                "burst": burst
            }))
            .map_err(|_e| HaxError::with_code(ErrorCode::SerializationError))?;
            net.send_op(OperationType::SetKickRateLimit, payload)
                .await?;
        }
        Ok(())
    }

    /// Clear bans (host only).
    pub async fn clear_bans(&self) -> HaxResult<()> {
        if !self.is_host {
            return Err(HaxError::with_code(ErrorCode::InvalidState));
        }
        self.ban_list.write().await.clear();
        Ok(())
    }

    /// Execute an event (host only).
    pub async fn execute_event(&self, op: OperationType, payload: Vec<u8>) -> HaxResult<()> {
        if !self.is_host {
            return Err(HaxError::with_code(ErrorCode::InvalidState));
        }
        if let Some(net) = &self.network {
            net.send_op(op, payload).await?;
        }
        Ok(())
    }

    /// Attach a network connection to this room (called after construction).
    pub fn attach_network(&mut self, net: Arc<HaxWebSocket>) {
        self.network = Some(net);
    }

    /// Get current connection state.
    pub async fn connection_state(&self) -> ConnectionState {
        *self.connection_state.read().await
    }

    /// Get current player id.
    pub fn current_player_id(&self) -> u32 {
        self.current_player_id
    }

    /// Get room name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Get room link.
    pub fn link(&self) -> &str {
        &self.link
    }

    /// Process all pending incoming operations and dispatch them to the room config callbacks.
    pub async fn process_incoming_ops(&self) -> HaxResult<usize> {
        let mut count = 0;
        while let Some((op, payload)) = self.incoming_ops.write().await.pop_front() {
            self.dispatch_operation(op, &payload).await?;
            count += 1;
        }
        Ok(count)
    }

    /// Dispatch a single incoming operation to the appropriate callback and update room state.
    async fn dispatch_operation(&self, op: OperationType, payload: &[u8]) -> HaxResult<()> {
        let json: Option<serde_json::Value> = serde_json::from_slice(payload).ok();

        // Intercept WebRTC signaling messages transported as binary frames.
        // The payload starts with the signaling frame opcode.
        // Opcode 1 (OP_SDP): offer from client → host (relay has already added peerId+sid)
        // Opcode 4 (OP_ICE): ICE candidate
        if !payload.is_empty() {
            let opcode = payload[0];
            if opcode == OP_SDP {
                // Try to decode as a WebRTC offer (host side receives client offers via relay)
                if let Ok(room_offer) = haxball_network::decode_room_offer_frame(payload) {
                    return self.handle_room_offer(room_offer).await;
                }
            } else if opcode == OP_ICE {
                // ICE candidate: [4][u32 BE peerId][deflateRaw(json candidate)]
                if let Ok((_peer_id, candidate)) = haxball_network::decode_room_ice_frame(payload) {
                    if let Some(peer) = &self.peer {
                        let _ = peer.add_ice_candidate(&candidate).await;
                    }
                    return Ok(());
                }
            }
        }

        match op {
            OperationType::PlayerJoin => {
                if let Some(j) = &json {
                    let id = j.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let name = j
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let flag = j
                        .get("flag")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let avatar = j
                        .get("avatar")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    let team = match j.get("team").and_then(|v| v.as_u64()).unwrap_or(0) {
                        1 => TeamId::Red,
                        2 => TeamId::Blue,
                        _ => TeamId::Spectator,
                    };
                    let player = Player {
                        id,
                        name,
                        flag,
                        avatar,
                        team,
                        admin: false,
                        spec: team == TeamId::Spectator,
                        ping: 0,
                        conn: None,
                        auth: None,
                    };
                    self.players.write().await.push(player);
                    self.config.on_player_join(id)?;
                }
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::PlayerLeave => {
                if let Some(j) = &json {
                    let id = j.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    self.players.write().await.retain(|p| p.id != id);
                    self.config.on_player_leave(id)?;
                }
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SendChat => {
                if let Some(j) = &json {
                    let id = j.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let msg = j
                        .get("msg")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    self.config.on_player_chat(id, &msg)?;
                }
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SendAnnouncement => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SendInput => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetHeadlessAvatar => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::KickBanPlayer => {
                if let Some(j) = &json {
                    let id = j.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let ban = j.get("ban").and_then(|v| v.as_bool()).unwrap_or(false);
                    if ban {
                        self.players.write().await.retain(|p| p.id != id);
                        self.config.on_player_leave(id)?;
                    }
                }
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::ReorderPlayers => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::StartGame => {
                self.state.write().await.game_active = true;
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::StopGame => {
                self.state.write().await.game_active = false;
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::PauseResumeGame => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetScoreLimit => {
                if let Some(j) = &json {
                    if let Some(v) = j.get("value").and_then(|v| v.as_u64()) {
                        self.state.write().await.score_limit = Some(v as u32);
                    }
                }
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetTimeLimit => {
                if let Some(j) = &json {
                    if let Some(v) = j.get("value").and_then(|v| v.as_u64()) {
                        self.state.write().await.time_limit = Some(v as u32);
                    }
                }
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetStadium => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetPlayerTeam => {
                if let Some(j) = &json {
                    let pid = j.get("player").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let team = match j.get("team").and_then(|v| v.as_u64()).unwrap_or(0) {
                        1 => TeamId::Red,
                        2 => TeamId::Blue,
                        _ => TeamId::Spectator,
                    };
                    if let Some(p) = self.players.write().await.iter_mut().find(|p| p.id == pid) {
                        p.team = team;
                        p.spec = team == TeamId::Spectator;
                    }
                }
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetTeamsLock => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetPlayerAdmin => {
                if let Some(j) = &json {
                    let pid = j.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let admin = j.get("admin").and_then(|v| v.as_bool()).unwrap_or(false);
                    if let Some(p) = self.players.write().await.iter_mut().find(|p| p.id == pid) {
                        p.admin = admin;
                    }
                }
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::AutoTeams => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetPlayerSync => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::Ping => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetAvatar => {
                if let Some(j) = &json {
                    let avatar = j
                        .get("value")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if let Some(p) = self
                        .players
                        .write()
                        .await
                        .iter_mut()
                        .find(|p| p.id == self.current_player_id)
                    {
                        p.avatar = Some(avatar);
                    }
                }
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetTeamColors => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetKickRateLimit => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetDiscProperties => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetPlayerDiscProperties => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::CustomEvent => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::BinaryCustomEvent => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetPlayerIdentity => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::SetPlayerChatIndicator => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::ConsistencyCheck => {
                self.config.on_operation_received(op, payload)?;
            }
            OperationType::Unknown => {
                self.config.on_operation_received(op, payload)?;
            }
        }
        Ok(())
    }

    /// Receive the next incoming operation from the WebSocket, if any.
    pub async fn recv_operation(&self) -> Option<(OperationType, Vec<u8>)> {
        self.incoming_ops.write().await.pop_front()
    }

    /// Get the number of pending incoming operations.
    pub async fn pending_incoming_ops(&self) -> usize {
        self.incoming_ops.read().await.len()
    }

    /// Handle a WebRTC offer received from a client (host side).
    async fn handle_room_offer(&self, room_offer: RoomOfferReceived) -> HaxResult<()> {
        if let Some(peer) = &self.peer {
            let offer = SessionDescription {
                r#type: SdpType::Offer,
                sdp: room_offer.description.sdp,
            };
            let answer = peer.create_answer(&offer).await?;
            peer.set_local_description(&answer).await?;
            if let Some(net) = &self.network {
                let answer_frame =
                    encode_room_answer_frame(room_offer.peer_id, &answer, &room_offer.candidates)?;
                net.send_bytes(answer_frame).await?;
            }
        }
        Ok(())
    }

    /// Handle an incoming WebRTC signaling message (binary format).
    async fn handle_signaling_binary(&self, opcode: u8, payload: &[u8]) -> HaxResult<()> {
        match opcode {
            OP_SDP => {
                // Offer received: handled by dispatch_operation via decode_room_offer_frame.
                // Kept for completeness if called directly.
                if let Some(peer) = &self.peer {
                    let room_offer = haxball_network::decode_room_offer_frame(payload)?;
                    let offer = SessionDescription {
                        r#type: SdpType::Offer,
                        sdp: room_offer.description.sdp,
                    };
                    let answer = peer.create_answer(&offer).await?;
                    peer.set_local_description(&answer).await?;
                    if let Some(net) = &self.network {
                        let answer_frame = encode_room_answer_frame(
                            room_offer.peer_id,
                            &answer,
                            &room_offer.candidates,
                        )?;
                        net.send_bytes(answer_frame).await?;
                    }
                }
            }
            OP_ICE => {
                if let Some(peer) = &self.peer {
                    let (_peer_id, candidate) = haxball_network::decode_room_ice_frame(payload)?;
                    peer.add_ice_candidate(&candidate).await?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Create a WebRTC peer for this room (stub implementation by default).
    pub async fn create_peer(&mut self) -> HaxResult<Arc<dyn WebRtcPeer>> {
        let peer = haxball_network::create_default_peer().await?;
        self.peer = Some(Arc::clone(&peer));
        Ok(peer)
    }

    /// Create an SDP offer and signal it to the remote peer (host side).
    pub async fn create_offer(&self) -> HaxResult<()> {
        let peer = self
            .peer
            .as_ref()
            .ok_or_else(|| HaxError::with_code(ErrorCode::InvalidState))?;
        let offer = peer.create_offer().await?;
        peer.set_local_description(&offer).await?;
        let ice_candidates = peer.drain_ice_candidates();
        let offer_frame = encode_client_offer_frame(
            true, // is_initiator (host creates offer)
            &offer,
            &ice_candidates,
            haxball_network::PROTOCOL_VERSION,
            self.password.as_deref(),
        )?;
        if let Some(net) = &self.network {
            net.send_bytes(offer_frame).await?;
        }
        Ok(())
    }

    /// Set the remote SDP description received from the other peer.
    pub async fn set_remote_description(
        &self,
        desc: &haxball_network::SessionDescription,
    ) -> HaxResult<()> {
        let peer = self
            .peer
            .as_ref()
            .ok_or_else(|| HaxError::with_code(ErrorCode::InvalidState))?;
        peer.set_remote_description(desc).await
    }

    /// Add a remote ICE candidate received via signaling.
    pub async fn add_ice_candidate(&self, cand: &haxball_network::IceCandidate) -> HaxResult<()> {
        let peer = self
            .peer
            .as_ref()
            .ok_or_else(|| HaxError::with_code(ErrorCode::InvalidState))?;
        peer.add_ice_candidate(cand).await
    }

    /// Get the current WebRTC peer connection state.
    pub async fn peer_state(&self) -> Option<haxball_network::PeerConnectionState> {
        self.peer.as_ref().map(|p| p.state())
    }
}

// =============================================================================
// Parameters
// =============================================================================

/// Parameters for creating a new room (host).
///
/// These parameters are passed to [`Room::create`] (and to the `create_room` helper of
/// the `haxball-api` crate) and describe the room itself. [`CreateParams::default`]
/// returns the default values: empty name, no password, no token, host player created
/// immediately, `max_player_count = 8` and room hidden from the public list.
pub struct CreateParams {
    /// Room name, shown in the room list and in the room link.
    pub name: String,
    /// Optional room password.
    pub password: Option<String>,
    /// Backend (headless) token used to create the room; it can be obtained from
    /// `https://www.haxball.com/headlesstoken`.
    pub token: Option<String>,
    /// Whether not to create the host player immediately.
    pub no_player: bool,
    /// Maximum number of players (default `8`).
    pub max_player_count: u32,
    /// Whether to show the room in the public list (default `false`).
    pub show_in_room_list: bool,
}

impl Default for CreateParams {
    fn default() -> Self {
        CreateParams {
            name: String::new(),
            password: None,
            token: None,
            no_player: false,
            max_player_count: 8,
            show_in_room_list: false,
        }
    }
}

/// Parameters for joining an existing room (client).
///
/// These parameters are passed to [`Room::join`] (and to the `join_room` helper of
/// the `haxball-api` crate). `JoinParams::default` returns the default values:
/// empty id, no password, no access token, no auth object and an anonymous client.
pub struct JoinParams {
    /// Id of the room to join (the `ROOM_ID` in
    /// `https://www.haxball.com/play?c=<ROOM_ID>`).
    pub id: String,
    /// Optional room password.
    pub password: Option<String>,
    /// Optional access token.
    pub token: Option<String>,
    /// Optional authentication object (`AuthObj`) for the legacy authentication.
    pub auth_obj: Option<haxball_core::AuthObj>,
    /// HaxBall identity (ECDSA P-256) for signing the room challenge.
    /// If `None`, the client presents itself anonymously (auth = null).
    pub identity: Option<haxball_network::Identity>,
}

/// Common configuration parameters shared by host and client.
///
/// These parameters are passed to [`Room::create`] and [`Room::join`] and describe
/// everything that is not specific to the room itself: the local player data
/// (`storage`), the addons to load (`libraries`, `plugins`, `config`, `renderer`),
/// the protocol settings (`version`, `proxy_agent`, `identity_token`) and the debug
/// options (`debug_desync`).
///
/// [`CommonParams::default`] returns the default configuration (protocol version `9`,
/// no addons, empty storage); the `common_params` helper of the `haxball-api` crate
/// builds it filling in the player name, country and avatar.
///
/// # Fields applied by the room logic
///
/// [`Room::create`] and [`Room::join`] currently read `storage` (player name, avatar
/// and geographic location) and `version` (protocol version sent with the offer).
/// The fields marked as *reserved* below are part of the public API but are not
/// applied by the room logic yet.
pub struct CommonParams {
    /// Local player data sent to the room: player name, avatar and geographic
    /// location ([`RoomStorage`]).
    pub storage: RoomStorage,
    /// Reserved: whether to disable the plugin mechanism.
    pub no_plugin_mechanism: bool,
    /// Reserved: libraries (`Library` addons) to load in the room.
    pub libraries: Vec<Arc<dyn Library>>,
    /// Reserved: room configuration with the room callbacks. Pass the configuration
    /// to [`Room::create`] / [`Room::join`] directly for now.
    pub config: Option<Arc<dyn RoomConfigTrait>>,
    /// Reserved: renderer to load in the room.
    pub renderer: Option<Arc<dyn Renderer>>,
    /// Reserved: plugins (`Plugin` addons) to load in the room.
    pub plugins: Vec<Arc<dyn Plugin>>,
    /// Protocol version used for the connection (default `9`, sent with the offer).
    pub version: u8,
    /// Reserved: optional `User-Agent` used through the proxy.
    pub proxy_agent: Option<String>,
    /// Reserved: optional identity token.
    pub identity_token: Option<String>,
    /// Reserved: forces desync debugging when set.
    pub debug_desync: Option<bool>,
}

impl Default for CommonParams {
    fn default() -> Self {
        CommonParams {
            storage: RoomStorage::default(),
            no_plugin_mechanism: false,
            libraries: Vec::new(),
            config: None,
            renderer: None,
            plugins: Vec::new(),
            version: 9,
            proxy_agent: None,
            identity_token: None,
            debug_desync: None,
        }
    }
}

// =============================================================================
// Default room config implementation
// =============================================================================

/// Default room configuration (without custom callbacks).
pub struct DefaultRoomConfig;

impl RoomConfigTrait for DefaultRoomConfig {
    fn name(&self) -> &str {
        "DefaultRoomConfig"
    }

    fn metadata(&self) -> RoomConfigMetadata {
        RoomConfigMetadata {
            name: "DefaultRoomConfig".to_string(),
            version: "1.0.0".to_string(),
            author: "haxball-rust".to_string(),
            description: "Default room config".to_string(),
        }
    }

    fn on_open(&self) -> HaxResult<()> {
        Ok(())
    }

    fn on_close(&self, _error: Option<haxball_core::HaxError>) -> HaxResult<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haxball_network::{FrameWriter, IceCandidate, PeerConnectionState, SessionDescription};
    use std::sync::Mutex;

    struct TestStats {
        player_join_calls: Vec<u32>,
        player_leave_calls: Vec<u32>,
        player_chat_calls: Vec<(u32, String)>,
        op_received_calls: Vec<OperationType>,
    }

    struct TestRoomConfig {
        pub stats: Mutex<TestStats>,
    }

    impl TestRoomConfig {
        fn new() -> Self {
            TestRoomConfig {
                stats: Mutex::new(TestStats {
                    player_join_calls: Vec::new(),
                    player_leave_calls: Vec::new(),
                    player_chat_calls: Vec::new(),
                    op_received_calls: Vec::new(),
                }),
            }
        }
    }

    impl RoomConfigTrait for TestRoomConfig {
        fn name(&self) -> &str {
            "TestRoomConfig"
        }

        fn metadata(&self) -> RoomConfigMetadata {
            RoomConfigMetadata {
                name: "TestRoomConfig".to_string(),
                version: "1.0.0".to_string(),
                author: "test".to_string(),
                description: "test".to_string(),
            }
        }

        fn on_open(&self) -> HaxResult<()> {
            Ok(())
        }
        fn on_close(&self, _error: Option<haxball_core::HaxError>) -> HaxResult<()> {
            Ok(())
        }
        fn on_player_join(&self, player_id: u32) -> HaxResult<()> {
            self.stats.lock().unwrap().player_join_calls.push(player_id);
            Ok(())
        }
        fn on_player_leave(&self, player_id: u32) -> HaxResult<()> {
            self.stats
                .lock()
                .unwrap()
                .player_leave_calls
                .push(player_id);
            Ok(())
        }
        fn on_player_chat(&self, player_id: u32, message: &str) -> HaxResult<()> {
            self.stats
                .lock()
                .unwrap()
                .player_chat_calls
                .push((player_id, message.to_string()));
            Ok(())
        }
        fn on_team_goal(&self, _team_id: TeamId) -> HaxResult<()> {
            Ok(())
        }
        fn on_operation_received(&self, op: OperationType, _msg: &[u8]) -> HaxResult<()> {
            self.stats.lock().unwrap().op_received_calls.push(op);
            Ok(())
        }
    }

    #[test]
    fn test_default_room_state() {
        let state = RoomState::default();
        assert!(!state.game_active);
        assert_eq!(state.current_frame_no, 0);
    }

    #[test]
    fn test_common_params_default() {
        let params = CommonParams::default();
        assert_eq!(params.storage.player_name, "abc");
        assert_eq!(params.version, 9);
    }

    #[tokio::test]
    async fn test_dispatch_player_join() {
        let config = Arc::new(TestRoomConfig::new()) as Arc<dyn RoomConfigTrait>;
        let room = Arc::new(Room {
            id: "test".to_string(),
            is_host: true,
            connection_state: RwLock::new(ConnectionState::Connected),
            state: RwLock::new(RoomState::default()),
            players: RwLock::new(Vec::new()),
            ban_list: RwLock::new(Vec::new()),
            config,
            addons: AddonContainer::new(),
            network: None,
            peer: None,
            current_player_id: 0,
            name: "test".to_string(),
            link: "https://example.com".to_string(),
            token: None,
            password: None,
            geo: GeoLocation::default(),
            max_player_count: 8,
            show_in_room_list: false,
            require_recaptcha: false,
            incoming_ops: RwLock::new(VecDeque::new()),
        });

        let payload = serde_json::to_vec(&serde_json::json!({
            "id": 1, "name": "Alice", "flag": "it", "team": 1
        }))
        .unwrap();
        room.incoming_ops
            .write()
            .await
            .push_back((OperationType::PlayerJoin, payload));

        let count = room.process_incoming_ops().await.unwrap();
        assert_eq!(count, 1);
        assert_eq!(room.players.read().await.len(), 1);
        assert_eq!(room.players.read().await[0].name, "Alice");
        assert_eq!(room.players.read().await[0].team, TeamId::Red);
    }

    #[tokio::test]
    async fn test_dispatch_player_leave() {
        let config = Arc::new(TestRoomConfig::new()) as Arc<dyn RoomConfigTrait>;
        let room = Arc::new(Room {
            id: "test".to_string(),
            is_host: true,
            connection_state: RwLock::new(ConnectionState::Connected),
            state: RwLock::new(RoomState::default()),
            players: RwLock::new(vec![Player {
                id: 1,
                name: "Alice".to_string(),
                flag: "it".to_string(),
                avatar: None,
                team: TeamId::Red,
                admin: false,
                spec: false,
                ping: 0,
                conn: None,
                auth: None,
            }]),
            ban_list: RwLock::new(Vec::new()),
            config,
            addons: AddonContainer::new(),
            network: None,
            peer: None,
            current_player_id: 0,
            name: "test".to_string(),
            link: "https://example.com".to_string(),
            token: None,
            password: None,
            geo: GeoLocation::default(),
            max_player_count: 8,
            show_in_room_list: false,
            require_recaptcha: false,
            incoming_ops: RwLock::new(VecDeque::new()),
        });

        let payload = serde_json::to_vec(&serde_json::json!({ "id": 1 })).unwrap();
        room.incoming_ops
            .write()
            .await
            .push_back((OperationType::PlayerLeave, payload));

        let count = room.process_incoming_ops().await.unwrap();
        assert_eq!(count, 1);
        assert_eq!(room.players.read().await.len(), 0);
    }

    #[tokio::test]
    async fn test_dispatch_start_stop_game() {
        let config = Arc::new(TestRoomConfig::new()) as Arc<dyn RoomConfigTrait>;
        let room = Arc::new(Room {
            id: "test".to_string(),
            is_host: true,
            connection_state: RwLock::new(ConnectionState::Connected),
            state: RwLock::new(RoomState::default()),
            players: RwLock::new(Vec::new()),
            ban_list: RwLock::new(Vec::new()),
            config,
            addons: AddonContainer::new(),
            network: None,
            peer: None,
            current_player_id: 0,
            name: "test".to_string(),
            link: "https://example.com".to_string(),
            token: None,
            password: None,
            geo: GeoLocation::default(),
            max_player_count: 8,
            show_in_room_list: false,
            require_recaptcha: false,
            incoming_ops: RwLock::new(VecDeque::new()),
        });

        room.incoming_ops
            .write()
            .await
            .push_back((OperationType::StartGame, Vec::new()));
        room.incoming_ops
            .write()
            .await
            .push_back((OperationType::StopGame, Vec::new()));

        let count = room.process_incoming_ops().await.unwrap();
        assert_eq!(count, 2);
        assert!(!room.state.read().await.game_active);
    }

    #[tokio::test]
    async fn test_integration_room_lifecycle() {
        let config = Arc::new(TestRoomConfig::new());
        let config_for_room: Arc<dyn RoomConfigTrait> =
            Arc::clone(&config) as Arc<dyn RoomConfigTrait>;
        let room = Arc::new(Room {
            id: "ROOM_ID".to_string(),
            is_host: true,
            connection_state: RwLock::new(ConnectionState::Connected),
            state: RwLock::new(RoomState::default()),
            players: RwLock::new(Vec::new()),
            ban_list: RwLock::new(Vec::new()),
            config: config_for_room,
            addons: AddonContainer::new(),
            network: None,
            peer: None,
            current_player_id: 0,
            name: "ROOM_ID".to_string(),
            link: "https://www.haxball.com/play?c=ROOM_ID".to_string(),
            token: None,
            password: None,
            geo: GeoLocation::default(),
            max_player_count: 8,
            show_in_room_list: true,
            require_recaptcha: false,
            incoming_ops: RwLock::new(VecDeque::new()),
        });

        // Simulate two players joining
        let p1_payload = serde_json::to_vec(&serde_json::json!({
            "id": 1, "name": "Alice", "flag": "it", "team": 1
        }))
        .unwrap();
        room.incoming_ops
            .write()
            .await
            .push_back((OperationType::PlayerJoin, p1_payload));

        let p2_payload = serde_json::to_vec(&serde_json::json!({
            "id": 2, "name": "Bob", "flag": "us", "team": 2
        }))
        .unwrap();
        room.incoming_ops
            .write()
            .await
            .push_back((OperationType::PlayerJoin, p2_payload));

        // Simulate a chat message
        let chat_payload = serde_json::to_vec(&serde_json::json!({
            "id": 1, "msg": "Hello Bob!"
        }))
        .unwrap();
        room.incoming_ops
            .write()
            .await
            .push_back((OperationType::SendChat, chat_payload));

        // Simulate start game
        room.incoming_ops
            .write()
            .await
            .push_back((OperationType::StartGame, Vec::new()));

        // Simulate set score limit
        let score_payload = serde_json::to_vec(&serde_json::json!({
            "value": 5
        }))
        .unwrap();
        room.incoming_ops
            .write()
            .await
            .push_back((OperationType::SetScoreLimit, score_payload));

        // Process all operations
        let count = room.process_incoming_ops().await.unwrap();
        assert_eq!(count, 5);

        // Verify final state
        let players = room.players.read().await;
        assert_eq!(players.len(), 2);
        assert_eq!(players[0].name, "Alice");
        assert_eq!(players[0].team, TeamId::Red);
        assert_eq!(players[1].name, "Bob");
        assert_eq!(players[1].team, TeamId::Blue);

        assert!(room.state.read().await.game_active);
        assert_eq!(room.state.read().await.score_limit, Some(5));

        // Verify that the callbacks were called
        let stats = config.stats.lock().unwrap();
        assert_eq!(stats.player_join_calls, vec![1, 2]);
        assert_eq!(stats.player_chat_calls, vec![(1, "Hello Bob!".to_string())]);
        assert_eq!(
            stats.op_received_calls,
            vec![
                OperationType::PlayerJoin,
                OperationType::PlayerJoin,
                OperationType::SendChat,
                OperationType::StartGame,
                OperationType::SetScoreLimit,
            ]
        );
    }

    #[tokio::test]
    async fn test_integration_webrtc_signaling() {
        let config = Arc::new(TestRoomConfig::new()) as Arc<dyn RoomConfigTrait>;
        let mut room = Room {
            id: "ROOM_ID".to_string(),
            is_host: true,
            connection_state: RwLock::new(ConnectionState::Connected),
            state: RwLock::new(RoomState::default()),
            players: RwLock::new(Vec::new()),
            ban_list: RwLock::new(Vec::new()),
            config,
            addons: AddonContainer::new(),
            network: None,
            peer: None,
            current_player_id: 0,
            name: "ROOM_ID".to_string(),
            link: "https://www.haxball.com/play?c=ROOM_ID".to_string(),
            token: None,
            password: None,
            geo: GeoLocation::default(),
            max_player_count: 8,
            show_in_room_list: true,
            require_recaptcha: false,
            incoming_ops: RwLock::new(VecDeque::new()),
        };

        // Create a stub WebRTC peer for the test
        let peer: Arc<dyn WebRtcPeer> = Arc::new(haxball_network::StubWebRtcPeer::default());
        room.peer = Some(Arc::clone(&peer));
        assert_eq!(room.peer_state().await, Some(PeerConnectionState::New));

        // Simulate an incoming offer (as if the remote client had sent it via relay)
        // Format: [1][u32 BE peerId][u8 sidLen][sid][deflateRaw([u8 initiator][str sdp][json candidates][extra?])]
        let offer = SessionDescription::offer("v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\n".to_string());
        // Build the frame manually, the way the relay would send it
        let extra = haxball_network::encode_client_extra(9, None).unwrap();
        let mut body_writer = FrameWriter::new();
        body_writer.write_u8(0); // initiator = false
        body_writer.write_varint_string(&offer.sdp);
        let empty_cands: Vec<IceCandidate> = vec![];
        let candidates_json = serde_json::to_string(&empty_cands).unwrap();
        body_writer.write_varint_string(&candidates_json);
        body_writer.write_bytes(&extra);
        let body = body_writer.into_inner();
        let compressed = haxball_network::deflate_raw(&body).unwrap();

        let mut frame = FrameWriter::new();
        frame.write_u8(haxball_network::OP_SDP);
        frame.write_u32_be(42); // peerId
        frame.write_u8(0); // sidLen = 0 (no sid for this test)
        frame.write_bytes(&compressed);
        let offer_payload = frame.into_inner();

        room.incoming_ops
            .write()
            .await
            .push_back((OperationType::PlayerJoin, offer_payload));

        let count = room.process_incoming_ops().await.unwrap();
        assert_eq!(count, 1);
        assert_eq!(
            room.peer_state().await,
            Some(PeerConnectionState::Connecting)
        );

        // Simulate an incoming ICE candidate (format: [4][u32 BE peerId][deflateRaw(json candidate)])
        let cand = IceCandidate {
            candidate: "candidate:1 1 udp 2122260223 127.0.0.1 12345 typ host".to_string(),
            sdp_mid: Some("0".to_string()),
            sdp_mline_index: Some(0),
            username_fragment: None,
        };
        let cand_payload = haxball_network::encode_room_ice_frame(42, &cand).unwrap();
        room.incoming_ops
            .write()
            .await
            .push_back((OperationType::Unknown, cand_payload));

        let count = room.process_incoming_ops().await.unwrap();
        assert_eq!(count, 1);
        assert_eq!(
            room.peer_state().await,
            Some(PeerConnectionState::Connecting)
        );
    }
}
