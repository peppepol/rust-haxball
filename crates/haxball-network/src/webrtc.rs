//! WebRTC / SDP signaling for peer-to-peer room communication.
//! Implements the WebRTC connection between host and client.
//!
//! Haxball uses WebRTC data channels for the real-time game connection once the
//! WebSocket handshake has placed the two peers in the same room. This crate
//! provides the signaling layer (offer / answer / ICE candidates) transported
//! over the existing HaxWebSocket, plus an abstract `WebRtcPeer` trait that can
//! be backed by a real WebRTC stack (e.g. rusrtc) when available.

#![warn(missing_docs)]

use async_trait::async_trait;
use haxball_core::{ErrorCode, HaxError, HaxResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::Mutex as AsyncMutex;
use webrtc::api::APIBuilder;
use webrtc::data_channel::data_channel_init::RTCDataChannelInit;
use webrtc::data_channel::RTCDataChannel;
use webrtc::ice_transport::ice_candidate::RTCIceCandidateInit;
use webrtc::ice_transport::ice_server::RTCIceServer;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::peer_connection_state::RTCPeerConnectionState as RtcState;
use webrtc::peer_connection::sdp::sdp_type::RTCSdpType;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription as RtcSessionDescription;
use webrtc::peer_connection::RTCPeerConnection;

// =============================================================================
// Session Description Protocol (SDP)
// =============================================================================

/// Type of a WebRTC session description.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SdpType {
    /// Offer description.
    Offer,
    /// Answer description.
    Answer,
    /// Provisional answer.
    PrAnswer,
    /// Description rollback.
    Rollback,
}

impl Default for SdpType {
    fn default() -> Self {
        SdpType::Offer
    }
}

/// A WebRTC session description (offer or answer).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionDescription {
    /// SDP description type.
    pub r#type: SdpType,
    /// SDP text.
    pub sdp: String,
}

impl SessionDescription {
    /// Creates an offer description.
    pub fn offer(sdp: String) -> Self {
        SessionDescription {
            r#type: SdpType::Offer,
            sdp,
        }
    }

    /// Creates an answer description.
    pub fn answer(sdp: String) -> Self {
        SessionDescription {
            r#type: SdpType::Answer,
            sdp,
        }
    }
}

/// An ICE candidate gathered during WebRTC connectivity checks.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IceCandidate {
    /// ICE candidate string.
    pub candidate: String,
    /// Media stream identifier (`sdpMid`).
    pub sdp_mid: Option<String>,
    /// Media line index (`sdpMLineIndex`).
    #[serde(rename = "sdpMLineIndex")]
    pub sdp_mline_index: Option<u16>,
    /// Optional username fragment.
    pub username_fragment: Option<String>,
}

// =============================================================================
// Signaling messages transported over the HaxWebSocket
// =============================================================================

/// A signaling message exchanged between host and client to negotiate WebRTC.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum SignalingMessage {
    /// Sent by the peer that wants to open the data channel (usually the host).
    Offer(SessionDescription),
    /// Sent in response to an Offer.
    Answer(SessionDescription),
    /// ICE candidate discovered by a peer.
    IceCandidate(IceCandidate),
    /// Notify that the WebRTC connection is established and ready.
    Connected,
    /// Notify that the WebRTC connection failed or closed.
    Disconnected,
    // (previous variants documented above)
}

// =============================================================================
// Abstract WebRTC peer
// =============================================================================

/// Callback fired when a remote data channel is opened.
pub type OnDataChannelCallback = Box<dyn Fn(String) + Send + Sync>;
/// Callback fired when a local ICE candidate is ready to be signaled.
pub type OnIceCandidateCallback = Box<dyn Fn(IceCandidate) + Send + Sync>;
/// Callback fired when a binary message arrives on a data channel: (label, data).
pub type OnMessageCallback = Box<dyn Fn(String, Vec<u8>) + Send + Sync>;
/// Callback fired when the peer connection state changes.
pub type OnStateChangeCallback = Box<dyn Fn(PeerConnectionState) + Send + Sync>;

