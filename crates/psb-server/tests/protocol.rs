use psb_core::{AnalysisFrame, DetectorState, DropEvent, N_BANDS, Settings};
use psb_server::countdown::{Countdown, CountdownState, CountdownView};
use psb_server::decimate::Decimator;
use psb_server::protocol::{
    CaptureState, ClientMsg, FrameMsg, PROTOCOL_VERSION, Role, ServerMsg, Status,
};

fn frame(t_ms: u64, beat: f32, drop: bool) -> AnalysisFrame {
    AnalysisFrame {
        t_ms,
        bands: [200; N_BANDS],
        bass: 0.823_456,
        mid: 0.4,
        high: 0.2,
        energy: 0.7,
        beat,
        drop: drop.then_some(DropEvent {
            t_ms,
            intensity: 0.9,
        }),
        state: DetectorState::Normal,
    }
}

#[test]
fn frame_json_matches_protocol() {
    let msg = ServerMsg::Frame(FrameMsg::from(&frame(1234, 1.0, false)));
    let json = serde_json::to_string(&msg).unwrap();
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["type"], "frame");
    assert_eq!(v["t"], 1234);
    assert_eq!(v["b"].as_array().unwrap().len(), N_BANDS);
    assert_eq!(v["bass"].as_f64().unwrap(), 0.823);
    assert_eq!(v["state"], "normal");
    assert!(json.len() < 400, "{} octets", json.len());
}

#[test]
fn hello_carries_version_settings_and_status() {
    let msg = ServerMsg::Hello {
        v: PROTOCOL_VERSION,
        settings: Settings::default(),
        countdown: Countdown::Idle.view(0),
        status: Status {
            capturing: true,
            capture: CaptureState::Running,
            source: Some("Metrolist.exe".into()),
            clients: 1,
        },
    };
    let v: serde_json::Value = serde_json::to_value(&msg).unwrap();
    assert_eq!(v["type"], "hello");
    assert_eq!(v["v"], 1);
    assert_eq!(v["settings"]["visual"]["primary_color"], "#00E5FF");
    assert_eq!(v["status"]["clients"], 1);
}

#[test]
fn drop_settings_and_status_messages_are_tagged() {
    let v = serde_json::to_value(ServerMsg::Drop {
        t: 5,
        intensity: 0.5,
    })
    .unwrap();
    assert_eq!(
        (v["type"].as_str(), v["t"].as_u64()),
        (Some("drop"), Some(5))
    );
    let v = serde_json::to_value(ServerMsg::Settings {
        settings: Settings::default(),
    })
    .unwrap();
    assert_eq!(v["type"], "settings");
    let v = serde_json::to_value(ServerMsg::Status(Status {
        capturing: false,
        capture: CaptureState::Stopped,
        source: None,
        clients: 0,
    }))
    .unwrap();
    assert_eq!(
        (v["type"].as_str(), v["capturing"].as_bool()),
        (Some("status"), Some(false))
    );
}

#[test]
fn client_hello_parses_roles() {
    let m: ClientMsg = serde_json::from_str(r#"{"type":"hello","role":"overlay"}"#).unwrap();
    assert!(matches!(
        m,
        ClientMsg::Hello {
            role: Role::Overlay
        }
    ));
    let m: ClientMsg = serde_json::from_str(r#"{"type":"hello","role":"preview"}"#).unwrap();
    assert!(matches!(
        m,
        ClientMsg::Hello {
            role: Role::Preview
        }
    ));
    assert!(serde_json::from_str::<ClientMsg>(r#"{"type":"hello","role":"admin"}"#).is_err());
}

/// ~94 trames/s (saut de 512 à 48 kHz).
fn t_of(i: u64) -> u64 {
    i * 512 * 1000 / 48_000
}

#[test]
fn decimator_outputs_60_per_second() {
    let mut d = Decimator::new(60);
    let emitted = (0..94)
        .filter(|&i| d.push(&frame(t_of(i), 0.0, false)).frame.is_some())
        .count();
    assert!((59..=61).contains(&emitted), "{emitted} trames émises");
}

#[test]
fn decimator_keeps_beat_peaks_and_every_drop() {
    let mut d = Decimator::new(60);
    let mut pending_beat = false;
    let mut saw_peak = false;
    for i in 0..94 {
        let beat = if i % 7 == 3 { 1.0 } else { 0.1 };
        let out = d.push(&frame(t_of(i), beat, i == 50));
        if i == 50 {
            assert_eq!(
                out.drop,
                Some((t_of(50), 0.9)),
                "drop transmis immédiatement"
            );
        }
        if beat == 1.0 && out.frame.is_none() {
            pending_beat = true;
        }
        if let Some(f) = out.frame {
            if pending_beat {
                assert_eq!(f.beat, 1.0, "pic de beat conservé");
                saw_peak = true;
            }
            pending_beat = false;
        }
    }
    assert!(
        saw_peak,
        "le cas « beat sur une trame non émise » doit être couvert"
    );
}

#[test]
fn decimator_restarts_when_time_goes_back() {
    let mut d = Decimator::new(60);
    for i in 0..94 {
        d.push(&frame(60_000 + t_of(i), 0.0, false));
    }
    // Nouveau moteur : le temps repart de zéro.
    let first = d.push(&frame(0, 0.0, false));
    assert_eq!(first.frame.map(|f| f.t), Some(0), "émission immédiate");
    let emitted = (1..95)
        .filter(|&i| d.push(&frame(t_of(i), 0.0, false)).frame.is_some())
        .count();
    assert!((59..=61).contains(&emitted), "{emitted} trames émises");
}

#[test]
fn status_json_carries_capture_state() {
    let v = serde_json::to_value(ServerMsg::Status(Status {
        capturing: false,
        capture: CaptureState::Lost,
        source: Some("Metrolist".into()),
        clients: 0,
    }))
    .unwrap();
    assert_eq!(
        (v["capture"].as_str(), v["capturing"].as_bool()),
        (Some("lost"), Some(false))
    );
}

#[test]
fn countdown_message_shape() {
    let msg = ServerMsg::Countdown(CountdownView {
        state: CountdownState::Running,
        remaining_ms: 95_000,
        total_ms: 120_000,
    });
    assert_eq!(
        serde_json::to_string(&msg).unwrap(),
        r#"{"type":"countdown","state":"running","remaining_ms":95000,"total_ms":120000}"#
    );
}

#[test]
fn hello_carries_countdown() {
    let msg = ServerMsg::Hello {
        v: PROTOCOL_VERSION,
        settings: Settings::default(),
        countdown: Countdown::start(60_000, 0).view(10_000),
        status: Status {
            capturing: false,
            capture: CaptureState::Stopped,
            source: None,
            clients: 0,
        },
    };
    let v: serde_json::Value = serde_json::to_value(&msg).unwrap();
    assert_eq!(v["countdown"]["state"], "running");
    assert_eq!(v["countdown"]["remaining_ms"], 50_000);
}
