//! psb-replay : rejoue un WAV ou une trace `.psbtrace` dans psb-core et rapporte les drops.
//! Outil de développement (ligne de commande), non distribué aux utilisateurs.

mod reference;

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;
use psb_core::{
    AnalysisFrame, AnalysisSettings, Analyzer, TraceReader, TraceRecord, downmix_interleaved,
};
use reference::{ReferenceTrack, Verdict};

#[derive(Parser)]
#[command(about = "Rejoue un WAV ou une trace dans le cœur d'analyse PreShowBeat")]
struct Args {
    /// Fichier WAV ou trace .psbtrace
    input: PathBuf,
    #[arg(long)]
    sensitivity: Option<f32>,
    #[arg(long)]
    drop_threshold: Option<f32>,
    #[arg(long)]
    smoothing: Option<f32>,
    /// Écrit les trames en CSV
    #[arg(long)]
    csv: Option<PathBuf>,
    /// Compare aux drops attendus (trace uniquement)
    #[arg(long)]
    expect: Option<PathBuf>,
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

fn run_wav(path: &Path, settings: AnalysisSettings) -> Result<Vec<AnalysisFrame>, String> {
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
    let mut a = Analyzer::new(spec.sample_rate, settings);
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

/// Évalue chaque morceau de la trace ; renvoie vrai si tout est conforme
/// et qu'au moins un morceau de référence a été évalué.
fn report_expectations(
    refs: &[ReferenceTrack],
    frames: &[AnalysisFrame],
    segments: &[Segment],
) -> bool {
    let mut ok = true;
    let mut evaluated = 0usize;
    for (i, seg) in segments.iter().enumerate() {
        let end_ms = segments.get(i + 1).map_or(u64::MAX, |s| s.start_ms);
        let Some(track) = reference::find_track(refs, &seg.title, &seg.artist) else {
            println!(
                "\n« {} » — {} : morceau sans référence",
                seg.title, seg.artist
            );
            continue;
        };
        let detected: Vec<f32> = frames
            .iter()
            .filter_map(|f| f.drop.map(|d| d.t_ms))
            .filter(|&t| t >= seg.start_ms && t < end_ms)
            .map(|t| (t - seg.start_ms) as f32 / 1000.0)
            .collect();
        let r = reference::evaluate(track, &detected);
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
    if evaluated == 0 {
        println!("\nÉCHEC : aucun morceau de référence évalué dans cette trace");
        return false;
    }
    ok
}

fn main() -> ExitCode {
    let args = Args::parse();
    let d = AnalysisSettings::default();
    let settings = AnalysisSettings {
        sensitivity: args.sensitivity.unwrap_or(d.sensitivity),
        drop_threshold: args.drop_threshold.unwrap_or(d.drop_threshold),
        smoothing: args.smoothing.unwrap_or(d.smoothing),
    };
    let trace = match is_trace(&args.input) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("impossible de lire {} : {e}", args.input.display());
            return ExitCode::from(2);
        }
    };
    if args.expect.is_some() && !trace {
        eprintln!(
            "--expect nécessite une trace (.psbtrace) : un WAV ne contient pas de changement de morceau"
        );
        return ExitCode::from(2);
    }
    let result = if trace {
        run_trace(&args.input, settings)
    } else {
        run_wav(&args.input, settings).map(|f| (f, Vec::new()))
    };
    let (frames, segments) = match result {
        Ok(r) => r,
        Err(e) => {
            eprintln!("erreur : {e}");
            return ExitCode::from(2);
        }
    };

    for f in &frames {
        if let Some(d) = f.drop {
            println!("drop  t={}  intensity={:.2}", fmt_time(d.t_ms), d.intensity);
        }
    }
    if let Some(csv) = &args.csv
        && let Err(e) = write_csv(csv, &frames)
    {
        eprintln!("écriture CSV impossible : {e}");
        return ExitCode::from(2);
    }
    if let Some(path) = &args.expect {
        let refs = match std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|t| reference::parse_reference(&t))
        {
            Ok(r) => r,
            Err(e) => {
                eprintln!("fichier d'attentes invalide : {e}");
                return ExitCode::from(2);
            }
        };
        if !report_expectations(&refs, &frames, &segments) {
            return ExitCode::from(1);
        }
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
