//! Fixtures CC0 (traces réelles versionnées) rejouées avec les réglages par défaut.
//! État figé par le calage J2b (`docs/notes/2026-11-27-j2b-calage.md`).

use std::process::Command;

fn fixtures_dir() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/psb-core/tests/fixtures"
    )
    .to_string()
}

fn replay_fixture(name: &str) -> (i32, String) {
    let dir = fixtures_dir();
    let out = Command::new(env!("CARGO_BIN_EXE_psb-replay"))
        .arg(format!("{dir}/cc0/{name}.psbtrace"))
        .arg("--expect")
        .arg(format!("{dir}/cc0-tracks.toml"))
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code().unwrap_or(-1), text)
}

#[test]
fn ascend_passes() {
    let (code, text) = replay_fixture("ascend");
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("OK"), "{text}");
}

#[test]
fn lost_utopia_passes() {
    let (code, text) = replay_fixture("lost-utopia");
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("OK"), "{text}");
}

/// Écart connu : l'entrée des basses à 0:14 (pas un drop pour l'auteur) est détectée,
/// le vrai drop de 0:20,7 aussi (réarmement pendant le Cooldown). Si ce test casse
/// parce que le faux drop disparaît, mettre à jour la note de calage.
#[test]
fn flying_temple_finds_its_drop_with_one_known_false_positive() {
    let (_, text) = replay_fixture("flying-temple");
    assert!(text.contains("attendu  20.7 s, trouvé"), "{text}");
    assert!(!text.contains("MANQUÉ"), "{text}");
    let unexpected: Vec<&str> = text.lines().filter(|l| l.contains("INATTENDU")).collect();
    assert_eq!(unexpected.len(), 1, "{text}");
    assert!(unexpected[0].contains("14.6 s"), "{text}");
}
