# Portable platform abstraction

Status: proposal for review; not an implementation or qualification claim.

Define map/unmap/protect, execution contexts, interrupts, monotonic timers, entropy, block and network I/O, DMA isolation and capability-aware device access. Separate Linux host, KVM guest and bare-metal adapters. Preserve semantic ABI contracts; binary portability is separately qualified. Reject unsupported security guarantees rather than silently downgrade.

Canonical vision: https://github.com/atto-os/.github/pull/5