/// State of the WebRTC peer connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PeerConnectionState {
    /// Connection not yet started.
    New,
    /// Connection in progress.
    Connecting,
    /// Connection established.
    Connected,
    /// Connection interrupted.
    Disconnected,
    /// Connection failed.
    Failed,
    /// Connection closed.
    Closed,
}

impl Default for PeerConnectionState {
    fn default() -> Self {
        PeerConnectionState::New
    }
}

/// Abstract WebRTC peer. A real implementation (e.g. backed by rusrtc or a
/// browser RTCPeerConnection) should implement this trait.
#[async_trait]
pub trait WebRtcPeer: Send + Sync {
    /// Create a local session description offer.
    async fn create_offer(&self) -> HaxResult<SessionDescription>;
    /// Create a local session description answer to a remote offer.
    async fn create_answer(&self, offer: &SessionDescription) -> HaxResult<SessionDescription>;
    /// Set the remote session description.
    async fn set_remote_description(&self, desc: &SessionDescription) -> HaxResult<()>;
    /// Set the local session description.
    async fn set_local_description(&self, desc: &SessionDescription) -> HaxResult<()>;
    /// Add a remote ICE candidate.
    async fn add_ice_candidate(&self, candidate: &IceCandidate) -> HaxResult<()>;
    /// Open a reliable data channel with the given label.
    async fn create_data_channel(&self, label: &str) -> HaxResult<()>;
    /// Send binary data over the open data channel.
    async fn send_data(&self, data: &[u8]) -> HaxResult<()> {
        self.send_data_on_channel("ro", data).await
    }
    /// Send binary data over a named Haxball data channel.
    async fn send_data_on_channel(&self, _channel: &str, _data: &[u8]) -> HaxResult<()> {
        Err(HaxError::with_code(ErrorCode::NotImplemented))
    }
    /// Close the peer connection.
    async fn close(&self) -> HaxResult<()>;
    /// Register a callback for incoming data channels.
    fn on_data_channel(&self, _cb: OnDataChannelCallback) {}
    /// Register a callback for local ICE candidates (to be signaled).
    fn on_ice_candidate(&self, _cb: OnIceCandidateCallback) {}
    /// Register a callback for connection state changes.
    fn on_state_change(&self, _cb: OnStateChangeCallback) {}
    /// Register a callback for incoming binary data on a data channel.
    fn on_message(&self, _cb: OnMessageCallback) {}
    /// Current connection state.
    fn state(&self) -> PeerConnectionState;
    /// Take candidates gathered since the previous call.
    fn drain_ice_candidates(&self) -> Vec<IceCandidate> {
        Vec::new()
    }
    /// Wait until ICE candidate gathering completes.
    async fn wait_for_ice_gathering(&self, _timeout: std::time::Duration) -> HaxResult<()> {
        Ok(())
    }
    /// Waits until the `_channel` data channel becomes `Open`.
    async fn wait_for_data_channel(
        &self,
        _channel: &str,
        _timeout: std::time::Duration,
    ) -> HaxResult<()> {
        Ok(())
    }
}

// =============================================================================
// Default (stub) WebRTC peer
// =============================================================================

/// A no-op WebRTC peer used until a real WebRTC backend is wired in.
/// It accepts the signaling exchange but does not open a real data channel.
#[derive(Debug, Default)]
pub struct StubWebRtcPeer {
    /// Current connection state.
    pub state: std::sync::Mutex<PeerConnectionState>,
}

#[async_trait]
impl WebRtcPeer for StubWebRtcPeer {
    async fn create_offer(&self) -> HaxResult<SessionDescription> {
        *self.state.lock().unwrap() = PeerConnectionState::Connecting;
        Ok(SessionDescription::offer(
            "v=0\r\nstub-offer\r\n".to_string(),
        ))
    }

