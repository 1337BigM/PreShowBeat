//! Rapport de beats : nombre d'onsets et plus long silence de beats dans des fenêtres
//! données (les 20 s qui suivent chaque drop important des morceaux de référence).

use psb_core::AnalysisFrame;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BeatReport {
    pub onsets: usize,
    /// Plus long écart entre deux onsets, ou entre un bord de fenêtre et un onset.
    pub longest_gap_ms: u64,
}

/// Un onset est une trame où l'impulsion de beat vaut exactement 1.
pub fn beat_report(frames: &[AnalysisFrame], windows: &[(u64, u64)]) -> BeatReport {
    let mut report = BeatReport::default();
    for &(start, end) in windows {
        let mut previous = start;
        for f in frames {
            if f.t_ms < start || f.t_ms >= end || f.beat < 1.0 {
                continue;
            }
            report.onsets += 1;
            report.longest_gap_ms = report.longest_gap_ms.max(f.t_ms.saturating_sub(previous));
            previous = f.t_ms;
        }
        report.longest_gap_ms = report.longest_gap_ms.max(end.saturating_sub(previous));
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use psb_core::{DetectorState, N_BANDS};

    fn frame(t_ms: u64, beat: f32) -> AnalysisFrame {
        AnalysisFrame {
            t_ms,
            bands: [0; N_BANDS],
            bass: 0.0,
            mid: 0.0,
            high: 0.0,
            energy: 0.0,
            beat,
            drop: None,
            state: DetectorState::Normal,
        }
    }

    #[test]
    fn beat_report_tolerates_time_going_back() {
        // Trames dont le temps recule (changement de source dans une trace) : pas de panique.
        let frames = [frame(3_000, 1.0), frame(2_000, 1.0)];
        let r = beat_report(&frames, &[(0, 10_000)]);
        assert_eq!(r.onsets, 2);
        assert!(r.longest_gap_ms >= 3_000);
        // Fenêtre à l'envers : rien à compter, pas de panique.
        assert_eq!(beat_report(&frames, &[(5_000, 1_000)]).onsets, 0);
    }

    #[test]
    fn gap_counts_window_edges() {
        let frames = [
            frame(1_000, 0.4),
            frame(2_000, 1.0),
            frame(3_000, 1.0),
            frame(4_000, 0.9),
        ];
        let r = beat_report(&frames, &[(0, 10_000)]);
        assert_eq!(
            r,
            BeatReport {
                onsets: 2,
                longest_gap_ms: 7_000
            }
        );
    }

    #[test]
    fn window_without_onset_is_one_long_gap() {
        let r = beat_report(&[frame(500, 1.0)], &[(1_000, 3_000)]);
        assert_eq!(
            r,
            BeatReport {
                onsets: 0,
                longest_gap_ms: 2_000
            }
        );
    }

    #[test]
    fn several_windows_add_up() {
        let frames = [frame(100, 1.0), frame(5_100, 1.0)];
        let r = beat_report(&frames, &[(0, 1_000), (5_000, 6_000)]);
        assert_eq!(r.onsets, 2);
        assert_eq!(r.longest_gap_ms, 900);
    }
}
