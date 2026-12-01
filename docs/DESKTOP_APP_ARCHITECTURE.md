# ZeroApps & ZeroUI Desktop Architecture Standard

This document defines the canonical software architecture, code organization, idiomatic Rust constraints, and binary packaging standard for all native Rust desktop applications built on `ZeroRust` (`zero-ui`, `zero-image`, `zero-concurrency`, and domain crates).

---

## 1. Core Architectural Paradigm: MVU + Async Worker Engine

`ZeroUI` is a declarative retained-arena GPU framework (`ZApplication::update` + `ZApplication::view`). Do **not** port OOP/DI patterns from C# or Java (class inheritance hierarchies, `Rc<RefCell<...>>` two-way observers, or single-implementation `IService` wrappers). All `ZeroApps` desktop applications MUST follow **Model–View–Update (MVU)** paired with an **Isolated Async Worker Engine**:

```mermaid
flowchart LR
    OS["OS / Window Events (AppEvent)"] --> Keymap["Keymap / ActionId Codec"]
    Keymap --> Cmd["Typed enum AppCommand"]
    Cmd --> Update["app::update (&mut State, &mut Engine, ctx)"]
    Update -->|"send_latest / Gate"| Engine["engine::* (Background Workers & Cache)"]
    Engine -->|"UiWaker + Tick"| Update
    Update --> State["Algebraic State (Viewport, Drawers, Overlays)"]
    State -->|"Immutable &State"| View["ui::* (Pure Declarative Views & ZWidget)"]
    View -->|"ActionId"| Keymap
```

---

## 2. Six Architectural Invariants (`A1`–`A6`)

### `A1` — Unidirectional Data Flow & Bijective `enum AppCommand`
- Every UI interaction (button click, context menu item, hotkey, drag handle, toast dismiss) MUST resolve to a single typed `enum AppCommand`.
- Scattered numeric `const ACT_*: u64 = ...` constants across view modules are forbidden. `ActionId` (`u64`) is strictly an opaque wire key implemented via bijective `AppCommand::to_id(self) -> ActionId` and `AppCommand::from_id(id: ActionId) -> Option<Self>` (covered by a unit test).

### `A2` — Strict 4-Layer Module Boundaries
Every `ZeroApps` desktop application MUST structure `src/` into four unidirectional layers:

```text
src/
├── main.rs            # Crate lints, CLI/smoke-test bootstrap, window launch
├── platform/          # Config serialization, OS shell/registry/dialogs, i18n
├── engine/            # Background workers, caches, pure math, atomic FS ops
├── app/               # State ADTs, AppCommand, pure keybindings, MVU update
├── ui/                # Pure view fns (&App, &UiContext) -> Element + ZWidget
└── tests/             # Unit tests & headless run_headless_smoke_test suites
```

| Layer | Allowed Dependencies | Forbidden Dependencies |
| --- | --- | --- |
| `src/platform/` | `std`, small value enums | `engine`, `app`, `ui` |
| `src/engine/` | Domain crates (`zero-image`, `zero-concurrency`), `UiContext`/`UiWaker`/`ImageHandle` | `app`, `ui`, declarative widgets (`Element`, `ZButton`) |
| `src/app/` | `engine`, `platform`, `ui::view_app`, `zero_ui` | Direct raw `wgpu`/shader internals |
| `src/ui/` | `app::{command, state}`, `platform::i18n`, read-only `engine` math, `zero_ui` | `&mut App`, `std::fs`, `std::thread`, OS/registry calls |

### `A3` — Algebraic State Machines (Zero Boolean Soup)
- Mutually exclusive UI modes and lifecycle states MUST be modeled as sum types (`enum`) so invalid states are unrepresentable at compile time:
  - Drawers: `enum RightDrawer { None, Inspector, Settings }` (never parallel `drawer_a_open: bool` + `drawer_b_open: bool`).
  - Overlays: `enum ActiveOverlay { None, ContextMenu(..), Modal(..) }` (never separate overlapping `open: bool` flags).
  - Async content lifecycles: `enum ContentState<T> { Empty, Loading { .. }, Ready(Box<T>), Error { message } }` (never independent `Option<Handle>`, `Option<String>`, `bool` flags that can drift).

