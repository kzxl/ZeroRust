# ZeroRust Ecosystem

> **Modular open-source Rust foundation for [ZeroUniverse](https://github.com/kzxl/ZeroPlatform), organized as 7 focused standalone repositories (`*-rs`) and unified here via Git Submodules for local multi-repo development.**

[![Repositories](https://img.shields.io/badge/Repositories-8%20Modules%20%E2%80%A2%2041%20Crates-0284c7.svg)](.gitmodules)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

---

## Choose What You Need

Each module is an independent GitHub repository with its own `README.md`, `Cargo.toml`, CI, and release tags — clone or depend only on what you use:

| Layer | Repository | Purpose | Crates |
| :---: | :--- | :--- | :-: |
| **L2** | **[`ZeroUI-rs`](https://github.com/kzxl/ZeroUI-rs)** | GPU desktop UI framework (`winit` + 4-pipeline `wgpu` SDF + `taffy` + `cosmic-text`) & WinForms benchmarks | 3 |
| **L2** | **[`ZeroDesktop-rs`](ZeroDesktop-rs/README.md)** | Windows desktop automation (`CUIAutomation8` `TreeScope_Subtree`, WinRT OCR, layered `WDA_EXCLUDEFROMCAPTURE` HUDs) & `zvision-host` *(tracked in meta-repo)* | 2 |
| **L1** | **[`ZeroMedia-rs`](https://github.com/kzxl/ZeroMedia-rs)** | 36+ format image decoding (`zero-image`), lazy `ZEXT v1` codec packs, embedded vision, photo, SIMD FFI + `desktop_vision` | 7 |
| **L1** | **[`ZeroCompute-rs`](https://github.com/kzxl/ZeroCompute-rs)** | AVX2/FMA GEMM, FlashAttention-2, Q4/Q8 GEMV, Int8 TinyAI, real-time DSP/FFT, C/Python FFI | 5 |
| **L1** | **[`ZeroIndustrial-rs`](https://github.com/kzxl/ZeroIndustrial-rs)** | `#![no_std]` EtherCAT, CANopen CiA 301/402, Modbus, 6-DOF/SCARA robotics, Soft-PLC, DDS, SHM IPC | 10 |
| **L1** | **[`ZeroEdge-rs`](https://github.com/kzxl/ZeroEdge-rs)** | L7 API gateway, declarative Caddy proxy control, zero-alloc FastCGI, sandboxed VFS, Linux `/proc` telemetry | 5 |
| **L1** | **[`ZeroConn-rs`](https://github.com/kzxl/ZeroConn-rs)** | Low-latency remote desktop streaming, `win32-capture` / `win32-input` automation arms, SIMD tile codec, ChaCha20 UDP tunnel | 5 |
| **L0** | **[`ZeroCore-rs`](https://github.com/kzxl/ZeroCore-rs)** | `#![no_std]` lock-free queues, concurrency primitives, AVX2/NEON SIMD kernels, `ZEXT v1` C-ABI contract | 4 |

---

## Dependency Architecture (DAG)

```text
Layer 2 (Flagship)      ZeroUI-rs       ZeroDesktop-rs
                            │                 │
                            ▼                 ▼
Layer 1 (Domains)   ZeroMedia-rs   ZeroCompute-rs   ZeroIndustrial-rs   ZeroEdge-rs   ZeroConn-rs
                          │              │                 │                 │             │
                          └──────────────┴─────────────────┴─────────────────┴─────────────┘
                                                           ▼
Layer 0 (Foundation)                                   ZeroCore-rs
```

---

## Developer Quick Start (All-in-One Meta-Repo)

Clone `ZeroRust` with all 7 submodules when developing across multiple repositories:

```powershell
git clone --recursive https://github.com/kzxl/ZeroRust.git
cd ZeroRust
pwsh -NoProfile -File scripts/check-all.ps1
```

[`.cargo/config.toml`](.cargo/config.toml) automatically patches `ZeroCore-rs`, `ZeroMedia-rs`, and `ZeroConn-rs` Git URLs to your local submodule checkouts and shares a single `target/` cache across all workspaces.

---

## License

Licensed under the [MIT License](LICENSE).
