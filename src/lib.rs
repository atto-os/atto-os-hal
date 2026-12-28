//! `attos-hal` — the Atto OS hardware abstraction layer.
//!
//! Core module: device traits ([`Clock`], [`Uart`], [`Console`]), a
//! deterministic [`FakeClock`] for tests, and a [`DeviceTable`] that maps
//! device ids to trait objects with explicit not-found / duplicate errors.
//!
//! Conventions:
//! - Traits are object-safe so drivers and tests can hold `&mut dyn _`.
//! - Missing and duplicate registrations are explicit errors, not panics.
//! - Model checks are not implementation proofs; a pass claim requires a
//!   nonzero number of executed tests.
//! - Receipts are PASS / FAIL / UNSUPPORTED / NOT_EXECUTED.

#![forbid(unsafe_code)]

use core::fmt;

/// Errors returned by [`DeviceTable`] operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceError {
    /// No device is registered under that id.
    NotFound,
    /// A device is already registered under that id.
    Duplicate,
    /// The table is at capacity.
    Full,
}

impl fmt::Display for DeviceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DeviceError::NotFound => write!(f, "device not found"),
            DeviceError::Duplicate => write!(f, "device already registered"),
            DeviceError::Full => write!(f, "device table is full"),
        }
    }
}

/// A monotonic time source. Implementations never go backwards and never
/// wrap in this model: `advance` uses checked addition.
pub trait Clock {
    /// Current time in ticks.
    fn now(&self) -> u64;
    /// Advance the clock by `delta` ticks. Returns the new time, or `None`
    /// on overflow (reject, do not wrap).
    fn advance(&mut self, delta: u64) -> Option<u64>;
}

/// A byte-oriented serial device.
pub trait Uart {
    /// Queue `bytes` for transmission. Returns the number accepted; a short
    /// write means the FIFO is full and the rest is rejected, not dropped
    /// silently past the count.
    fn write(&mut self, bytes: &[u8]) -> usize;
    /// Pop the next received byte, if any.
    fn read(&mut self) -> Option<u8>;
}

/// A line-oriented console built on a [`Uart`] backend.
pub trait Console {
    /// Write a line (the backend decides framing). Returns bytes written.
    fn write_line(&mut self, line: &str) -> usize;
}

/// Deterministic fake clock: starts at `start`, only moves via [`Clock::advance`].
#[derive(Debug, Clone)]
pub struct FakeClock {
    now: u64,
}

impl FakeClock {
    /// Create a fake clock starting at `start` ticks.
    pub fn new(start: u64) -> Self {
        FakeClock { now: start }
    }
}

impl Clock for FakeClock {
    fn now(&self) -> u64 {
        self.now
    }
    fn advance(&mut self, delta: u64) -> Option<u64> {
        self.now = self.now.checked_add(delta)?;
        Some(self.now)
    }
}

/// Fixed-capacity fake UART with an inbound and outbound byte buffer.
#[derive(Debug)]
pub struct FakeUart {
    tx: [u8; N_UART_BUF],
    tx_len: usize,
    rx: [u8; N_UART_BUF],
    rx_len: usize,
}

const N_UART_BUF: usize = 16;

impl FakeUart {
    /// Empty fake UART.
    pub fn new() -> Self {
        FakeUart {
            tx: [0; N_UART_BUF],
            tx_len: 0,
            rx: [0; N_UART_BUF],
            rx_len: 0,
        }
    }

    /// Queue `bytes` as if the peer sent them (available via [`Uart::read`]).
    pub fn feed_rx(&mut self, bytes: &[u8]) -> usize {
        let mut n = 0;
        for &b in bytes {
            if self.rx_len == N_UART_BUF {
                break;
            }
            self.rx[self.rx_len] = b;
            self.rx_len += 1;
            n += 1;
        }
        n
    }

    /// Bytes queued for transmission (FIFO order).
    pub fn tx_bytes(&self) -> &[u8] {
        &self.tx[..self.tx_len]
    }
}

impl Default for FakeUart {
    fn default() -> Self {
        FakeUart::new()
    }
}

