//! Tests de fumée sur la machine réelle (Windows) : `cargo test -p psb-audio -- --ignored`.
#![cfg(windows)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use psb_audio::{AudioBackend, AudioSink, CaptureStatus, SourceId, WasapiBackend, windows_build};

#[derive(Clone, Default)]
struct Collect {
    frames: Arc<Mutex<usize>>,
    statuses: Arc<Mutex<Vec<CaptureStatus>>>,
}

impl AudioSink for Collect {
    fn on_samples(&mut self, interleaved: &[f32]) {
        *self.frames.lock().unwrap() += interleaved.len() / 2;
    }
    fn on_status(&mut self, status: CaptureStatus) {
        self.statuses.lock().unwrap().push(status);
    }
}

#[test]
#[ignore]
fn reads_a_plausible_windows_build() {
    assert!(windows_build() >= 10_000, "build = {}", windows_build());
}

#[test]
#[ignore]
fn lists_at_least_the_system_source() {
    let b = WasapiBackend::new().unwrap();
    let sources = b.list_sources().unwrap();
    assert!(
        sources
            .iter()
            .any(|s| s.id == SourceId::System { device_id: None }),
        "{sources:?}"
    );
}

#[test]
#[ignore]
fn system_capture_delivers_samples_or_silence() {
    let mut b = WasapiBackend::new().unwrap();
    let sink = Collect::default();
    let format = b
        .start(
            &SourceId::System { device_id: None },
            Box::new(sink.clone()),
        )
        .unwrap();
    assert_eq!((format.sample_rate, format.channels), (48_000, 2));
    std::thread::sleep(Duration::from_secs(1));
    b.stop();
    let n = *sink.frames.lock().unwrap();
    assert!(n >= 40_000, "{n} trames en 1 s");
}

#[test]
#[ignore]
fn unknown_app_waits_without_error() {
    let mut b = WasapiBackend::new().unwrap();
    let sink = Collect::default();
    b.start(
        &SourceId::App {
            exe: "NexistePas.exe".into(),
        },
        Box::new(sink.clone()),
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    b.stop();
    assert_eq!(
        sink.statuses.lock().unwrap().first(),
        Some(&CaptureStatus::SourceLost)
    );
}
