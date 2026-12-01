# ZeroUI Render Pipeline Bottleneck Analysis (Release Profile)

- **Environment**: Windows (`win-x64`), `rustc 1.99.0`, `wgpu 24.0.5` (`Immediate` present mode), `taffy 0.7.7`, `cosmic-text 0.13.2`
- **Harness**: `cargo run --release -p zero-ui --example bench_zeroui -- --mode <startup|controls|grid10k> --frames 120 --profile`
- **Source Files Profiled**:
  - [`crates/ui/zero-ui-core/src/tree.rs`](../crates/ui/zero-ui-core/src/tree.rs)
  - [`crates/ui/zero-ui-render/src/text.rs`](../crates/ui/zero-ui-render/src/text.rs)
  - [`crates/ui/zero-ui-render/src/gpu.rs`](../crates/ui/zero-ui-render/src/gpu.rs)
  - [`crates/ui/zero-ui/src/app.rs`](../crates/ui/zero-ui/src/app.rs)

---

## 1. Empirical Measurements

### A. Cold Startup Breakdown (`--mode startup`, first frame)

| Stage | Time (ms) | Share of Startup (373.47 ms) | Code Location |
| --- | ---: | ---: | --- |
| **GPU Adapter + Device + WGSL Pipeline Init** | **180.225** | **48.3%** | `GpuRenderer::new_with_vsync` (`gpu.rs`) |
| Win32 Window Creation (`winit`) | 78.544 | 21.0% | `RunnerState::resumed` (`app.rs`) |
| System Font DB Scan (`FontSystem::new`) | 52.412 | 14.0% | `TextEngine::new` (`text.rs`) |
| First Layout (`taffy`, 11 nodes) | 4.799 | 1.3% | `UiTree::build_and_layout` (`tree.rs`) |
| First Text Shaping & Rasterization | 1.342 | 0.4% | `TextEngine::layout_text_instances` (`text.rs`) |
| First GPU Submit + Atlas 4MB Upload | 1.643 | 0.4% | `GpuRenderer::render_profiled` (`gpu.rs`) |
| Process Launch / Misc Overhead | ~54.509 | 14.6% | OS loader + event loop startup |
| **Total Wall Startup** | **373.474** | **100%** | Working Set: **240.16 MB** |

> **Key finding**: Contrary to the earlier assumption that font loading dominates startup, **`wgpu` device/DX12/pipeline initialization (`180.23 ms`) is 3.4x slower than `FontSystem::new()` (`52.41 ms`)**.

---

### B. Steady-State Dashboard (`--mode controls`: 500 live controls, `1,647` nodes, `624` quads, `1,424` glyphs, 120 measured frames)

Wall frame time: **4.639 ms avg** (`P50: 4.505 ms`, `P95: 5.423 ms`, **215.5 FPS**). CPU+GPU pipeline sum: **4.3063 ms**.

| Stage | Avg Time (ms) | Share (%) | Status |
| --- | ---: | ---: | --- |
| **`layout_ms` (`UiTree::build_and_layout`)** | **3.6849** | **85.6%** | **Primary Bottleneck** |
| `text_layout_ms` (`TextEngine` cached emit) | 0.2158 | 5.0% | Fast (shape cache hit) |
| `view_ms` (`BenchApp::view`) | 0.1718 | 4.0% | Moderate (`Element` allocs) |
| `gpu_submit_ms` (VB write + 2 draw calls) | 0.1252 | 2.9% | Very Fast |
| `collect_ms` (`UiTree::collect_draw_list`) | 0.0506 | 1.2% | Very Fast |
| `quad_prep_ms` (Quad instance packing) | 0.0296 | 0.7% | Negligible |
| `acquire_ms` + `present_ms` + `atlas_upload_ms` | 0.0285 | 0.7% | Negligible (`0` atlas uploads) |

---

### C. High-Churn Scroll + Filter (`--mode grid10k`: 10,000 rows virtualized, `306` nodes, `26` quads, `1,107` glyphs, 120 measured frames)

Wall frame time: **5.955 ms avg** (`P50: 5.807 ms`, `P95: 8.086 ms`, **167.9 FPS**). CPU+GPU pipeline sum: **5.7020 ms**.

