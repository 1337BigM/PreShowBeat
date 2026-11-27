//! psb-replay : rejoue des WAV ou des traces `.psbtrace` dans psb-core et rapporte les drops.
//! Outil de développement (ligne de commande), non distribué aux utilisateurs.

mod beats;
mod reference;

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;
use psb_core::{
    AnalysisFrame, AnalysisSettings, Analyzer, HOP, N_BANDS, TraceHeader, TraceReader, TraceRecord,
    TraceWriter, downmix_interleaved,
};
use reference::{DropKind, ReferenceTrack, TrackReport, Verdict};

#[derive(Parser)]
#[command(about = "Rejoue des WAV ou des traces dans le cœur d'analyse PreShowBeat")]
struct Args {
    /// Fichiers WAV ou traces .psbtrace
    #[arg(required = true)]
    inputs: Vec<PathBuf>,
    #[arg(long)]
    sensitivity: Option<f32>,
    #[arg(long)]
    drop_threshold: Option<f32>,
    #[arg(long)]
    smoothing: Option<f32>,
    /// Écrit les trames en CSV (une seule entrée)
    #[arg(long)]
    csv: Option<PathBuf>,
    /// Compare aux drops attendus (traces uniquement)
    #[arg(long)]
    expect: Option<PathBuf>,
    /// Convertit l'unique WAV d'entrée en trace
    #[arg(long)]
    write_trace: Option<PathBuf>,
    /// Avec --write-trace : marque le début du morceau, au format "Titre|Artiste"
    #[arg(long, requires = "write_trace")]
    track: Option<String>,
    /// Avec --write-trace : ne garde que les N premières secondes du WAV
    #[arg(long, requires = "write_trace")]
    max_seconds: Option<f32>,
    /// Balaye les réglages (exige --expect) et indique la meilleure combinaison
    #[arg(long, requires = "expect")]
    sweep: bool,
    /// Rapport de beats (exige --expect) : onsets et plus long silence dans les 20 s qui
    /// suivent chaque drop important, aux sensibilités 0,2, 0,5 et 0,8
    #[arg(long, requires = "expect")]
    beats: bool,
}

/// Début d'un morceau dans une trace.
struct Segment {
    title: String,
    artist: String,
    start_ms: u64,
}

fn fmt_time(ms: u64) -> String {
    // Arrondi au dixième avant le découpage : 59,96 s s'affiche 01:00.0, jamais 00:60.0.
    let tenths = (ms + 50) / 100;
    format!(
        "{:02}:{:02}.{}",
        tenths / 600,
        (tenths % 600) / 10,
        tenths % 10
    )
}

fn is_trace(path: &Path) -> std::io::Result<bool> {
    let mut magic = [0u8; 4];
    let n = File::open(path)?.read(&mut magic)?;
    Ok(n == 4 && &magic == b"PSBT")
}

/// Nom de fichier seul (jamais de chemin complet à l'écran).
fn short(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| "?".into(), |n| n.to_string_lossy().into_owned())
}

/// WAV → (fréquence, échantillons mono).
fn load_wav(path: &Path) -> Result<(u32, Vec<f32>), String> {
    let mut reader = hound::WavReader::open(path).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>(),
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
            reader
                .samples::<i32>()
                .map(|s| s.map(|v| v as f32 * scale))
                .collect()
        }
    }
    .map_err(|e| e.to_string())?;
    let mut mono = Vec::with_capacity(interleaved.len() / spec.channels.max(1) as usize);
    downmix_interleaved(&interleaved, spec.channels, &mut mono);
    Ok((spec.sample_rate, mono))
}

fn run_wav(path: &Path, settings: AnalysisSettings) -> Result<Vec<AnalysisFrame>, String> {
    let (sample_rate, mono) = load_wav(path)?;
    let mut a = Analyzer::new(sample_rate, settings);
    let mut frames = Vec::new();
    a.push_samples(&mono, |_, f| frames.push(f.clone()));
    Ok(frames)
}

fn run_trace(
    path: &Path,
    settings: AnalysisSettings,
) -> Result<(Vec<AnalysisFrame>, Vec<Segment>), String> {
    let file = BufReader::new(File::open(path).map_err(|e| e.to_string())?);
    let (mut reader, header) = TraceReader::new(file).map_err(|e| e.to_string())?;
    let mut a = Analyzer::new(header.sample_rate, settings);
    let mut frames: Vec<AnalysisFrame> = Vec::new();
    let mut segments = Vec::new();
    let hop_ms = header.hop as f64 * 1000.0 / header.sample_rate as f64;
    while let Some(rec) = reader.next_record().map_err(|e| e.to_string())? {
        match rec {
            TraceRecord::Hop(raw) => frames.push(a.process_raw(&raw)),
            TraceRecord::TrackChanged { title, artist } => {
                a.on_track_changed();
                let start_ms = (frames.len() as f64 * hop_ms) as u64;
                segments.push(Segment {
                    title,
                    artist,
                    start_ms,
                });
            }
            TraceRecord::Paused | TraceRecord::Resumed => {}
        }
    }
    Ok((frames, segments))
}

