//! Accès à la plateforme audio, derrière un trait (les tests utilisent une fausse capture).

use psb_audio::{AudioBackend, AudioError, MediaEvents, SourceId, SourceInfo};
use serde::Serialize;

pub trait Platform: Send + Sync + 'static {
    fn list_sources(&self) -> Result<Vec<SourceInfo>, AudioError>;
    /// Faux sous Windows < build 20348 : seules les sorties sont capturables.
    fn supports_app_capture(&self) -> bool;
    /// Nouvelle capture, une par démarrage du moteur.
    fn backend(&self) -> Result<Box<dyn AudioBackend>, AudioError>;
    /// Suivi des morceaux (sessions média), s'il est disponible.
    fn media(&self) -> Option<Box<dyn MediaEvents>>;
}

/// Plateforme Windows : capture WASAPI et sessions média système.
#[cfg(windows)]
pub struct WindowsPlatform;

#[cfg(windows)]
impl Platform for WindowsPlatform {
    fn list_sources(&self) -> Result<Vec<SourceInfo>, AudioError> {
        self.backend()?.list_sources()
    }
    fn supports_app_capture(&self) -> bool {
        psb_audio::supports_app_capture(psb_audio::windows_build())
    }
    fn backend(&self) -> Result<Box<dyn AudioBackend>, AudioError> {
        Ok(Box::new(psb_audio::WasapiBackend::new()?))
    }
    fn media(&self) -> Option<Box<dyn MediaEvents>> {
        psb_audio::SystemMediaEvents::new()
            .ok()
            .map(|m| Box::new(m) as Box<dyn MediaEvents>)
    }
}

/// Source telle que l'UI l'affiche ; `id` est la forme texte de [`SourceId`].
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SourceView {
    pub id: String,
    pub label: String,
    pub active: bool,
}

/// Sans capture par application, seules les sorties restent proposées.
pub fn visible_sources(sources: Vec<SourceInfo>, app_capture: bool) -> Vec<SourceView> {
    sources
        .into_iter()
        .filter(|s| app_capture || matches!(s.id, SourceId::System { .. }))
        .map(|s| SourceView {
            id: s.id.to_arg(),
            label: s.label,
            active: s.active,
        })
        .collect()
}

/// Source relancée au démarrage : la dernière choisie, si elle figure dans la liste (même
/// muette). La sortie par défaut est toujours disponible.
pub fn startup_source(
    last: Option<&SourceId>,
    sources: &[SourceInfo],
    app_capture: bool,
) -> Option<SourceId> {
    match last? {
        SourceId::System { device_id: None } => last.cloned(),
        SourceId::System { .. } => sources
            .iter()
            .find(|s| Some(&s.id) == last)
            .map(|s| s.id.clone()),
        SourceId::App { exe } if app_capture => sources
            .iter()
            .find(|s| matches!(&s.id, SourceId::App { exe: e } if e.eq_ignore_ascii_case(exe)))
            .map(|s| s.id.clone()),
        SourceId::App { .. } => None,
    }
}
