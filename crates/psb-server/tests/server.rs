use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use psb_core::{AnalysisFrame, DetectorState, DropEvent, N_BANDS, Settings};
use psb_server::protocol::CaptureState;
use psb_server::{Asset, MemoryAssets, MemoryLogo, ServerConfig, ServerError, ServerHandle, start};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;

fn assets(with_index: bool) -> Arc<MemoryAssets> {
    let mut m = HashMap::new();
    if with_index {
        m.insert(
            "index.html".to_string(),
            Asset {
                bytes: Cow::Borrowed(b"<html>overlay</html>"),
                mime: "text/html; charset=utf-8",
            },
        );
    }
    m.insert(
        "assets/app.js".to_string(),
        Asset {
            bytes: Cow::Borrowed(b"console.log(1)"),
            mime: "text/javascript",
        },
    );
    Arc::new(MemoryAssets(m))
}

async fn server(with_index: bool) -> ServerHandle {
    start(
        ServerConfig {
            ports: 0..=0,
            assets: assets(with_index),
            allowed_origins: Vec::new(),
            logo: None,
        },
        Settings::default(),
    )
    .await
    .unwrap()
}

/// Requête HTTP minimale ; renvoie (code, en-têtes + corps).
async fn get(port: u16, path: &str) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    s.write_all(
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").as_bytes(),
    )
    .await
    .unwrap();
    let mut buf = String::new();
    s.read_to_string(&mut buf).await.unwrap();
    let code = buf.split_whitespace().nth(1).unwrap().parse().unwrap();
    (code, buf)
}

async fn ws(port: u16, role: &str) -> Ws {
    let (mut c, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws"))
        .await
        .unwrap();
    c.send(Message::text(format!(
        r#"{{"type":"hello","role":"{role}"}}"#
    )))
    .await
    .unwrap();
    c
}

/// Prochain message JSON (avec délai maximal).
async fn next_json(c: &mut Ws) -> serde_json::Value {
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(2), c.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        if let Message::Text(t) = msg {
            return serde_json::from_str(&t).unwrap();
        }
    }
}

/// Premier message du type demandé.
async fn next_of(c: &mut Ws, kind: &str) -> serde_json::Value {
    loop {
        let v = next_json(c).await;
        if v["type"] == kind {
            return v;
        }
    }
}

fn frame(i: u64, drop: bool) -> AnalysisFrame {
    let t_ms = i * 512 * 1000 / 48_000;
    AnalysisFrame {
        t_ms,
        bands: [100; N_BANDS],
        bass: 0.5,
        mid: 0.3,
        high: 0.1,
        energy: 0.4,
        beat: 0.0,
        drop: drop.then_some(DropEvent {
            t_ms,
            intensity: 0.8,
        }),
        state: DetectorState::Normal,
    }
}

