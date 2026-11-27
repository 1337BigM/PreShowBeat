//! Orchestration de l'application PreShowBeat, indépendante de Tauri et du DOM :
//! persistance des réglages, choix et changement de source, arrêt propre.

mod controller;
mod logo;
mod persist;
mod platform;
mod worker;

pub use controller::*;
pub use logo::*;
pub use persist::*;
pub use platform::*;
pub use worker::*;