    async fn create_answer(&self, _offer: &SessionDescription) -> HaxResult<SessionDescription> {
        *self.state.lock().unwrap() = PeerConnectionState::Connecting;
        Ok(SessionDescription::answer(
            "v=0\r\nstub-answer\r\n".to_string(),
        ))
    }

    async fn set_remote_description(&self, _desc: &SessionDescription) -> HaxResult<()> {
        Ok(())
    }

    async fn set_local_description(&self, _desc: &SessionDescription) -> HaxResult<()> {
        Ok(())
    }

    async fn add_ice_candidate(&self, _candidate: &IceCandidate) -> HaxResult<()> {
        Ok(())
    }

    async fn create_data_channel(&self, _label: &str) -> HaxResult<()> {
        Ok(())
    }

    async fn send_data(&self, _data: &[u8]) -> HaxResult<()> {
        Err(HaxError::with_code(ErrorCode::NotImplemented))
    }

    async fn close(&self) -> HaxResult<()> {
        *self.state.lock().unwrap() = PeerConnectionState::Closed;
        Ok(())
    }

    fn state(&self) -> PeerConnectionState {
        *self.state.lock().unwrap()
    }
}

/// Real WebRTC peer implementation based on the `webrtc` crate.
pub struct WebRtcPeerImpl {
    peer_connection: Arc<RTCPeerConnection>,
    local_description: Arc<AsyncMutex<Option<RtcSessionDescription>>>,
    data_channels: Arc<AsyncMutex<HashMap<String, Arc<RTCDataChannel>>>>,
    ice_candidates: Arc<Mutex<Vec<IceCandidate>>>,
    on_data_channel: Arc<Mutex<Option<Arc<dyn Fn(String) + Send + Sync>>>>,
    on_ice_candidate: Arc<Mutex<Option<Arc<dyn Fn(IceCandidate) + Send + Sync>>>>,
    on_state_change: Arc<Mutex<Option<Arc<dyn Fn(PeerConnectionState) + Send + Sync>>>>,
    on_message: Arc<Mutex<Option<Arc<dyn Fn(String, Vec<u8>) + Send + Sync>>>>,
}

impl WebRtcPeerImpl {
    /// Creates a WebRTC peer with the given STUN server.
    pub async fn new(stun_server: &str) -> HaxResult<Self> {
        let api = APIBuilder::new().build();
        let peer_connection = api
            .new_peer_connection(RTCConfiguration {
                ice_servers: vec![RTCIceServer {
                    urls: vec![stun_server.to_string()],
                    ..Default::default()
                }],
                ..Default::default()
            })
            .await
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;

        let peer = Self {
            peer_connection: Arc::new(peer_connection),
            local_description: Arc::new(AsyncMutex::new(None)),
            data_channels: Arc::new(AsyncMutex::new(HashMap::new())),
            ice_candidates: Arc::new(Mutex::new(Vec::new())),
            on_data_channel: Arc::new(Mutex::new(None)),
            on_ice_candidate: Arc::new(Mutex::new(None)),
            on_state_change: Arc::new(Mutex::new(None)),
            on_message: Arc::new(Mutex::new(None)),
        };
        peer.register_callbacks();
        Ok(peer)
    }

