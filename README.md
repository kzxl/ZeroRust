# ZeroRust (`zero-rs`) ⚡🦀

> **Sovereign Industrial Automation, Hard Real-Time Fieldbus & Robotics Motion Control Framework for Rust.**  
> Proudly engineered as the hard real-time foundation of the [ZeroUniverse](https://github.com/kzxl/ZeroPlatform) ecosystem.

[![CI](https://github.com/kzxl/ZeroRust/actions/workflows/ci.yml/badge.svg)](https://github.com/kzxl/ZeroRust/actions)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![no_std](https://img.shields.io/badge/no__std-compatible-success.svg)](crates/industrial/zero-core)

---

## 🌟 Vision & Architecture

Where **ZeroPlatform (.NET)** governs Desktop HMI, Distributed SCADA, High-Level Computer Vision, and AI-driven Process Supervision, **ZeroRust** commands the **Sub-Millisecond Edge, Hard Real-Time Robotics, Embedded I/O, and Industrial Protocols**:

```
                       ┌────────────────────────────────────────────────────────┐
                       │               ZeroPlatform (.NET 8/9/10)               │
                       │   Desktop HMI • SCADA • Distributed Cloud • Vision     │
                       └───────────────────────────▲────────────────────────────┘
                                                   │ zero-ipc (Shared Memory Ring Buffer)
                                                   ▼
┌────────────────────────────────────────────────────────────────────────────────────────────────┐
│                                       ZeroRust (`zero-rs`)                                     │
├───────────────────────────────┬────────────────────────────────┬───────────────────────────────┤
│          zero-core            │           zero-bus             │         zero-ethercat         │
│ • #![no_std] primitives      │ • Real-time CAN 2.0 / CAN-FD   │ • EtherCAT Master (ESM/CoE)   │
│ • Lock-free SPSC RingBuffer   │ • CANopen CiA 301 (NMT/SDO/PDO)│ • Distributed Clocks (DC) Sync│
│ • Zero-alloc Binary Parsing   │ • CiA 402 Servo Drive Profile  │ • Cyclic LRW Process Data     │
├───────────────────────────────┼────────────────────────────────┼───────────────────────────────┤
│         zero-motion           │         zero-dynamics          │           zero-plc            │
│ • 6-DOF / SCARA / Cartesian   │ • Recursive Newton-Euler (RNEA)│ • IEC 61131-3 Bytecode VM     │
│ • Forward & Inverse Kinematics│ • Geometric Jacobian Matrix    │ • Standard FBs (TON, CTU, PID)│
│ • 7-Phase Jerk-Limited S-Curve│ • Sensorless Collision Detect  │ • Zero-Downtime Hot Reload    │
├───────────────────────────────┼────────────────────────────────┼───────────────────────────────┤
│           zero-hal            │            zero-dsp            │          zero-modbus          │
│ • Digital I/O & Debouncing    │ • 2nd-Order Butterworth IIR    │ • Modbus RTU (Serial/RS485)   │
│ • 4x Quadrature Decoder       │ • Moving Average (Const-size)  │ • Modbus TCP (MBAP Header)    │
│ • Step/Dir DDA Pulse Train    │ • 1D Optimal Kalman Filter     │ • Tableless & Fast CRC16      │
│ • Hardware Mock Abstractions  │ • Radix-2 FFT Vibration Peak   │ • Zero-alloc PDU Serialization│
├───────────────────────────────┼────────────────────────────────┼───────────────────────────────┤
│           zero-dds            │          zero-tinyai           │      zero-ipc & vision        │
│ • Pure Rust Zero-alloc CDR    │ • Int8 Quantized Forward Pass  │ • zero-ipc: 64B aligned SHM   │
│ • ROS 2 Standard Messages     │ • 1D Convolution Kernel        │ • zero-vision: Otsu / Sobel / │
│ • Micro-XRCE-DDS Client       │ • Predictive Anomaly AutoEnc   │   Connected Component Blobs   │
└───────────────────────────────┴────────────────────────────────┴───────────────────────────────┘
```

---

## 📦 Crates Overview (35 Crates)

| Crate | Capabilities | Target Environments |
| :--- | :--- | :--- |
| **[`zero-core`](crates/industrial/zero-core)** | `#![no_std]` lock-free queues, cacheline-aligned SPSC ring buffer, zero-alloc byte slices, fixed-point math | Bare-metal MCUs (STM32, ESP32), RT-PREEMPT Linux, Windows |
| **[`zero-bus`](crates/industrial/zero-bus)** | Industrial Fieldbus engine: CAN 2.0/FD, CANopen CiA 301 master/slave, CiA 402 drive state machine (PPM, PVM, CSP) | Embedded Controllers, Industrial Gateways, RTOS |
| **[`zero-ethercat`](crates/industrial/zero-ethercat)** | Industrial Real-Time EtherCAT Master: Framing (0x88A4), ESM state machine, CoE mailbox, Distributed Clocks (DC) | Real-time multi-axis servo drives, EtherCAT terminals |
| **[`zero-motion`](crates/industrial/zero-motion)** | Robotics kinematics (6-Axis articulated, SCARA, Cartesian), Inverse Kinematics solvers, 7-phase jerk-limited S-curve motion profile | Robotic arms, CNC machines, multi-axis gantry stages |
| **[`zero-dynamics`](crates/industrial/zero-dynamics)** | Robotics dynamics: $O(N)$ Recursive Newton-Euler (RNEA), Mass matrix $M(q)$, Geometric Jacobian, sensorless collision detection, impedance/admittance | Collaborative robots (Cobots), compliance assembly |
| **[`zero-plc`](crates/industrial/zero-plc)** | Deterministic Soft-PLC runtime: IEC 61131-3 bytecode VM, standard FBs (`TON`, `TOF`, `CTU`, `PID_Compact`), zero-downtime hot-reload | Software PLC replacement, Edge machine controllers |
| **[`zero-hal`](crates/industrial/zero-hal)** | Hardware abstraction layer: Digital I/O debouncing, 4x Quadrature Encoder decoding with Index Z latching, Step/Dir DDA pulse generator | Stepper/Servo drives, Optical Encoders, Endstop sensors |
| **[`zero-dsp`](crates/industrial/zero-dsp)** | Real-time signal processing: Butterworth Low-Pass filter, Moving Average, 1D Kalman sensor fusion, Radix-2 FFT vibration spectrum analysis | Load cells, Pressure sensors, Bearing vibration analysis |
| **[`zero-modbus`](crates/industrial/zero-modbus)** | Industrial Modbus RTU (RS485) & Modbus TCP engine, zero-allocation PDU parsing, CRC16 checksum computation | PLCs, Remote I/O racks, Inverters, Energy meters |
| **[`zero-dds`](crates/industrial/zero-dds)** | Micro-ROS & ROS 2 direct link: zero-alloc OMG CDR serializer, ROS 2 standard messages (`Twist`, `Imu`), Micro-XRCE-DDS client | AMR/AGV mobile robotics, ROS 2 Nav2/MoveIt fleets |
| **[`zero-tinyai`](crates/compute/zero-tinyai)** | Edge Neuromorphic TinyAI: Int8 quantized forward pass, Conv1D, Anomaly Detection AutoEncoder on vibration FFT | Bearing/spindle predictive maintenance on MCU |
| **[`zero-ipc`](crates/industrial/zero-ipc)** | Ultra-low-latency Shared Memory IPC bridge connecting ZeroRust edge controllers to ZeroPlatform (.NET) host/SCADA | Cross-process IPC, Windows FileMapping, POSIX SHM |
| **[`zero-vision`](crates/media/zero-vision)** | Embedded computer vision: Otsu auto-thresholding, Sobel edge filter, Connected Component Labeling (CCL) / Blob Analysis | Industrial sorting, PCB alignment, Edge optical inspection |
| **[`zero-sys`](crates/net/zero-sys)** | Sovereign Linux system telemetry (`/proc/stat`, `/proc/meminfo`, `/proc/net/dev`), Systemd service management, POSIX web root permissions | Linux Edge Gateways, Sovereign Web Hosting (ZPanl) |
| **[`zero-fastcgi`](crates/net/zero-fastcgi)** | Pure Rust FastCGI v1.0 binary framing & client, zero-alloc name-value encoding, PHP-FPM worker pool configuration generator | PHP application hosting, ZPanl web engine, API gateways |
| **[`zero-caddy`](crates/net/zero-caddy)** | Caddy v2 reverse proxy configuration, Caddyfile & JSON route builders (Static/SPA/PHP-FPM), Caddy Admin API (`POST /load`) client | Reverse proxy automation, dynamic SSL routing, ZPanl |
| **[`zero-vfs`](crates/net/zero-vfs)** | Virtual file system security jail, path traversal prevention, atomic staging rename protocol, zero-alloc MIME engine | Sovereign Web File Manager, ZPanl storage, secure editors |
| **[`zero-capture`](crates/net/zero-capture)** | Cross-platform screen acquisition, 64-byte cacheline-aligned `FrameBufferPool`, SIMD 32x32 tile damage detection | ZConn host, Remote Desktop, Display duplication |
| **[`zero-codec`](crates/net/zero-codec)** | High-speed `ZeroTile` compression, SIMD XOR diffing, zero-run RLE, integer YUV444p/YUV420p, dynamic bandwidth governor | Ultra-low latency screen encoding, graphical streaming |
| **[`zero-input`](crates/net/zero-input)** | Synthetic input injection, USB HID scancode maps, `SafetyGuard` anti-stuck key state machine, loop-free clipboard | Remote control, teleoperation, gaming input |
| **[`zero-tunnel`](crates/net/zero-tunnel)** | Low-latency multiplexed UDP protocol (`ZProto`), RFC 8489 STUN client, NAT classifier, ChaCha20 E2EE, jitter buffer | Peer-to-peer transport, NAT traversal, mesh tunnels |
| **[`zero-zconn`](crates/net/zero-zconn)** | Sovereign Remote Desktop host daemon, client engine, quality presets, and ZeroPlatform (.NET C#) C-FFI bindings | ZConn Remote Desktop, Teleoperation, HMI streaming |
| **[`zero-tensor`](crates/compute/zero-tensor)** | Native compute substrate & microkernel acceleration (AVX2/FMA GEMM, FlashAttention, Quantized GEMV) | Edge LLM inference, high-speed numeric kernels |
| **[`zero-photo`](crates/media/zero-photo)** | Computational photography, film simulations, tone curves, and real-time visual RAW filters | Desktop photo workflows, RAW pipelines |
| **[`zero-d4`](crates/industrial/zero-d4)** | Hardware Abstraction Layer (HAL) and DryOS RTOS bindings for Canon DIGIC 4 / 5D Mark II | Embedded camera firmware research |
| **[`zero-simd`](crates/compute/zero-simd)** | Hardware-intrinsic SIMD microkernels, fast math, activations, and quantization routines (`#![no_std]` capable) | Vectorized math across edge & desktop crates |
| **[`zero-compute`](crates/compute/zero-compute)** | High-performance compute substrate, cache-aware schedulers, and device runtime | Compute orchestration, parallel execution |
| **[`zero-compute-ffi`](crates/compute/zero-compute-ffi)** | Universal C-ABI export gateway and native dynamic library generator for ZeroUniverse Compute Substrate | .NET / Python / C native interop |
| **[`zero-graphics-ffi`](crates/media/zero-graphics-ffi)** | High-performance SIMD C-ABI Graphics, Vision, SDF, and LTTB downsampling kernels | ZeroGraphics (.NET / WPF) acceleration |
| **[`zero-gateway`](crates/net/zero-gateway)** | Ultra-high-throughput, sub-millisecond API Gateway & L7 reverse proxy | Edge routing, high-concurrency HTTP/API ingress |
| **[`zero-image`](crates/media/zero-image)** | Pure-Rust multi-format image decoding (36+ formats + RAW preview), EXIF, SIMD histogram/swizzle, thumbnailing, natural sorting, and LRU cache | Desktop image viewers, ZView native engine |
| **[`zero-image-ffi`](crates/media/zero-image-ffi)** | Cross-platform C-ABI FFI bridge (`zi_*`) exposing `zero-image` (`zero_image.dll`) | .NET P/Invoke (`ZView`), C/C++ hosts |
| **[`zero-ui-core`](crates/ui/zero-ui-core)** | Headless retained-arena UI tree, Flexbox/Grid layout (`taffy`), Living Slate design tokens, viewport culling, and reverse hit-testing | Desktop UI layout & headless tests |
| **[`zero-ui-render`](crates/ui/zero-ui-render)** | `wgpu` instanced SDF rounded-rect renderer, cached `cosmic-text` glyph atlas, and direct BGRA GPU texture uploader | Cross-platform GPU UI rendering |
| **[`zero-ui`](crates/ui/zero-ui)** | Sovereign cross-platform Rust desktop UI framework (`winit` + `wgpu` SDF + `taffy` + `cosmic-text` + `zero-image`) with 25+ controls and virtual data grids | Native desktop applications, ZView Mini |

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

`ZeroUI` uses a declarative Flutter-style parent–child builder backed by a flat retained arena (`taffy`), cached `cosmic-text` shaping, and 2-call instanced `wgpu` SDF rendering. Large screens split cleanly across files using standard Rust multiple `impl` blocks:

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

See [`crates/ui/zero-ui/README.md`](crates/ui/zero-ui/README.md) for the complete widget API reference.

---

## 🛡️ Design Invariants

1. **Sub-Microsecond Determinism**: No heap allocation on critical real-time execution paths.
2. **`#![no_std]` First**: Fundamental algorithms and data structures run on bare-metal microcontrollers without operating system overhead.
3. **Safety & Zero Panic**: Rigorous error modeling via explicit Rust `Result<T, E>`.
4. **Symbiosis with ZeroUniverse**: Operates directly in tandem with `ZeroPlatform`'s high-level orchestrator.

---

## 📜 License

Licensed under the [MIT License](LICENSE).
