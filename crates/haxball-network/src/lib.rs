//! WebSocket and WebRTC networking for the Haxball game protocol Rust port.

#![warn(missing_docs)]

mod identity;
mod protocol;
mod signaling;
mod webrtc;

pub use identity::{Identity, ID_KEY_PREFIX};
pub use protocol::{decode_json, encode_json, Frame, FrameReader, FrameWriter};

pub use signaling::{
    // Game protocol
    decode_auth_reply,
    decode_challenge,
    decode_chat,
    // Client offer/answer
    decode_client_answer_frame,
    decode_client_answer_payload,
    // Extra
    decode_client_extra,
    // ICE
    decode_client_ice_frame,
    decode_client_ping,
    // Ready/Error
    decode_error_frame,
    decode_game_state,
    decode_kick,
    decode_ping_reply,
    decode_room_ice_frame,
    // Room ID / Token
    decode_room_id_frame,
    // Room offer/answer
    decode_room_offer_frame,
    // Hello / SetCf
    decode_set_cf_frame,
    decode_token_frame,
    // Compression
    deflate_raw,
    encode_auth_reply_frame,
    encode_client_extra,
    encode_client_ice_frame,
    encode_client_info,
    encode_client_offer_body,
    encode_client_offer_frame,
    encode_error_frame,
    encode_hello_frame,
    // Ping WS
    encode_ping_frame,
    encode_ready_frame,
    encode_room_answer_frame,
    encode_room_ice_frame,
    encode_room_id_frame,
    encode_set_cf_frame,
    encode_token_frame,
    inflate_raw,
    AuthReply,
    ChatMessage,
    KickInfo,
    RoomOfferReceived,
    // Mode
    SignalingMode,
    // Game protocol opcodes
    CLIENT_OP_INPUT,
    CLIENT_OP_PING,
    GAME_OP_CHALLENGE,
    GAME_OP_CHAT,
    GAME_OP_FRAME_SYNC,
    GAME_OP_KICK,
    GAME_OP_PING_REPLY,
    GAME_OP_PLAYER_INPUT,
    GAME_OP_STATE,
    // Opcode signaling
    OP_ERROR,
    OP_HELLO,
    OP_ICE,
    OP_PING,
    OP_ROOM_ID,
    OP_ROOM_TOKEN,
    OP_SDP,
    OP_SET_CF,
    PING_INTERVAL_MS,
    // Constants
    PROTOCOL_VERSION,
    RECONNECT_DELAY_MS,
    RECONNECT_JITTER_MS,
    WS_CLOSE_BANNED,
    WS_CLOSE_RECAPTCHA_REQUIRED,
    WS_CLOSE_ROOM_CLOSED,
    WS_CLOSE_ROOM_FULL,
    WS_CLOSE_VERSION_MISMATCH,
    WS_CLOSE_WRONG_PASSWORD,
};
pub use webrtc::{
    create_default_peer, decode_signaling, send_signaling, IceCandidate, OnDataChannelCallback,
    OnIceCandidateCallback, OnMessageCallback, OnStateChangeCallback, PeerConnectionState, SdpType,
    SessionDescription, SignalingMessage, StubWebRtcPeer, WebRtcPeer, WebRtcPeerImpl,
};

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use futures::{SinkExt, StreamExt};
use haxball_core::{ConnectionState, ErrorCode, HaxError, HaxResult, OperationType};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, Mutex};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::header;
use tokio_tungstenite::tungstenite::protocol::Message;
use tokio_tungstenite::{client_async, client_async_tls, MaybeTlsStream};
use url::Url;

// =============================================================================
// Network configuration
// =============================================================================

