//! Which of two ways is faster on this PC, found out while one plays (asynchronous compute: [`super::held`]).
//!
//! What a card gains by computing beside its graphics queue goes by its make and its size, and the measurements we have are of a few (22.67 ms a frame
//! against 23.85, RTX 4080). So the engine draws a stretch one way, two the other, and one the first way again, twice over: a street that grows fuller
//! meanwhile counts for both. What it is by itself stays unless the other one is clearly faster. `LARP_PC_ASYNC_TRY=0`: it stays without a look.
use std::time::Duration;

/// How long a stretch is, and what of it does not count, as the engine still changes over.
const STRETCH: Duration = Duration::from_secs(12);
const SETTLES: Duration = Duration::from_secs(2);
/// When play has gone on for so long: before, everything is still being loaded.
const LATER: Duration = Duration::from_secs(20);
const TURNS: [bool; 8] = [true, false, false, true, true, false, false, true];
/// A frame that took longer waited for something else.
const HITCH: Duration = Duration::from_millis(100);
/// The other way has to be so much faster.
const CLEARLY: f64 = 0.02;

#[derive(Default)]
pub(super) struct Tries {
    played: Duration,
    /// How far it is in the stretch, which one it is, and its frames in milliseconds.
    at: Duration,
    turn: usize,
    frames: Vec<f32>,
    /// The usual frame of each stretch.
    usual: Vec<f64>,
    pub(super) said: Option<bool>,
}

/// What came of it: milliseconds with and without, and whether it stays on.
#[derive(Debug, PartialEq)]
pub(super) struct Found {
    pub(super) with: f64,
    pub(super) without: f64,
    pub(super) stays: bool,
}

impl Tries {
    /// A frame of the world took `took`. Whether the next one is drawn that way, and once what was found.
    pub(super) fn frame(&mut self, took: Duration) -> (bool, Option<Found>) {
        if let Some(said) = self.said {
            return (said, None);
        }
        if took > HITCH {
            return (TURNS[self.turn], None);
        }
        self.played += took;
        if self.played < LATER {
            return (TURNS[0], None);
        }
        self.at += took;
        if self.at >= SETTLES {
            self.frames.push(took.as_secs_f32() * 1000.0);
        }
        if self.at >= STRETCH {
            self.frames.sort_by(f32::total_cmp);
            // (The mean of the middle half: a median alone jumps where frames come at two paces.)
            let middle = &self.frames[self.frames.len() / 4..(self.frames.len() * 3 / 4).max(1)];
            self.usual.push(middle.iter().map(|ms| f64::from(*ms)).sum::<f64>() / middle.len() as f64);
            self.frames.clear();
            (self.at, self.turn) = (Duration::ZERO, self.turn + 1);
        }
        if self.turn < TURNS.len() {
            return (TURNS[self.turn], None);
        }
        let mean = |way: bool| self.usual.iter().zip(TURNS).filter(|(_, on)| *on == way).map(|(ms, _)| ms).sum::<f64>() / 4.0;
        let (with, without) = (mean(true), mean(false));
        let stays = without >= with * (1.0 - CLEARLY);
        self.said = Some(stays);
        (stays, Some(Found { with, without, stays }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays with frames that take `ms(way, seconds played)`.
    fn plays(ms: impl Fn(bool, f64) -> f64) -> (Found, usize, f64) {
        let (mut tries, mut way, mut turns, mut played) = (Tries::default(), true, 0, 0.0);
        loop {
            let took = ms(way, played);
            played += took / 1000.0;
            let (next, found) = tries.frame(Duration::from_secs_f64(took / 1000.0));
            turns += usize::from(next != way);
            way = next;
            if let Some(found) = found {
                assert_eq!(tries.frame(Duration::from_millis(5)), (found.stays, None), "it is settled");
                return (found, turns, played);
            }
            assert!(played < 200.0);
        }
    }

    #[test]
    fn the_faster_way_stays() {
        let (found, turns, played) = plays(|on, _| if on { 28.0 } else { 29.5 });
        assert!(found.stays && (found.with - 28.0).abs() < 0.01 && (found.without - 29.5).abs() < 0.01, "{found:?}");
        assert_eq!(turns, 4, "the engine changes over no more often than that");
        assert!((115.0..120.0).contains(&played));
        assert!(!plays(|on, _| if on { 30.0 } else { 28.0 }).0.stays);
        assert!(plays(|on, _| if on { 28.2 } else { 28.0 }).0.stays, "as good as the same");
    }

    #[test]
    fn a_street_that_grows_fuller_counts_for_neither() {
        let (found, ..) = plays(|on, at| 25.0 + at / 15.0 + if on { 0.0 } else { 1.0 });
        assert!((found.without - found.with - 1.0).abs() < 0.15, "{found:?}");
        // Nor do frames that waited for something.
        let n = std::cell::Cell::new(0);
        let (found, ..) = plays(|on, _| {
            n.set(n.get() + 1);
            if n.get() % 50 == 0 && on { 180.0 } else { 25.0 }
        });
        assert!((found.with - 25.0).abs() < 0.01 && found.stays);
    }
}