    fn register_callbacks(&self) {
        let on_ice_candidate = Arc::clone(&self.on_ice_candidate);
        let ice_candidates = Arc::clone(&self.ice_candidates);
        self.peer_connection
            .on_ice_candidate(Box::new(move |candidate| {
                let callback = Arc::clone(&on_ice_candidate);
                let ice_candidates = Arc::clone(&ice_candidates);
                Box::pin(async move {
                    let Some(candidate) = candidate else {
                        return;
                    };
                    let Ok(init) = candidate.to_json() else {
                        return;
                    };
                    let callback = callback.lock().unwrap().clone();
                    let candidate = IceCandidate {
                        candidate: init.candidate,
                        sdp_mid: Some("0".to_string()),
                        sdp_mline_index: None,
                        username_fragment: None,
                    };
                    ice_candidates.lock().unwrap().push(candidate.clone());
                    if let Some(callback) = callback {
                        callback(candidate);
                    }
                })
            }));

        let on_state_change = Arc::clone(&self.on_state_change);
        self.peer_connection
            .on_peer_connection_state_change(Box::new(move |state| {
                let callback = Arc::clone(&on_state_change);
                Box::pin(async move {
                    let callback = callback.lock().unwrap().clone();
                    if let Some(callback) = callback {
                        callback(map_peer_state(state));
                    }
                })
            }));

        let on_data_channel = Arc::clone(&self.on_data_channel);
        let on_message = Arc::clone(&self.on_message);
        let data_channels = Arc::clone(&self.data_channels);
        self.peer_connection
            .on_data_channel(Box::new(move |channel| {
                let callback = Arc::clone(&on_data_channel);
                let on_message = Arc::clone(&on_message);
                let data_channels = Arc::clone(&data_channels);
                Box::pin(async move {
                    let label = channel.label().to_string();
                    attach_message_handler(&channel, label.clone(), on_message);
                    data_channels
                        .lock()
                        .await
                        .insert(label.clone(), Arc::clone(&channel));
                    let callback = callback.lock().unwrap().clone();
                    if let Some(callback) = callback {
                        callback(label);
                    }
                })
            }));
    }

    fn configure_data_channel(&self, channel: &Arc<RTCDataChannel>) {
        channel.on_open(Box::new(|| Box::pin(async {})));
        attach_message_handler(
            channel,
            channel.label().to_string(),
            Arc::clone(&self.on_message),
        );
    }

    fn rtc_description(description: &SessionDescription) -> HaxResult<RtcSessionDescription> {
        match description.r#type {
            SdpType::Offer => RtcSessionDescription::offer(description.sdp.clone())
                .map_err(|_| HaxError::with_code(ErrorCode::SerializationError)),
            SdpType::Answer => RtcSessionDescription::answer(description.sdp.clone())
                .map_err(|_| HaxError::with_code(ErrorCode::SerializationError)),
            SdpType::PrAnswer => RtcSessionDescription::pranswer(description.sdp.clone())
                .map_err(|_| HaxError::with_code(ErrorCode::SerializationError)),
            SdpType::Rollback => Err(HaxError::with_code(ErrorCode::NotImplemented)),
        }
    }

    fn session_description(description: RtcSessionDescription) -> SessionDescription {
        let r#type = match description.sdp_type {
            RTCSdpType::Offer => SdpType::Offer,
            RTCSdpType::Answer => SdpType::Answer,
            RTCSdpType::Pranswer => SdpType::PrAnswer,
            RTCSdpType::Rollback => SdpType::Rollback,
            RTCSdpType::Unspecified => SdpType::Offer,
        };
        SessionDescription {
            r#type,
            sdp: description.sdp,
        }
    }
}

#[async_trait]
impl WebRtcPeer for WebRtcPeerImpl {
    async fn create_offer(&self) -> HaxResult<SessionDescription> {
        let offer = self
            .peer_connection
            .create_offer(None)
            .await
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        *self.local_description.lock().await = Some(offer.clone());
        Ok(Self::session_description(normalize_sdp(offer)?))
    }

    async fn create_answer(&self, offer: &SessionDescription) -> HaxResult<SessionDescription> {
        self.set_remote_description(offer).await?;
        let answer = self
            .peer_connection
            .create_answer(None)
            .await
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        *self.local_description.lock().await = Some(answer.clone());
        Ok(Self::session_description(normalize_sdp(answer)?))
    }

