use psb_audio::{
    MediaEvent, MediaFollower, MediaSnapshot, ProcEntry, ReattachWatcher, SourceId, TrackTracker,
    WatchEvent, find_target, find_targets, media_session_matches, root_pid, select_media_session,
    silence_frames, sources_from_sessions, supports_app_capture,
};

fn p(pid: u32, parent: Option<u32>, exe: &str) -> ProcEntry {
    ProcEntry {
        pid,
        parent,
        exe: exe.into(),
    }
}

fn procs() -> Vec<ProcEntry> {
    vec![
        p(0, None, "[System Process]"),
        p(900, None, "explorer.exe"),
        p(1960, Some(900), "Metrolist.exe"),
        p(13716, Some(1960), "Metrolist.exe"),
        p(50352, Some(900), "Discord.exe"),
        p(40448, Some(50352), "discord.exe"),
    ]
}

fn snap(title: &str, playing: bool) -> MediaSnapshot {
    MediaSnapshot {
        app_id: "Metrolist.Desktop".into(),
        title: title.into(),
        artist: "LONOWN, riserayss".into(),
        playing,
    }
}

#[test]
fn root_pid_climbs_same_exe_parents() {
    assert_eq!(root_pid(&procs(), 13716), 1960);
    // Comparaison des noms insensible à la casse.
    assert_eq!(root_pid(&procs(), 40448), 50352);
    assert_eq!(root_pid(&procs(), 900), 900);
    assert_eq!(root_pid(&procs(), 4242), 4242);
}

#[test]
fn find_target_returns_root_pid() {
    assert_eq!(find_target(&procs(), "metrolist.exe"), Some(1960));
    assert_eq!(find_target(&procs(), "Spotify.exe"), None);
}

#[test]
fn sources_are_deduped_across_outputs() {
    let s = sources_from_sessions(
        &[
            (13716, false),
            (13716, true),
            (40448, false),
            (0, false),
            (9999, true),
        ],
        &procs(),
    );
    assert_eq!(s.len(), 2, "{s:?}");
    assert_eq!(
        s[0].id,
        SourceId::App {
            exe: "Metrolist.exe".into()
        }
    );
    assert!(s[0].active);
    assert_eq!(s[0].label, "Metrolist");
    assert_eq!(
        s[1].id,
        SourceId::App {
            exe: "Discord.exe".into()
        }
    );
    assert!(!s[1].active);
}

#[test]
fn media_app_ids_match_exe_names() {
    assert!(media_session_matches("Metrolist.Desktop", "Metrolist.exe"));
    assert!(media_session_matches("Chrome", "chrome.exe"));
    assert!(media_session_matches(
        "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
        "Spotify.exe"
    ));
    assert!(!media_session_matches("Chrome", "Metrolist.exe"));
    assert!(!media_session_matches("Chrome", ""));
}

// Review Focus 4
#[test]
fn tracker_ignores_baseline_empty_titles_and_repeats() {
    let mut t = TrackTracker::new();
    assert_eq!(
        t.observe(&snap("starly (Slowed)", true)),
        None,
        "1er instantané = référence"
    );
    assert_eq!(t.observe(&snap("starly (Slowed)", true)), None);
    assert_eq!(t.observe(&snap("", true)), None, "titre vide (pub)");
    assert_eq!(
        t.observe(&snap("Loop", true)),
        Some(MediaEvent::TrackChanged {
            app_id: "Metrolist.Desktop".into(),
            title: "Loop".into(),
            artist: "LONOWN, riserayss".into()
        })
    );
    assert_eq!(
        t.observe(&snap("Loop", false)),
        Some(MediaEvent::PlaybackPaused)
    );
    assert_eq!(t.observe(&snap("Loop", false)), None);
    assert_eq!(
        t.observe(&snap("Loop", true)),
        Some(MediaEvent::PlaybackResumed)
    );
}

#[test]
fn tracker_resumes_after_ad_on_a_new_title_only() {
    let mut t = TrackTracker::new();
    t.observe(&snap("Loop", true));
    assert_eq!(t.observe(&snap("", true)), None);
    // Retour du même titre après la pub : pas de changement de morceau.
    assert_eq!(t.observe(&snap("Loop", true)), None);
}

