# Contributing to rust-haxball

Thank you for your interest in contributing to **rust-haxball**, a pure Rust port of the
Haxball game protocol.

## Protocol reference

- `docs/PROTOCOL.md` documents the Haxball protocol as implemented in this workspace
  (WebSocket/WebRTC signaling, data channels, opcodes, authentication) and the outcome of
  the real tests.
- `docs/WORK_STATUS.md` tracks the current state and the missing parts.
- `docs/API.md` lists the public API of the `haxball-api` crate.

Before implementing a new module, consult `docs/PROTOCOL.md` and keep the implementation
aligned with the protocol.

## Requirements

- Rust stable toolchain (Cargo workspace at the repository root)
- Network access only if you want to run the live room examples

## Build and test

```powershell
cargo build --workspace --all-targets
cargo test --workspace
cargo check --workspace --all-targets
```

To verify documentation (the workspace uses `#![warn(missing_docs)]`):

```powershell
$env:RUSTFLAGS="-W missing_docs"; cargo check --workspace --all-targets
cargo doc --workspace --no-deps --open
```

Live room examples (optional, require network access):

```powershell
$env:HAXBALL_ROOM_ID="ROOM_ID"; cargo run -p haxball-api --example join_room
$env:HAXBALL_TOKEN="ROOM_TOKEN"; cargo run -p haxball-api --example create_room
```

The `ROOM_TOKEN` (a headless token used by the examples as `HAXBALL_TOKEN` /
`HAXBALL_ROOM_TOKEN`) can be obtained from https://www.haxball.com/headlesstoken.

## Coding guidelines

- Keep code consistent with the structure, naming, style and patterns of the
  surrounding crates.
- Rust code lives at the workspace root, organized as a Cargo workspace.
- Document every public item (`///` on items, `//!` on modules) in **English**.
- All documentation (`README.md`, `docs/`, `AGENTS.md`, this file) must be written in
  **English**.
- Keep the `missing_docs` lint clean; `cargo doc --workspace --no-deps` must build
  without rustdoc warnings.

## Commit conventions

Commit messages must be written in **English** and follow this format:

- `feat(type): <message>` — new feature
- `fix(type): <message>` — bug fix
- `docs(type): <message>` — documentation
- `release: <message>` — release commit

`type` can be one of: `core`, `protocol`, `network`.

Examples:

- `feat(network): align client signaling with the verified protocol format`
- `fix(protocol): decode the challenge frame payload correctly`
- `docs(core): translate documentation to English`
- `release: v0.1.0`

## License

By contributing to this project, you agree that your contributions will be licensed
under the [MIT License](./LICENSE).

## Pull requests

1. Open an issue or describe the motivation for the change.
2. Keep changes focused; do not mix unrelated refactors with fixes or documentation.
3. Make sure `cargo test --workspace` passes and documentation builds without warnings.
4. Update `docs/` and rustdoc comments when behavior or the public API changes.
