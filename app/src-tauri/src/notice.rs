//! Texte des notifications affichées dans l'UI (aucun chemin de fichier).

use psb_control::Notice;
use psb_engine::EngineWarning;

pub fn text(n: &Notice) -> String {
    match n {
        Notice::Engine(EngineWarning::BlocksDropped { total }) => {
            format!("Analyse en retard : {total} blocs audio perdus")
        }
        Notice::Engine(EngineWarning::Discontinuities { total }) => {
            format!("Capture discontinue : {total} trous signalés par le système")
        }
        Notice::Engine(EngineWarning::MediaUnavailable(e)) => {
            format!("Suivi des morceaux indisponible ({e}) : détection purement audio")
        }
        Notice::Engine(EngineWarning::TraceInterrupted(e)) => {
            format!("Enregistrement de trace interrompu : {e}")
        }
        Notice::TrackChanged { title, artist } if artist.is_empty() => {
            format!("Morceau : {title}")
        }
        Notice::TrackChanged { title, artist } => format!("Morceau : {title} — {artist}"),
        Notice::CaptureFailed(e) => format!("Capture impossible : {e}"),
        Notice::SettingsRecovered => {
            "Réglages illisibles : valeurs par défaut (ancien fichier mis de côté)".into()
        }
        Notice::SettingsUnreadable => {
            "Fichier de réglages inaccessible : valeurs par défaut, les changements ne seront pas enregistrés"
                .into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notice_texts_are_french_and_pathless() {
        let all = [
            Notice::Engine(EngineWarning::BlocksDropped { total: 4 }),
            Notice::Engine(EngineWarning::Discontinuities { total: 2 }),
            Notice::Engine(EngineWarning::MediaUnavailable("accès refusé".into())),
            Notice::Engine(EngineWarning::TraceInterrupted("disque plein".into())),
            Notice::TrackChanged {
                title: "Loop".into(),
                artist: "Jerri".into(),
            },
            Notice::CaptureFailed("source introuvable : X.exe".into()),
            Notice::SettingsRecovered,
            Notice::SettingsUnreadable,
        ];
        for n in &all {
            let t = text(n);
            assert!(!t.is_empty(), "{n:?}");
            assert!(!t.contains('\\') && !t.contains(":/"), "{t}");
        }
        assert_eq!(text(&all[0]), "Analyse en retard : 4 blocs audio perdus");
        assert_eq!(text(&all[4]), "Morceau : Loop — Jerri");
        assert!(text(&all[7]).contains("ne seront pas enregistrés"));
        let untitled = Notice::TrackChanged {
            title: "Loop".into(),
            artist: String::new(),
        };
        assert_eq!(text(&untitled), "Morceau : Loop");
    }
}