/// Network configuration for WebSocket and WebRTC peers.
#[derive(Debug, Clone)]
pub struct NetworkConfig {
    /// Hostname of the HTTP backend (e.g. `www.haxball.com`).
    pub hostname: String,
    /// Host-side WebSocket hostname (`p2p.haxball.com`).
    pub hostname_ws_host: String,
    /// Client-side WebSocket hostname (`p2p2.haxball.com`).
    pub hostname_ws_client: String,
    /// Whether to use secure connections (`wss`/`https`).
    pub secure: bool,
    /// Whether the `Origin` header can be set freely.
    pub websocket_change_origin_allowed: bool,
    /// Optional explicit WebSocket URL (proxy).
    pub websocket_url: Option<String>,
    /// Optional explicit HTTP URL (proxy).
    pub http_url: Option<String>,
    /// STUN server for WebRTC.
    pub stun_server: String,
    /// Optional proxy User-Agent.
    pub proxy_agent: Option<String>,
    /// Optional proxy used for the WebSocket and HTTP connections.
    ///
    /// When set, [`HaxWebSocket::connect`] establishes the WebSocket connection
    /// through the proxy (HTTP `CONNECT` or SOCKS5) and
    /// [`HaxWebSocket::request_host_connection`] sends the backend request through
    /// the same proxy.
    pub proxy: Option<ProxyConfig>,
    /// Optional identity token.
    pub identity_token: Option<String>,
    /// Protocol version (default `9`).
    pub version: u8,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        NetworkConfig {
            hostname: "www.haxball.com".to_string(),
            hostname_ws_host: "p2p.haxball.com".to_string(),
            hostname_ws_client: "p2p.haxball.com".to_string(),
            secure: true,
            websocket_change_origin_allowed: true,
            websocket_url: None,
            http_url: None,
            stun_server: "stun:stun.l.google.com:19302".to_string(),
            proxy_agent: None,
            proxy: None,
            identity_token: None,
            version: 9,
        }
    }
}

// =============================================================================
// Proxy support
// =============================================================================

/// Proxy used for the WebSocket and HTTP connections.
///
/// Configure it through [`NetworkConfig::proxy`]: when set, both the WebSocket
/// handshake ([`HaxWebSocket::connect`]) and the backend HTTP calls
/// ([`HaxWebSocket::request_host_connection`]) go through the proxy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyConfig {
    /// HTTP proxy reached with the `CONNECT` method.
    ///
    /// The URL must contain scheme, host and port (e.g. `http://127.0.0.1:8080`).
    Http {
        /// Proxy URL (e.g. `http://127.0.0.1:8080`).
        url: String,
        /// Optional username for basic authentication.
        username: Option<String>,
        /// Optional password for basic authentication.
        password: Option<String>,
    },
    /// SOCKS5 proxy (e.g. `socks5://127.0.0.1:1080`).
    Socks5 {
        /// Proxy URL (e.g. `socks5://127.0.0.1:1080`).
        url: String,
        /// Optional username.
        username: Option<String>,
        /// Optional password.
        password: Option<String>,
    },
}

impl ProxyConfig {
    /// Builds a [`ProxyConfig`] from a URL such as `http://127.0.0.1:8080` or
    /// `socks5://user:pass@127.0.0.1:1080`.
    ///
    /// The scheme selects the proxy type (`http`/`https` -> [`ProxyConfig::Http`],
    /// `socks5`/`socks5h` -> [`ProxyConfig::Socks5`]); the optional `user:password`
    /// part of the URL is used for authentication and is removed from the stored URL.
    pub fn from_url(url: &str) -> HaxResult<Self> {
        let parsed = Url::parse(url).map_err(|_| {
            HaxError::new(
                ErrorCode::InvalidState,
                vec![format!("invalid proxy URL: {url}")],
            )
        })?;
        let scheme = parsed.scheme().to_ascii_lowercase();
        let host = parsed
            .host_str()
            .ok_or_else(|| HaxError::with_code(ErrorCode::InvalidState))?;
        let port = parsed
            .port_or_known_default()
            .ok_or_else(|| HaxError::with_code(ErrorCode::InvalidState))?;
        let username = if parsed.username().is_empty() {
            None
        } else {
            Some(parsed.username().to_string())
        };
        let password = parsed.password().map(str::to_string);
        let clean_url = format!("{scheme}://{host}:{port}");

        match scheme.as_str() {
            "http" | "https" => Ok(ProxyConfig::Http {
                url: clean_url,
                username,
                password,
            }),
            "socks5" | "socks5h" => Ok(ProxyConfig::Socks5 {
                url: clean_url,
                username,
                password,
            }),
            other => Err(HaxError::new(
                ErrorCode::InvalidState,
                vec![format!("unsupported proxy scheme: {other}")],
            )),
        }
    }