| Stage | Avg Time (ms) | Share (%) | Status |
| --- | ---: | ---: | --- |
| **`layout_ms` (`UiTree::build_and_layout`)** | **4.4032** | **77.2%** | **Primary Bottleneck (worse at 306 nodes than 1,647)** |
| **`text_layout_ms` (`TextEngine` uncached cells)** | **1.0578** | **18.5%** | **Secondary Bottleneck (5x higher than `controls`)** |
| `gpu_submit_ms` | 0.1223 | 2.1% | Very Fast |
| `view_ms` | 0.0459 | 0.8% | Negligible (`z_virtual_table`) |
| `quad_prep_ms` + `collect_ms` + `acquire_ms` + `present_ms` | 0.0728 | 1.3% | Negligible |

---

## 2. Root Cause Bottlenecks (Code-Verified)

### Bottleneck #1 (85.6% in Controls / 77.2% in Grid10k): Full Tree Rebuild & `taffy.clear()` Every Frame
- **Location**: `UiTree::build_and_layout` (`crates/ui/zero-ui-core/src/tree.rs:73-161`) and `WindowEvent::RedrawRequested` (`crates/ui/zero-ui/src/app.rs:316-360`).
- **What happens today**:
  1. Every redraw (including pure pointer hover changes in `CursorMoved`) calls `self.app.view(&self.ctx)` and **`self.taffy.clear()`**, destroying all 1,647 `TaffyTree` nodes, re-converting `Style -> taffy::Style`, re-inserting leaves and child arrays, and solving Flexbox layout from zero.
  2. In `collect_draw_list`, every `ElementKind::Text(s)` does `s.clone()`, and every `TextEngine::measure(...)` call allocates an owned `text.to_string()` on the heap just to construct `MeasureKey` for a hash lookup.

### Bottleneck #2 (18.5% in Grid10k + Major Cause of `layout_ms` Spike on Scroll): Double Text Shaping on Cache Misses
- **Location**: `TextEngine::measure` and `TextEngine::layout_text_instances` (`crates/ui/zero-ui-render/src/text.rs:125-330`).
- **What happens today**:
  - When scrolling through 10,000 rows (`grid10k`), ~132 unseen cell strings (`SKU-xxxxx`, price, stock) enter the viewport each frame.
  - Step A: `taffy` invokes `TextMeasurer::measure` (`font_size` in logical px), which creates a `cosmic_text::Buffer`, runs HarfBuzz/rustybuzz shaping, and **discards all shaped glyph positions**, caching only `(w, h)`.
  - Step B: `render_profiled` calls `TextEngine::layout_text_instances` (`font_size * scale`), **misses `shape_cache` for the same unseen cell text**, and creates a second `cosmic_text::Buffer` to shape the exact same string a second time!
  - Even on cache hits, `layout_text_instances` still allocates `ShapeKey { text: cmd.text.clone(), ... }` and `render_profiled` allocates fresh `Vec<QuadInstance>` and `Vec<TexInstance>` buffers each frame.

### Bottleneck #3 (100% GPU Init = 180 ms + 240 MB RAM Baseline): Uncached WGSL/DX12 Init & Full Font DB Scan
- **Location**: `GpuRenderer::new_with_vsync` (`crates/ui/zero-ui-render/src/gpu.rs:208-290`) and `TextEngine::new` (`text.rs:64`).
- **What happens today**:
  - `wgpu::Instance::default()` probes all backends, compiles `shader.wgsl` without a persistent `PipelineCache` (`cache: None`), and `FontSystem::new()` scans the entire Windows font directory synchronously before the first window frame appears.
  - Resident footprint reaches `~240 MB` working set / `~200 MB` private bytes immediately from DX12/Vulkan driver allocations + full font database + `4 MB` RGBA glyph atlas (`1024x1024x4`).

### Bottleneck #4 (Architectural / Correctness Ceiling): Unlayered 2-Pass Draw Ordering & Synchronous Full-Atlas Upload
- **Location**: `GpuRenderer::render_profiled` (`crates/ui/zero-ui-render/src/gpu.rs:568-745`).
- **What happens today**:
  - Whenever any glyph rasterizes (`atlas_dirty = true`), `take_dirty_atlas()` uploads the full **4 MB** (`1024x1024x4`) texture (`0.675 ms` first frame; grows with dynamic typing/scrolling) rather than uploading only the dirty bounding rows (`cursor_y .. cursor_y + shelf_h`).
  - Render order strictly draws all quads (`quad_pipeline`), then all images, then all text (`atlas_bind_group`). Expanding desktop controls (e.g., `z_select` floating menus, tooltips, modals, popovers) requires z-layer / command-run batching so overlay quads occlude underlying text cleanly.
  - Scroll containers currently manage row indices manually (`z_virtual_table`) rather than having a built-in clipped `z_scroll_view` with native scrollbar hit-testing and wheel state.