async fn wait_for(cond: impl Fn() -> bool) -> bool {
    for _ in 0..100 {
        if cond() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    false
}

#[tokio::test]
async fn binds_loopback_only() {
    let s = server(true).await;
    assert_eq!(s.local_addr().ip(), std::net::Ipv4Addr::LOCALHOST);
    assert_eq!(
        s.overlay_url(),
        format!("http://127.0.0.1:{}/overlay", s.port())
    );
    s.shutdown().await;
}

#[tokio::test]
async fn serves_overlay_index_and_assets() {
    let s = server(true).await;
    let (code, body) = get(s.port(), "/overlay").await;
    assert_eq!(code, 200);
    assert!(body.to_lowercase().contains("content-type: text/html"));
    assert!(body.contains("<html>overlay</html>"));
    assert_eq!(get(s.port(), "/overlay/").await.0, 200);
    assert_eq!(get(s.port(), "/overlay/?preview=1").await.0, 200);
    assert_eq!(get(s.port(), "/overlay/assets/app.js").await.0, 200);
    assert_eq!(get(s.port(), "/overlay/absent.js").await.0, 404);
    s.shutdown().await;
}

#[tokio::test]
async fn missing_overlay_build_is_503() {
    let s = server(false).await;
    let (code, body) = get(s.port(), "/overlay").await;
    assert_eq!(code, 503);
    assert!(body.contains("npm run build -w overlay"));
    s.shutdown().await;
}

#[tokio::test]
async fn ws_client_gets_hello_then_frames_and_drops() {
    let s = server(true).await;
    let mut c = ws(s.port(), "overlay").await;
    let hello = next_json(&mut c).await;
    assert_eq!(
        (hello["type"].as_str(), hello["v"].as_u64()),
        (Some("hello"), Some(1))
    );
    assert!(wait_for(|| s.overlay_clients() == 1).await);
    for i in 0..94 {
        s.publish_frame(&frame(i, i == 47));
    }
    let mut frames = 0;
    let mut drops = 0;
    while frames + drops < 200 {
        let Ok(Some(Ok(Message::Text(t)))) =
            tokio::time::timeout(Duration::from_millis(300), c.next()).await
        else {
            break;
        };
        let v: serde_json::Value = serde_json::from_str(&t).unwrap();
        match v["type"].as_str() {
            Some("frame") => frames += 1,
            Some("drop") => drops += 1,
            _ => {}
        }
    }
    assert!((59..=61).contains(&frames), "{frames} trames");
    assert_eq!(drops, 1);
    s.shutdown().await;
}

#[tokio::test]
async fn settings_are_broadcast() {
    let s = server(true).await;
    let mut c = ws(s.port(), "preview").await;
    next_of(&mut c, "hello").await;
    let mut new = Settings::default();
    new.visual.primary_color = "#123456".into();
    s.publish_settings(&new);
    let v = next_of(&mut c, "settings").await;
    assert_eq!(v["settings"]["visual"]["primary_color"], "#123456");
    // Un nouveau client reçoit les réglages courants dans son hello.
    let mut late = ws(s.port(), "preview").await;
    assert_eq!(
        next_of(&mut late, "hello").await["settings"]["visual"]["primary_color"],
        "#123456"
    );
    s.shutdown().await;
}

#[tokio::test]
async fn status_reflects_capture_state() {
    let s = server(true).await;
    let mut c = ws(s.port(), "preview").await;
    let hello = next_of(&mut c, "hello").await;
    assert_eq!(
        (
            hello["status"]["capture"].as_str(),
            hello["status"]["capturing"].as_bool()
        ),
        (Some("stopped"), Some(false))
    );
    let mut expect = async |state: CaptureState, capture: &str, capturing: bool| {
        s.set_capture(state, Some("Metrolist".into()));
        let v = next_of(&mut c, "status").await;
        assert_eq!(
            (
                v["capture"].as_str(),
                v["capturing"].as_bool(),
                v["source"].as_str()
            ),
            (Some(capture), Some(capturing), Some("Metrolist"))
        );
    };
    expect(CaptureState::Starting, "starting", false).await;
    expect(CaptureState::Running, "running", true).await;
    expect(CaptureState::Lost, "lost", false).await;
    assert_eq!(s.status().capture, CaptureState::Lost);
    s.shutdown().await;
}

#[tokio::test]
async fn stream_restart_keeps_frames_flowing() {
    let s = server(true).await;
    let mut c = ws(s.port(), "overlay").await;
    next_of(&mut c, "hello").await;
    // Premier moteur : trames de 30 s à 60 s.
    for i in 2_820..5_640 {
        s.publish_frame(&frame(i, false));
    }
    // Nouveau moteur : le temps repart de zéro.
    for i in 0..10 {
        s.publish_frame(&frame(i, false));
    }
    let found = tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            let v = next_of(&mut c, "frame").await;
            if v["t"].as_u64().unwrap() < 1000 {
                return;
            }
        }
    })
    .await;
    assert!(found.is_ok(), "aucune trame du nouveau moteur");
    s.shutdown().await;
}

