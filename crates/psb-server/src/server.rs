//! Serveur HTTP + WebSocket local (127.0.0.1 uniquement).

use std::net::SocketAddr;
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use psb_core::{AnalysisFrame, Settings};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;

use crate::assets::{AssetSource, EmbeddedOverlay, LogoSource};
use crate::countdown::{Countdown, CountdownView};
use crate::decimate::Decimator;
use crate::guard::{host_allowed, origin_allowed};
use crate::protocol::{CaptureState, ClientMsg, PROTOCOL_VERSION, Role, ServerMsg, Status};

const FRAME_RATE_HZ: u32 = 60;
const BROADCAST_CAPACITY: usize = 256;
const NOT_BUILT: &str = "overlay non compilé : npm run build -w overlay";

pub struct ServerConfig {
    pub ports: RangeInclusive<u16>,
    pub assets: Arc<dyn AssetSource>,
    /// Origines acceptées sur `/ws` en plus du serveur lui-même (WebView de l'app).
    pub allowed_origins: Vec<String>,
    /// Image centrale servie sous `/user/logo` (aucune : 404).
    pub logo: Option<Arc<dyn LogoSource>>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        ServerConfig {
            ports: 47800..=47809,
            assets: Arc::new(EmbeddedOverlay),
            allowed_origins: Vec::new(),
            logo: None,
        }
    }
}

#[derive(thiserror::Error, Debug)]
pub enum ServerError {
    #[error("aucun port libre entre {0} et {1}")]
    NoFreePort(u16, u16),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

struct Shared {
    tx: broadcast::Sender<Arc<str>>,
    settings: watch::Sender<Settings>,
    capture: Mutex<(CaptureState, Option<String>)>,
    overlay_clients: AtomicUsize,
    decimator: Mutex<Decimator>,
    assets: Arc<dyn AssetSource>,
    logo: Option<Arc<dyn LogoSource>>,
    allowed_origins: Vec<String>,
    port: u16,
    shutdown: watch::Sender<bool>,
    /// Origine de l'horloge du compte à rebours.
    started: Instant,
    countdown: Mutex<Countdown>,
}

impl Shared {
    fn status(&self) -> Status {
        let (capture, source) = self.capture.lock().expect("verrou de statut").clone();
        Status {
            capturing: capture == CaptureState::Running,
            capture,
            source,
            clients: self.overlay_clients.load(Ordering::Relaxed),
        }
    }

    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    fn countdown(&self) -> CountdownView {
        self.countdown
            .lock()
            .expect("verrou du compte à rebours")
            .view(self.now_ms())
    }

    fn set_countdown(&self, c: Countdown) {
        *self.countdown.lock().expect("verrou du compte à rebours") = c;
        self.broadcast(&ServerMsg::Countdown(self.countdown()));
    }

    fn broadcast(&self, msg: &ServerMsg) {
        match serde_json::to_string(msg) {
            // Aucun client connecté : l'envoi échoue, sans conséquence.
            Ok(json) => {
                let _ = self.tx.send(Arc::from(json));
            }
            Err(e) => tracing::warn!("sérialisation impossible : {e}"),
        }
    }
}

pub struct ServerHandle {
    shared: Arc<Shared>,
    addr: SocketAddr,
    task: JoinHandle<()>,
}

impl ServerHandle {
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    pub fn overlay_url(&self) -> String {
        format!("http://127.0.0.1:{}/overlay", self.port())
    }

    /// Décime à 60 Hz ; tout drop est transmis immédiatement.
    pub fn publish_frame(&self, f: &AnalysisFrame) {
        if let Some(d) = f.drop {
            tracing::info!("drop à {} ms, intensité {:.2}", d.t_ms, d.intensity);
        }
        let out = self
            .shared
            .decimator
            .lock()
            .expect("verrou du décimateur")
            .push(f);
        if let Some((t, intensity)) = out.drop {
            self.shared.broadcast(&ServerMsg::Drop { t, intensity });
        }
        if let Some(frame) = out.frame {
            self.shared.broadcast(&ServerMsg::Frame(frame));
        }
    }