---

## 3. Prioritized Optimization & Capability Roadmap

| Priority | Initiative | Target Stage / Issue | Expected Impact |
| --- | --- | --- | --- |
| **P0 (Quick Wins)** | 1. Unify text measure + shape cache at `scale = 1.0` (single `cosmic_text::Buffer` pass) + zero-alloc `hashbrown::HashTable` / `Equivalent` lookup on `&str` (no `.to_string()` per lookup) + scratch `Vec` reuse in `GpuRenderer` | `grid10k` `layout_ms` (`4.40 ms`) + `text_layout_ms` (`1.06 ms`) | **-50% to -70%** frame time on scrolling (`~5.7 ms` -> `~1.8–2.5 ms`) |
| **P0 (Quick Wins)** | 2. Paint-only fast path for hover/cursor-move in `app.rs` (skip `view()` + `taffy` when layout inputs are unchanged) + dirty-row `write_texture` for `TextEngine` atlas | Hover redraw (`3.68 ms` -> `<0.25 ms`) + atlas uploads (`4 MB` -> `<32 KB`) | Instant hover responsiveness & elimination of mid-scroll upload stalls |
| **P1 (Architecture)** | 3. Incremental retained `UiTree` diffing (keyed node reconciliation, mutate `taffy::Style` only on changed nodes) + `TextCache`/`Arc<str>` instead of `String::clone` | `controls` `layout_ms` (`3.68 ms`, 85.6% of frame) | **-60% to -80%** layout CPU time on large dashboards (`500+` controls -> **400+ FPS**) |
| **P1 (Architecture)** | 4. Z-index / Paint-Layer run batching (flush `(quad, tex)` batches per z-layer) + built-in `z_scroll_view` primitive | Correct overlays (`z_select` popups, modals, tooltips, nested scroll) | Unlocks full desktop window/popup composition while keeping <10 draw calls |
| **P1 (Startup/RAM)** | 5. `wgpu::PipelineCache` persistence on disk + lazy/subset font loading (`FontSystem::new_with_locale_and_db` with UI font priority) + async shell splash readiness | `gpu_init_ms` (`180 ms`) + `font_init_ms` (`52 ms`) + RAM (`240 MB`) | Reduces cold startup toward **<150–180 ms** and lowers idle font memory |
| **P2 (Desktop Parity)** | 6. Rich text selection/caret editing + OS clipboard (`arboard`), IME composition pre-edit (`WindowEvent::Ime`), and accessibility (`accesskit`) | Enterprise ERP form parity with WinForms/WPF | Production readiness for full `ZView` / SCADA / ERP desktop migration |

---

## 4. P0 Optimization Verification (Before vs After)

Implemented in commit `P0` across:
- [`crates/ui/zero-ui-render/src/text.rs`](../crates/ui/zero-ui-render/src/text.rs): unified single-pass `CachedTextLayout` (`measure` populates glyph positions so `layout_text_instances` never re-shapes), FNV-1a zero-alloc `&str` lookup, ASCII `Shaping::Basic` fast path, and horizontal dirty-band atlas tracking (`DirtyAtlasSlice`).
- [`crates/ui/zero-ui-render/src/gpu.rs`](../crates/ui/zero-ui-render/src/gpu.rs): reusable scratch `Vec` buffers (`quad_scratch`, `wire_scratch`, `text_scratch`) and sub-rect `write_texture` atlas uploads.
- [`crates/ui/zero-ui-core/src/tree.rs`](../crates/ui/zero-ui-core/src/tree.rs): zero child `Vec` allocation for leaf nodes.
- [`crates/ui/zero-ui/src/app.rs`](../crates/ui/zero-ui/src/app.rs): paint-only hover fast path (`CursorMoved` skips `view()` + `taffy` relayout when `layout_dirty == false`).

