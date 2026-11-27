//! Capture audio et sessions média de PreShowBeat.
//!
//! Les traits et la logique pure sont indépendants de l'OS ; l'implémentation
//! Windows vit sous `cfg(windows)`.

mod logic;
mod types;

pub use logic::*;
pub use types::*;