// Review Focus 2
#[tokio::test]
async fn clients_are_counted_and_abrupt_disconnect_is_harmless() {
    let s = server(true).await;
    let a = ws(s.port(), "overlay").await;
    let mut b = ws(s.port(), "overlay").await;
    let _p = ws(s.port(), "preview").await;
    assert!(
        wait_for(|| s.overlay_clients() == 2).await,
        "{}",
        s.overlay_clients()
    );
    // Coupure brutale : la connexion est lâchée sans fermeture WebSocket.
    drop(a);
    assert!(
        wait_for(|| s.overlay_clients() == 1).await,
        "{}",
        s.overlay_clients()
    );
    for i in 0..30 {
        s.publish_frame(&frame(i, false));
    }
    assert_eq!(next_of(&mut b, "frame").await["type"], "frame");
    s.shutdown().await;
}

#[tokio::test]
async fn slow_client_does_not_block_others() {
    let s = server(true).await;
    let _slow = ws(s.port(), "overlay").await; // ne lit jamais
    let mut fast = ws(s.port(), "overlay").await;
    next_of(&mut fast, "hello").await;
    let mut last_t = 0;
    for i in 0..10_000 {
        let f = frame(i, false);
        last_t = f.t_ms;
        s.publish_frame(&f);
        if i % 500 == 0 {
            tokio::task::yield_now().await;
        }
    }
    let mut seen_last = false;
    while let Ok(Some(Ok(Message::Text(t)))) =
        tokio::time::timeout(Duration::from_millis(500), fast.next()).await
    {
        let v: serde_json::Value = serde_json::from_str(&t).unwrap();
        if v["type"] == "frame" && v["t"].as_u64().unwrap() + 20 >= last_t {
            seen_last = true;
            break;
        }
    }
    assert!(
        seen_last,
        "le client rapide n'a pas reçu les dernières trames"
    );
    s.shutdown().await;
}

// Review Focus 3
#[tokio::test]
async fn falls_back_to_next_free_port() {
    let _busy = std::net::TcpListener::bind(("127.0.0.1", 47900)).unwrap();
    let s = start(
        ServerConfig {
            ports: 47900..=47901,
            assets: assets(true),
            allowed_origins: Vec::new(),
            logo: None,
        },
        Settings::default(),
    )
    .await
    .unwrap();
    assert_eq!(s.port(), 47901);
    s.shutdown().await;
}

#[tokio::test]
async fn errors_when_all_ports_are_taken() {
    let _a = std::net::TcpListener::bind(("127.0.0.1", 47910)).unwrap();
    let _b = std::net::TcpListener::bind(("127.0.0.1", 47911)).unwrap();
    let r = start(
        ServerConfig {
            ports: 47910..=47911,
            assets: assets(true),
            allowed_origins: Vec::new(),
            logo: None,
        },
        Settings::default(),
    )
    .await;
    assert!(matches!(r, Err(ServerError::NoFreePort(47910, 47911))));
}

#[test]
fn embedded_overlay_serves_the_vite_build_when_present() {
    use psb_server::{AssetSource, EmbeddedOverlay};
    let dist = concat!(env!("CARGO_MANIFEST_DIR"), "/../../overlay/dist/index.html");
    if std::path::Path::new(dist).exists() {
        let index = EmbeddedOverlay
            .get("index.html")
            .expect("index.html embarqué");
        assert!(index.mime.starts_with("text/html"));
    }
}

async fn server_allowing(origins: &[&str]) -> ServerHandle {
    start(
        ServerConfig {
            ports: 0..=0,
            assets: assets(true),
            allowed_origins: origins.iter().map(|o| o.to_string()).collect(),
            logo: None,
        },
        Settings::default(),
    )
    .await
    .unwrap()
}

/// Poignée de main WebSocket avec un en-tête Origin.
async fn ws_with_origin(
    port: u16,
    origin: &str,
) -> Result<Ws, tokio_tungstenite::tungstenite::Error> {
    let mut req = format!("ws://127.0.0.1:{port}/ws")
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert("Origin", HeaderValue::from_str(origin).unwrap());
    tokio_tungstenite::connect_async(req).await.map(|(c, _)| c)
}

fn http_status(e: tokio_tungstenite::tungstenite::Error) -> u16 {
    match e {
        tokio_tungstenite::tungstenite::Error::Http(r) => r.status().as_u16(),
        e => panic!("erreur inattendue : {e}"),
    }
}