    /// Returns the proxy URL and the optional username/password.
    pub fn parts(&self) -> (&str, Option<&str>, Option<&str>) {
        match self {
            ProxyConfig::Http {
                url,
                username,
                password,
            } => (url, username.as_deref(), password.as_deref()),
            ProxyConfig::Socks5 {
                url,
                username,
                password,
            } => (url, username.as_deref(), password.as_deref()),
        }
    }
}

/// Stream connected through a proxy: a plain TCP connection (direct or established
/// with the HTTP `CONNECT` method) or a SOCKS5 connection.
enum TunnelStream {
    /// Plain TCP connection.
    Plain(TcpStream),
    /// Connection established through a SOCKS5 proxy.
    Socks5(tokio_socks::tcp::Socks5Stream<TcpStream>),
}

impl AsyncRead for TunnelStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            TunnelStream::Plain(stream) => Pin::new(stream).poll_read(cx, buf),
            TunnelStream::Socks5(stream) => Pin::new(stream).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for TunnelStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            TunnelStream::Plain(stream) => Pin::new(stream).poll_write(cx, buf),
            TunnelStream::Socks5(stream) => Pin::new(stream).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            TunnelStream::Plain(stream) => Pin::new(stream).poll_flush(cx),
            TunnelStream::Socks5(stream) => Pin::new(stream).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            TunnelStream::Plain(stream) => Pin::new(stream).poll_shutdown(cx),
            TunnelStream::Socks5(stream) => Pin::new(stream).poll_shutdown(cx),
        }
    }
}

/// Connects to `host:port` through the given proxy.
async fn connect_via_proxy(proxy: &ProxyConfig, host: &str, port: u16) -> HaxResult<TunnelStream> {
    let (url, username, password) = proxy.parts();
    let proxy_url =
        Url::parse(url).map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;
    let proxy_host = proxy_url
        .host_str()
        .ok_or_else(|| HaxError::with_code(ErrorCode::ConnectionFailed))?;
    let proxy_port = proxy_url
        .port_or_known_default()
        .ok_or_else(|| HaxError::with_code(ErrorCode::ConnectionFailed))?;

    match proxy {
        ProxyConfig::Http { .. } => {
            let mut stream =
                TcpStream::connect((proxy_host, proxy_port))
                    .await
                    .map_err(|error| {
                        HaxError::new(
                            ErrorCode::ConnectionFailed,
                            vec![format!("proxy connection failed: {error}")],
                        )
                    })?;

            let mut request = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n");
            if let (Some(user), Some(pass)) = (username, password) {
                let credentials = BASE64_STANDARD.encode(format!("{user}:{pass}"));
                request.push_str(&format!("Proxy-Authorization: Basic {credentials}\r\n"));
            }
            request.push_str("\r\n");

            stream
                .write_all(request.as_bytes())
                .await
                .map_err(|error| {
                    HaxError::new(
                        ErrorCode::ConnectionFailed,
                        vec![format!("proxy CONNECT request failed: {error}")],
                    )
                })?;
            stream.flush().await.map_err(|error| {
                HaxError::new(
                    ErrorCode::ConnectionFailed,
                    vec![format!("proxy CONNECT flush failed: {error}")],
                )
            })?;

            let mut reader = BufReader::new(stream);
            let mut status = None;
            loop {
                let mut line = String::new();
                let read = reader.read_line(&mut line).await.map_err(|error| {
                    HaxError::new(
                        ErrorCode::ConnectionFailed,
                        vec![format!("proxy CONNECT response failed: {error}")],
                    )
                })?;
                if read == 0 {
                    return Err(HaxError::new(
                        ErrorCode::ConnectionFailed,
                        vec!["proxy closed the connection during CONNECT".to_string()],
                    ));
                }
                if line == "\r\n" || line == "\n" {
                    break;
                }
                if status.is_none() {
                    status = line
                        .split_whitespace()
                        .nth(1)
                        .and_then(|code| code.parse::<u16>().ok());
                }
            }

            match status {
                Some(200) => Ok(TunnelStream::Plain(reader.into_inner())),
                Some(code) => Err(HaxError::new(
                    ErrorCode::ConnectionFailed,
                    vec![format!("proxy CONNECT refused with status {code}")],
                )),
                None => Err(HaxError::with_code(ErrorCode::ConnectionFailed)),
            }
        }
        ProxyConfig::Socks5 { .. } => {
            let stream = match (username, password) {
                (Some(user), Some(pass)) => {
                    tokio_socks::tcp::Socks5Stream::connect_with_password(
                        (proxy_host, proxy_port),
                        (host, port),
                        user,
                        pass,
                    )
                    .await
                }
                _ => {
                    tokio_socks::tcp::Socks5Stream::connect((proxy_host, proxy_port), (host, port))
                        .await
                }
            };
            stream.map(TunnelStream::Socks5).map_err(|error| {
                HaxError::new(
                    ErrorCode::ConnectionFailed,
                    vec![format!("SOCKS5 connection failed: {error}")],
                )
            })
        }
    }
}

