//! Morceaux de référence et comparaison avec les drops détectés.

use serde::Deserialize;

/// Tolérance de correspondance entre un drop attendu et un drop détecté.
pub const TOLERANCE_S: f32 = 1.5;
/// Seules les 90 premières secondes d'un morceau sont évaluées.
pub const HORIZON_S: f32 = 90.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DropKind {
    Light,
    Major,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExpectedDrop {
    pub at_s: f32,
    pub kind: DropKind,
    pub optional: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceTrack {
    pub title: String,
    pub artist: String,
    pub drops: Vec<ExpectedDrop>,
}

/// Verdict pour un drop attendu.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Ok { expected_s: f32, found_s: f32 },
    Missed { expected_s: f32 },
    OptionalAbsent { expected_s: f32 },
}

/// Résultat de l'évaluation d'un morceau.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackReport {
    pub verdicts: Vec<Verdict>,
    /// Drops détectés dans l'horizon sans drop attendu correspondant.
    pub unexpected_s: Vec<f32>,
}

impl TrackReport {
    pub fn passed(&self) -> bool {
        self.unexpected_s.is_empty()
            && !self
                .verdicts
                .iter()
                .any(|v| matches!(v, Verdict::Missed { .. }))
    }
}

/// « m:ss » ou « m:ss.d » → secondes.
pub fn parse_mmss(s: &str) -> Result<f32, String> {
    let (m, sec) = s
        .split_once(':')
        .ok_or_else(|| format!("« {s} » : format m:ss attendu"))?;
    let m: u32 = m
        .trim()
        .parse()
        .map_err(|_| format!("« {s} » : minutes invalides"))?;
    let sec: f32 = sec
        .trim()
        .parse()
        .map_err(|_| format!("« {s} » : secondes invalides"))?;
    if !(0.0..60.0).contains(&sec) {
        return Err(format!("« {s} » : secondes hors de [0, 60["));
    }
    Ok(m as f32 * 60.0 + sec)
}

#[derive(Deserialize)]
struct RawFile {
    track: Vec<RawTrack>,
}

#[derive(Deserialize)]
struct RawTrack {
    title: String,
    artist: String,
    drops: Vec<RawDrop>,
}

#[derive(Deserialize)]
struct RawDrop {
    at: String,
    kind: DropKind,
    #[serde(default)]
    optional: bool,
}

/// Lit le fichier d'attentes (`[[track]]`).
pub fn parse_reference(toml_text: &str) -> Result<Vec<ReferenceTrack>, String> {
    let raw: RawFile = toml::from_str(toml_text).map_err(|e| e.to_string())?;
    raw.track
        .into_iter()
        .map(|t| {
            let drops = t
                .drops
                .into_iter()
                .map(|d| {
                    Ok(ExpectedDrop {
                        at_s: parse_mmss(&d.at)?,
                        kind: d.kind,
                        optional: d.optional,
                    })
                })
                .collect::<Result<_, String>>()?;
            Ok(ReferenceTrack {
                title: t.title,
                artist: t.artist,
                drops,
            })
        })
        .collect()
}

/// Morceau de référence correspondant au titre et aux artistes publiés par le lecteur :
/// titre égal sans tenir compte de la casse, artiste attendu contenu dans la chaîne d'artistes.
pub fn find_track<'a>(
    refs: &'a [ReferenceTrack],
    title: &str,
    artists: &str,
) -> Option<&'a ReferenceTrack> {
    let title = title.trim().to_lowercase();
    let artists = artists.to_lowercase();
    refs.iter()
        .find(|r| r.title.to_lowercase() == title && artists.contains(&r.artist.to_lowercase()))
}

/// Compare les drops détectés (secondes depuis le début du morceau) aux attentes.
pub fn evaluate(track: &ReferenceTrack, detected_s: &[f32]) -> TrackReport {
    let in_horizon: Vec<f32> = detected_s
        .iter()
        .copied()
        .filter(|&t| t < HORIZON_S)
        .collect();
    let mut used = vec![false; in_horizon.len()];
    let verdicts = track
        .drops
        .iter()
        .map(|e| {
            let best = in_horizon
                .iter()
                .enumerate()
                .filter(|(i, t)| !used[*i] && (*t - e.at_s).abs() <= TOLERANCE_S)
                .min_by(|a, b| (a.1 - e.at_s).abs().total_cmp(&(b.1 - e.at_s).abs()));
            match best {
                Some((i, &t)) => {
                    used[i] = true;
                    Verdict::Ok {
                        expected_s: e.at_s,
                        found_s: t,
                    }
                }
                None if e.optional => Verdict::OptionalAbsent { expected_s: e.at_s },
                None => Verdict::Missed { expected_s: e.at_s },
            }
        })
        .collect();
    let unexpected_s = in_horizon
        .iter()
        .zip(&used)
        .filter(|(_, u)| !**u)
        .map(|(t, _)| *t)
        .collect();
    TrackReport {
        verdicts,
        unexpected_s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFERENCE: &str = include_str!("../../../crates/psb-core/tests/reference-tracks.toml");

    #[test]
    fn parses_minutes_seconds() {
        assert_eq!(parse_mmss("0:42"), Ok(42.0));
        assert_eq!(parse_mmss("1:05.5"), Ok(65.5));
        assert!(parse_mmss("42").is_err());
        assert!(parse_mmss("0:7x").is_err());
    }

    #[test]
    fn parses_reference_file() {
        let refs = parse_reference(REFERENCE).unwrap();
        assert_eq!(refs.len(), 4);
        assert_eq!(refs[0].drops.len(), 2);
        assert_eq!(
            refs[0].drops[0],
            ExpectedDrop {
                at_s: 10.0,
                kind: DropKind::Light,
                optional: true
            }
        );
        assert!(!refs[1].drops[0].optional);
    }

    #[test]
    fn matches_player_metadata_loosely() {
        let refs = parse_reference(REFERENCE).unwrap();
        let t = find_track(&refs, "starly (Slowed)", "LONOWN, riserayss").unwrap();
        assert_eq!(t.title, "Starly (Slowed)");
        assert!(find_track(&refs, "Loop", "Someone Else").is_none());
    }

    #[test]
    fn evaluates_hits_misses_and_extras() {
        let refs = parse_reference(REFERENCE).unwrap();
        let starly = &refs[0];
        let r = evaluate(starly, &[41.0]);
        assert_eq!(
            r.verdicts,
            vec![
                Verdict::OptionalAbsent { expected_s: 10.0 },
                Verdict::Ok {
                    expected_s: 42.0,
                    found_s: 41.0
                }
            ]
        );
        assert!(r.passed());

        let r = evaluate(starly, &[30.0, 95.0]);
        assert_eq!(r.unexpected_s, vec![30.0]);
        assert!(r.verdicts.contains(&Verdict::Missed { expected_s: 42.0 }));
        assert!(!r.passed());
    }
}
