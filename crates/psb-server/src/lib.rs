//! Serveur local PreShowBeat : protocole, décimation, HTTP + WebSocket sur 127.0.0.1.

mod assets;
pub mod countdown;
pub mod decimate;
pub mod guard;
pub mod protocol;
mod server;

pub use assets::{Asset, AssetSource, EmbeddedOverlay, LogoSource, MemoryAssets, MemoryLogo};
pub use server::{ServerConfig, ServerError, ServerHandle, start};
