use std::time::{Duration, Instant};

use psb_audio::SourceId;
use psb_control::{FileStore, LoadOutcome, MemoryStore, Persisted, Saver, SettingsStore, load};
use psb_core::Settings;

fn with_sensitivity(v: f32) -> Persisted {
    let mut p = Persisted::default();
    p.settings.analysis.sensitivity = v;
    p
}

#[test]
fn missing_file_gives_defaults() {
    let store = MemoryStore::with(None);
    assert_eq!(load(&store), (Persisted::default(), LoadOutcome::Fresh));
    assert_eq!(Persisted::default().version, psb_control::PERSIST_VERSION);
}

// Review Focus 3
#[test]
fn corrupt_file_is_backed_up_and_defaults_used() {
    let store = MemoryStore::with(Some(b"{pas du json"));
    assert_eq!(load(&store), (Persisted::default(), LoadOutcome::Recovered));
    assert!(store.backed_up());
    assert_eq!(store.writes(), 0, "aucune écriture avant un changement");
}

#[test]
fn out_of_range_values_are_clamped_on_load() {
    let json = br#"{"version":1,"settings":{"analysis":{"sensitivity":5},"visual":{"primary_color":"x"}}}"#;
    let (p, outcome) = load(&MemoryStore::with(Some(json)));
    assert_eq!(outcome, LoadOutcome::Loaded);
    assert_eq!(p.settings.analysis.sensitivity, 1.0);
    assert_eq!(p.settings.visual.primary_color, "#00E5FF");
}

#[test]
fn future_version_and_unknown_fields_are_tolerated() {
    let json = br##"{"version":2,"nouveau":{"a":1},"settings":{"visual":{"secondary_color":"#010203"}},"last_source":{"App":{"exe":"Metrolist.exe"}}}"##;
    let (p, outcome) = load(&MemoryStore::with(Some(json)));
    assert_eq!(outcome, LoadOutcome::Loaded);
    assert_eq!(p.settings.visual.secondary_color, "#010203");
    // Réécrit au format courant : une future version ne le croira pas déjà migré.
    assert_eq!(p.version, psb_control::PERSIST_VERSION);
    assert_eq!(
        p.last_source,
        Some(SourceId::App {
            exe: "Metrolist.exe".into()
        })
    );
}

#[test]
fn saves_are_coalesced() {
    let store = MemoryStore::default();
    let mut saver = Saver::spawn(Box::new(store.clone()), Duration::from_millis(100));
    for i in 1..=20 {
        saver.save(with_sensitivity(i as f32 / 20.0));
    }
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(store.writes(), 1);
    assert_eq!(store.last(), Some(with_sensitivity(1.0)));
    saver.finish().unwrap();
    assert_eq!(store.writes(), 1, "rien en attente à la fin");
}

// Review Focus 5
#[test]
fn finish_writes_pending_immediately() {
    let store = MemoryStore::default();
    let mut saver = Saver::spawn(Box::new(store.clone()), Duration::from_secs(10));
    saver.save(with_sensitivity(0.9));
    let t0 = Instant::now();
    saver.finish().unwrap();
    assert!(t0.elapsed() < Duration::from_secs(1));
    assert_eq!(store.writes(), 1);
    assert_eq!(store.last(), Some(with_sensitivity(0.9)));
}

#[test]
fn file_store_roundtrips_and_replaces_atomically() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("psb-control-{}-{nanos}", std::process::id()));
    let store = FileStore::new(dir.join("config"));
    assert_eq!(store.load().unwrap(), None);
    store.save(b"premier").unwrap();
    store.save(b"second").unwrap();
    assert_eq!(store.load().unwrap().as_deref(), Some(&b"second"[..]));
    let names: Vec<String> = std::fs::read_dir(dir.join("config"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["settings.json"]);
    store.backup_corrupt().unwrap();
    assert!(dir.join("config/settings.json.bak").exists());
    assert_eq!(store.load().unwrap(), None);
    std::fs::remove_dir_all(&dir).unwrap();
    // Le défaut des réglages reste celui de psb-core.
    assert_eq!(Persisted::default().settings, Settings::default());
}

/// Fichier présent mais impossible à lire (verrouillé par un antivirus, par exemple).
struct LockedStore;

impl SettingsStore for LockedStore {
    fn load(&self) -> std::io::Result<Option<Vec<u8>>> {
        Err(std::io::Error::other("fichier verrouillé"))
    }
    fn save(&self, _: &[u8]) -> std::io::Result<()> {
        panic!("aucune écriture attendue")
    }
    fn backup_corrupt(&self) -> std::io::Result<()> {
        panic!("rien à mettre de côté")
    }
}

#[test]
fn read_error_is_reported_as_unreadable() {
    assert_eq!(
        load(&LockedStore),
        (Persisted::default(), LoadOutcome::Unreadable)
    );
}
