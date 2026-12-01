# ZeroConcurrency (`zero-concurrency`)

Zero-external-dependency lock-free concurrency library for ZeroRust, distilling the ZeroPlatform `ZeroConcurrency` philosophy into idiomatic zero-UB Rust.

## Modules

- **`cache_padded` (`no_std`)**: `CachePadded<T>` (`repr(align(128))` on `x86_64`/`aarch64`/`powerpc64`, `repr(align(64))` elsewhere) preventing L1/L2 false sharing.
- **`backoff` (`no_std`)**: Exponential `Backoff` (`spin_loop` -> `yield_now`).
- **`spsc` (`alloc`)**: Lock-free bounded SPSC ring (`spsc_channel`) with cached shadow indices, `!Sync` endpoint safety, and slice/batch transfers.
- **`mpmc` (`alloc`)**: Dmitry Vyukov 64-bit monotonic sequence bounded MPMC ring (`MpmcRing`) with zero wrap-around ABA hazards.
- **`disruptor` (`alloc`)**: Pre-allocated LMAX Disruptor ring (`disruptor`) with independent gating `Sequence` consumers.
- **`channel` (`std`)**: Bounded CSP channel (`channel`) combining lock-free `MpmcRing` fast-paths, `try_recv_latest`/`recv_latest` coalescing, batching, and `Condvar` parking.
- **`worker` (`std`)**: `DedicatedWorker` (`Fifo` / `LatestWins`) and `GenerationGate` for stale-work cancellation.
- **`pool` (`std`)**: `WorkStealingPool` with lock-free per-worker rings, global overflow ring, and `parallel_for_each`.
- **`rate_limit` (`std`)**: Single-atomic lock-free GCRA `TokenBucket`.

## Verification

```bash
cargo check -p zero-concurrency --no-default-features --features alloc
cargo clippy -p zero-concurrency --all-targets -- -D warnings
cargo test -p zero-concurrency
cargo test --release -p zero-concurrency -- --nocapture
```
