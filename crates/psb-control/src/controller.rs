//! Contrôleur de l'application : une source capturée à la fois, réglages, arrêt.
//!
//! Le rappel du moteur ne partage rien avec le contrôleur (ni verrou ni référence) : arrêter
//! un moteur, ce qui joint son thread d'analyse, ne peut donc pas interbloquer.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use psb_audio::{AudioError, CaptureStatus, MediaEvent, SourceId, SourceInfo};
use psb_core::{Settings, SettingsPatch};
use psb_engine::{EngineConfig, EngineError, EngineEvent, EngineHandle, EngineWarning};
use psb_server::ServerHandle;
use psb_server::protocol::CaptureState;
use serde::Serialize;

use crate::logo::{LogoStore, MAX_LOGO_BYTES, is_png};
use crate::persist::{LoadOutcome, Persisted, Saver};
use crate::platform::{Platform, SourceView, startup_source, visible_sources};

/// Information destinée à l'utilisateur ; le texte est formaté par l'app.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    Engine(EngineWarning),
    TrackChanged {
        title: String,
        artist: String,
    },
    CaptureFailed(String),
    /// Réglages invalides au démarrage : valeurs par défaut, ancien fichier mis de côté.
    SettingsRecovered,
    /// Fichier de réglages inaccessible : valeurs par défaut, rien n'est enregistré.
    SettingsUnreadable,
}

/// État de l'app pour l'UI.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub settings: Settings,
    /// Source courante, ou à défaut la dernière choisie (forme texte).
    pub source: Option<String>,
    pub source_label: Option<String>,
    pub capture: CaptureState,
    pub overlay_url: String,
    pub app_capture_supported: bool,
}