| Scenario / Metric | Before P0 | After P0 | Delta |
| --- | ---: | ---: | --- |
| **`grid10k` Wall Frame Time (120f)** | `5.955 ms` (`167.9 FPS`) | **`3.077 ms` (`325.0 FPS`)** | **1.94x faster (-48.3%)** |
| **`grid10k` P95 Frame Time** | `8.086 ms` | **`4.822 ms`** | **-40.4%** |
| **`grid10k` `layout_ms`** | `4.4032 ms` | **`1.2215 ms`** | **3.60x faster (-72.3%)** |
| **`grid10k` `text_layout_ms`** | `1.0578 ms` | **`0.0984 ms`** | **10.75x faster (-90.7%)** |
| **`controls` Wall Frame Time (120f)** | `4.639 ms` (`215.5 FPS`) | **`4.385 ms` (`228.1 FPS`)** | **-5.5%** |
| **`controls` `text_layout_ms`** | `0.2158 ms` | **`0.1213 ms`** | **1.78x faster (-43.8%)** |
| **Test Suite (`zero-ui* --all-targets`)** | `8/8` passed | **`10/10` passed** | Added single-pass & dirty-band proofs |

> **Empirical conclusion after P0**: Text double-shaping is eliminated (`text_layout_ms <= 0.12 ms`), leaving `taffy.clear()` full-tree relayout (`controls` `layout_ms = 3.5936 ms`, `87.3%` of CPU pipeline) and `acquire_ms` DX12 swapchain wait (`1.2685 ms` in `grid10k` now that CPU dropped below GPU cadence) as the dominant remaining opportunities for **P1** (incremental retained `UiTree` + Z-layer batching + `PipelineCache`).

---

## 5. P1 Optimization Verification (Baseline vs P0 vs P1)

Implemented across:
- [`crates/ui/zero-ui-core/src/tree.rs`](../crates/ui/zero-ui-core/src/tree.rs), [`style.rs`](../crates/ui/zero-ui-core/src/style.rs), [`draw.rs`](../crates/ui/zero-ui-core/src/draw.rs), [`element.rs`](../crates/ui/zero-ui-core/src/element.rs): incremental retained-arena `UiTree` reconciliation (no `taffy.clear()`, `layout_eq` separating layout vs paint-only fields, cached `last_measured` text width skipping unchanged monospace `mark_dirty`, `DrawList` recycled `text_pool`, and hierarchical `z_index` + `scroll_y`).
- [`crates/ui/zero-ui-render/src/gpu.rs`](../crates/ui/zero-ui-render/src/gpu.rs): `wgpu::Backends::PRIMARY`, persistent disk `PipelineCache`, and sorted Z-layer sub-range draw batching (zero extra vertex buffers; fast 2-call path when `has_layers == false`).
- [`crates/ui/zero-ui/src/app.rs`](../crates/ui/zero-ui/src/app.rs), [`widgets/inputs.rs`](../crates/ui/zero-ui/src/widgets/inputs.rs), [`widgets/navigation.rs`](../crates/ui/zero-ui/src/widgets/navigation.rs): background-thread `TextEngine::new()` overlapping GPU/window init, `z_index(20)` on expanded `z_select` popups, and `z_scroll_view`.

| Scenario / Metric | Baseline | After P0 | After P1 | Total Gain (vs Baseline) |
| --- | ---: | ---: | ---: | --- |
| **`font_init_ms` (wall wait on main thread)** | `52.412 ms` | `51.451 ms` | **`0.008 ms`** | **-99.98% (overlapped GPU init)** |
| **Cold Startup (`run_bench.ps1` median of 5)** | `322.683 ms` | — | **`240.878 ms`** | **-25.4%** (`235.29 MB` WS) |
| **500 Controls (`run_bench.ps1` vs WinForms)** | `5.045 ms` (`198.2 FPS`) | `4.385 ms` (`228.1 FPS`) | **`3.833 ms` (`260.9 FPS`)** | **`1.32x` faster · `52.47x` vs WinForms** |
| **500 Controls `layout_ms` (`--profile`)** | `3.6849 ms` | `3.5936 ms` | **`3.0138 ms`** | **-18.2%** (with 125 bars mutating every frame; `0 ms` when static) |
| **10k Virtual Grid (`--profile`)** | `5.955 ms` (`167.9 FPS`) | `3.077 ms` (`325.0 FPS`) | **`2.694 ms` (`371.2 FPS`)** | **`2.21x` faster (-54.8%) · `20.47x` vs WinForms** |
| **10k Grid `layout_ms` (`--profile`)** | `4.4032 ms` | `1.2215 ms` | **`0.7400 ms`** | **`5.95x` faster (-83.2%)** |
| **Unit Tests (`zero-ui* --all-targets`)** | `8/8` | `10/10` | **`14/14` passed** | Zero failures, zero warnings |

---

## 6. P2 Optimization & Desktop Parity Verification