### `A4` — Non-Blocking UI Thread & Bounded Workers
- The UI thread MUST never block on disk I/O, heavy decoding, network calls, or full channels.
- UI-to-worker channels use non-blocking coalescing (`DedicatedWorker::send_latest`); worker-to-UI responses use non-blocking drop-oldest queues (`ZeroSender::send_drop_oldest`) stamped with monotonic `GenerationGate` tokens so stale results are discarded before upload or mutation.
- GPU uploads are per-frame budgeted (for example, at most 4 thumbnails per frame) and continue cleanly via `UiContext::request_redraw_after(...)` + `AppEvent::Tick` rather than spawning extra OS timer threads.

### `A5` — Panic-Free Production Code & Pragmatic Traits (`R_RUST`, `R_NEV`)
- Non-test crate code MUST deny panics at compile time in `src/main.rs` (or `src/lib.rs`):
  ```rust
  #![cfg_attr(
      not(test),
      deny(
          clippy::unwrap_used,
          clippy::expect_used,
          clippy::panic,
          clippy::todo,
          clippy::unimplemented
      )
  )]
  ```
- Mutex locks recover from poisoning via `.unwrap_or_else(|e| e.into_inner())`; fallible boundaries propagate explicit `Result<T, E>` or `Option<T>`.
- Introduce `trait` abstractions **only** at genuine polymorphism seams (`zero_ui::ZWidget` for composable GPU controls, or cross-OS platform adapters) — never single-implementation `IFoo` service wrappers.
- Every `.rs` source file MUST stay modular and strictly `< 450 LOC`.

### `A6` — Binary Size, Feature Gating & Distribution Packaging

#### Release Profile Baseline
Optimize size globally while preserving maximum throughput on SIMD/imaging hot paths:
```toml
[profile.release]
opt-level = "s"
lto = true
codegen-units = 1
panic = "abort"
strip = true

[profile.release.package.zero-simd]
opt-level = 3
[profile.release.package.zero-image]
opt-level = 3
[profile.release.package.fast_image_resize]
opt-level = 3
```

#### Workspace Feature Discipline
- **OS-Scoped GPU Backends**: In `zero-ui-render`, `wgpu` sets `default-features = false` + `features = ["wgsl"]` and enables target backends only for the active OS (Windows: `dx12`, retaining Vulkan-first + DX12/WARP fallback; macOS: `metal`), stripping unused cross-OS backends and `webgpu` (`naga/wgsl-out`).
- **Modular `zero-image` Codec Features**: Heavy decoders in `zero-image` (`default = ["formats-all"]`) are split into opt-in features:
  - `formats-core`: `bmp`, `gif`, `ico`, `jpeg`, `png`, `tiff`, `webp` + EXIF & RAW embedded JPEG preview
  - `formats-extra`: `dds`, `ff`, `hdr`, `pnm`, `qoi`, `tga`
  - Individual heavy decoders: `format-svg` (`resvg`), `format-raw` (`rawloader`), `format-jxl` (`jxl-oxide`), `format-exr` (`image/exr`), `format-psd` (`psd`)
  - `formats-all`: enables all codecs (`ZView` default full workstation build)
- **Zero Crate Duplication**: Audit `cargo tree --duplicates`. Disabling `format-svg` in Core builds eliminates transitive duplicates from `resvg` (`fontdb 0.23`, `rustybuzz 0.20`, `ttf-parser 0.25`, `png 0.17`, `gif 0.13`, `zune-jpeg 0.4`).

#### Verified Binary Size Benchmark (`ZView` win-x64 release)