/// Requête HTTP brute avec un Host choisi ; renvoie le code.
async fn raw_status(port: u16, path: &str, host: &str) -> u16 {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    s.write_all(
        format!(
            "GET {path} HTTP/1.1
Host: {host}
Connection: close

"
        )
        .as_bytes(),
    )
    .await
    .unwrap();
    let mut buf = String::new();
    s.read_to_string(&mut buf).await.unwrap();
    buf.split_whitespace().nth(1).unwrap().parse().unwrap()
}

// Review Focus 4
#[tokio::test]
async fn ws_rejects_foreign_origin() {
    let s = server(true).await;
    let err = ws_with_origin(s.port(), "https://evil.com")
        .await
        .unwrap_err();
    assert_eq!(http_status(err), 403);
    s.shutdown().await;
}

#[tokio::test]
async fn ws_accepts_self_and_allowed_origins() {
    let s = server_allowing(&["http://tauri.localhost"]).await;
    let port = s.port();
    for origin in [
        format!("http://127.0.0.1:{port}"),
        "http://tauri.localhost".into(),
    ] {
        let mut c = ws_with_origin(port, &origin).await.unwrap();
        assert_eq!(next_json(&mut c).await["type"], "hello", "{origin}");
    }
    s.shutdown().await;
}

// Review Focus 4
#[tokio::test]
async fn foreign_host_is_rejected_on_every_route() {
    let s = server(true).await;
    for path in ["/overlay", "/overlay/assets/app.js", "/ws"] {
        assert_eq!(raw_status(s.port(), path, "evil.com").await, 403, "{path}");
    }
    assert_eq!(
        raw_status(s.port(), "/overlay", &format!("localhost:{}", s.port())).await,
        200
    );
    s.shutdown().await;
}

// --- Compte à rebours ---

#[tokio::test]
async fn late_client_gets_countdown_in_hello() {
    let srv = server(true).await;
    srv.start_countdown(120_000);
    let mut c = ws(srv.port(), "overlay").await;
    let hello = next_of(&mut c, "hello").await;
    assert_eq!(hello["countdown"]["state"], "running");
    let remaining = hello["countdown"]["remaining_ms"].as_u64().unwrap();
    assert!(remaining > 0 && remaining <= 120_000, "{remaining}");
    assert_eq!(hello["countdown"]["total_ms"], 120_000);
    srv.shutdown().await;
}

#[tokio::test]
async fn start_twice_restarts_full_duration() {
    let srv = server(true).await;
    srv.start_countdown(120_000);
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(srv.countdown().remaining_ms < 119_900);
    srv.start_countdown(120_000);
    assert!(srv.countdown().remaining_ms > 119_900);
    srv.shutdown().await;
}

#[tokio::test]
async fn countdown_changes_are_broadcast() {
    let srv = server(true).await;
    let mut c = ws(srv.port(), "overlay").await;
    let hello = next_of(&mut c, "hello").await;
    assert_eq!(hello["countdown"]["state"], "idle");
    srv.start_countdown(30_000);
    let started = next_of(&mut c, "countdown").await;
    assert_eq!(started["state"], "running");
    assert_eq!(started["total_ms"], 30_000);
    srv.reset_countdown();
    let reset = next_of(&mut c, "countdown").await;
    assert_eq!(reset["state"], "idle");
    srv.shutdown().await;
}

// --- Image centrale (/user/logo) ---

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDRfake";

async fn server_with_logo(logo: Option<Arc<MemoryLogo>>) -> ServerHandle {
    start(
        ServerConfig {
            ports: 0..=0,
            assets: assets(true),
            allowed_origins: Vec::new(),
            logo: logo.map(|l| l as Arc<dyn psb_server::LogoSource>),
        },
        Settings::default(),
    )
    .await
    .unwrap()
}

/// Requête HTTP brute ; renvoie (code, en-têtes en minuscules, corps en octets).
async fn get_bytes(port: u16, path: &str) -> (u16, String, Vec<u8>) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    s.write_all(
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").as_bytes(),
    )
    .await
    .unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    let split = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&buf[..split]).to_lowercase();
    let code = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (code, head, buf[split + 4..].to_vec())
}