Implemented across:
- [`crates/ui/zero-ui-core/src/element.rs`](../crates/ui/zero-ui-core/src/element.rs), [`tree.rs`](../crates/ui/zero-ui-core/src/tree.rs): O(1) keyed subtree memoization (`Element::memo(key)` + `reuse_memo(key)`), short-circuiting both `view()` construction and `reconcile_node` / `taffy` traversal on unchanged branches.
- [`crates/ui/zero-ui-render/src/gpu.rs`](../crates/ui/zero-ui-render/src/gpu.rs): triple-buffered uncapped swapchain (`desired_maximum_frame_latency = 3` when `vsync == false`) reducing DX12 `acquire_ms` stalls.
- [`crates/ui/zero-ui/src/clipboard.rs`](../crates/ui/zero-ui/src/clipboard.rs), [`app.rs`](../crates/ui/zero-ui/src/app.rs), [`widgets/inputs.rs`](../crates/ui/zero-ui/src/widgets/inputs.rs): zero-dependency Win32 Unicode clipboard (`CF_UNICODETEXT`), `KeyModifiers`, `WindowEvent::Ime` (`ImePreedit` / `ImeCommit` for Vietnamese input methods), and rich UTF-8 `TextInputState` (`z_text_input_state` with cursor, `Shift` selection, and `Ctrl+A/C/X/V`).

| Scenario / Metric | Baseline | After P1 | After P2 | Gain vs Baseline |
| --- | ---: | ---: | ---: | --- |
| **10k Virtual Grid (`--profile`, 120f)** | `5.955 ms` (`167.9 FPS`) | `2.694 ms` (`371.2 FPS`) | **`2.232 ms` (`448.0 FPS`)** | **`2.67x` faster (-62.5%)** |
| **10k Grid DX12 `acquire_ms`** | `0.015 ms` | `1.3447 ms` | **`0.8714 ms`** | **-35.2% vs P1** (`P95 = 2.439 ms`) |
| **500 Controls Full-Mutate (`--profile`)** | `4.639 ms` (`215.5 FPS`) | `3.943 ms` (`253.6 FPS`) | **`3.678 ms` (`271.9 FPS`)** | **`1.26x` faster (`P95 = 4.153 ms`)** |
| **500 Controls Memoized (`controls_memo`)** | — | — | **`2.262 ms` (`442.1 FPS`)** | **`layout_ms = 0.6718 ms` (-76.8% vs `controls`)** |
| **Unit Tests (`zero-ui* --all-targets`)** | `8/8` | `14/14` | **`17/17` passed** | Zero failures, zero warnings |

---

## 7. P3 Optimization & Native Accessibility Verification

Implemented across:
- [`crates/ui/zero-ui-core/src/a11y.rs`](../crates/ui/zero-ui-core/src/a11y.rs), [`element.rs`](../crates/ui/zero-ui-core/src/element.rs), [`tree.rs`](../crates/ui/zero-ui-core/src/tree.rs), [`lib.rs`](../crates/ui/zero-ui-core/src/lib.rs): zero-dependency semantic accessibility metadata (`A11yRole`, `A11yProps`, lazy `Option<Box<A11yProps>>`) and on-demand `UiTree::build_a11y_snapshot()` with pure-layout wrapper pruning and atomic interactive label inference.
- [`crates/ui/zero-ui-render/src/gpu.rs`](../crates/ui/zero-ui-render/src/gpu.rs), [`lib.rs`](../crates/ui/zero-ui-render/src/lib.rs): off-thread `GpuPreInit::start()` (`Instance + Adapter + Device + VkPipelineCache + Bgra8UnormSrgb` pipelines) overlapping hidden window creation + font scan, with Vulkan-first selection on Windows + automatic `PRIMARY` fallback and release `DISCARD_HAL_LABELS`.
- [`crates/ui/zero-ui/Cargo.toml`](../crates/ui/zero-ui/Cargo.toml), [`src/a11y.rs`](../crates/ui/zero-ui/src/a11y.rs), [`src/app.rs`](../crates/ui/zero-ui/src/app.rs), [`widgets/{buttons,inputs,navigation}.rs`](../crates/ui/zero-ui/src/widgets/inputs.rs): `accesskit 0.25` + `accesskit_winit 0.34` (`rwh_06`) Windows UIA integration (`Click`, `Focus`, `SetValue` -> `ImeCommit`), physical DPI coordinate scaling, 2 Hz (`500 ms`) coalescing during `continuous_redraw` animations with `0 ms` instant flush on discrete user input, and `GpuInitTimings` sub-stage profiling.