/// WAV → trace équivalente ; `track` = (titre, artiste) inséré à t = 0 ;
/// `max_seconds` tronque le WAV (fixtures limitées à l'horizon d'évaluation).
fn write_trace(
    wav: &Path,
    out: &Path,
    track: Option<(&str, &str)>,
    max_seconds: Option<f32>,
    settings: AnalysisSettings,
) -> Result<usize, String> {
    let (sample_rate, mut mono) = load_wav(wav)?;
    if let Some(secs) = max_seconds {
        mono.truncate((secs.max(0.0) as f64 * sample_rate as f64) as usize);
    }
    let file = BufWriter::new(File::create(out).map_err(|e| e.to_string())?);
    let header = TraceHeader {
        sample_rate,
        hop: HOP as u32,
        n_bands: N_BANDS as u16,
    };
    let mut w = TraceWriter::new(file, &header).map_err(|e| e.to_string())?;
    if let Some((title, artist)) = track {
        w.write(&TraceRecord::TrackChanged {
            title: title.into(),
            artist: artist.into(),
        })
        .map_err(|e| e.to_string())?;
    }
    let mut a = Analyzer::new(sample_rate, settings);
    let mut hops = 0usize;
    let mut err = None;
    a.push_samples(&mono, |raw, _| {
        if err.is_none() {
            match w.write(&TraceRecord::Hop(raw.clone())) {
                Ok(()) => hops += 1,
                Err(e) => err = Some(e.to_string()),
            }
        }
    });
    if let Some(e) = err {
        return Err(e);
    }
    w.finish()
        .and_then(|mut f| f.flush())
        .map_err(|e| e.to_string())?;
    Ok(hops)
}

fn write_csv(path: &Path, frames: &[AnalysisFrame]) -> std::io::Result<()> {
    let mut w = BufWriter::new(File::create(path)?);
    writeln!(w, "t_ms,bass,mid,high,energy,beat,state,drop_intensity")?;
    for f in frames {
        let state = format!("{:?}", f.state).to_lowercase();
        let drop = f
            .drop
            .map(|d| format!("{:.3}", d.intensity))
            .unwrap_or_default();
        writeln!(
            w,
            "{},{:.4},{:.4},{:.4},{:.4},{:.4},{state},{drop}",
            f.t_ms, f.bass, f.mid, f.high, f.energy, f.beat
        )?;
    }
    w.flush()
}

/// Pour chaque morceau de la trace : référence trouvée (ou non), libellé, évaluation.
fn evaluate_segments<'a>(
    refs: &'a [ReferenceTrack],
    frames: &[AnalysisFrame],
    segments: &[Segment],
) -> Vec<(Option<&'a ReferenceTrack>, String, TrackReport)> {
    segments
        .iter()
        .enumerate()
        .map(|(i, seg)| {
            let end_ms = segments.get(i + 1).map_or(u64::MAX, |s| s.start_ms);
            let detected: Vec<f32> = frames
                .iter()
                .filter_map(|f| f.drop.map(|d| d.t_ms))
                .filter(|&t| t >= seg.start_ms && t < end_ms)
                .map(|t| (t - seg.start_ms) as f32 / 1000.0)
                .collect();
            let track = reference::find_track(refs, &seg.title, &seg.artist);
            let report = match track {
                Some(t) => reference::evaluate(t, &detected),
                None => TrackReport {
                    verdicts: Vec::new(),
                    unexpected_s: Vec::new(),
                },
            };
            (track, format!("« {} » — {}", seg.title, seg.artist), report)
        })
        .collect()
}

