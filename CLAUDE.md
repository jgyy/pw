# palbot: repository rules

A bot that plays Palworld on macOS (Rust, `src/`) through a bridge inserted into the game (Rust, `bridge/`). See
README.md for how it works.

## Rust rules (every change must keep these green)

| Rule | How it is kept here |
|---|---|
| Language version | Stable toolchain pinned in `rust-toolchain.toml`; `edition = "2021"` in `Cargo.toml` |
| Style and lint | `cargo fmt --check` (house style in `rustfmt.toml`: 200 columns) and `cargo clippy --all-targets -- -D warnings` |
| Static typing | `#![deny(warnings)]`, `#![deny(missing_docs)]` and `#![deny(clippy::missing_docs_in_private_items)]` in `src/lib.rs` and `src/main.rs`; `#![deny(warnings)]` in `tests/main.rs` |
| Docstrings | `///` on every item, private ones too (fields: a lower-case fragment; the rest: a sentence), `//!` on modules; `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` must pass (and with `--document-private-items`) |
| Error handling | `Result<T, E>` and `?`; error types derive `thiserror::Error`; no `unwrap()`/`expect()` outside tests (`#![deny(clippy::unwrap_used, clippy::expect_used)]`, tests allowed by `clippy.toml`) |
| Resource management | RAII: files and sockets close on `Drop` |
| Data models | `serde` / `serde_json` with `#[derive(Serialize, Deserialize)]` for every model: what is written to disk (`memory.json`: `play::memory::Memory`, `graphics.json`: `host::graphics::Kept`) and what the bridge sends (the ping, the objects found, the widgets on screen). They read leniently: `#[serde(default)]` plus a `base::lenient` reader on each field, so a missing or mistyped field is its default. `serde_json::Value` is left only where JSON is open-ended: the values of the game's own properties, and the arguments and answers of its functions |
| Package manager | cargo, with `Cargo.toml` and `Cargo.lock` committed |
| CLI | `clap` derive API with subcommands and typed arguments (`src/cli.rs`: `run [--detach] [--windowed] [--world W] [--name N] [--steps N]`, `launch`, `stop`, `status`, `ui`, `ask REQUESTS`, `service <action>`) |
| Progress bars | `indicatif` for long command-line work (none at present) |
| Run | `cargo run --release -- <cmd>` |
| Tests | `#[cfg(test)]` unit tests beside the code, integration tests in `tests/`; run with `cargo test --release` |
| `.gitignore` | ignores `/target` |

## Project rules

- No source file over 1,000 lines and no directory over 10 files (`tests/test_size.rs` enforces both, for `bridge/` too).
- Internal modules are `pub(crate)`; only what `main.rs` and `tests/` use is public (and documented).
- Verify changes against the live game (see README "Running 24/7"), not only with tests.
- The bot plays as a player could: with the keys, and with the functions the game's own menus call. It never teleports
  the character, gives itself items or levels, or changes the world's rules (`bridge/src/ue/call.rs` refuses such
  functions), but for one thing: the whole game runs twice as fast (`base::FASTER`; the bridge takes 1 to 2), and what
  is timed by the game's clock is timed with that. (The worlds it makes are on the Casual difficulty.) What there is to
  earn, catch and find stays as it is. It only ever runs one copy of the game, enters no world but its own, and keeps
  acting instead of waiting.
- The game starts full screen with its volume at the most, and its graphics are kept such that it draws 30 to 60 frames
  a second on average (`src/host/graphics.rs`).