### Empirical Windows iGPU Findings (`Intel UHD Graphics 630`)
1. **Vulkan-first vs Forced DX12 on Windows**:
   - An intermediate P3 run forcing `wgpu::Backends::DX12` nearly doubled RAM (`235 MB` -> **`447–459 MB`** working set), missed the pipeline cache (`gpu_cache_hit = false`, cold FXC compile `550.9 ms`), and degraded `present_ms` (`0.012 ms` -> `0.106 ms`) + `grid10k` throughput (`448 FPS` -> `369 FPS`).
   - Restoring **Vulkan-first (`Backends::VULKAN` + `PRIMARY` fallback)** restored **`232.5 MB`** cold working set, enabled **`gpu_cache_hit = true`** on every warm startup, and dropped main-thread `gpu_init_ms` to **`62.0–97.8 ms`**.
2. **Windows UIA Event Coalescing (`0 ms` interactive / `500 ms` animation)**:
   - Because desktop UIA clients send `WM_GETOBJECT` on launch, publishing `TreeUpdate` synchronously on every `continuous_redraw` frame (`160–400 Hz`) added `+2.20 ms/frame` in 1,647-node `controls`. Coalescing animation refreshes to `500 ms` reduced continuous per-frame UIA overhead to **`0.002–0.018 ms`**.

| Scenario / Metric | Baseline | After P2 | After P3 | Gain vs Baseline / P2 |
| --- | ---: | ---: | ---: | --- |
| **Cold/Warm Startup (`--profile`, med of 5)** | `373.474 ms` | `268.145 ms` | **`184.643 ms`** (`166.99–203.78`) | **`2.02x` faster (-50.6% vs Base / -31.1% vs P2)** |
| **Main-Thread `gpu_init_ms` (`startup`)** | `180.225 ms` | `162.285 ms` | **`87.909 ms`** (`66.17–97.75`) | **`2.05x` faster (`-45.8%` vs P2, Vulkan + PreInit)** |
| **Startup RAM (`working_set_mb`)** | `240.16 MB` | `235.15 MB` | **`232.48 MB`** (`188.7 MB` priv) | **`-3.2%` vs Baseline** (`-49.2%` vs forced DX12) |
| **10k Virtual Grid (`--profile`, 120f)** | `5.955 ms` (`167.9 FPS`) | `2.232 ms` (`448.0 FPS`) | **`2.467 ms` (`405.4 FPS`, `P50 = 2.206 ms`)** | **`2.41x` faster vs Base** (`P50` matches P2) |
| **500 Controls Memoized (`controls_memo`)** | — | `2.262 ms` (`442.1 FPS`) | **`2.875 ms` (`347.9 FPS`, `P50 = 2.346 ms`)** | **`P50` within 1.3% of P2** (`layout_ms = 0.7097 ms`) |
| **500 Controls Full-Mutate (`controls`)** | `4.639 ms` (`215.5 FPS`) | `3.678 ms` (`271.9 FPS`) | **`4.963 ms` (`201.5 FPS`, `P50 = 4.604 ms`)** | **`P50 = 4.604 ms`** (live AccessKit UIA active) |
| **Unit Tests (`zero-ui* --all-targets`)** | `8/8` | `17/17` | **`19/19` passed** | Added UIA snapshot pruning & AccessKit mapping proofs |

---

## 8. P4 Comprehensive Optimization & Desktop Architecture Verification

Implemented across:
- [`crates/ui/zero-ui-core/src/style.rs`](../crates/ui/zero-ui-core/src/style.rs), [`element.rs`](../crates/ui/zero-ui-core/src/element.rs), [`tree/mod.rs`](../crates/ui/zero-ui-core/src/tree/mod.rs), [`tree/paint.rs`](../crates/ui/zero-ui-core/src/tree/paint.rs), [`tree/a11y_snapshot.rs`](../crates/ui/zero-ui-core/src/tree/a11y_snapshot.rs):
  - **Relayout Boundaries**: Fixed `Px×Px` and `.contain_layout()` containers trap descendant layout invalidations and solve local `taffy::compute_layout_with_measure` subtrees (`partial_relayouts`) without re-running root Flexbox.
  - **`Cow<'static, str>` Zero-Alloc Static Text**: `text_static(&'static str)` avoids heap string allocations for static UI labels.
  - **`PositionMode::Absolute` & `FocusManager` Tree Hooks**: Added `.absolute()` / `.top()` / `.right()` / `.bottom()` / `.left()`, `focusable_actions()`, `:focus-visible` quad ring rendering (`collect_draw_list_with_focus`), and `build_a11y_snapshot_with_focus`.