/// Affiche l'évaluation ; renvoie (conforme, nombre de morceaux évalués).
fn report_expectations(
    refs: &[ReferenceTrack],
    frames: &[AnalysisFrame],
    segments: &[Segment],
) -> (bool, usize) {
    let mut ok = true;
    let mut evaluated = 0usize;
    for (track, label, r) in evaluate_segments(refs, frames, segments) {
        let Some(track) = track else {
            println!("\n{label} : morceau sans référence");
            continue;
        };
        println!("\n« {} » — {}", track.title, track.artist);
        for v in &r.verdicts {
            match v {
                Verdict::Ok {
                    expected_s,
                    found_s,
                } => {
                    println!(
                        "  OK                attendu {expected_s:5.1} s, trouvé {found_s:5.1} s"
                    )
                }
                Verdict::Missed { expected_s } => {
                    println!("  MANQUÉ            attendu {expected_s:5.1} s")
                }
                Verdict::OptionalAbsent { expected_s } => {
                    println!("  optionnel absent  attendu {expected_s:5.1} s")
                }
            }
        }
        for t in &r.unexpected_s {
            println!("  INATTENDU         drop à {t:5.1} s");
        }
        ok &= r.passed();
        evaluated += 1;
    }
    (ok, evaluated)
}

/// Bilan d'une combinaison de réglages sur toutes les traces.
#[derive(Default, Clone, Copy)]
struct Tally {
    majors_found: usize,
    majors: usize,
    optionals_found: usize,
    optionals: usize,
    unexpected: usize,
}

fn tally(
    refs: &[ReferenceTrack],
    inputs: &[PathBuf],
    settings: AnalysisSettings,
) -> Result<Tally, String> {
    let mut t = Tally::default();
    for input in inputs {
        let (frames, segments) = run_trace(input, settings)?;
        for (track, _, report) in evaluate_segments(refs, &frames, &segments) {
            let Some(track) = track else { continue };
            for (expected, verdict) in track.drops.iter().zip(&report.verdicts) {
                let found = matches!(verdict, Verdict::Ok { .. }) as usize;
                if expected.optional {
                    t.optionals += 1;
                    t.optionals_found += found;
                } else {
                    t.majors += 1;
                    t.majors_found += found;
                }
            }
            t.unexpected += report.unexpected_s.len();
        }
    }
    Ok(t)
}

/// Balaye drop_threshold ∈ {0.0 … 1.0} × sensitivity ∈ {0.3, 0.5, 0.7}.
/// Rang : moins d'inattendus, puis plus de majeurs, puis plus d'optionnels,
/// puis la combinaison la plus proche des réglages par défaut.
fn sweep(refs: &[ReferenceTrack], inputs: &[PathBuf], smoothing: f32) -> Result<(), String> {
    let defaults = AnalysisSettings::default();
    let mut best: Option<(Tally, f32, f32, f32)> = None;
    for step in 0..=10 {
        let dt = step as f32 / 10.0;
        for sens in [0.3f32, 0.5, 0.7] {
            let settings = AnalysisSettings {
                sensitivity: sens,
                drop_threshold: dt,
                smoothing,
            };
            let t = tally(refs, inputs, settings)?;
            println!(
                "dt={dt:.1} sens={sens:.1}  majeurs {}/{}  inattendus {}  optionnels {}/{}",
                t.majors_found, t.majors, t.unexpected, t.optionals_found, t.optionals
            );
            let distance =
                (dt - defaults.drop_threshold).abs() + (sens - defaults.sensitivity).abs();
            let better = match &best {
                None => true,
                Some((b, _, _, bd)) => (
                    std::cmp::Reverse(t.unexpected),
                    t.majors_found,
                    t.optionals_found,
                )
                    .cmp(&(
                        std::cmp::Reverse(b.unexpected),
                        b.majors_found,
                        b.optionals_found,
                    ))
                    .then(bd.total_cmp(&distance))
                    .is_gt(),
            };
            if better {
                best = Some((t, dt, sens, distance));
            }
        }
    }
    if let Some((_, dt, sens, _)) = best {
        println!("meilleure : dt={dt:.1} sens={sens:.1}");
    }
    Ok(())
}

/// Durée observée après chaque drop important.
const BEAT_WINDOW_MS: u64 = 20_000;

/// Fenêtres `[drop, drop + 20 s]` des drops importants, bornées à la fin du morceau.
fn beat_windows(refs: &[ReferenceTrack], segments: &[Segment]) -> Vec<(u64, u64)> {
    let mut windows = Vec::new();
    for (i, seg) in segments.iter().enumerate() {
        let end = segments.get(i + 1).map_or(u64::MAX, |s| s.start_ms);
        let Some(track) = reference::find_track(refs, &seg.title, &seg.artist) else {
            continue;
        };
        for d in track.drops.iter().filter(|d| d.kind == DropKind::Major) {
            let at = seg.start_ms + (d.at_s * 1000.0) as u64;
            windows.push((at, (at + BEAT_WINDOW_MS).min(end)));
        }
    }
    windows
}