#[tokio::test]
async fn logo_served_as_png_no_store() {
    let logo = Arc::new(MemoryLogo(std::sync::Mutex::new(Some(PNG.to_vec()))));
    let srv = server_with_logo(Some(logo)).await;
    for path in ["/user/logo", "/user/logo?v=3"] {
        let (code, head, body) = get_bytes(srv.port(), path).await;
        assert_eq!(code, 200, "{path}");
        assert!(head.contains("content-type: image/png"), "{head}");
        assert!(head.contains("cache-control: no-store"), "{head}");
        assert_eq!(body, PNG);
    }
    srv.shutdown().await;
}

#[tokio::test]
async fn logo_absent_is_404() {
    let srv = server_with_logo(None).await;
    assert_eq!(get_bytes(srv.port(), "/user/logo").await.0, 404);
    srv.shutdown().await;
    let empty = Arc::new(MemoryLogo(std::sync::Mutex::new(None)));
    let srv = server_with_logo(Some(empty)).await;
    assert_eq!(get_bytes(srv.port(), "/user/logo").await.0, 404);
    srv.shutdown().await;
}

#[tokio::test]
async fn logo_refuses_foreign_host() {
    let logo = Arc::new(MemoryLogo(std::sync::Mutex::new(Some(PNG.to_vec()))));
    let srv = server_with_logo(Some(logo)).await;
    assert_eq!(raw_status(srv.port(), "/user/logo", "evil.com").await, 403);
    srv.shutdown().await;
}

// --- /user/logo lisible par l'UI de l'app (J5 : aperçu dessiné dans la page) ---

async fn server_with_logo_origins(origins: &[&str]) -> ServerHandle {
    let logo = Arc::new(MemoryLogo(std::sync::Mutex::new(Some(PNG.to_vec()))));
    start(
        ServerConfig {
            ports: 0..=0,
            assets: assets(true),
            allowed_origins: origins.iter().map(|o| o.to_string()).collect(),
            logo: Some(logo as Arc<dyn psb_server::LogoSource>),
        },
        Settings::default(),
    )
    .await
    .unwrap()
}

/// GET avec un en-tête Origin facultatif ; renvoie (code, en-têtes en minuscules).
async fn get_with_origin(port: u16, path: &str, origin: Option<&str>) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let origin = origin
        .map(|o| format!("Origin: {o}\r\n"))
        .unwrap_or_default();
    s.write_all(
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n{origin}Connection: close\r\n\r\n")
            .as_bytes(),
    )
    .await
    .unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    let split = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&buf[..split]).to_lowercase();
    let code = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (code, head)
}

#[tokio::test]
async fn logo_allows_configured_webview_origin() {
    let srv = server_with_logo_origins(&["http://tauri.localhost"]).await;
    let (code, head) =
        get_with_origin(srv.port(), "/user/logo?v=1", Some("http://tauri.localhost")).await;
    assert_eq!(code, 200);
    assert!(
        head.contains("access-control-allow-origin: http://tauri.localhost"),
        "{head}"
    );
    assert!(head.contains("vary: origin"), "{head}");
    srv.shutdown().await;
}

#[tokio::test]
async fn logo_has_no_cors_for_other_origins() {
    let srv = server_with_logo_origins(&["http://tauri.localhost"]).await;
    for origin in [
        Some("http://evil.example"),
        Some("http://tauri.localhost.evil"),
        None,
    ] {
        let (code, head) = get_with_origin(srv.port(), "/user/logo", origin).await;
        assert_eq!(code, 200, "{origin:?}");
        assert!(
            !head.contains("access-control-allow-origin"),
            "{origin:?} : {head}"
        );
    }
    srv.shutdown().await;
}

#[tokio::test]
async fn logo_with_allowed_origin_still_checks_host() {
    let srv = server_with_logo_origins(&["http://tauri.localhost"]).await;
    assert_eq!(raw_status(srv.port(), "/user/logo", "evil.com").await, 403);
    srv.shutdown().await;
}
