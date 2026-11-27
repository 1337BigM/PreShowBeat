//! psb-dev : prototype bout en bout sans UI (J2).
//! Capture live → analyse → overlay OBS, avec enregistrement facultatif d'une trace.
//! Outil de développement (console), non distribué aux utilisateurs.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{ArgGroup, Parser, builder::NonEmptyStringValueParser};

#[derive(Parser)]
#[command(about = "Prototype PreShowBeat : capture live, overlay OBS, enregistrement de traces")]
#[command(group(ArgGroup::new("mode").required(true).args(["list", "source"])))]
struct Args {
    /// Liste les sources audio disponibles
    #[arg(long)]
    list: bool,
    /// Source à capter : nom d'exécutable (ex. Metrolist.exe), `system` ou `system:<id>`
    #[arg(long, value_parser = NonEmptyStringValueParser::new())]
    source: Option<String>,
    /// Port HTTP fixe (sinon 47800, puis les 9 suivants)
    #[arg(long)]
    port: Option<u16>,
    /// Enregistre une trace d'analyse (.psbtrace) dans ce fichier
    #[arg(long)]
    record_trace: Option<PathBuf>,
    #[arg(long)]
    sensitivity: Option<f32>,
    #[arg(long)]
    drop_threshold: Option<f32>,
    #[arg(long)]
    smoothing: Option<f32>,
}

#[cfg(not(windows))]
fn main() -> ExitCode {
    let _ = Args::parse();
    eprintln!("psb-dev ne fonctionne que sous Windows pour l'instant.");
    ExitCode::from(2)
}

#[cfg(windows)]
#[tokio::main]
async fn main() -> ExitCode {
    let args = Args::parse();
    tracing_subscriber::fmt()
        .with_target(false)
        .with_writer(std::io::stderr)
        .init();
    match app::run(args).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erreur : {e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(windows)]
mod app {
    use std::fs::File;
    use std::io::BufWriter;
    use std::sync::Arc;

    use psb_audio::{
        AudioBackend, CaptureStatus, MediaEvent, MediaEvents, SourceId, SystemMediaEvents,
        WasapiBackend,
    };
    use psb_core::{AnalysisSettings, Settings};
    use psb_engine::{EngineConfig, EngineEvent, EngineWarning};
    use psb_server::protocol::CaptureState;
    use psb_server::{EmbeddedOverlay, ServerConfig};

    use super::Args;

    type BoxError = Box<dyn std::error::Error>;

    fn list() -> Result<(), BoxError> {
        let backend = WasapiBackend::new()?;
        if !backend.supports_app_capture() {
            println!(
                "⚠ Windows < build 20348 : capture par application indisponible, sorties uniquement."
            );
        }
        for s in backend.list_sources()? {
            let id = match &s.id {
                SourceId::App { exe } => exe.clone(),
                SourceId::System { device_id: None } => "system".into(),
                SourceId::System {
                    device_id: Some(id),
                } => format!("system:{id}"),
            };
            println!(
                "{} {:<28} --source {id}",
                if s.active { "●" } else { " " },
                s.label
            );
        }
        Ok(())
    }

    pub async fn run(args: Args) -> Result<(), BoxError> {
        if args.list {
            return list();
        }
        let source = SourceId::parse(args.source.as_deref().unwrap_or_default());
        let d = AnalysisSettings::default();
        let analysis = AnalysisSettings {
            sensitivity: args.sensitivity.unwrap_or(d.sensitivity),
            drop_threshold: args.drop_threshold.unwrap_or(d.drop_threshold),
            smoothing: args.smoothing.unwrap_or(d.smoothing),
        }
        .clamped();
        let settings = Settings {
            analysis,
            ..Settings::default()
        };

        let ports = args.port.map_or(47800..=47809, |p| p..=p);
        let server = Arc::new(
            psb_server::start(
                ServerConfig {
                    ports,
                    assets: Arc::new(EmbeddedOverlay),
                    allowed_origins: Vec::new(),
                },
                settings,
            )
            .await?,
        );
        println!("Overlay OBS : {}", server.overlay_url());

        let trace = match &args.record_trace {
            Some(path) => {
                // Chemin affiché tel que saisi (jamais résolu en chemin absolu).
                println!("Enregistrement de la trace : {}", path.display());
                Some(Box::new(BufWriter::new(File::create(path)?)) as Box<dyn std::io::Write + Send>)
            }
            None => None,
        };
        let media: Option<Box<dyn MediaEvents>> = match source {
            SourceId::App { .. } => Some(Box::new(SystemMediaEvents::new()?)),
            SourceId::System { .. } => None,
        };
        let label = source.label_hint();
        let events_server = server.clone();
        let events_label = label.clone();
        let on_event = Box::new(move |e: EngineEvent| match e {
            EngineEvent::Frame(f) => {
                events_server.publish_frame(&f);
                if let Some(d) = f.drop {
                    tracing::info!(
                        "DROP t={:.1} s intensité={:.2}",
                        d.t_ms as f32 / 1000.0,
                        d.intensity
                    );
                }
            }
            EngineEvent::Capture(s) => {
                match s {
                    CaptureStatus::Running => tracing::info!("capture : {events_label}"),
                    CaptureStatus::SourceLost => {
                        tracing::warn!("source perdue : {events_label} (en attente de son retour)")
                    }
                    CaptureStatus::Reattached => {
                        tracing::info!("source ré-attachée : {events_label}")
                    }
                }
                let state = match s {
                    CaptureStatus::Running | CaptureStatus::Reattached => CaptureState::Running,
                    CaptureStatus::SourceLost => CaptureState::Lost,
                };
                events_server.set_capture(state, Some(events_label.clone()));
            }
            EngineEvent::Media(MediaEvent::TrackChanged { title, artist, .. }) => {
                tracing::info!("morceau : {title} — {artist}");
            }
            EngineEvent::Media(MediaEvent::PlaybackPaused) => tracing::info!("lecture en pause"),
            EngineEvent::Media(MediaEvent::PlaybackResumed) => tracing::info!("lecture reprise"),
            EngineEvent::Warning(w) => match w {
                EngineWarning::BlocksDropped { total } => {
                    tracing::warn!("analyse en retard : {total} blocs audio perdus")
                }
                EngineWarning::Discontinuities { total } => {
                    tracing::warn!("capture discontinue : {total} trous signalés par le système")
                }
                EngineWarning::MediaUnavailable(e) => {
                    tracing::warn!("suivi des morceaux indisponible : {e}")
                }
                EngineWarning::TraceInterrupted(e) => {
                    tracing::warn!("enregistrement de trace interrompu : {e}")
                }
            },
        });

        // Avant le démarrage : les statuts émis ensuite par la capture font foi.
        server.set_capture(CaptureState::Starting, Some(label));
        let engine = psb_engine::start(
            Box::new(WasapiBackend::new()?),
            media,
            EngineConfig {
                source,
                settings: analysis,
                trace,
            },
            on_event,
        )?;
        println!("Ctrl+C pour arrêter.");
        tokio::signal::ctrl_c().await?;

        let dropped = engine.dropped_blocks();
        tokio::task::spawn_blocking(move || engine.stop()).await??;
        server.set_capture(CaptureState::Stopped, None);
        if dropped > 0 {
            tracing::warn!("{dropped} blocs audio perdus pendant la session");
        }
        if let Ok(server) = Arc::try_unwrap(server) {
            server.shutdown().await;
        }
        println!("Arrêté.");
        Ok(())
    }
}