    pub fn publish_settings(&self, s: &Settings) {
        self.shared.settings.send_replace(s.clone());
        self.shared.broadcast(&ServerMsg::Settings {
            settings: s.clone(),
        });
    }

    /// Met à jour l'état de capture et le diffuse à tous les clients.
    pub fn set_capture(&self, state: CaptureState, source: Option<String>) {
        // Libellé de la source (nom d'application ou de sortie), jamais un chemin.
        tracing::info!(
            "capture : {state:?} ({})",
            source.as_deref().unwrap_or("aucune source")
        );
        *self.shared.capture.lock().expect("verrou de statut") = (state, source);
        self.shared
            .broadcast(&ServerMsg::Status(self.shared.status()));
    }

    pub fn status(&self) -> Status {
        self.shared.status()
    }

    /// Lance le compte à rebours, ou le relance depuis la durée complète.
    pub fn start_countdown(&self, total_ms: u64) {
        let c = Countdown::start(total_ms, self.shared.now_ms());
        self.shared.set_countdown(c);
    }

    pub fn reset_countdown(&self) {
        self.shared.set_countdown(Countdown::Idle);
    }

    pub fn countdown(&self) -> CountdownView {
        self.shared.countdown()
    }

    pub fn overlay_clients(&self) -> usize {
        self.shared.overlay_clients.load(Ordering::Relaxed)
    }

    pub async fn shutdown(self) {
        let _ = self.shared.shutdown.send(true);
        let mut task = self.task;
        if tokio::time::timeout(Duration::from_secs(2), &mut task)
            .await
            .is_err()
        {
            task.abort();
        }
    }
}

async fn bind(ports: &RangeInclusive<u16>) -> Result<TcpListener, ServerError> {
    for port in ports.clone() {
        match TcpListener::bind(("127.0.0.1", port)).await {
            Ok(l) => return Ok(l),
            Err(e) => tracing::debug!("port {port} indisponible : {e}"),
        }
    }
    Err(ServerError::NoFreePort(*ports.start(), *ports.end()))
}

pub async fn start(cfg: ServerConfig, settings: Settings) -> Result<ServerHandle, ServerError> {
    let listener = bind(&cfg.ports).await?;
    let addr = listener.local_addr()?;
    let (tx, _) = broadcast::channel(BROADCAST_CAPACITY);
    let (shutdown, mut shutdown_rx) = watch::channel(false);
    let shared = Arc::new(Shared {
        tx,
        settings: watch::channel(settings).0,
        capture: Mutex::new((CaptureState::Stopped, None)),
        overlay_clients: AtomicUsize::new(0),
        decimator: Mutex::new(Decimator::new(FRAME_RATE_HZ)),
        assets: cfg.assets,
        logo: cfg.logo,
        allowed_origins: cfg.allowed_origins,
        port: addr.port(),
        shutdown,
        started: Instant::now(),
        countdown: Mutex::new(Countdown::Idle),
    });
    let app = Router::new()
        .route("/overlay", get(index))
        .route("/overlay/", get(index))
        .route("/overlay/{*path}", get(asset))
        .route("/user/logo", get(user_logo))
        .route("/ws", get(ws_upgrade))
        .layer(middleware::from_fn(check_host))
        .with_state(shared.clone());
    let task = tokio::spawn(async move {
        let result = axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.changed().await;
            })
            .await;
        if let Err(e) = result {
            tracing::warn!("serveur arrêté : {e}");
        }
    });
    tracing::info!("overlay servi sur http://{addr}/overlay");
    Ok(ServerHandle { shared, addr, task })
}