#[derive(thiserror::Error, Debug)]
pub enum ControlError {
    #[error(transparent)]
    Engine(#[from] EngineError),
    #[error(transparent)]
    Audio(#[from] AudioError),
    #[error("enregistrement des réglages : {0}")]
    Save(#[from] std::io::Error),
    #[error("image refusée : PNG de 2 Mo au plus attendu")]
    InvalidLogo,
    /// Le détail (qui peut contenir un chemin) n'est jamais affiché.
    #[error("enregistrement de l'image impossible")]
    Logo(#[source] std::io::Error),
}

type NoticeSink = Arc<dyn Fn(Notice) + Send + Sync>;

pub struct Controller {
    platform: Arc<dyn Platform>,
    server: Arc<ServerHandle>,
    logo: Arc<dyn LogoStore>,
    persisted: Persisted,
    saver: Saver,
    /// Faux si le fichier existant n'a pas pu être lu : il n'est alors jamais écrasé.
    persist: bool,
    on_notice: NoticeSink,
    engine: Option<EngineHandle>,
    source: Option<(SourceId, String)>,
    /// Incrémentée à chaque démarrage ou arrêt : les statuts d'un moteur périmé sont ignorés.
    generation: Arc<AtomicU64>,
    /// Dernière liste de sources obtenue de la plateforme (libellés).
    known_sources: Vec<SourceInfo>,
}

impl Controller {
    pub fn new(
        platform: Arc<dyn Platform>,
        server: Arc<ServerHandle>,
        logo: Arc<dyn LogoStore>,
        mut persisted: Persisted,
        outcome: LoadOutcome,
        saver: Saver,
        on_notice: NoticeSink,
    ) -> Self {
        // Fichier de J4 sans `logo_seq` : la suite des révisions part de la révision lue,
        // même si l'image a disparu (la révision est remise à 0 juste après).
        persisted.logo_seq = persisted.logo_seq.max(persisted.settings.visual.logo_rev);
        // Image supprimée du disque pendant que l'app était fermée.
        let logo_lost = persisted.settings.visual.logo_rev > 0 && !logo.exists();
        if logo_lost {
            persisted.settings = persisted.settings.with_logo_rev(0);
        }
        server.publish_settings(&persisted.settings);
        match outcome {
            LoadOutcome::Recovered => on_notice(Notice::SettingsRecovered),
            LoadOutcome::Unreadable => on_notice(Notice::SettingsUnreadable),
            LoadOutcome::Fresh | LoadOutcome::Loaded => {}
        }
        let controller = Controller {
            platform,
            server,
            logo,
            persisted,
            saver,
            persist: outcome != LoadOutcome::Unreadable,
            on_notice,
            engine: None,
            source: None,
            generation: Arc::new(AtomicU64::new(0)),
            known_sources: Vec::new(),
        };
        if logo_lost {
            controller.save();
        }
        controller
    }

    /// Serveur partagé, pour que l'appelant l'arrête après [`Controller::shutdown`].
    pub fn server(&self) -> Arc<ServerHandle> {
        self.server.clone()
    }

    pub fn snapshot(&self) -> Snapshot {
        let (source, source_label) = match &self.source {
            Some((id, label)) => (Some(id.to_arg()), Some(label.clone())),
            None => (
                self.persisted.last_source.as_ref().map(SourceId::to_arg),
                None,
            ),
        };
        Snapshot {
            settings: self.persisted.settings.clone(),
            source,
            source_label,
            capture: self.server.status().capture,
            overlay_url: self.server.overlay_url(),
            app_capture_supported: self.platform.supports_app_capture(),
        }
    }

    pub fn list_sources(&mut self) -> Result<Vec<SourceView>, ControlError> {
        self.known_sources = self.platform.list_sources()?;
        Ok(visible_sources(
            self.known_sources.clone(),
            self.platform.supports_app_capture(),
        ))
    }

    /// Relance la dernière source si elle est disponible ; sinon l'utilisateur choisit.
    pub fn auto_start(&mut self) -> Result<Option<SourceId>, ControlError> {
        self.known_sources = self.platform.list_sources()?;
        let Some(id) = startup_source(
            self.persisted.last_source.as_ref(),
            &self.known_sources,
            self.platform.supports_app_capture(),
        ) else {
            return Ok(None);
        };
        self.select_source(id.clone())?;
        Ok(Some(id))
    }

    pub fn select_source(&mut self, id: SourceId) -> Result<(), ControlError> {
        // Le moteur précédent est retiré même si son arrêt échoue : le changement continue.
        if let Err(e) = self.stop_engine() {
            (self.on_notice)(Notice::CaptureFailed(e.to_string()));
        }
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let label = self.label_for(&id);
        // Avant le démarrage : les statuts émis ensuite par la capture font foi.
        self.server
            .set_capture(CaptureState::Starting, Some(label.clone()));
        match self.start_engine(&id, &label, generation) {
            Ok(engine) => {
                self.engine = Some(engine);
                self.source = Some((id.clone(), label));
                self.persisted.last_source = Some(id);
                self.save();
                Ok(())
            }
            Err(e) => {
                self.server.set_capture(CaptureState::Stopped, None);
                (self.on_notice)(Notice::CaptureFailed(e.to_string()));
                Err(e)
            }
        }
    }

    pub fn stop_capture(&mut self) -> Result<(), ControlError> {
        let r = self.stop_engine();
        self.server.set_capture(CaptureState::Stopped, None);
        r
    }

    pub fn update_settings(&mut self, patch: &SettingsPatch) -> Settings {
        let next = self.persisted.settings.apply(patch);
        if next.analysis != self.persisted.settings.analysis
            && let Some(engine) = &self.engine
        {
            engine.set_settings(next.analysis);
        }
        self.set_settings(next)
    }

    /// Enregistre une nouvelle image (PNG déjà réduit par l'UI) et en change la révision.
    pub fn set_logo(&mut self, png: &[u8]) -> Result<Settings, ControlError> {
        if !is_png(png) || png.len() > MAX_LOGO_BYTES {
            return Err(ControlError::InvalidLogo);
        }
        self.logo.put(png).map_err(ControlError::Logo)?;
        // La révision ne redescend jamais (fichier de J4 sans `logo_seq` : suite de la révision lue).
        let last = self
            .persisted
            .logo_seq
            .max(self.persisted.settings.visual.logo_rev);
        let rev = match last.wrapping_add(1) {
            0 => 1,
            r => r,
        };
        self.persisted.logo_seq = rev;
        Ok(self.set_settings(self.persisted.settings.with_logo_rev(rev)))
    }

    pub fn clear_logo(&mut self) -> Result<Settings, ControlError> {
        self.logo.remove().map_err(ControlError::Logo)?;
        Ok(self.set_settings(self.persisted.settings.with_logo_rev(0)))
    }

    /// Lance (ou relance) le compte à rebours sur la durée réglée.
    pub fn start_countdown(&self) {
        let secs = u64::from(self.persisted.settings.visual.countdown_secs);
        self.server.start_countdown(secs * 1000);
    }

    pub fn reset_countdown(&self) {
        self.server.reset_countdown();
    }

    fn set_settings(&mut self, next: Settings) -> Settings {
        self.persisted.settings = next.clone();
        self.server.publish_settings(&next);
        self.save();
        next
    }

    fn save(&self) {
        if self.persist {
            self.saver.save(self.persisted.clone());
        }
    }

    /// Arrête la capture et écrit les réglages en attente ; le serveur reste à l'appelant.
    pub fn shutdown(mut self) -> Result<(), ControlError> {
        // Réglages d'abord : l'arrêt de la capture peut tarder, et l'app coupe le processus
        // si l'arrêt dure trop (garde-fou) ; rien ne doit alors être perdu.
        let saved = self.saver.finish();
        let engine = self.stop_engine();
        self.server.set_capture(CaptureState::Stopped, None);
        engine?;
        Ok(saved?)
    }

    fn stop_engine(&mut self) -> Result<(), ControlError> {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.source = None;
        match self.engine.take() {
            Some(engine) => Ok(engine.stop()?),
            None => Ok(()),
        }
    }

    /// Libellé d'une source : pris dans la dernière liste connue, sinon une nouvelle
    /// énumération (coûteuse : sessions audio et processus).
    fn label_for(&mut self, id: &SourceId) -> String {
        if let Some(s) = self.known_sources.iter().find(|s| &s.id == id) {
            return s.label.clone();
        }
        match self.platform.list_sources() {
            Ok(list) => {
                self.known_sources = list;
                self.known_sources
                    .iter()
                    .find(|s| &s.id == id)
                    .map_or_else(|| id.label_hint(), |s| s.label.clone())
            }
            Err(_) => id.label_hint(),
        }
    }

    fn start_engine(
        &self,
        id: &SourceId,
        label: &str,
        generation: u64,
    ) -> Result<EngineHandle, ControlError> {
        let media = match id {
            SourceId::App { .. } => self.platform.media(),
            SourceId::System { .. } => None,
        };
        let (server, current, notice, label) = (
            self.server.clone(),
            self.generation.clone(),
            self.on_notice.clone(),
            label.to_string(),
        );
        let on_event = Box::new(move |e: EngineEvent| {
            if current.load(Ordering::SeqCst) != generation {
                return;
            }
            match e {
                EngineEvent::Frame(f) => server.publish_frame(&f),
                EngineEvent::Capture(s) => {
                    let state = match s {
                        CaptureStatus::Running | CaptureStatus::Reattached => CaptureState::Running,
                        CaptureStatus::SourceLost => CaptureState::Lost,
                    };
                    server.set_capture(state, Some(label.clone()));
                }
                EngineEvent::Media(MediaEvent::TrackChanged { title, artist, .. }) => {
                    notice(Notice::TrackChanged { title, artist })
                }
                EngineEvent::Media(_) => {}
                EngineEvent::Warning(w) => notice(Notice::Engine(w)),
            }
        });
        Ok(psb_engine::start(
            self.platform.backend()?,
            media,
            EngineConfig {
                source: id.clone(),
                settings: self.persisted.settings.analysis,
                trace: None,
            },
            on_event,
        )?)
    }
}
