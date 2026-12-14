//! The cooperative native deadline (phase 4, D9).
//!
//! The native route has no process-level time limit of its own, so long
//! loops check a wall-clock deadline as they go: histogram binning, box
//! quartiles and points, colour-scale colouring, tick and tick-label
//! loops, each `_doPlot` round and each colour bar (phase-4 review, R1). The deadline is
//! set for the current thread by [`set`] for the duration of a native
//! render; with none set, [`check`] never fails. [`crate::native::render`]
//! called with no deadline set gives itself [`NATIVE_DEADLINE`] (phase-4
//! review, R15); [`crate::Renderer`] sets the smaller of that and its
//! render time limit (R6). On expiry the render
//! stops with [`super::Failure::Deadline`]: `auto` then falls back to
//! plotly.js, and `--route native` fails with the reason
//! [`crate::router::reason::NATIVE_DEADLINE`].

use std::cell::Cell;
use std::time::{Duration, Instant};

/// The wall-clock time the native route may take, from the start of the
/// gate to the start of raster.
pub const NATIVE_DEADLINE: Duration = Duration::from_secs(10);

thread_local! {
    static DEADLINE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// The deadline passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Expired;

/// Restores the previous deadline when dropped.
#[derive(Debug)]
pub struct Guard {
    prev: Option<Instant>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        DEADLINE.with(|d| d.set(self.prev));
    }
}

/// Sets the deadline of the current thread until the guard is dropped.
pub fn set(until: Option<Instant>) -> Guard {
    let prev = DEADLINE.with(|d| d.replace(until));
    Guard { prev }
}

/// Whether the current thread has a deadline.
pub fn is_set() -> bool {
    DEADLINE.with(|d| d.get().is_some())
}

/// Whether the current thread's deadline has passed.
pub fn expired() -> bool {
    DEADLINE.with(|d| d.get().is_some_and(|t| Instant::now() >= t))
}

/// `Err(Expired)` once the deadline has passed.
pub fn check() -> Result<(), Expired> {
    if expired() {
        Err(Expired)
    } else {
        Ok(())
    }
}

/// Checks the deadline every 4096 calls, for tight loops.
#[derive(Debug, Default)]
pub struct Ticker {
    n: u32,
}

impl Ticker {
    /// Counts one step; checks the deadline on every 4096th.
    pub fn tick(&mut self) -> Result<(), Expired> {
        self.n = self.n.wrapping_add(1);
        if self.n & 0xfff == 0 {
            check()
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadline_is_per_guard() {
        assert!(check().is_ok());
        {
            let _g = set(Some(Instant::now()));
            assert_eq!(check(), Err(Expired));
            let mut t = Ticker::default();
            let fails = (0..10_000).filter(|_| t.tick().is_err()).count();
            assert_eq!(fails, 2);
            {
                let _h = set(None);
                assert!(check().is_ok());
            }
            assert!(expired());
        }
        assert!(check().is_ok());
    }
}