fn serve_asset(shared: &Shared, path: &str) -> Response {
    match shared.assets.get(path) {
        Some(a) => (
            [
                (header::CONTENT_TYPE, a.mime),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            a.bytes,
        )
            .into_response(),
        None if path == "index.html" => {
            (StatusCode::SERVICE_UNAVAILABLE, NOT_BUILT).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Image centrale : jamais mise en cache (l'overlay la recharge à chaque révision).
/// Image centrale. Lue hors du fil asynchrone (la source peut lire le disque). L'UI de
/// l'app, servie par Tauri, la charge depuis une autre origine : CORS accordé à ses seules
/// origines configurées, comme pour `/ws`.
async fn user_logo(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    let source = shared.logo.clone();
    let png = tokio::task::spawn_blocking(move || source.and_then(|l| l.get()))
        .await
        .ok()
        .flatten();
    let Some(png) = png else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut response = (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        png,
    )
        .into_response();
    if let Some(origin) = header(&headers, header::ORIGIN)
        && shared.allowed_origins.iter().any(|o| o == origin)
        && let Ok(value) = header::HeaderValue::from_str(origin)
    {
        let h = response.headers_mut();
        h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, value);
        h.insert(header::VARY, header::HeaderValue::from_static("origin"));
    }
    response
}

async fn index(State(shared): State<Arc<Shared>>) -> Response {
    serve_asset(&shared, "index.html")
}

async fn asset(State(shared): State<Arc<Shared>>, Path(path): Path<String>) -> Response {
    if path.is_empty() {
        return serve_asset(&shared, "index.html");
    }
    serve_asset(&shared, &path)
}

fn header(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

/// Rebinding DNS : un Host étranger est refusé sur toutes les routes.
async fn check_host(req: Request, next: Next) -> Response {
    if host_allowed(header(req.headers(), header::HOST)) {
        next.run(req).await
    } else {
        (StatusCode::FORBIDDEN, "hôte refusé").into_response()
    }
}

/// L'Origin est vérifiée avant la mise à niveau : rien n'est échangé avec une page tierce.
async fn ws_upgrade(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let origin = header(&headers, header::ORIGIN);
    if !origin_allowed(origin, shared.port, &shared.allowed_origins) {
        return (StatusCode::FORBIDDEN, "origine refusée").into_response();
    }
    ws.on_upgrade(move |socket| client(socket, shared))
}

async fn client(mut socket: WebSocket, shared: Arc<Shared>) {
    let mut rx = shared.tx.subscribe();
    let mut shutdown = shared.shutdown.subscribe();
    let hello = ServerMsg::Hello {
        v: PROTOCOL_VERSION,
        settings: shared.settings.borrow().clone(),
        status: shared.status(),
        countdown: shared.countdown(),
    };
    let Ok(json) = serde_json::to_string(&hello) else {
        return;
    };
    if socket.send(Message::text(json)).await.is_err() {
        return;
    }
    let mut role: Option<Role> = None;
    loop {
        tokio::select! {
            msg = rx.recv() => match msg {
                Ok(json) => {
                    if socket.send(Message::text(json.as_ref())).await.is_err() {
                        break;
                    }
                }
                // Client en retard : il saute des messages mais reste connecté.
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            },
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Text(t))) => {
                    if let Ok(ClientMsg::Hello { role: r }) = serde_json::from_str::<ClientMsg>(&t)
                        && role.is_none()
                    {
                        role = Some(r);
                        if r == Role::Overlay {
                            shared.overlay_clients.fetch_add(1, Ordering::Relaxed);
                            shared.broadcast(&ServerMsg::Status(shared.status()));
                        }
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
            // Le signal d'arrêt ne change qu'une fois (false → true).
            _ = shutdown.changed() => break,
        }
    }
    if role == Some(Role::Overlay) {
        shared.overlay_clients.fetch_sub(1, Ordering::Relaxed);
        shared.broadcast(&ServerMsg::Status(shared.status()));
    }
}