impl Uart for FakeUart {
    fn write(&mut self, bytes: &[u8]) -> usize {
        let mut n = 0;
        for &b in bytes {
            if self.tx_len == N_UART_BUF {
                break; // FIFO full: short write, rest rejected
            }
            self.tx[self.tx_len] = b;
            self.tx_len += 1;
            n += 1;
        }
        n
    }
    fn read(&mut self) -> Option<u8> {
        if self.rx_len == 0 {
            return None;
        }
        let b = self.rx[0];
        for i in 0..self.rx_len - 1 {
            self.rx[i] = self.rx[i + 1];
        }
        self.rx_len -= 1;
        Some(b)
    }
}

/// [`Console`] over any [`Uart`]: each line is written followed by `\n`.
pub struct LineConsole<'a> {
    uart: &'a mut dyn Uart,
}

impl<'a> LineConsole<'a> {
    /// Wrap a UART backend.
    pub fn new(uart: &'a mut dyn Uart) -> Self {
        LineConsole { uart }
    }
}

impl Console for LineConsole<'_> {
    fn write_line(&mut self, line: &str) -> usize {
        let mut n = self.uart.write(line.as_bytes());
        if n == line.len() {
            n += self.uart.write(b"\n");
        }
        n
    }
}

/// A bounded device table mapping ids to `&mut dyn` devices.
///
/// Fixed capacity, no allocation. Registration is by name; lookup, insert
/// and removal report [`DeviceError`] explicitly.
pub struct DeviceTable<'a> {
    names: [&'a str; N_DEVICES],
    devices: [Option<&'a mut dyn Device>; N_DEVICES],
    len: usize,
}

const N_DEVICES: usize = 8;

/// Marker for anything registerable in a [`DeviceTable`].
///
/// Object-safe by design: the table erases device kinds behind
/// `&mut dyn Device`, so the only permitted behaviour is a defaulted,
/// allocation-free label.
pub trait Device {
    /// Short human-readable label for the device kind.
    fn describe(&self) -> &'static str {
        "device"
    }
}

impl Device for FakeClock {
    fn describe(&self) -> &'static str {
        "fake-clock"
    }
}

impl Device for FakeUart {
    fn describe(&self) -> &'static str {
        "fake-uart"
    }
}

impl<'a> DeviceTable<'a> {
    /// Empty table.
    pub fn new() -> Self {
        DeviceTable {
            names: [""; N_DEVICES],
            devices: core::array::from_fn(|_| None),
            len: 0,
        }
    }

    /// Register `dev` under `name`. Fails on duplicate name or full table.
    pub fn insert(&mut self, name: &'a str, dev: &'a mut dyn Device) -> Result<(), DeviceError> {
        if self.names[..self.len].contains(&name) {
            return Err(DeviceError::Duplicate);
        }
        if self.len == N_DEVICES {
            return Err(DeviceError::Full);
        }
        self.names[self.len] = name;
        self.devices[self.len] = Some(dev);
        self.len += 1;
        Ok(())
    }

    /// Look up a device by name.
    pub fn get(&self, name: &str) -> Result<&(dyn Device + '_), DeviceError> {
        for i in 0..self.len {
            if self.names[i] == name {
                if let Some(d) = self.devices[i].as_ref() {
                    return Ok(*d); // &mut dyn coerces to &dyn
                }
            }
        }
        Err(DeviceError::NotFound)
    }

    /// Mutable lookup by name.
    pub fn get_mut(&mut self, name: &str) -> Result<&mut (dyn Device + '_), DeviceError> {
        let idx = (0..self.len).find(|&i| self.names[i] == name);
        match idx.and_then(|i| self.devices[i].as_mut()) {
            Some(d) => Ok(*d), // reborrowed to &mut self's lifetime
            None => Err(DeviceError::NotFound),
        }
    }

