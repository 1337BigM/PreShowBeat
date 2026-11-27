//! Compte à rebours de l'écran d'intro : machine à états pure, l'instant courant est
//! fourni par l'appelant (aucune horloge ici).

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Countdown {
    #[default]
    Idle,
    Running {
        total_ms: u64,
        started_at_ms: u64,
    },
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CountdownState {
    Idle,
    Running,
    Finished,
}

/// État vu par les clients : chacun en déduit sa fin d'après sa propre horloge.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountdownView {
    pub state: CountdownState,
    pub remaining_ms: u64,
    pub total_ms: u64,
}

impl Countdown {
    pub fn start(total_ms: u64, now_ms: u64) -> Countdown {
        Countdown::Running {
            total_ms,
            started_at_ms: now_ms,
        }
    }

    pub fn view(&self, now_ms: u64) -> CountdownView {
        match *self {
            Countdown::Idle => CountdownView {
                state: CountdownState::Idle,
                remaining_ms: 0,
                total_ms: 0,
            },
            Countdown::Running {
                total_ms,
                started_at_ms,
            } => {
                let elapsed = now_ms.saturating_sub(started_at_ms);
                let remaining_ms = total_ms.saturating_sub(elapsed);
                CountdownView {
                    state: if remaining_ms == 0 {
                        CountdownState::Finished
                    } else {
                        CountdownState::Running
                    },
                    remaining_ms,
                    total_ms,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_view_counts_down() {
        let v = Countdown::start(120_000, 1_000).view(31_000);
        assert_eq!(
            v,
            CountdownView {
                state: CountdownState::Running,
                remaining_ms: 90_000,
                total_ms: 120_000
            }
        );
    }

    #[test]
    fn finishes_at_zero() {
        let c = Countdown::start(120_000, 1_000);
        for now in [121_000, 500_000] {
            let v = c.view(now);
            assert_eq!(v.state, CountdownState::Finished);
            assert_eq!(v.remaining_ms, 0);
            assert_eq!(v.total_ms, 120_000);
        }
    }

    #[test]
    fn idle_view() {
        let v = Countdown::Idle.view(42);
        assert_eq!(
            v,
            CountdownView {
                state: CountdownState::Idle,
                remaining_ms: 0,
                total_ms: 0
            }
        );
    }

    #[test]
    fn clock_before_start_is_full_duration() {
        assert_eq!(
            Countdown::start(10_000, 5_000).view(4_000).remaining_ms,
            10_000
        );
    }
}
