//! Fichiers de l'overlay : embarqués dans le binaire (`overlay/dist`) ou en mémoire (tests).

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Mutex;

use rust_embed::RustEmbed;

pub struct Asset {
    pub bytes: Cow<'static, [u8]>,
    pub mime: &'static str,
}

/// Source des fichiers servis sous `/overlay/` (chemin relatif, ex. `assets/app.js`).
pub trait AssetSource: Send + Sync + 'static {
    fn get(&self, path: &str) -> Option<Asset>;
}

/// Image centrale choisie par l'utilisateur (PNG), servie sous `/user/logo`.
pub trait LogoSource: Send + Sync + 'static {
    fn get(&self) -> Option<Vec<u8>>;
}

/// Image en mémoire (tests).
pub struct MemoryLogo(pub Mutex<Option<Vec<u8>>>);

impl LogoSource for MemoryLogo {
    fn get(&self) -> Option<Vec<u8>> {
        self.0.lock().expect("verrou de l'image").clone()
    }
}

/// Overlay compilé par Vite, embarqué à la compilation (lu sur disque en debug).
#[derive(RustEmbed)]
// Chemin relatif à la crate (pas d'interpolation de variables sans feature dédiée).
#[folder = "../../overlay/dist"]
#[allow_missing = true]
struct Dist;

pub struct EmbeddedOverlay;

impl AssetSource for EmbeddedOverlay {
    fn get(&self, path: &str) -> Option<Asset> {
        Dist::get(path).map(|f| Asset {
            bytes: f.data,
            mime: mime_for(path),
        })
    }
}

/// Fichiers en mémoire (tests).
pub struct MemoryAssets(pub HashMap<String, Asset>);

impl AssetSource for MemoryAssets {
    fn get(&self, path: &str) -> Option<Asset> {
        self.0.get(path).map(|a| Asset {
            bytes: a.bytes.clone(),
            mime: a.mime,
        })
    }
}

pub(crate) fn mime_for(path: &str) -> &'static str {
    match path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "ico" => "image/x-icon",
        _ => "application/octet-stream",
    }
}