fn beats(
    refs: &[ReferenceTrack],
    inputs: &[PathBuf],
    base: AnalysisSettings,
) -> Result<(), String> {
    for input in inputs {
        println!("\n== {} ==", short(input));
        for sensitivity in [0.2f32, 0.5, 0.8] {
            let settings = AnalysisSettings {
                sensitivity,
                ..base
            };
            let (frames, segments) = run_trace(input, settings)?;
            let windows = beat_windows(refs, &segments);
            let r = beats::beat_report(&frames, &windows);
            let total = frames.iter().filter(|f| f.beat >= 1.0).count();
            println!(
                "sens={sensitivity:.1}  fenêtres {}  onsets {:4}  plus long silence {:5.1} s  (onsets sur toute la trace : {total})",
                windows.len(),
                r.onsets,
                r.longest_gap_ms as f32 / 1000.0
            );
        }
    }
    Ok(())
}

fn load_refs(path: &Path) -> Result<Vec<ReferenceTrack>, String> {
    std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|t| reference::parse_reference(&t))
}

fn usage(msg: &str) -> ExitCode {
    eprintln!("{msg}");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args = Args::parse();
    let d = AnalysisSettings::default();
    let settings = AnalysisSettings {
        sensitivity: args.sensitivity.unwrap_or(d.sensitivity),
        drop_threshold: args.drop_threshold.unwrap_or(d.drop_threshold),
        smoothing: args.smoothing.unwrap_or(d.smoothing),
    };
    let mut kinds = Vec::with_capacity(args.inputs.len());
    for input in &args.inputs {
        match is_trace(input) {
            Ok(t) => kinds.push(t),
            Err(e) => return usage(&format!("impossible de lire {} : {e}", short(input))),
        }
    }

    if let Some(out) = &args.write_trace {
        if args.inputs.len() != 1 || kinds[0] {
            return usage("--write-trace attend exactement un fichier WAV en entrée");
        }
        let track = match args.track.as_deref().map(|t| t.split_once('|')) {
            None => None,
            Some(Some((title, artist))) => Some((title.trim(), artist.trim())),
            Some(None) => return usage("--track attend le format \"Titre|Artiste\""),
        };
        return match write_trace(&args.inputs[0], out, track, args.max_seconds, settings) {
            Ok(hops) => {
                println!("trace écrite : {} ({hops} sauts)", short(out));
                ExitCode::SUCCESS
            }
            Err(e) => usage(&format!("erreur : {e}")),
        };
    }
    if args.expect.is_some() && kinds.iter().any(|t| !t) {
        return usage(
            "--expect nécessite des traces (.psbtrace) : un WAV ne contient pas de changement de morceau",
        );
    }
    if args.csv.is_some() && args.inputs.len() != 1 {
        return usage("--csv attend une seule entrée");
    }
    let refs = match args.expect.as_deref().map(load_refs).transpose() {
        Ok(r) => r,
        Err(e) => return usage(&format!("fichier d'attentes invalide : {e}")),
    };
    if args.beats {
        return match beats(&refs.unwrap_or_default(), &args.inputs, settings) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => usage(&format!("erreur : {e}")),
        };
    }
    if args.sweep {
        return match sweep(&refs.unwrap_or_default(), &args.inputs, settings.smoothing) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => usage(&format!("erreur : {e}")),
        };
    }

    let mut ok = true;
    let mut evaluated = 0usize;
    for (input, &trace) in args.inputs.iter().zip(&kinds) {
        if args.inputs.len() > 1 {
            println!("\n== {} ==", short(input));
        }
        let result = if trace {
            run_trace(input, settings)
        } else {
            run_wav(input, settings).map(|f| (f, Vec::new()))
        };
        let (frames, segments) = match result {
            Ok(r) => r,
            Err(e) => return usage(&format!("erreur ({}) : {e}", short(input))),
        };
        for f in &frames {
            if let Some(d) = f.drop {
                println!("drop  t={}  intensity={:.2}", fmt_time(d.t_ms), d.intensity);
            }
        }
        if let Some(csv) = &args.csv
            && let Err(e) = write_csv(csv, &frames)
        {
            return usage(&format!("écriture CSV impossible : {e}"));
        }
        if let Some(refs) = &refs {
            let (o, n) = report_expectations(refs, &frames, &segments);
            ok &= o;
            evaluated += n;
        }
    }
    if refs.is_some() && evaluated == 0 {
        println!("\nÉCHEC : aucun morceau de référence évalué dans cette trace");
        return ExitCode::from(1);
    }
    if !ok {
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::fmt_time;

    #[test]
    fn fmt_time_never_shows_60_seconds() {
        assert_eq!(fmt_time(59_960), "01:00.0");
        assert_eq!(fmt_time(28_340), "00:28.3");
    }
}
