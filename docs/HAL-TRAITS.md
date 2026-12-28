# HAL Traits

`attos-hal` is the hardware abstraction layer foundation crate: the small set of
traits every Atto device driver and the kernel agree on, plus deterministic fake
implementations used by the simulator, tests and examples.

Conventions follow the fleet-wide rules in `PLAN.md`: zero external dependencies,
edition 2021, reject-not-wrap error reporting, and receipts (PASS/FAIL/…) rather
than silent success.

## Traits

| Trait | Purpose | Notes |
| --- | --- | --- |
| `Clock` | `now()` and `advance(delta)` | `advance` returns `Option<u64>` — overflow is rejected, never wrapped |
| `Uart` | byte I/O with fixed buffers | full TX buffer is a short write (`n < len`), not an error variant |
| `Console` | line-framed output on top of `Uart` | `write_line` appends the newline itself |
| `Device` | marker for table registration | object-safe; only behaviour is a defaulted `describe()` label |

## Device table

`DeviceTable` maps `&'a str` names to `&mut dyn Device` behind a fixed capacity
(`N_DEVICES = 8`), with no allocation:

- `insert` rejects `Duplicate` names and `Full` capacity explicitly
  (`DeviceError::{NotFound, Duplicate, Full}`) — nothing is wrapped.
- `get` / `get_mut` return `Result<…, DeviceError>`; a missing name is
  `NotFound`, never a panic.
- Devices are distinguished by behaviour: tests assert on `describe()` and the
  effect of calls (e.g. `FakeClock::now`), not on pointer identity.

## Fakes

- `FakeClock::new(start)` — deterministic; only moves via `Clock::advance`, and
  `advance` past `u64::MAX` returns `None` (reject, don't wrap).
- `FakeUart::new()` — separate fixed-size TX and RX FIFOs; `tx_bytes` /
  `read_byte` let tests observe exactly what a driver emitted.
- `LineConsole::new(&mut uart)` — composes `Console` over any `Uart`; a short
  write mid-line writes no newline, so framing failures are observable.

## Status

Foundation only. Real drivers (QEMU device models, see the drivers repo) attach
to these traits; a model check here is not an implementation proof — the
evidence class for HAL work is the receipt emitted by the conformance suite.