    async fn set_remote_description(&self, description: &SessionDescription) -> HaxResult<()> {
        self.peer_connection
            .set_remote_description(Self::rtc_description(description)?)
            .await
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))
    }

    async fn set_local_description(&self, _description: &SessionDescription) -> HaxResult<()> {
        let local_description = self
            .local_description
            .lock()
            .await
            .clone()
            .ok_or_else(|| HaxError::with_code(ErrorCode::InvalidState))?;
        self.peer_connection
            .set_local_description(local_description)
            .await
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))
    }

    async fn add_ice_candidate(&self, candidate: &IceCandidate) -> HaxResult<()> {
        self.peer_connection
            .add_ice_candidate(RTCIceCandidateInit {
                candidate: candidate.candidate.clone(),
                sdp_mid: candidate.sdp_mid.clone(),
                sdp_mline_index: candidate.sdp_mline_index,
                username_fragment: candidate.username_fragment.clone(),
            })
            .await
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))
    }

    async fn create_data_channel(&self, label: &str) -> HaxResult<()> {
        // Three data channels negotiated with fixed ids, created before createOffer:
        //   id 0 = ro  (reliable, ordered)
        //   id 1 = ru  (reliable, unordered)
        //   id 2 = uu  (unreliable, maxRetransmits=0, unordered)
        let (negotiated_id, init) = match label {
            "ro" => (
                Some(0),
                RTCDataChannelInit {
                    ordered: Some(true),
                    ..Default::default()
                },
            ),
            "ru" => (
                Some(1),
                RTCDataChannelInit {
                    ordered: Some(false),
                    ..Default::default()
                },
            ),
            "uu" => (
                Some(2),
                RTCDataChannelInit {
                    ordered: Some(false),
                    max_retransmits: Some(0),
                    ..Default::default()
                },
            ),
            other => {
                return Err(HaxError::new(
                    ErrorCode::InvalidState,
                    vec![format!("unknown data channel label: {other}")],
                ))
            }
        };
        let mut init = init;
        init.negotiated = negotiated_id;
        let channel = self
            .peer_connection
            .create_data_channel(label, Some(init))
            .await
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        self.configure_data_channel(&channel);
        self.data_channels
            .lock()
            .await
            .insert(label.to_string(), channel);
        Ok(())
    }

    async fn send_data(&self, data: &[u8]) -> HaxResult<()> {
        self.send_data_on_channel("ro", data).await
    }

    async fn send_data_on_channel(&self, channel_name: &str, data: &[u8]) -> HaxResult<()> {
        let channels = self.data_channels.lock().await;
        let channel = channels
            .get(channel_name)
            .ok_or_else(|| HaxError::with_code(ErrorCode::InvalidState))?;
        channel
            .send(&bytes::Bytes::copy_from_slice(data))
            .await
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        Ok(())
    }

    async fn close(&self) -> HaxResult<()> {
        self.peer_connection
            .close()
            .await
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))
    }

    fn on_data_channel(&self, callback: OnDataChannelCallback) {
        *self.on_data_channel.lock().unwrap() = Some(Arc::from(callback));
    }

    fn on_ice_candidate(&self, callback: OnIceCandidateCallback) {
        *self.on_ice_candidate.lock().unwrap() = Some(Arc::from(callback));
    }

    fn on_state_change(&self, callback: OnStateChangeCallback) {
        *self.on_state_change.lock().unwrap() = Some(Arc::from(callback));
    }

    fn on_message(&self, callback: OnMessageCallback) {
        *self.on_message.lock().unwrap() = Some(Arc::from(callback));
    }

    fn state(&self) -> PeerConnectionState {
        map_peer_state(self.peer_connection.connection_state())
    }

    fn drain_ice_candidates(&self) -> Vec<IceCandidate> {
        std::mem::take(&mut *self.ice_candidates.lock().unwrap())
    }

    async fn wait_for_ice_gathering(&self, timeout: std::time::Duration) -> HaxResult<()> {
        tokio::time::timeout(timeout, async {
            loop {
                if self.peer_connection.ice_gathering_state()
                    == webrtc::ice_transport::ice_gathering_state::RTCIceGatheringState::Complete
                {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))
    }

    async fn wait_for_data_channel(
        &self,
        channel_name: &str,
        timeout: std::time::Duration,
    ) -> HaxResult<()> {
        let channel_name = channel_name.to_string();
        tokio::time::timeout(timeout, async {
            loop {
                let channels = self.data_channels.lock().await;
                if channels.get(&channel_name).is_some_and(|channel| {
                    channel.ready_state()
                        == webrtc::data_channel::data_channel_state::RTCDataChannelState::Open
                }) {
                    break;
                }
                drop(channels);
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))
    }
}

fn attach_message_handler(
    channel: &Arc<RTCDataChannel>,
    label: String,
    on_message: Arc<Mutex<Option<Arc<dyn Fn(String, Vec<u8>) + Send + Sync>>>>,
) {
    channel.on_message(Box::new(move |message| {
        let on_message = Arc::clone(&on_message);
        let label = label.clone();
        Box::pin(async move {
            let callback = on_message.lock().unwrap().clone();
            if let Some(callback) = callback {
                callback(label, message.data.to_vec());
            }
        })
    }));
}

fn map_peer_state(state: RtcState) -> PeerConnectionState {
    match state {
        RtcState::New => PeerConnectionState::New,
        RtcState::Connecting => PeerConnectionState::Connecting,
        RtcState::Connected => PeerConnectionState::Connected,
        RtcState::Disconnected => PeerConnectionState::Disconnected,
        RtcState::Failed => PeerConnectionState::Failed,
        RtcState::Closed => PeerConnectionState::Closed,
        RtcState::Unspecified => PeerConnectionState::New,
    }
}

fn normalize_sdp(description: RtcSessionDescription) -> HaxResult<RtcSessionDescription> {
    let session_id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() % 2_000_000_000)
        .unwrap_or(1);
    let mut fingerprint = None;
    let mut ice_ufrag = None;
    let mut ice_pwd = None;
    let mut media = None;
    let mut connection = None;
    for line in description.sdp.lines().map(str::trim_end) {
        if line.starts_with("a=fingerprint:") {
            fingerprint = Some(line.to_string());
        } else if line.starts_with("a=ice-ufrag:") {
            ice_ufrag = Some(line.to_string());
        } else if line.starts_with("a=ice-pwd:") {
            ice_pwd = Some(line.to_string());
        } else if line.starts_with("m=application ") {
            media = Some(line.to_string());
        } else if line.starts_with("c=IN ") {
            connection = Some(line.to_string());
        }
    }

    let mut lines = vec![
        "v=0".to_string(),
        format!("o=rtc {session_id} 0 IN IP4 127.0.0.1"),
        "s=-".to_string(),
        "t=0 0".to_string(),
        "a=group:BUNDLE 0".to_string(),
        "a=msid-semantic:WMS *".to_string(),
        "a=ice-options:ice2,trickle".to_string(),
    ];
    if let Some(fingerprint) = fingerprint {
        lines.push(fingerprint);
    }
    if let Some(media) = media {
        lines.push(media);
    }
    if let Some(connection) = connection {
        lines.push(connection);
    }
    lines.extend([
        "a=mid:0".to_string(),
        "a=sendrecv".to_string(),
        "a=sctp-port:5000".to_string(),
        "a=max-message-size:262144".to_string(),
        "a=setup:actpass".to_string(),
    ]);
    if let Some(ice_ufrag) = ice_ufrag {
        lines.push(ice_ufrag);
    }
    if let Some(ice_pwd) = ice_pwd {
        lines.push(ice_pwd);
    }

    let sdp = format!("{}\r\n", lines.join("\r\n"));
    if matches!(
        description.sdp_type,
        RTCSdpType::Rollback | RTCSdpType::Unspecified
    ) {
        return Err(HaxError::with_code(ErrorCode::NotImplemented));
    }
    match description.sdp_type {
        RTCSdpType::Offer => RtcSessionDescription::offer(sdp),
        RTCSdpType::Answer => RtcSessionDescription::answer(sdp),
        RTCSdpType::Pranswer => RtcSessionDescription::pranswer(sdp),
        RTCSdpType::Rollback | RTCSdpType::Unspecified => unreachable!(),
    }
    .map_err(|_| HaxError::with_code(ErrorCode::SerializationError))
}

// =============================================================================
// Signaling over HaxWebSocket
// =============================================================================

/// Send a signaling message over the WebSocket as a binary frame
/// `[uint8 type][deflate-raw(payload)]` (protocol format).
pub async fn send_signaling(
    ws: &crate::HaxWebSocket,
    msg_type: u8,
    payload: &[u8],
) -> HaxResult<()> {
    ws.send_raw(msg_type, payload.to_vec()).await
}

/// Decode a signaling message from a binary WebSocket frame payload.
/// The message type is determined by the frame's raw_op, not the payload.
pub fn decode_signaling(_payload: &[u8]) -> HaxResult<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_client_offer_encode() {
        let offer = SessionDescription::offer("v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\n".to_string());
        let encoded =
            crate::signaling::encode_client_offer_frame(false, &offer, &[], 9, None).unwrap();
        // Opcode 1
        assert_eq!(encoded[0], crate::signaling::OP_SDP);
        // Compressed payload (verified in the signaling.rs tests)
        assert!(encoded.len() > 1);
    }

    #[test]
    fn test_room_answer_encode() {
        let answer_sdp = "v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\n".to_string();
        let answer = SessionDescription::answer(answer_sdp.clone());
        let encoded = crate::signaling::encode_room_answer_frame(42, &answer, &[]).unwrap();
        // Opcode 1
        assert_eq!(encoded[0], crate::signaling::OP_SDP);
        // PeerId (u32 BE)
        assert_eq!(
            u32::from_be_bytes([encoded[1], encoded[2], encoded[3], encoded[4]]),
            42
        );
    }

    #[test]
    fn test_ice_candidate() {
        let cand = IceCandidate {
            candidate: "candidate:1 1 udp 2122260223 127.0.0.1 12345 typ host".to_string(),
            sdp_mid: Some("0".to_string()),
            sdp_mline_index: Some(0),
            username_fragment: None,
        };
        let json = serde_json::to_string(&cand).unwrap();
        let decoded: IceCandidate = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.candidate, cand.candidate);
        assert_eq!(decoded.sdp_mid, Some("0".to_string()));
    }

    #[tokio::test]
    async fn test_stub_peer() {
        let peer = StubWebRtcPeer::default();
        assert_eq!(peer.state(), PeerConnectionState::New);
        let offer = peer.create_offer().await.unwrap();
        assert_eq!(offer.r#type, SdpType::Offer);
        assert_eq!(peer.state(), PeerConnectionState::Connecting);
        let answer = peer.create_answer(&offer).await.unwrap();
        assert_eq!(answer.r#type, SdpType::Answer);
        assert!(peer.send_data(&[]).await.is_err());
    }

    #[tokio::test]
    async fn test_real_peer_offer() {
        let peer = WebRtcPeerImpl::new("stun:stun.l.google.com:19302")
            .await
            .unwrap();
        peer.create_data_channel("ro").await.unwrap();
        let offer = peer.create_offer().await.unwrap();
        assert_eq!(offer.r#type, SdpType::Offer);
        assert!(offer.sdp.contains("m=application"));
        peer.set_local_description(&offer).await.unwrap();
        assert_eq!(peer.state(), PeerConnectionState::New);
        peer.close().await.unwrap();
    }
}

// =============================================================================
// Default WebRTC backend
// =============================================================================
//
// Currently only StubWebRtcPeer is available (no-op). To activate a
// real WebRTC backend (e.g. just-webrtc):
//   1. Add the chosen WebRTC crate to the haxball-network dependencies.
//   2. Implement the WebRtcPeer trait for that backend in a module
//      gated by #[cfg(feature = "rtc-backend")].
//   3. Export create_default_peer() which returns the real backend.
//   4. Room::create_peer() in haxball-room already calls create_default_peer().

/// Creates the default WebRTC peer (stub when rtc-backend is disabled).
pub async fn create_default_peer() -> HaxResult<Arc<dyn WebRtcPeer>> {
    Ok(Arc::new(
        WebRtcPeerImpl::new("stun:stun.l.google.com:19302").await?,
    ))
}