// =============================================================================
// Internal shared state
// =============================================================================

struct Inner {
    state: Mutex<ConnectionState>,
    tx: Mutex<Option<mpsc::UnboundedSender<Message>>>,
    tx_frame: Mutex<Option<mpsc::UnboundedSender<Frame>>>,
}

/// WebSocket client with Haxball binary framing (`[opcode][payload]`).
pub struct HaxWebSocket {
    config: NetworkConfig,
    inner: Arc<Inner>,
    /// Receiver for incoming Haxball frames, handed out once on connect().
    rx_frame: Mutex<Option<mpsc::UnboundedReceiver<Frame>>>,
}

impl HaxWebSocket {
    /// Creates a new WebSocket client (not yet connected).
    pub fn new(config: NetworkConfig) -> Self {
        let (tx_frame, rx_frame) = mpsc::unbounded_channel::<Frame>();
        HaxWebSocket {
            config,
            inner: Arc::new(Inner {
                state: Mutex::new(ConnectionState::Disconnected),
                tx: Mutex::new(None),
                tx_frame: Mutex::new(Some(tx_frame)),
            }),
            rx_frame: Mutex::new(Some(rx_frame)),
        }
    }

    /// Connects to the given WebSocket URL and returns the receiver for incoming frames.
    pub async fn connect(&self, url: &str) -> HaxResult<mpsc::UnboundedReceiver<Frame>> {
        *self.inner.state.lock().await = ConnectionState::Connecting;

        let parsed_url =
            Url::parse(url).map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        let secure = matches!(parsed_url.scheme(), "wss" | "https");
        let host = parsed_url
            .host_str()
            .ok_or_else(|| HaxError::with_code(ErrorCode::ConnectionFailed))?
            .to_string();
        let port = parsed_url
            .port_or_known_default()
            .ok_or_else(|| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        let mut request = parsed_url
            .into_client_request()
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        request.headers_mut().insert(
            header::USER_AGENT,
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/133.0.0.0"
                .parse()
                .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?,
        );
        request.headers_mut().insert(
            header::CACHE_CONTROL,
            "no-cache"
                .parse()
                .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?,
        );
        request.headers_mut().insert(
            header::PRAGMA,
            "no-cache"
                .parse()
                .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?,
        );
        if self.config.websocket_change_origin_allowed {
            request.headers_mut().insert(
                header::ORIGIN,
                "https://html5.haxball.com"
                    .parse()
                    .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?,
            );
        }

        // Establish the TCP connection (directly or through the configured proxy)
        // and perform the WebSocket handshake, adding TLS for `wss`/`https`.
        let tunnel = match self.config.proxy.as_ref() {
            Some(proxy) => connect_via_proxy(proxy, &host, port).await?,
            None => TunnelStream::Plain(TcpStream::connect((&host[..], port)).await.map_err(
                |error| {
                    HaxError::new(
                        ErrorCode::ConnectionFailed,
                        vec![format!("TCP connection failed: {error}")],
                    )
                },
            )?),
        };

        let (ws_stream, _) = if secure {
            client_async_tls(request, tunnel).await
        } else {
            client_async(request, MaybeTlsStream::Plain(tunnel)).await
        }
        .map_err(|error| {
            HaxError::new(
                ErrorCode::ConnectionFailed,
                vec![format!("WebSocket handshake failed: {error}")],
            )
        })?;

        let (mut write, mut read) = ws_stream.split();
        let (tx, mut rx_ws) = mpsc::unbounded_channel::<Message>();

        *self.inner.tx.lock().await = Some(tx);

        // Take the rx_frame out so we can return it to the caller.
        let rx_frame = self
            .rx_frame
            .lock()
            .await
            .take()
            .ok_or_else(|| HaxError::with_code(ErrorCode::ConnectionFailed))?;

        // Get a clone of the tx_frame to push received frames into the channel.
        let tx_frame = self
            .inner
            .tx_frame
            .lock()
            .await
            .as_ref()
            .cloned()
            .ok_or_else(|| HaxError::with_code(ErrorCode::ConnectionFailed))?;

        // Writer task: sends binary WebSocket messages in the same task that owns the sink.
        tokio::spawn(async move {
            while let Some(message) = rx_ws.recv().await {
                if write.send(message).await.is_err() {
                    break;
                }
            }
        });

        // Reader task: decodes incoming Haxball frames and pushes them to the rx channel.
        let inner_r = Arc::clone(&self.inner);
        tokio::spawn(async move {
            while let Some(Ok(msg)) = read.next().await {
                match msg {
                    Message::Binary(bytes) => {
                        if let Ok(frame) = Frame::decode(&bytes) {
                            let _ = tx_frame.send(frame);
                        }
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
            *inner_r.state.lock().await = ConnectionState::Disconnected;
        });

        *self.inner.state.lock().await = ConnectionState::Connected;
        Ok(rx_frame)
    }

    /// Send an operation over the WebSocket as a binary Haxball frame.
    pub async fn send_op(&self, op: OperationType, payload: Vec<u8>) -> HaxResult<()> {
        let tx = self.inner.tx.lock().await;
        let tx = tx
            .as_ref()
            .ok_or_else(|| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        let frame = Frame::new(op, payload);
        let bytes = frame.encode();
        tx.send(Message::Binary(bytes))
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        Ok(())
    }

    /// Sends a payload as a binary frame with a raw opcode (without compression flag).
    pub async fn send_raw(&self, raw_op: u8, payload: Vec<u8>) -> HaxResult<()> {
        let tx = self.inner.tx.lock().await;
        let tx = tx
            .as_ref()
            .ok_or_else(|| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        let bytes = Frame::from_raw_op(raw_op, payload).encode();
        tx.send(Message::Binary(bytes))
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        Ok(())
    }

    /// Send a JSON control message (e.g. EventFactory messages) as a frame.
    pub async fn send_json(&self, op: OperationType, value: &serde_json::Value) -> HaxResult<()> {
        let tx = self.inner.tx.lock().await;
        let tx = tx
            .as_ref()
            .ok_or_else(|| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        let bytes = encode_json(op, value)?;
        tx.send(Message::Binary(bytes))
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        Ok(())
    }

    /// Sends a WebRTC signaling frame as a binary WebSocket message.
    /// The payload is sent directly (without a prefixed raw_op byte),
    /// as expected by the haxball.js server for WebRTC signaling.
    /// msg_type becomes the first byte of the payload (1=offer, 4=candidate, 0=end, 8=heartbeat).
    pub async fn send_signaling_frame(&self, msg_type: u8, payload: &[u8]) -> HaxResult<()> {
        let tx = self.inner.tx.lock().await;
        let tx = tx
            .as_ref()
            .ok_or_else(|| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        let mut bytes = Vec::with_capacity(1 + payload.len());
        bytes.push(msg_type);
        bytes.extend_from_slice(payload);
        tx.send(Message::Binary(bytes))
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        Ok(())
    }

    /// Sends raw bytes directly as a binary WebSocket message.
    /// Used for already complete signaling frames (opcode included).
    pub async fn send_bytes(&self, bytes: Vec<u8>) -> HaxResult<()> {
        let tx = self.inner.tx.lock().await;
        let tx = tx
            .as_ref()
            .ok_or_else(|| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        tx.send(Message::Binary(bytes))
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        Ok(())
    }

    /// Returns the current state of the WebSocket connection.
    pub async fn state(&self) -> ConnectionState {
        *self.inner.state.lock().await
    }

    /// Closes the WebSocket connection and sets the state to `Disconnected`.
    pub async fn disconnect(&self) -> HaxResult<()> {
        if let Some(tx) = self.inner.tx.lock().await.as_ref() {
            let _ = tx.send(Message::Close(None));
        }
        *self.inner.state.lock().await = ConnectionState::Disconnected;
        Ok(())
    }

    /// Returns the client's network configuration.
    pub fn config(&self) -> &NetworkConfig {
        &self.config
    }
}

/// Information returned by the backend for a room host connection.
#[derive(Debug, Clone)]
pub struct HostConnectionInfo {
    /// URL of the host WebSocket endpoint.
    pub url: String,
    /// Token granted by the server for the host connection.
    pub token: String,
}

#[derive(Debug, serde::Deserialize)]
struct HostResponse {
    action: String,
    url: Option<String>,
    token: Option<String>,
    sitekey: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
struct HostResponseEnvelope {
    data: HostResponse,
    error: Option<serde_json::Value>,
}

impl HaxWebSocket {
    /// Obtain a host WebSocket endpoint and the server-issued room token.
    pub async fn request_host_connection(
        &self,
        token: &str,
        recaptcha_token: Option<&str>,
    ) -> HaxResult<HostConnectionInfo> {
        let default_base;
        let base = if let Some(http_url) = self.config.http_url.as_deref() {
            http_url.trim_end_matches('/')
        } else {
            default_base = format!(
                "{}://{}/rs/",
                if self.config.secure { "https" } else { "http" },
                self.config.hostname
            );
            default_base.trim_end_matches('/')
        };
        let endpoint = format!("{}/api/host", base.trim_end_matches('/'));
        let response = self
            .build_http_client()?
            .post(endpoint)
            .header(reqwest::header::ACCEPT, "*/*")
            .header(
                reqwest::header::USER_AGENT,
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/133.0.0.0",
            )
            .form(&[
                ("token", token),
                ("rcr", recaptcha_token.unwrap_or_default()),
            ])
            .send()
            .await
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?
            .error_for_status()
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?
            .json::<HostResponseEnvelope>()
            .await
            .map_err(|_| HaxError::with_code(ErrorCode::SerializationError))?;

        if response.error.is_some() {
            return Err(HaxError::with_code(ErrorCode::ConnectionFailed));
        }
        let response = response.data;
        match response.action.as_str() {
            "connect" => {
                let url = response
                    .url
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| HaxError::with_code(ErrorCode::ConnectionFailed))?;
                let token = response
                    .token
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| HaxError::with_code(ErrorCode::InvalidToken))?;
                Ok(HostConnectionInfo { url, token })
            }
            "recaptcha" => Err(HaxError::new(
                ErrorCode::RecaptchaRequired,
                response.sitekey.into_iter().collect(),
            )),
            _ => Err(HaxError::with_code(ErrorCode::ConnectionFailed)),
        }
    }

    /// Builds the HTTP client used for the backend calls, applying the configured
    /// proxy (HTTP or SOCKS5) when present.
    fn build_http_client(&self) -> HaxResult<reqwest::Client> {
        let mut builder = reqwest::Client::builder();
        if let Some(proxy) = self.config.proxy.as_ref() {
            let (url, username, password) = proxy.parts();
            let mut proxy_url = url.to_string();
            if let (Some(user), Some(pass)) = (username, password) {
                if let Ok(mut parsed) = Url::parse(&proxy_url) {
                    let _ = parsed.set_username(user);
                    let _ = parsed.set_password(Some(pass));
                    proxy_url = parsed.to_string();
                }
            }
            if let Ok(proxy) = reqwest::Proxy::all(&proxy_url) {
                builder = builder.proxy(proxy);
            }
        }
        builder
            .build()
            .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))
    }

    /// Builds the host WebSocket URL from the endpoint and token.
    pub fn host_websocket_url(&self, endpoint: &str, token: &str) -> HaxResult<String> {
        let mut url =
            Url::parse(endpoint).map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        if !url.path().trim_end_matches('/').ends_with("host") {
            let path = format!("{}/host", url.path().trim_end_matches('/'));
            url.set_path(&path);
        }
        url.query_pairs_mut().append_pair("token", token);
        Ok(url.to_string())
    }

    /// Get the client WebSocket URL for joining a room.
    pub fn client_websocket_url(&self, room_id: &str, token: Option<&str>) -> HaxResult<String> {
        let mut url = Url::parse(&format!(
            "{}://{}/client",
            if self.config.secure { "wss" } else { "ws" },
            self.config.hostname_ws_client
        ))
        .map_err(|_| HaxError::with_code(ErrorCode::ConnectionFailed))?;
        url.query_pairs_mut().append_pair("id", room_id);
        if let Some(token) = token {
            url.query_pairs_mut().append_pair("token", token);
        }
        Ok(url.to_string())
    }
}

// =============================================================================
// SDP / WebRTC signaling (placeholder)
// =============================================================================

/// SDP information with its ICE candidates.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SdpInfo {
    /// Session SDP text.
    pub sdp: String,
    /// ICE candidates as strings.
    pub ice_candidates: Vec<String>,
}

impl Default for SdpInfo {
    fn default() -> Self {
        SdpInfo {
            sdp: String::new(),
            ice_candidates: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;
    use tokio::net::TcpListener;

    #[test]
    fn test_default_config() {
        let cfg = NetworkConfig::default();
        assert_eq!(cfg.hostname, "www.haxball.com");
        assert_eq!(cfg.version, 9);
    }

    #[tokio::test]
    async fn test_binary_websocket_roundtrip() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut websocket = tokio_tungstenite::accept_async(stream).await.unwrap();
            let message = websocket.next().await.unwrap().unwrap();
            websocket.send(message).await.unwrap();
        });

        let websocket = HaxWebSocket::new(NetworkConfig::default());
        let mut receiver = websocket
            .connect(&format!("ws://{}/host", address))
            .await
            .unwrap();
        websocket
            .send_op(OperationType::SendChat, vec![1, 2, 3])
            .await
            .unwrap();

        let frame = receiver.recv().await.unwrap();
        assert_eq!(frame.raw_op, OperationType::SendChat.as_u8());
        assert_eq!(frame.payload, vec![1, 2, 3]);
        server.await.unwrap();
    }

    #[test]
    fn proxy_from_url_parses_schemes_and_credentials() {
        let http = ProxyConfig::from_url("http://user:pass@127.0.0.1:8080").unwrap();
        assert_eq!(
            http,
            ProxyConfig::Http {
                url: "http://127.0.0.1:8080".to_string(),
                username: Some("user".to_string()),
                password: Some("pass".to_string()),
            }
        );

        let socks = ProxyConfig::from_url("socks5://127.0.0.1:1080").unwrap();
        assert_eq!(
            socks,
            ProxyConfig::Socks5 {
                url: "socks5://127.0.0.1:1080".to_string(),
                username: None,
                password: None,
            }
        );

        assert!(ProxyConfig::from_url("ftp://127.0.0.1:21").is_err());
        assert!(ProxyConfig::from_url("not a url").is_err());
    }

    /// Spawns a minimal WebSocket echo server and returns its address.
    async fn spawn_ws_echo_server() -> (tokio::task::JoinHandle<()>, std::net::SocketAddr) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut websocket = tokio_tungstenite::accept_async(stream).await.unwrap();
            let message = websocket.next().await.unwrap().unwrap();
            websocket.send(message).await.unwrap();
        });
        (server, address)
    }

    #[tokio::test]
    async fn websocket_connects_through_http_connect_proxy() {
        let (ws_server, ws_address) = spawn_ws_echo_server().await;

        // Minimal HTTP CONNECT proxy that tunnels to the WebSocket server.
        let proxy_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy_address = proxy_listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut client, _) = proxy_listener.accept().await.unwrap();
            let mut header = Vec::new();
            let mut byte = [0u8; 1];
            while !header.ends_with(b"\r\n\r\n") {
                let read = client.read(&mut byte).await.unwrap();
                assert!(read > 0, "proxy client closed the connection");
                header.push(byte[0]);
            }
            let request = String::from_utf8_lossy(&header).into_owned();
            assert!(request.starts_with("CONNECT "));
            let target = request
                .lines()
                .next()
                .unwrap()
                .split_whitespace()
                .nth(1)
                .unwrap()
                .to_string();
            let mut upstream = TcpStream::connect(target).await.unwrap();
            client
                .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                .await
                .unwrap();

            let (mut client_read, mut client_write) = tokio::io::split(client);
            let (mut upstream_read, mut upstream_write) = tokio::io::split(upstream);
            let _ = tokio::join!(
                tokio::io::copy(&mut client_read, &mut upstream_write),
                tokio::io::copy(&mut upstream_read, &mut client_write),
            );
        });

        let config = NetworkConfig {
            proxy: Some(ProxyConfig::Http {
                url: format!("http://{proxy_address}"),
                username: None,
                password: None,
            }),
            ..NetworkConfig::default()
        };
        let websocket = HaxWebSocket::new(config);
        let mut receiver = websocket
            .connect(&format!("ws://{ws_address}/host"))
            .await
            .unwrap();
        websocket
            .send_op(OperationType::SendChat, vec![1, 2, 3])
            .await
            .unwrap();

        let frame = receiver.recv().await.unwrap();
        assert_eq!(frame.raw_op, OperationType::SendChat.as_u8());
        assert_eq!(frame.payload, vec![1, 2, 3]);

        ws_server.await.unwrap();
    }

    #[tokio::test]
    async fn websocket_connects_through_socks5_proxy() {
        let (ws_server, ws_address) = spawn_ws_echo_server().await;

        // Minimal SOCKS5 proxy (no authentication).
        let socks_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let socks_address = socks_listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut client, _) = socks_listener.accept().await.unwrap();

            // Greeting: version + list of authentication methods.
            let mut greeting = [0u8; 2];
            client.read_exact(&mut greeting).await.unwrap();
            assert_eq!(greeting[0], 0x05);
            let mut methods = vec![0u8; greeting[1] as usize];
            client.read_exact(&mut methods).await.unwrap();
            client.write_all(&[0x05, 0x00]).await.unwrap();

            // Request: version, command, reserved, address type.
            let mut request = [0u8; 4];
            client.read_exact(&mut request).await.unwrap();
            assert_eq!(request[0], 0x05);
            assert_eq!(request[1], 0x01); // CONNECT
            let host = match request[3] {
                0x01 => {
                    let mut addr = [0u8; 4];
                    client.read_exact(&mut addr).await.unwrap();
                    format!("{}.{}.{}.{}", addr[0], addr[1], addr[2], addr[3])
                }
                0x03 => {
                    let mut len = [0u8; 1];
                    client.read_exact(&mut len).await.unwrap();
                    let mut domain = vec![0u8; len[0] as usize];
                    client.read_exact(&mut domain).await.unwrap();
                    String::from_utf8_lossy(&domain).into_owned()
                }
                other => panic!("unsupported SOCKS5 address type: {other}"),
            };
            let mut port = [0u8; 2];
            client.read_exact(&mut port).await.unwrap();
            let target = format!("{host}:{}", u16::from_be_bytes(port));

            let mut upstream = TcpStream::connect(target).await.unwrap();
            client
                .write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0])
                .await
                .unwrap();

            let (mut client_read, mut client_write) = tokio::io::split(client);
            let (mut upstream_read, mut upstream_write) = tokio::io::split(upstream);
            let _ = tokio::join!(
                tokio::io::copy(&mut client_read, &mut upstream_write),
                tokio::io::copy(&mut upstream_read, &mut client_write),
            );
        });

        let config = NetworkConfig {
            proxy: Some(ProxyConfig::Socks5 {
                url: format!("socks5://{socks_address}"),
                username: None,
                password: None,
            }),
            ..NetworkConfig::default()
        };
        let websocket = HaxWebSocket::new(config);
        let mut receiver = websocket
            .connect(&format!("ws://{ws_address}/host"))
            .await
            .unwrap();
        websocket
            .send_op(OperationType::SendChat, vec![4, 5, 6])
            .await
            .unwrap();

        let frame = receiver.recv().await.unwrap();
        assert_eq!(frame.raw_op, OperationType::SendChat.as_u8());
        assert_eq!(frame.payload, vec![4, 5, 6]);

        ws_server.await.unwrap();
    }

    #[test]
    fn test_host_websocket_url() {
        let websocket = HaxWebSocket::new(NetworkConfig::default());
        let url = websocket
            .host_websocket_url("wss://example.test/socket", "secret")
            .unwrap();
        assert_eq!(url, "wss://example.test/socket/host?token=secret");
    }
}
