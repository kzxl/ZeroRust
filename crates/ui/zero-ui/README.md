# ZeroUI (`zero-ui`)

Sovereign pure-Rust desktop UI framework built inside `ZeroRust` (`winit` + `wgpu` SDF + `taffy` Flexbox + `cosmic-text` + `zero-image`).

---

## Architecture

| Crate | Responsibility |
| --- | --- |
| [`zero-ui-core`](../zero-ui-core) | Retained flat-arena `UiTree`, `taffy` Flexbox layout, Living Slate design tokens (`ZTheme`), viewport culling, reverse paint-order hit-testing |
| [`zero-ui-render`](../zero-ui-render) | 2-draw-call instanced `wgpu` SDF rounded-rect + texture pipelines, cached `cosmic-text` measurement & shaping + 1024x1024 R8Unorm 1-byte glyph atlas, direct BGRA32 upload |
| [`zero-ui`](.) | Window & event loop runner (`run`, `run_with_options`), modular widget suite (`widgets/`), keyboard/text input handling, headless smoke-test driver (`run_headless_smoke_test`) |

---

## Widget Catalog

Exported at crate root (`use zero_ui::*;`):

- **Buttons & Actions** ([`widgets/buttons.rs`](src/widgets/buttons.rs)): `z_button_primary`, `z_button_secondary`, `z_button_danger`, `z_button_ghost`, `z_toggle_button`, `z_icon_button`, `z_segmented_control`
- **Inputs & Selection** ([`widgets/inputs.rs`](src/widgets/inputs.rs)): `z_text_input`, `z_checkbox`, `z_switch`, `z_radio_group`, `z_slider`, `z_select`
- **Navigation & Containers** ([`widgets/navigation.rs`](src/widgets/navigation.rs)): `z_card`, `z_tabs`, `z_sidebar_item`, `z_breadcrumb`, `z_divider_h`, `z_divider_v`
- **Data Visualization & Virtualization** ([`widgets/data.rs`](src/widgets/data.rs)): `z_virtual_table` (O(1) DOM node materialization), `z_table_row`, `z_kpi_card`, `z_progress_bar`, `z_list_item`, `z_histogram_bars`
- **Feedback & 4-State Matrix** ([`widgets/feedback.rs`](src/widgets/feedback.rs)): `z_badge`, `z_status_pill`, `z_alert`, `z_empty_state`, `z_skeleton_rows`, `StatusTone`

---

## Partial-View Code Organization

For large screens, split `impl MyApp { fn view_*(...) -> Element }` across focused files (matching C# `partial class` ergonomics without macros). See [`examples/zview_mini`](examples/zview_mini):

- `main.rs`: state, event handling, root layout assembly
- `titlebar.rs`: window bar & theme toggle
- `toolbar.rs`: navigation, zoom presets, panel toggle
- `viewport.rs`: GPU image surface with zoom/pan
- `exif_drawer.rs`: metadata key-value inspector & 48-bar histogram
- `statusbar.rs`: image dimensions, latency, live node/culling/FPS counters

---

## Runnable Examples & Benchmarks

```powershell
# 1. Interactive Control Gallery (25+ controls + 10k Virtual DataGrid + Dark/Light toggle)
cargo run --release -p zero-ui --example control_gallery
cargo run --release -p zero-ui --example control_gallery -- --smoke-test

# 2. ZView Mini GPU Image Viewer
cargo run --release -p zero-ui --example zview_mini -- path/to/image.png
cargo run --release -p zero-ui --example zview_mini -- --smoke-test path/to/image.png

# 3. Raw Performance Benchmark vs WinForms (.NET 8)
cargo run --release -p zero-ui --example bench_zeroui -- --mode controls --frames 120
cargo run --release -p zero-ui --example bench_zeroui -- --mode grid10k --frames 120
pwsh -NoProfile -File benchmarks/run_bench.ps1
```

See [`../../../benchmarks/BENCHMARK_RESULTS.md`](../../../benchmarks/BENCHMARK_RESULTS.md) for measured throughput, P95 latency, cold startup, memory, and binary size comparisons against WinForms (.NET 8).
