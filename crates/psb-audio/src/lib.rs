//! Capture audio et sessions média de PreShowBeat.
//!
//! Les traits et la logique pure sont indépendants de l'OS ; l'implémentation
//! Windows vit sous `cfg(windows)`.

mod logic;
mod types;
#[cfg(windows)]
mod windows;

pub use logic::*;
pub use types::*;
#[cfg(windows)]
pub use windows::{SystemMediaEvents, WasapiBackend, windows_build};
