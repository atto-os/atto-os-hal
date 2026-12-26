# Define platform operations for hosted and native AttoOS

Draft for review · [AttoOS design proposal](https://github.com/atto-os/.github/pull/5)

Keep host dependencies in adapters. A freestanding kernel build must link without Linux calls. Expose typed operations with explicit ownership, cancellation and failure across the platform boundary.

| Operation | Hosted Linux | KVM guest | Bare metal |
| --- | --- | --- | --- |
| Map and protect memory | Host mappings within a qualified compartment | Guest page tables | Native page tables |
| Enter a domain | Validated sandbox or process dispatch | Guest privilege transition | Native privilege transition |
| Arm deadline | Host monotonic timer | Virtual timer interrupt | Hardware timer interrupt |
| Submit block or packet I/O | Brokered host request | VirtIO queue | Qualified driver |
| Revoke device access | Broker drains requests | Quiesce virtual queue | Drain DMA and invalidate translations |

## Admission and teardown

Query supported properties before accepting a workload. Check memory isolation, mediated I/O, preemption, clock resolution, entropy source and device access independently. Deny an unsatisfied requirement before mapping guest pages. Emulated time and deterministic test entropy must be identified as test inputs.

Each submission holds a scoped buffer lease until exactly one terminal result. Cancellation requests do not release buffers. After detach, discard stale delivery while still reclaiming the old lease. If device quiescence cannot be established, quarantine affected pages.

Run the same map, submit, cancel, detach and late-completion sequence per adapter. Require zero duplicate releases, no writes to recycled buffers and explicit unsupported results for absent features.