#[test]
fn app_capture_needs_build_20348() {
    assert!(!supports_app_capture(19045));
    assert!(supports_app_capture(20348));
    assert!(supports_app_capture(26200));
}

#[test]
fn silence_frames_cover_waited_time() {
    assert_eq!(silence_frames(200, 48_000), 9_600);
    assert_eq!(silence_frames(0, 48_000), 0);
}

// Review Focus 1
#[test]
fn watcher_reports_loss_then_new_pid() {
    let mut w = ReattachWatcher::new("Metrolist.exe".into());
    assert_eq!(w.poll(&procs()), WatchEvent::Found(1960));
    assert_eq!(w.poll(&procs()), WatchEvent::Unchanged);
    let without: Vec<ProcEntry> = procs()
        .into_iter()
        .filter(|e| e.exe != "Metrolist.exe")
        .collect();
    assert_eq!(w.poll(&without), WatchEvent::Lost);
    assert_eq!(w.poll(&without), WatchEvent::Unchanged);
    let mut relaunched = without.clone();
    relaunched.push(p(2222, Some(900), "Metrolist.exe"));
    relaunched.push(p(2300, Some(2222), "Metrolist.exe"));
    assert_eq!(w.poll(&relaunched), WatchEvent::Found(2222));
}

#[test]
fn watcher_starts_lost_when_target_is_absent() {
    let mut w = ReattachWatcher::new("Spotify.exe".into());
    assert_eq!(w.poll(&procs()), WatchEvent::Lost);
    assert_eq!(w.poll(&procs()), WatchEvent::Unchanged);
}

#[test]
fn windows_audio_engine_is_not_a_source() {
    let mut table = procs();
    table.push(p(3916, None, "audiodg.exe"));
    let s = sources_from_sessions(&[(3916, true), (13716, true)], &table);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].label, "Metrolist");
}

fn session(app_id: &str, title: &str, playing: bool) -> MediaSnapshot {
    MediaSnapshot {
        app_id: app_id.into(),
        title: title.into(),
        artist: "Tricks & Traps".into(),
        playing,
    }
}

fn changed(app_id: &str, title: &str) -> Option<MediaEvent> {
    Some(MediaEvent::TrackChanged {
        app_id: app_id.into(),
        title: title.into(),
        artist: "Tricks & Traps".into(),
    })
}

#[test]
fn target_app_never_falls_back_to_another_session() {
    // Vidéo Chrome en lecture, la cible ne publie aucune session : rien n'est suivi.
    let all = [session("Chrome", "Vidéo", true)];
    assert!(select_media_session(&all, Some("Metrolist.exe"), None).is_none());
    let mut f = MediaFollower::new(Some("Metrolist.exe".into()));
    assert_eq!(f.observe(&all), None);
    assert_eq!(f.observe(&[session("Chrome", "Autre vidéo", true)]), None);
}

#[test]
fn target_app_prefers_its_playing_session() {
    let all = [
        session("Chrome", "Vidéo", true),
        session("Metrolist.Desktop", "Ascend", false),
        session("Metrolist.Desktop", "Lost Utopia", true),
    ];
    let s = select_media_session(&all, Some("Metrolist.exe"), None).unwrap();
    assert_eq!(s.title, "Lost Utopia");
    let paused = [session("Metrolist.Desktop", "Ascend", false)];
    let s = select_media_session(&paused, Some("Metrolist.exe"), None).unwrap();
    assert_eq!(s.title, "Ascend");
}

#[test]
fn system_source_follows_the_only_playing_session_then_sticks() {
    let mut f = MediaFollower::new(None);
    assert_eq!(f.observe(&[session("Spotify", "Ascend", true)]), None);
    // Une vidéo démarre en parallèle : la session suivie reste Spotify.
    let both = [
        session("Spotify", "Flying Temple", true),
        session("Chrome", "Vidéo", true),
    ];
    assert_eq!(f.observe(&both), changed("Spotify", "Flying Temple"));
    // La pause est vue alors que plus aucune session ne joue.
    let paused = [
        session("Spotify", "Flying Temple", false),
        session("Chrome", "Vidéo", false),
    ];
    assert_eq!(f.observe(&paused), Some(MediaEvent::PlaybackPaused));
    assert_eq!(f.observe(&[]), None);
}

