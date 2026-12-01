# ZeroRust (`zero-rs`) ⚡🦀

> **Sovereign Multi-Domain Rust Foundation for [ZeroUniverse](https://github.com/kzxl/ZeroPlatform): Hard Real-Time Industrial & Robotics Control, Edge Networking, SIMD/AI Compute, Multi-Format Imaging, and ZeroUI GPU Desktop Framework.**

[![Domains](https://img.shields.io/badge/Workspace-5%20Domains%20%E2%80%A2%2039%20Crates-0284c7.svg)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![no_std](https://img.shields.io/badge/no__std-compatible-success.svg)](crates/industrial/zero-core)

---

## 🌟 Vision & 5-Domain Workspace Architecture

`ZeroRust` powers the native performance, hard real-time control, edge networking, imaging, and GPU desktop UI layer of **ZeroUniverse** (`ZeroPlatform` & `ZeroApps`):

```text
                ┌────────────────────────────────────────────────────────────┐
                │            ZeroPlatform (.NET) & ZeroApps                  │
                │   ZView (Pure Rust)  •  ZGate  •  ZPanl  •  SCADA / HMI    │
                └─────────────────────────────▲──────────────────────────────┘
                                              │ zero-ipc / ZEXT C-ABI / path deps
                                              ▼
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│                                 ZeroRust (5 Domains · 39 Crates)                         │
├───────────────────────────┬───────────────────────────┬──────────────────────────────────┤
│   crates/industrial (14)  │      crates/net (10)      │       crates/compute (5)         │
│ • zero-core / concurrency │ • zero-gateway (L7 proxy) │ • zero-simd (AVX2/NEON kernels)  │
│ • zero-bus / ethercat     │ • zero-sys / caddy / vfs  │ • zero-compute / compute-ffi     │
│ • zero-motion / dynamics  │ • zero-fastcgi            │ • zero-tensor (GEMM/FlashAttn)   │
│ • zero-plc / hal / dsp    │ • zero-capture / codec    │ • zero-tinyai (Int8 Edge AI)     │
│ • zero-modbus / dds / ipc │ • zero-input / tunnel     │                                  │
│ • zero-ext-abi / zero-d4  │ • zero-zconn (Remote HMI) │                                  │
├───────────────────────────┴───────────────────────────┴──────────────────────────────────┤
│            crates/media (7)            │                crates/ui (3)                    │
│ • zero-image / ext-codecs / ext-wic    │ • zero-ui-core (taffy + ZTheme + Canvas/Hit)    │
│ • zero-image-ffi (`zero_image.dll`)    │ • zero-ui-render (4-pipeline wgpu + glyph/SDF)  │
│ • zero-photo / graphics-ffi / vision   │ • zero-ui (45+ controls + Vector Canvas + Grid) │
└────────────────────────────────────────┴─────────────────────────────────────────────────┘
```

> **Headless by default**: `default-members` in [`Cargo.toml`](Cargo.toml) includes all **37 headless crates**; build or run desktop UI targets explicitly via `-p zero-ui` (avoiding GUI system dependencies on headless Linux servers).

---

## 📦 Crates Overview (39 Crates)

### 1. Industrial, Robotics & Embedded Control (`crates/industrial/` — 14 crates)

| Crate | Capabilities | Target Environments |
| :--- | :--- | :--- |
| **[`zero-core`](crates/industrial/zero-core)** | `#![no_std]` lock-free queues, cacheline-aligned SPSC ring buffer, zero-alloc byte slices, fixed-point math | Bare-metal MCUs (STM32, ESP32), RT Linux, Windows |
| **[`zero-concurrency`](crates/industrial/zero-concurrency)** | Lock-free concurrent primitives, atomics, bounded channels, and coordination utilities | Embedded RT & multi-threaded services |
| **[`zero-bus`](crates/industrial/zero-bus)** | CAN 2.0/FD, CANopen CiA 301 master/slave, CiA 402 drive state machine (PPM, PVM, CSP) | Embedded Controllers, Industrial Gateways, RTOS |
| **[`zero-ethercat`](crates/industrial/zero-ethercat)** | EtherCAT Master: Framing (0x88A4), ESM state machine, CoE mailbox, Distributed Clocks (DC) | Multi-axis servo drives, EtherCAT terminals |
| **[`zero-motion`](crates/industrial/zero-motion)** | 6-Axis / SCARA / Cartesian kinematics, IK solvers, 7-phase jerk-limited S-curve motion profile | Robotic arms, CNC machines, gantry stages |
| **[`zero-dynamics`](crates/industrial/zero-dynamics)** | $O(N)$ Recursive Newton-Euler (RNEA), Mass matrix $M(q)$, Geometric Jacobian, collision detection | Cobots, force/impedance assembly |
| **[`zero-plc`](crates/industrial/zero-plc)** | IEC 61131-3 bytecode VM, standard FBs (`TON`, `TOF`, `CTU`, `PID_Compact`), hot reload | Soft-PLC, Edge machine controllers |
| **[`zero-hal`](crates/industrial/zero-hal)** | Digital I/O debouncing, 4x Quadrature Encoder with Index Z, Step/Dir DDA pulse generator | Stepper/Servo drives, Optical Encoders |
| **[`zero-dsp`](crates/industrial/zero-dsp)** | Butterworth Low-Pass filter, Moving Average, 1D Kalman sensor fusion, Radix-2 FFT spectrum | Load cells, Pressure sensors, Vibration |
| **[`zero-modbus`](crates/industrial/zero-modbus)** | Modbus RTU (RS485) & Modbus TCP engine, zero-alloc PDU parsing, fast CRC16 | PLCs, Remote I/O, Inverters, Meters |
| **[`zero-dds`](crates/industrial/zero-dds)** | Zero-alloc OMG CDR serializer, ROS 2 messages (`Twist`, `Imu`), Micro-XRCE-DDS client | AMR/AGV mobile robotics, ROS 2 |
| **[`zero-ipc`](crates/industrial/zero-ipc)** | 64B-aligned Shared Memory IPC ring-buffer bridge to ZeroPlatform (.NET) | Cross-process Windows FileMapping / POSIX SHM |
| **[`zero-ext-abi`](crates/industrial/zero-ext-abi)** | Stable C-ABI VTable contract, panic firewall (`ZEXT_ERR_PANIC`), `manifest.json` parser & lazy OS-aware loader ([`EXTENSION_STANDARD.md`](docs/EXTENSION_STANDARD.md)) | Lean core `ZeroApps` + native/FFI extension plugins |
| **[`zero-d4`](crates/industrial/zero-d4)** | HAL and DryOS RTOS bindings for Canon DIGIC 4 / 5D Mark II | Embedded camera firmware research |

### 2. Networking, Hosting & Remote Streaming (`crates/net/` — 10 crates)

| Crate | Capabilities | Target Environments |
| :--- | :--- | :--- |
| **[`zero-gateway`](crates/net/zero-gateway)** | Ultra-high-throughput API Gateway & L7 reverse proxy | Edge routing, HTTP/API ingress (`ZGate`) |
| **[`zero-sys`](crates/net/zero-sys)** | Zero-alloc Linux `/proc` telemetry, Systemd control, POSIX permissions | Linux Edge Gateways (`ZPanl`) |
| **[`zero-fastcgi`](crates/net/zero-fastcgi)** | Pure-Rust FastCGI v1.0 framing & PHP-FPM Unix socket client | PHP app hosting (`ZPanl`) |
| **[`zero-caddy`](crates/net/zero-caddy)** | Caddy v2 Caddyfile & JSON route builders, Admin API (`POST /load`) | Dynamic SSL reverse proxy (`ZPanl`) |
| **[`zero-vfs`](crates/net/zero-vfs)** | Virtual file system sandbox, path-traversal guard, atomic rename, MIME engine | Web File Manager (`ZPanl`), secure storage |
| **[`zero-capture`](crates/net/zero-capture)** | Screen acquisition, 64B cacheline `FrameBufferPool`, SIMD 32x32 tile damage | Remote Desktop host (`ZConn`) |
| **[`zero-codec`](crates/net/zero-codec)** | `ZeroTile` compression, SIMD XOR diffing, RLE, integer YUV444p/YUV420p | Ultra-low-latency display streaming |
| **[`zero-input`](crates/net/zero-input)** | Synthetic HID input injection, `SafetyGuard` anti-stuck state machine, clipboard | Remote control, teleoperation |
| **[`zero-tunnel`](crates/net/zero-tunnel)** | Multiplexed UDP (`ZProto`), RFC 8489 STUN, NAT classifier, ChaCha20 E2EE | P2P NAT traversal, mesh tunnels |
| **[`zero-zconn`](crates/net/zero-zconn)** | Remote Desktop host daemon, client engine, presets, and C-FFI bindings | ZConn Remote Desktop, HMI streaming |

### 3. Compute, SIMD & Edge AI (`crates/compute/` — 5 crates)

| Crate | Capabilities | Target Environments |
| :--- | :--- | :--- |
| **[`zero-simd`](crates/compute/zero-simd)** | Hardware-intrinsic SIMD microkernels, fast math, activations, quantization (`#![no_std]` capable) | Vectorized kernels across workspace |
| **[`zero-compute`](crates/compute/zero-compute)** | High-performance compute substrate, cache-aware schedulers, device runtime | Parallel compute orchestration |
| **[`zero-compute-ffi`](crates/compute/zero-compute-ffi)** | Universal C-ABI FFI export gateway (`zero_compute.dll`) | .NET / Python / C native interop |
| **[`zero-tensor`](crates/compute/zero-tensor)** | AVX2/FMA GEMM, FlashAttention, quantized GEMV, transformer ops | Edge LLM / numeric acceleration |
| **[`zero-tinyai`](crates/compute/zero-tinyai)** | Int8 quantized forward pass, Conv1D, anomaly AutoEncoder on vibration FFT | Predictive maintenance on MCU |

### 4. Media, Vision & Imaging (`crates/media/` — 7 crates)

| Crate | Capabilities | Target Environments |
| :--- | :--- | :--- |
| **[`zero-image`](crates/media/zero-image)** | Modular multi-format decoding (`formats-core` default subset or 36+ `formats-all` with `format-svg`/`raw`/`jxl`/`exr`/`psd` feature gates), EXIF, SIMD histogram/swizzle, thumbnails, natural sort, LRU cache | Desktop viewers, slim GUI apps (`6.57 MB` ZView Core+ZEXT / `10.06 MB` Full) |
| **[`zero-ext-codecs`](crates/media/zero-ext-codecs)** | Lazy-loaded `ZEXT v1` Pro Codec Pack (`cdylib`, `zext.codec.pro`) bundling SVG, JXL, RAW, EXR, PSD, HDR, and specialty decoders | `ZView` Modular Core (`6.57 MB` + `5.39 MB` `--profile zext-release` DLL) |
| **[`zero-ext-wic`](crates/media/zero-ext-wic)** | Ultra-lightweight Windows WIC `ZEXT v1` plugin (`zext.codec.wic`) decoding `.heic`, `.heif`, `.avif`, and `.jxr` via OS/Store codecs | Windows `ZView` & desktop hosts (`107 KB` `--profile zext-release` DLL) |
| **[`zero-image-ffi`](crates/media/zero-image-ffi)** | Cross-platform C-ABI bridge (`zi_*`, `zero_image.dll`) | .NET P/Invoke (`ZView`), C/C++ hosts |
| **[`zero-vision`](crates/media/zero-vision)** | Embedded vision: Otsu thresholding, Sobel edges, Connected Component Labeling / blobs | Industrial sorting, PCB inspection |
| **[`zero-photo`](crates/media/zero-photo)** | Computational photography, film simulations, tone curves, visual RAW filters | Desktop photography pipelines |
| **[`zero-graphics-ffi`](crates/media/zero-graphics-ffi)** | SIMD C-ABI Graphics, Vision, SDF, and LTTB downsampling kernels | ZeroGraphics (.NET / WPF) acceleration |

### 5. Desktop GPU UI Framework — ZeroUI (`crates/ui/` — 3 crates)

| Crate | Capabilities | Target Environments |
| :--- | :--- | :--- |
| **[`zero-ui-core`](crates/ui/zero-ui-core)** | Retained flat-arena `UiTree`, `taffy` Flexbox/Grid/Wrap layout, Living Slate `ZTheme` (`Density`, geometry/focus tokens), state styles (`hover_border`, `focus_ring`, `.bg_gradient()`), 2D `CanvasPainter` vector ops, `CustomPaint`/`PaintCtx`, analytical `HitRegion` (`.hit_circle()`, `.hit_ring()`, `.hit_rounded()`, `.hit_test_fn()`), `ZWidget` trait, `Tween`/`Spring`, `action_id`, `.portal()`, zero-Taffy scroll, viewport culling, reverse paint-order hit-testing | Desktop UI layout & headless CI tests |
| **[`zero-ui-render`](crates/ui/zero-ui-render)** | 4-pipeline instanced `wgpu` renderer (pixel-edge snapped SDF rounded-rect with linear gradients/shadows/per-side borders/rounded clip + analytical 2D SDF vector canvas pipeline for line/circle/arc/ring/quadratic Bézier/rounded-rect + mipmapped image pipeline with in-place handle reuse/channel isolation/checkerboard + dedicated Nearest-sampled crisp glyph pipeline with dual-polarity sRGB stem compensation), cached `cosmic-text` shaper with O(1) ellipsis cache & `2048x2048` R8Unorm atlas, O(N) layer batching | Cross-platform GPU rendering |
| **[`zero-ui`](crates/ui/zero-ui)** | Declarative builder, `ZWidget` & deep customization (`ZButton`, `ZCard`, `InputStyle`, `z_text_input_styled`, `z_data_grid_row_cells`, `z_tree_view_custom`), 2D vector widgets (`z_canvas`, `z_radial_gauge`, `z_sparkline`, `z_sparkline_auto`, `z_donut_chart`, `z_knob`), frameless chrome (`z_window_titlebar`, `request_redraw_after`), `TextInputState` & multi-line `TextAreaState`, 45+ controls, AccessKit UIA, 10k virtual DataGrid, `rfd` dialogs, slim `formats-core` imaging default (opt-in `formats-all`) | Native GPU desktop apps (`ZView`, `zview_mini`, galleries) |

---

## 🚀 Quick Start Examples

### 1. Lock-free Shared Memory IPC Bridge (`zero-ipc`)

```rust
use zero_ipc::{ShmRingBuffer, MotionCommandPayload};

let mut shm_memory = [0u8; 4096];
let mut ring = ShmRingBuffer::init_new(&mut shm_memory, 16, 64).expect("SHM initialized");

let cmd = MotionCommandPayload {
    timestamp_ns: 1_000_000,
    command_type: 1, // Position mode
    target_positions: [1000, 2000, 3000, 0, 0, 0],
    target_velocities: [100, 200, 300, 0, 0, 0],
    controlword: 0x000F,
    reserved: 0,
};

ring.push(&cmd).expect("Command pushed to shared memory");
```

### 2. Embedded Vision Blob Extraction (`zero-vision`)

```rust
use zero_vision::{ImageBuffer, Blob, BlobAnalyzer, otsu_threshold, binarize};

let img: ImageBuffer<4096> = ImageBuffer::new(64, 64);
let th = otsu_threshold(&img);

let mut binary = ImageBuffer::new(64, 64);
binarize(&img, &mut binary, th, false);

let mut scratch = [0u16; 4096];
let mut blobs = [Blob::default(); 16];
let count = BlobAnalyzer::analyze(&binary, &mut scratch, &mut blobs);
println!("Detected {} foreground blobs on production line", count);
```

### 3. Step/Dir DDA Pulse Generator (`zero-hal`)

```rust
use zero_hal::stepdir::StepDirGenerator;

// 100 kHz base clock, commanding 10,000 steps/sec
let mut gen = StepDirGenerator::new(100_000);
gen.set_velocity(10_000, true);

let (step_pin, dir_pin) = gen.tick();
```

### 4. Sovereign Web Hosting & FastCGI Framing (`zero-caddy` & `zero-fastcgi`)

```rust
use zero_caddy::{VhostBuilder, VhostDescriptor, VhostKind};
use zero_fastcgi::FastCgiRequestBuilder;

// 1. Generate declarative Caddy configuration for PHP-FPM
let desc = VhostDescriptor::new("example.com", "/var/www/example.com", VhostKind::PhpFpm);
let caddyfile = VhostBuilder::build_caddyfile(&desc, Some("unix//run/php/php8.2-fpm.sock"));

// 2. Pure Rust zero-alloc binary FastCGI frame packing
let mut stream_buf = [0u8; 1024];
let mut builder = FastCgiRequestBuilder::new(1, &mut stream_buf);
let written = builder.build_request("GET", "/index.php", &[], &[]).unwrap();
```

### 5. Sovereign Remote Desktop Streaming (`zero-zconn`)

```rust
use zero_zconn::{ZConnHost, ZConnClient, HostConfig, ClientConfig};
use zero_capture::MockCapturer;
use zero_input::MockInjector;

// 1. Host: initialize zero-copy capture, SIMD ZeroTile codec, and input injector
let capturer = Box::new(MockCapturer::new(1920, 1080));
let injector = Box::new(MockInjector::new());
let mut host = ZConnHost::new(HostConfig::default(), capturer, injector);

// 2. Client: initialize presentation surface & jitter buffer
let mut client = ZConnClient::new(ClientConfig::default(), 1920, 1080);

// 3. Process frame: encodes 32x32 tiles and outputs UDP datagrams
let packets = host.process_frame_step(16).expect("Capture & encode frame");

// 4. Ingest and render at client
for pkt in &packets {
    client.handle_incoming_packet(pkt);
}
let display_pixels = client.render_surface(); // Direct D3D11 / WPF shared texture
```

### 6. High-Speed Multi-Format Image Decoding & Histogram (`zero-image`)

```rust
use std::path::Path;
use zero_image::{decode_file, is_supported_extension};

let path = Path::new("sample.png");
if is_supported_extension("png") {
    // Single-pass decode -> BGRA32 buffer + EXIF orientation + 256-bin luminance histogram
    let decoded = decode_file(path, true, true).expect("Decoded image");
    println!(
        "{}x{} decoded in {:.2} ms ({})",
        decoded.buffer.width,
        decoded.buffer.height,
        decoded.metadata.decode_latency_ms,
        decoded.metadata.decoder_name,
    );
    if let Some(hist) = decoded.histogram {
        println!("Mean Luma: {:.1}", hist.mean_luma);
    }
}
```

### 7. Sovereign GPU Desktop UI with Partial-Style Views (`zero-ui`)

`ZeroUI` uses a declarative Flutter-style parent–child builder (`ZWidget`, `CustomPaint`, analytical `HitRegion`) backed by a flat retained arena (`taffy`), cached `cosmic-text` shaping, and 4-pipeline instanced `wgpu` SDF/vector/image/glyph rendering. Large screens split cleanly across files using standard Rust multiple `impl` blocks:

```rust
use zero_ui::{
    col, row, run, text, z_button_primary, z_card, z_kpi_card, z_table_row, z_virtual_table,
    AppEvent, Element, StatusTone, TableColumn, UiContext, ZApplication,
};

struct DashboardApp {
    scroll_row: usize,
    active_count: usize,
}

impl ZApplication for DashboardApp {
    fn update(&mut self, event: AppEvent, _ctx: &mut UiContext) {
        if let AppEvent::Click(1) = event {
            self.scroll_row += 10;
        }
    }

    fn view(&self, ctx: &UiContext) -> Element {
        let t = &ctx.theme;
        col()
            .fill()
            .p(14.0)
            .gap(12.0)
            .bg(t.bg_primary)
            .child(self.view_header(ctx)) // Partial-style view method from another module/file
            .child(
                z_card(Some("Production Metrics"), Some("Live GPU Dashboard"), t)
                    .child(z_kpi_card("Throughput", "12,480/s", "+8.2%", StatusTone::Success, t))
                    .child(z_virtual_table(
                        &[
                            TableColumn { title: "SKU", width: Some(110.0), mono: true },
                            TableColumn { title: "Item", width: None, mono: false },
                        ],
                        10_000,
                        self.scroll_row,
                        20,
                        26.0,
                        t,
                        |idx, striped| {
                            z_table_row(
                                &[("SKU-0001", Some(110.0), true), ("ZeroDrive Servo", None, false)],
                                idx == self.scroll_row,
                                striped,
                                26.0,
                                Some(1000 + idx as u64),
                                t,
                            )
                        },
                    )),
            )
    }
}

impl DashboardApp {
    fn view_header(&self, ctx: &UiContext) -> Element {
        row()
            .w_full()
            .justify_between()
            .items_center()
            .child(text(format!("Active Lines: {}", self.active_count)).bold().color(ctx.theme.text_primary))
            .child(z_button_primary("Next Page", 1, &ctx.theme))
    }
}
```

---

## 🧪 Runnable Examples & Benchmarks

All desktop UI examples and benchmarks live inside [`crates/ui/zero-ui/examples`](crates/ui/zero-ui/examples) and [`benchmarks/`](benchmarks):

| Example | Purpose | Run Command | Headless Smoke Test |
| --- | --- | --- | --- |
| **`zview_mini`** | Native GPU image viewer (`zero-image` + EXIF + 48-bar histogram + Dark/Light theme + partial views across 6 files) | `cargo run --release -p zero-ui --example zview_mini -- path/to/image.png` | `cargo run --release -p zero-ui --example zview_mini -- --smoke-test path/to/image.png` |
| **`control_gallery`** | Interactive showcase of 25+ controls, live search filter, Dark/Light theme, 4-State Matrix, and 10,000-row Virtual DataGrid | `cargo run --release -p zero-ui --example control_gallery` | `cargo run --release -p zero-ui --example control_gallery -- --smoke-test` |
| **`bench_zeroui`** | Uncapped (`Immediate` present mode) GPU benchmark harness (`startup`, `controls`, `grid10k`) | `cargo run --release -p zero-ui --example bench_zeroui -- --mode controls --frames 120` | — |

### ZeroUI (Rust) vs WinForms (.NET 8) Benchmark

Reproduce the full apples-to-apples Windows (`win-x64`) comparison:

```powershell
pwsh -NoProfile -File benchmarks/run_bench.ps1
```

Verified measurements recorded in [`benchmarks/BENCHMARK_RESULTS.md`](benchmarks/BENCHMARK_RESULTS.md):
- **500 Live Controls (120 frames)**: ZeroUI **5.045 ms avg** (`198.2 FPS`) vs WinForms **201.446 ms avg** (`5.0 FPS`) — **39.93x faster**
- **10,000-Row Virtual Grid Scroll + Filter**: ZeroUI **6.466 ms avg** (`154.7 FPS`) vs WinForms `VirtualMode` **70.241 ms avg** (`14.2 FPS`) — **10.86x faster**
- **Cold Startup (median of 5)**: ZeroUI **322.683 ms** (`239.96 MB` WS) vs WinForms **112.491 ms** (`48.11 MB` WS) — GPU swapchain + font DB warmup trade-off

See [`crates/ui/zero-ui/README.md`](crates/ui/zero-ui/README.md) for the complete widget API reference, and [`benchmarks/UI_BOTTLENECK_ANALYSIS.md`](benchmarks/UI_BOTTLENECK_ANALYSIS.md) for per-stage profiler timings and the next-phase optimization roadmap (`P0`–`P2`).

---

## 🛡️ Design Invariants

1. **Sub-Microsecond Determinism**: No heap allocation on critical real-time execution paths.
2. **`#![no_std]` First**: Fundamental algorithms and data structures run on bare-metal microcontrollers without operating system overhead.
3. **Safety & Zero Panic**: Rigorous error modeling via explicit Rust `Result<T, E>`.
4. **Symbiosis with ZeroUniverse**: Operates directly in tandem with `ZeroPlatform`'s high-level orchestrator.
5. **Canonical Desktop App Standard (`ZeroApps`)**: All pure-Rust desktop apps built on `ZeroUI` follow [`docs/DESKTOP_APP_ARCHITECTURE.md`](docs/DESKTOP_APP_ARCHITECTURE.md) (4-layer MVU, algebraic state, panic-free lints, and lean release packaging) and [`docs/EXTENSION_STANDARD.md`](docs/EXTENSION_STANDARD.md) for lazy `ZEXT v1` native C-ABI plugins.

---

## 📜 License

Licensed under the [MIT License](LICENSE).