- [`crates/ui/zero-ui-render/src/text.rs`](../crates/ui/zero-ui-render/src/text.rs), [`shader.wgsl`](../crates/ui/zero-ui-render/src/shader.wgsl), [`gpu/mod.rs`](../crates/ui/zero-ui-render/src/gpu/mod.rs), [`gpu/render.rs`](../crates/ui/zero-ui-render/src/gpu/render.rs):
  - **`R8Unorm` 1-Byte Glyph Atlas**: Shrunk glyph atlas RAM/VRAM footprint **4x (`4 MB` → `1 MB`)** and fragment sampling to `.r` coverage (`first_atlas_ms`: `0.918 ms` → **`0.250 ms`**, `-72.8%`).
  - **Selective Core Font Loading**: Loads 7 core Win32 UI fonts (`segoeui`, `segoeuib`, `consola`, `consolab`, `arial`, `arialbd`, `seguisym`) via `fontdb::Database` + `FontSystem::new_with_locale_and_db`, cutting `first_layout_ms` by **`4.24x`** (`4.585 ms` → **`1.082 ms`**) and reducing process working set.
- [`crates/ui/zero-ui/src/a11y.rs`](../crates/ui/zero-ui/src/a11y.rs), [`app/mod.rs`](../crates/ui/zero-ui/src/app/mod.rs), [`app/runner.rs`](../crates/ui/zero-ui/src/app/runner.rs), [`widgets/{inputs,navigation,data}.rs`](../crates/ui/zero-ui/src/widgets/navigation.rs):
  - **Incremental `A11yDiffCache`**: Emits delta-only `accesskit::TreeUpdate` (`tree: None`) after initial snapshot and skips clean frames completely (`None`).
  - **Keyboard `Tab` / `Shift+Tab` Focus Cycle + Floating Overlays**: `UiContext.focused_action`, floating `.absolute().z_index(40)` `z_select` dropdowns (zero layout shift), and `.absolute().z_index(100)` `z_modal`.

| Scenario / Metric | Baseline | After P3 | After P4 | Gain (vs P3 / vs Baseline) |
| --- | ---: | ---: | ---: | --- |
| **Cold/Warm Startup (`--profile`, med 5)** | `373.474 ms` | `184.643 ms` | **`191.074 ms`** (`174.15–216.09`) | **`1.95x` vs Base** (`first_layout = 1.082 ms`) |
| **First Atlas Upload (`first_atlas_ms`)** | `1.643 ms` (with submit) | `0.918 ms` (med) | **`0.250 ms`** (`0.210–0.278`) | **`-72.8%` vs P3** (`R8Unorm` 1 MB atlas) |
| **Startup RAM (`working_set_mb`)** | `240.16 MB` | `232.48 MB` | **`225.82 MB`** (`183.1 MB` priv) | **`-14.3 MB` vs Base** (`-6.7 MB` vs P3) |
| **500 Controls (`--profile`, 120f)** | `4.639 ms` (`215.5 FPS`) | `4.963 ms` (`201.5 FPS`) | **`4.140 ms` (`241.6 FPS`, `P50 = 3.806 ms`)** | **`+19.9%` FPS vs P3** (`layout = 3.022 ms`) |
| **500 Controls Memoized (`controls_memo`)** | — | `2.875 ms` (`347.9 FPS`) | **`2.623 ms` (`381.2 FPS`, `P50 = 2.233 ms`)** | **`layout = 0.4980 ms` (`-29.8%` vs P3)** |
| **10k Virtual Grid (`--profile`, 120f)** | `5.955 ms` (`167.9 FPS`) | `2.467 ms` (`405.4 FPS`) | **`2.518 ms` (`397.1 FPS`, `P50 = 2.219 ms`)** | **`layout = 0.5448 ms` (`-87.6%` vs Base)** |
| **Unit Tests (`zero-ui* --all-targets`)** | `8/8` | `19/19` | **`22/22` passed** | Zero failures, zero warnings |

---

## 9. Post-P4 Evolution: Desktop Feature Parity (P5–P8), GPU/Text Sharpness & C1 Customization

Subsequent commits extended ZeroUI from core throughput optimizations into a full-featured GPU desktop toolkit (`53/53` unit tests + release headless smoke tests passing with zero compiler warnings):