#[test]
fn switching_followed_app_is_not_a_track_change() {
    let mut f = MediaFollower::new(None);
    assert_eq!(f.observe(&[session("Spotify", "Ascend", true)]), None);
    // Spotify disparaît, Chrome devient la seule lecture : nouvelle référence, pas d'événement.
    assert_eq!(f.observe(&[session("Chrome", "Vidéo", true)]), None);
    assert_eq!(
        f.observe(&[session("Chrome", "Vidéo 2", true)]),
        changed("Chrome", "Vidéo 2")
    );
    // Retour sur Spotify : encore une nouvelle référence.
    assert_eq!(f.observe(&[session("Spotify", "Ascend", true)]), None);
}

#[test]
fn two_root_instances_keep_the_current_pid() {
    // Deux instances racines du même exe (deux profils Chrome) : l'ordre de la table
    // varie d'un sondage à l'autre, le PID suivi ne doit pas changer.
    let a = vec![
        p(900, None, "explorer.exe"),
        p(7000, Some(900), "chrome.exe"),
        p(7100, Some(7000), "chrome.exe"),
        p(5000, Some(900), "chrome.exe"),
    ];
    let mut b = a.clone();
    b.reverse();
    assert_eq!(find_targets(&a, "chrome.exe"), vec![5000, 7000]);
    assert_eq!(find_targets(&b, "chrome.exe"), vec![5000, 7000]);
    let mut w = ReattachWatcher::new("chrome.exe".into());
    assert_eq!(w.poll(&a), WatchEvent::Found(5000));
    assert_eq!(w.poll(&b), WatchEvent::Unchanged);
    // L'instance suivie se ferme : bascule sur l'autre.
    let without: Vec<ProcEntry> = a.iter().filter(|e| e.pid != 5000).cloned().collect();
    assert_eq!(w.poll(&without), WatchEvent::Found(7000));
    // Elle revient : on reste sur 7000.
    assert_eq!(w.poll(&a), WatchEvent::Unchanged);
}

#[test]
fn pausing_does_not_jump_to_another_session_of_the_same_app() {
    // Deux onglets Chrome (même app_id) : B en pause, listé en premier ; A joue.
    let tabs = |a_playing: bool| {
        [
            session("Chrome", "Vidéo B", false),
            session("Chrome", "Morceau A", a_playing),
        ]
    };
    let mut f = MediaFollower::new(Some("chrome.exe".into()));
    assert_eq!(f.observe(&tabs(true)), None);
    assert_eq!(f.observe(&tabs(false)), Some(MediaEvent::PlaybackPaused));
    assert_eq!(f.observe(&tabs(true)), Some(MediaEvent::PlaybackResumed));
    // Source système : même règle quand plus rien ne joue.
    let mut f = MediaFollower::new(None);
    assert_eq!(f.observe(&tabs(true)), None);
    assert_eq!(f.observe(&tabs(false)), Some(MediaEvent::PlaybackPaused));
    assert_eq!(f.observe(&tabs(true)), Some(MediaEvent::PlaybackResumed));
}

#[test]
fn another_session_starting_while_paused_is_followed() {
    let mut f = MediaFollower::new(Some("chrome.exe".into()));
    let a = session("Chrome", "Morceau A", true);
    assert_eq!(f.observe(std::slice::from_ref(&a)), None);
    let mut a_paused = a.clone();
    a_paused.playing = false;
    assert_eq!(
        f.observe(&[a_paused.clone()]),
        Some(MediaEvent::PlaybackPaused)
    );
    // L'utilisateur lance une autre vidéo : elle devient la session suivie.
    assert_eq!(
        f.observe(&[a_paused, session("Chrome", "Vidéo B", true)]),
        changed("Chrome", "Vidéo B")
    );
}
