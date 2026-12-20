# rust-haxball

A **pure Rust** port of haxball game protocol (an API for Haxball hosts, clients and protocol).
The project is organized as a Cargo workspace; the entry point for library users
is the **`haxball-api`** crate (Rust crate name: `haxball_api`).

## Workspace crates

| Crate | Contents |
|---|---|
| `haxball-core` | Fundamental types and enums (`OperationType`, `TeamId`, `HaxError`, `GeoLocation`, `AuthObj`, ...) |
| `haxball-language` | Language, callbacks and errors (`Language`, `HBError`, `Callback`) |
| `haxball-utils` | Utility functions (`key_state`, `number_to_color`, `ip_to_number`, `generate_auth`, ...) |
| `haxball-network` | Codec/frames, deflate-raw compression, WebSocket/WebRTC signaling, ECDSA identity, WebRTC peer |
| `haxball-room` | Room (`Room`), players, events, create/join parameters |
| `haxball-addons` | `Plugin`, `Renderer`, `Library`, `RoomConfig` |
| `haxball-api` | **Public library**: exposed modules and functions, `HaxballAPI` facade |

## Using the library

> **Not published yet**: the crate is **not available on crates.io**, so it can only be
> used by cloning this repository and referring to it with a path dependency.

```bash
git clone https://github.com/peppepol/rust-haxball.git
```

```toml
[dependencies]
# path to the cloned repository
haxball-api = { path = "path/to/rust-haxball/crates/haxball-api" }
```

### Joining a room

```rust
use haxball_api::{common_params, generate_identity, join_params, join_room, HaxResult};

#[tokio::main]
async fn main() -> HaxResult<()> {
    let identity = generate_identity()?;
    let room = join_room(
        join_params("ROOM_ID", Some(identity)),
        Some(common_params("rust-client", "it", None)),
        None, // default RoomConfig
    )
    .await?;
    println!("Connected to {} ({})", room.id, room.link());
    room.leave().await?;
    Ok(())
}
```

### Creating a room

```rust
use haxball_api::{common_params, create_params, create_room, HaxResult};

#[tokio::main]
async fn main() -> HaxResult<()> {
    let room = create_room(
        create_params("Rust-Host-Room", Some(std::env::var("HAXBALL_TOKEN").unwrap())),
        Some(common_params("rust-host", "it", None)),
        None,
    )
    .await?;
    println!("Room ID: {}", room.id);
    Ok(())
}
```

### Identity and challenge reply

```rust
use haxball_api::{build_auth_reply, generate_identity, identity_from_idkey};

let identity = generate_identity()?;
let idkey = identity.to_idkey(); // "idkey.<x>.<y>.<d>"
let same = identity_from_idkey(&idkey)?;
let reply = build_auth_reply(Some(&same), &[1, 2, 3, 4], "rust-client", "it", None)?;
assert_eq!(reply[0], 0); // challenge/auth reply opcode on the ro channel
```

### Compression and utilities

```rust
use haxball_api::{deflate_raw, inflate_raw, key_state, number_to_color};

let compressed = deflate_raw(b"hello")?;
assert_eq!(inflate_raw(&compressed)?, b"hello");
assert_eq!(key_state(1, 0, true), 4 | 16); // right + kick
assert_eq!(number_to_color(0xFF0000), "rgba(255,0,0,0)");
```

### Object-oriented facade

```rust
use haxball_api::{ApiConfig, HaxballAPI};

let api = HaxballAPI::init(ApiConfig::default());
let state = api.utils().key_state(1, 0, true);
let room_api = api.room();
```

## Proxy support

Both the WebSocket connection and the backend HTTP requests can go through a proxy
(HTTP `CONNECT` or SOCKS5), configured with `ApiConfig::proxy` (or
`NetworkConfig::proxy` when using `HaxWebSocket` / `Room` directly):

```rust
use haxball_api::{network::ProxyConfig, ApiConfig, HaxballAPI};

let mut config = ApiConfig::default();
config.proxy = Some(ProxyConfig::from_url("http://user:pass@127.0.0.1:8080").unwrap());
let api = HaxballAPI::init(config);
```

`ProxyConfig::from_url` accepts `http://`, `https://`, `socks5://` and `socks5h://`
URLs with optional `user:password` credentials; the credentials are removed from the
stored URL and used for the proxy authentication.

See the `join_room_proxy` example for a complete usage.

## Documentation

- [`docs/API.md`](./docs/API.md) — complete list of exposed modules, functions and types
- [`docs/PROTOCOL.md`](./docs/PROTOCOL.md) — verified Haxball protocol (WebRTC signaling, auth, channels)
- [`docs/WORK_STATUS.md`](./docs/WORK_STATUS.md) — porting status and next steps
- **Complete rustdoc**: every public item of every crate is documented
  (`#![warn(missing_docs)]` with no warnings). To generate it:
  `cargo doc --workspace --no-deps --open`.

## Examples

```powershell
# Join a real room
$env:HAXBALL_ROOM_ID="ROOM_ID"; cargo run -p haxball-api --example join_room

# Join a real room through a proxy (HTTP CONNECT or SOCKS5)
$env:HAXBALL_ROOM_ID="ROOM_ID"; $env:HAXBALL_PROXY="http://127.0.0.1:8080"; cargo run -p haxball-api --example join_room_proxy

# Create / host (requires HAXBALL_TOKEN)
$env:HAXBALL_TOKEN="..."; cargo run -p haxball-api --example create_room
```

Optional variables for `join_room`: `HAXBALL_ROOM_TOKEN`, `HAXBALL_IDENTITY`
(`idkey.x.y.d`), `HAXBALL_PLAYER_NAME`, `HAXBALL_COUNTRY`, `HAXBALL_DEBUG_LOG`.

Required variables for `join_room_proxy`: `HAXBALL_ROOM_ID` and `HAXBALL_PROXY`
(e.g. `http://127.0.0.1:8080` or `socks5://127.0.0.1:1080`); the other variables are
the same as `join_room`.

> The `ROOM_TOKEN` (the `HAXBALL_TOKEN` / `HAXBALL_ROOM_TOKEN` used by the examples) is a
> headless token that can be obtained from https://www.haxball.com/headlesstoken.

## Tests

```powershell
cargo test --workspace
cargo build --workspace --all-targets
```

## Contributing

📮 Submit PRs to help solve issues or add features
🐛 Find and report issues
🌟 Leave a star to the repository

See [`CONTRIBUTING.md`](./CONTRIBUTING.md) for build/test commands, coding guidelines
and commit conventions.

## License

Released under the [MIT License](./LICENSE).

## Disclaimer

This project is an independent, unofficial port of haxball game protocol and is provided
for educational and development purposes only. The author of this project assumes
**no responsibility** for any improper, unauthorized or illegal use of the software,
including (but not limited to) use that violates Haxball's terms of service, applicable
laws or third-party rights. The software is provided "as is", without warranty of any
kind; use it at your own risk. Haxball and all related trademarks and assets belong to
their respective owners.