- **P5a & P5b — Robustness & Native Pointer/Editing**: Atlas overflow reset/recovery, reusable image vertex buffers, zero-Taffy scroll (`scroll_x`/`scroll_y`), modal pointer/focus isolation, `CursorKind`, `disabled`, pointer capture, click-on-release semantics, `RightClick`/`DoubleClick`, keyboard activation, password masking, Undo/Redo, and draggable sliders/scrollbars.
- **P6 — Layout & Visual Polish**: `DisplayMode::Grid`, `FlexWrapMode::Wrap`, SDF elevation shadows, per-side borders (`BORDER_TOP/RIGHT/BOTTOM/LEFT`), rounded container clipping (`clip_radius`), BGRA 2x2 mipmap downsampling, `TextAlign`/`TextOverflow::Ellipsis`, geometric `ZIcon` suite, GPU channel isolation (R/G/B/Alpha/Luma) + alpha checkerboard.
- **P7 — Enterprise Controls & Motion**: Constrained column width truncation (`no_shrink` + `w_full`), `max_w`/`max_h`, `action_id` FNV-1a IDs, `Tween`/`Spring` animations, `clamp_overlay_pos`, DPI/system theme change events, `rfd` native file dialogs, `z_data_grid`, `z_tree_view`, `z_context_menu`, `z_splitter_v`/`h`, `z_toast`, `z_tooltip`, `z_error_state`.
- **P8 — Portal, Frameless Chrome & TextArea**: Rounded clip propagation to images and text, root overlay `.portal()` escaping parent clip/scroll in both paint and hit-testing, `UiContext::request_redraw_after` (`ControlFlow::WaitUntil` + `AppEvent::Tick`), frameless window controls (`z_window_titlebar`, minimize/maximize/drag), `TextInputState` horizontal scroll, and multi-line `TextAreaState` / `z_textarea`.
- **GPU & Text Sharpness Pass (`perf(zero-ui-render)`)**: Dedicated Nearest-sampled `glyph_pipeline` (`vs_glyph`/`fs_glyph`) with dual-polarity sRGB stem compensation (`gamma` 0.62–1.24), vertex-stage `to_output_rgb` conversion, pixel-edge quad snapping (`snap_quad_rect`), integer `font_px` hinting + `SubpixelBin::Zero` Y-binning, `2048x2048` glyph atlas, reusable `Buffer` + O(1) `ellipsis_cache`, in-place `GpuImage` texture reuse, and O(N + L) counting-sort layer batching.
- **C1 — Deep Control Customization**: `Density` / geometry / focus tokens in `ZTheme` (`with_density`, `with_accent`, `with_radius`), `.bg_gradient()` linear gradients in WGSL, `.hover_border()` / `.active_border()` / `.focus_border()` / `.focus_ring()` / `.hover_color()` (inherited by passive children), plus customizable builders and slots (`ZButton`, `ZCard`, `z_text_input_styled`, `z_data_grid_row_cells`, `z_tree_view_custom`).
- **C2 — GPU 2D SDF Vector Canvas (`zero-ui-core/src/canvas.rs`, `zero-ui-render` Pipeline 4, `zero-ui/src/widgets/canvas.rs`)**: Dedicated 4th `wgpu` pipeline (`vs_vector`/`fs_vector`, `VectorInstance`, `vector_pipeline`, `zeroui_pipeline_cache_v7_`) rendering analytical SDF lines, circles, arcs/rings, quadratic Béziers, and rounded rects in `CanvasPainter` + `z_canvas`, `z_radial_gauge`, `z_sparkline`, and `z_knob`.
- **C3 — `CustomPaint`, Non-Rectangular `HitRegion`, and `ZWidget` (`zero-ui-core/src/custom_paint.rs`)**: Retained `PaintCtx` / `CustomPainter` callbacks, analytical hit shapes (`.hit_circle()`, `.hit_ring()`, `.hit_rounded()`, `.hit_test_fn()`), composable `ZWidget` trait (`.child_widget()`, impls on `ZButton` / `ZCard`, `.hit_circle()` on `z_knob`), plus `z_sparkline_auto` and `z_donut_chart`.
- **Latest Verification (`zero-ui*`)**: `zero-ui-core` **29/29**, `zero-ui-render` **13/13**, `zero-ui` **17/17** (`59/59` total), plus headless release smoke tests (`control_gallery` 172 nodes, `zview_mini` 54 nodes).
