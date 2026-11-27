//! Décimation des trames d'analyse (~94/s) vers 60/s, sans perdre de beat ni de drop.

use psb_core::AnalysisFrame;

use crate::protocol::FrameMsg;

pub struct Decimated {
    pub frame: Option<FrameMsg>,
    /// `(t_ms, intensité)` d'un drop, transmis immédiatement.
    pub drop: Option<(u64, f32)>,
}

pub struct Decimator {
    interval_ms: f64,
    next_due: Option<f64>,
    last_t: Option<u64>,
    beat_max: f32,
}

impl Decimator {
    pub fn new(rate_hz: u32) -> Self {
        Decimator {
            interval_ms: 1000.0 / rate_hz.max(1) as f64,
            next_due: None,
            last_t: None,
            beat_max: 0.0,
        }
    }

    pub fn push(&mut self, f: &AnalysisFrame) -> Decimated {
        // Le temps recule : nouveau moteur (changement de source), on repart de zéro.
        if self.last_t.is_some_and(|last| f.t_ms < last) {
            self.next_due = None;
            self.beat_max = 0.0;
        }
        self.last_t = Some(f.t_ms);
        self.beat_max = self.beat_max.max(f.beat);
        let t = f.t_ms as f64;
        let due = *self.next_due.get_or_insert(t);
        let frame = if t >= due {
            // Après un trou (pause de capture), on repart de t au lieu d'émettre en rafale.
            let next = due + self.interval_ms;
            self.next_due = Some(if next <= t {
                t + self.interval_ms
            } else {
                next
            });
            let mut msg = FrameMsg::from(f);
            msg.beat = self.beat_max;
            self.beat_max = 0.0;
            Some(msg)
        } else {
            None
        };
        Decimated {
            frame,
            drop: f.drop.map(|d| (d.t_ms, d.intensity)),
        }
    }
}