| Build Configuration | Features & Profile | Output Size | Delta vs Baseline | Smoke Test (`assets/app.png`) |
| --- | --- | --- | --- | --- |
| **Baseline** | `opt-level = 3`, `lto = "thin"`, all codecs | `16.14 MB` | — | Pass |
| **Full Optimized** *(default)* | `formats-all`, `opt-level = "s"`, Fat LTO, `panic = "abort"`, OS-scoped `wgpu`, `opt-level = 3` SIMD hot paths | **`10.06 MB`** | **-37.7% (-6.08 MB)** | `loaded=true` (`nodes=107`) |
| **Core Edition** (`--no-default-features`) | `formats-core` + EXIF/RAW JPEG preview, Fat LTO, `panic = "abort"`, OS-scoped `wgpu` | **`6.48 MB`** | **-59.9% (-9.66 MB)** | `loaded=true` (`nodes=107`) |

#### Distribution & Shared Library Decision Matrix
Rust lacks a stable Rust-level ABI and relies on LTO + monomorphization, so library splitting follows strict trade-offs:

| Strategy | Binary Layout | When to Use |
| --- | --- | --- |
| **Static Single Binary** *(Default)* | One optimized `.exe` (~5–9 MB depending on enabled codecs) | Standalone desktop applications (`ZView`). Smallest total disk footprint, zero DLL hell, full cross-crate LTO dead-code elimination. |
| **Shared Rust `dylib`** (`zero_runtime.dll`) | Small per-app `.exe` (~0.5–1 MB) + shared workspace `.dll` | **ZeroSuite** multi-app installations shipped together in one folder and always compiled from the **same workspace + exact `rustc` version**. Never use `dylib` for a single standalone app (increases total size). |
| **Core `.exe` + C-ABI Plugin `.dll`/`.zext`** (`cdylib`, `#[repr(C)]`) | Slim `.exe` (`6.48 MB` Core) + lazy-loaded `ZEXT v1` plugin packages (`manifest.json` + `bin/<os>-<arch>/`) via [`zero-ext-abi`](../crates/industrial/zero-ext-abi) | Heavy optional format decoders (`RAW`, `JXL`, `EXR`, `SVG`), filters (`zero-photo`), or cross-language `.NET`/C++ extension seams conforming to [`EXTENSION_STANDARD.md`](EXTENSION_STANDARD.md). |

---

## 3. Rust API & Idiomatic Conventions

- **Conversion Prefixes**: `as_*` (cheap borrow), `to_*` (allocating/converting), `into_*` (consumes `self`).
- **Domain Newtypes**: Prefer typed structs/enums over parallel primitive tuples or magic indices.
- **Vector Controls as `ZWidget`**: Encapsulate multi-primitive `CustomPaint` / `z_canvas` / `HitRegion` components into reusable `ZWidget` structs under `src/ui/widgets.rs`.
- **Pure Keymaps**: Map `(KeyCode, KeyModifiers, &App, &UiContext) -> Option<AppCommand>` without mutating state.
- **Test-Only Telemetry**: Gate test-only inspection fields and accessors with `#[cfg(test)]` instead of `#[allow(dead_code)]`.

---

## 4. Pre-Commit Verification Checklist

Every `ZeroApps` desktop application commit MUST pass all 5 gates with exit code `0`:
1. `cargo test` — 100% unit, invariant (`AppCommand` roundtrip, algebraic state mutual exclusion), and headless UI smoke tests pass.
2. `cargo clippy --no-deps --all-targets -- -D warnings` — 0 warnings, 0 panic/unwrap lint violations, 0 dead code.
3. `cargo run -- --smoke-test <fixture>` — headless UI layout & pipeline decode verification passes.
4. `cargo tree --duplicates` — reviewed when adding or upgrading GUI/media dependencies.
5. File size audit — every `src/**/*.rs` file is strictly `< 450 LOC`.
