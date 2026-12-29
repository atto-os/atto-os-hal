//! Integration: hal's `Clock` trait against attos-time's `TickClock`.
//!
//! `TickClock` is the fleet's monotonic tick source; `hal::Clock` is
//! the device-facing trait. Adapting `TickClock` to `Clock` must
//! preserve both crates' reject-not-wrap semantics: overflow returns
//! `None` (hal) / `Err` (time) and leaves the clock untouched, and
//! `advance_to` rejects past ticks.

use attos_hal::{Clock, FakeClock};
use attos_time::{Tick, TickClock};

struct TickClockAdapter(TickClock);

impl Clock for TickClockAdapter {
    fn now(&self) -> u64 {
        self.0.now().get()
    }
    fn advance(&mut self, delta: u64) -> Option<u64> {
        self.0.advance(delta).ok().map(Tick::get)
    }
}

#[test]
fn adapter_matches_fake_clock_on_a_sequence() {
    let mut fake = FakeClock::new(0);
    let mut adapter = TickClockAdapter(TickClock::new());
    for delta in [5u64, 7, 0, 12] {
        assert_eq!(fake.advance(delta), adapter.advance(delta));
        assert_eq!(fake.now(), adapter.now());
    }
    assert_eq!(adapter.now(), 24);
}

#[test]
fn overflow_rejects_without_wrapping_in_both() {
    let mut fake = FakeClock::new(u64::MAX - 1);
    assert_eq!(fake.advance(2), None);
    assert_eq!(fake.now(), u64::MAX - 1);

    let mut clock = TickClock::new();
    clock.advance(u64::MAX - 1).unwrap();
    assert!(clock.advance(2).is_err());
    assert_eq!(clock.now(), Tick::new(u64::MAX - 1));

    let mut adapter = TickClockAdapter(clock);
    assert_eq!(adapter.advance(2), None);
    assert_eq!(adapter.now(), u64::MAX - 1);
    // The last tick is still reachable exactly.
    assert_eq!(adapter.advance(1), Some(u64::MAX));
}

#[test]
fn advance_to_rejects_past_ticks() {
    let mut clock = TickClock::new();
    clock.advance(50).unwrap();
    assert!(clock.advance_to(Tick::new(49)).is_err());
    assert_eq!(clock.now(), Tick::new(50));
    assert_eq!(clock.advance_to(Tick::new(50)).unwrap(), Tick::new(50));
    assert_eq!(clock.advance_to(Tick::new(51)).unwrap(), Tick::new(51));
}