    /// Number of registered devices.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the table is empty.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl Default for DeviceTable<'_> {
    fn default() -> Self {
        DeviceTable::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_clock_advances_and_never_wraps() {
        let mut c = FakeClock::new(0);
        assert_eq!(c.now(), 0);
        assert_eq!(c.advance(10), Some(10));
        assert_eq!(c.advance(0), Some(10));
        // Reject on overflow rather than wrapping.
        let mut c2 = FakeClock::new(u64::MAX);
        assert_eq!(c2.advance(1), None);
        assert_eq!(c2.now(), u64::MAX);
    }

    #[test]
    fn uart_write_is_fifo_and_read_pops() {
        let mut u = FakeUart::new();
        assert_eq!(u.write(b"ab"), 2);
        assert_eq!(u.tx_bytes(), b"ab");
        assert_eq!(u.feed_rx(b"xyz"), 3);
        assert_eq!(u.read(), Some(b'x'));
        assert_eq!(u.read(), Some(b'y'));
        assert_eq!(u.read(), Some(b'z'));
        assert_eq!(u.read(), None);
    }

    #[test]
    fn uart_fifo_full_is_short_write() {
        let mut u = FakeUart::new();
        let big = [7u8; N_UART_BUF + 4];
        assert_eq!(u.write(&big), N_UART_BUF); // rest rejected, not dropped silently
        assert_eq!(u.tx_bytes().len(), N_UART_BUF);
        // Short write means the count is honest.
        assert_eq!(u.write(b"q"), 0);
    }

    #[test]
    fn console_appends_newline() {
        let mut u = FakeUart::new();
        {
            let mut con = LineConsole::new(&mut u);
            assert_eq!(con.write_line("hi"), 3); // "hi" + "\n"
        }
        assert_eq!(u.tx_bytes(), b"hi\n");
    }

    #[test]
    fn device_table_lookup_and_missing() {
        let mut a = FakeClock::new(5);
        let mut table: DeviceTable = DeviceTable::new();
        table.insert("clock", &mut a).unwrap();
        assert_eq!(table.len(), 1);
        assert!(!table.is_empty());
        assert!(table.get("clock").is_ok());
        assert!(table.get("uart").is_err());
    }

    #[test]
    fn device_table_rejects_duplicates() {
        let mut a = FakeClock::new(0);
        let mut b = FakeClock::new(1);
        let mut table: DeviceTable = DeviceTable::new();
        table.insert("clock", &mut a).unwrap();
        assert_eq!(table.insert("clock", &mut b), Err(DeviceError::Duplicate));
        assert_eq!(table.len(), 1); // unchanged by the rejected insert
        assert!(table.get("clock").is_ok());
    }

    #[test]
    fn device_table_capacity_is_enforced() {
        const NAMES: [&str; N_DEVICES] = ["a", "b", "c", "d", "e", "f", "g", "h"];
        let mut clocks: [FakeClock; N_DEVICES] = core::array::from_fn(|_| FakeClock::new(0));
        let mut table: DeviceTable = DeviceTable::new();
        for (name, dev) in NAMES.iter().zip(clocks.iter_mut()) {
            table.insert(name, dev).unwrap();
        }
        assert_eq!(table.len(), N_DEVICES);
        // One more device must be rejected, not evict or grow.
        let mut extra = FakeClock::new(0);
        assert_eq!(table.insert("i", &mut extra), Err(DeviceError::Full));
        assert_eq!(table.len(), N_DEVICES);
        // The first slot is still intact.
        assert_eq!(table.get("a").unwrap().describe(), "fake-clock");
    }

    #[test]
    fn device_table_uses_trait_objects() {
        // A Clock and a Uart live behind one `&mut dyn Device`.
        let mut clock = FakeClock::new(100);
        let mut uart = FakeUart::new();
        let mut table: DeviceTable = DeviceTable::new();
        table.insert("clk", &mut clock).unwrap();
        table.insert("uart", &mut uart).unwrap();
        // Retrieve and distinguish by behaviour, not concrete type:
        assert_eq!(table.get("clk").unwrap().describe(), "fake-clock");
        assert_eq!(table.get("uart").unwrap().describe(), "fake-uart");
        // Mutable lookup also goes through the trait object:
        let du = table.get_mut("uart").unwrap();
        assert_eq!(du.describe(), "fake-uart");
        assert_eq!(table.len(), 2);
    }
}
