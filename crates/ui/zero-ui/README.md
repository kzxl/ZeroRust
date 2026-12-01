# ZeroUI (`zero-ui`)

Sovereign pure-Rust desktop UI framework built inside `ZeroRust` (`winit` + `wgpu` SDF + `taffy` Flexbox + `cosmic-text` + `zero-image`).

---

## Architecture

| Crate | Responsibility |
| --- | --- |
| [`zero-ui-core`](../zero-ui-core) | Retained flat-arena `UiTree`, `taffy` Flexbox & Grid layout, Living Slate design tokens (`ZTheme`, `Density`), state styles & linear gradients, `Tween`/`Spring` animations, compile-time `action_id`, overlay `.portal()`, viewport culling, reverse paint-order hit-testing |
| [`zero-ui-render`](../zero-ui-render) | Layered instanced `wgpu` 4-pipeline renderer: pixel-edge snapped SDF rects (linear gradients/shadows/per-side borders/rounded clip) + 2D SDF vector canvas (line/circle/arc/triangle/bezier) + mipmapped image pipeline + Nearest-sampled crisp glyph pipeline (`2048x2048` R8Unorm atlas, O(1) ellipsis cache) |
| [`zero-ui`](.) | Window & event loop runner (`run`, `run_with_options`, frameless chrome, `request_redraw_after`), pointer capture, AccessKit UIA, IME & clipboard, modular enterprise widget suite (`widgets/`, `z_canvas`), headless smoke-test driver (`run_headless_smoke_test`) |

---

## Widget Catalog

Exported at crate root (`use zero_ui::*;`):

- **Buttons & Icons** ([`widgets/buttons.rs`](src/widgets/buttons.rs), [`widgets/custom.rs`](src/widgets/custom.rs), [`widgets/icons.rs`](src/widgets/icons.rs)): `ZButton` (`ButtonStyle` with icon/leading/trailing slots & `.bg_gradient()`), `z_button_primary`, `z_button_secondary`, `z_button_danger`, `z_button_ghost`, `z_toggle_button`, `z_icon_button`, `z_segmented_control`, `z_icon` (`ZIcon`)
- **Inputs & Selection** ([`widgets/inputs.rs`](src/widgets/inputs.rs), [`widgets/text_input.rs`](src/widgets/text_input.rs), [`widgets/text_area.rs`](src/widgets/text_area.rs)): `z_text_input`, `z_text_input_state`, `z_text_input_styled` (`TextInputState`, `InputStyle` with leading/trailing slots), `z_textarea` (`TextAreaState`), `z_checkbox`, `z_switch`, `z_radio_group`, `z_slider`, `z_slider_draggable`, `z_select`
- **Navigation, Overlays & Splitters** ([`widgets/navigation.rs`](src/widgets/navigation.rs), [`widgets/custom.rs`](src/widgets/custom.rs)): `ZCard` (`CardStyle` with header action & footer slots), `z_window_titlebar`, `z_card`, `z_tabs`, `z_sidebar_item`, `z_breadcrumb`, `z_scroll_view`, `z_scroll_view_interactive`, `z_modal`, `z_context_menu`, `z_splitter_v`, `z_splitter_h`, `z_divider_h`, `z_divider_v`
- **2D Vector Canvas & Data Visualization** ([`widgets/canvas.rs`](src/widgets/canvas.rs), [`widgets/data.rs`](src/widgets/data.rs)): `z_canvas` (`CanvasPainter` — line, circle, arc, triangle, quad/cubic bezier, area chart), `z_radial_gauge`, `z_sparkline`, `z_sparkline_auto` (`CustomPaint`), `z_donut_chart` (`HitRegion::Ring`), `z_knob` (`HitRegion::Circle`), `z_data_grid`, `z_data_grid_row`, `z_data_grid_row_cells`, `z_virtual_table`, `z_table_row`, `z_tree_view`, `z_tree_view_custom`, `z_kpi_card`, `z_progress_bar`, `z_list_item`, `z_histogram_bars`
- **Feedback & 4-State Matrix** ([`widgets/feedback.rs`](src/widgets/feedback.rs)): `z_badge`, `z_status_pill`, `z_alert`, `z_toast`, `z_tooltip`, `z_empty_state`, `z_error_state`, `z_skeleton_rows`, `StatusTone`

---

## Deep Customization & Theming

ZeroUI supports four customization layers without writing custom shaders:

1. **Theme & Density Tokens (`ZTheme`, `Density`)**: Adjust spacing and heights globally via `ZTheme::obsidian_dark().with_density(Density::Compact | Standard | Comfortable).with_accent(color).with_radius(sm, md, lg)`, or customize semantic palette colors per subtree.
2. **Element State Styles & GPU Gradients**: Chain `.bg_gradient(start, end, angle_deg)`, `.hover_bg(...)`, `.active_bg(...)`, `.hover_border(...)`, `.active_border(...)`, `.focus_border(...)`, `.focus_ring(...)`, `.hover_color(...)` (inherited by passive child `text(...)`), `.active_color(...)`, and `.apply(|el| ...)` on any element.
3. **Configurable Builders & Custom Slots**:
   - [`ZButton`](src/widgets/custom.rs) (`ButtonStyle`): full control over height, padding, font size, borders, gradient fill, text hover/active colors, `icon_left`/`icon_right`, and `leading`/`trailing` custom slots.
   - [`ZCard`](src/widgets/custom.rs) (`CardStyle`): custom elevation, gradient fill, `header_action`, and `footer` slots.
   - [`z_text_input_styled`](src/widgets/text_input.rs) (`InputStyle`): `leading`/`trailing` slots (e.g., search icons, badges, clear buttons) and full focus/caret/selection styling.
   - [`z_data_grid_row_cells`](src/widgets/data.rs) & [`z_tree_view_custom`](src/widgets/data.rs): custom per-cell and per-node widget renderers inside virtualized grids and indented trees.
4. **CustomPaint, Non-Rectangular Hit-Testing & `ZWidget` Trait**:
   - `.custom_paint(|ctx| { ... })` receives computed Taffy layout bounds (`ctx.rect`), clip rect, and live hover/press/focus state (`ctx.is_hovered`) to emit rects, gradients, text, and 2D SDF vectors dynamically.
   - `.hit_circle()`, `.hit_ring(inner_ratio)`, `.hit_rounded(r)`, and `.hit_test_fn(|lx, ly, rect| ...)` define non-rectangular interactive hit geometry.
   - Implement `ZWidget` and compose via `.child_widget(widget, &theme)`.

---

## Recommended App Architecture (4-Layer MVU)

All production desktop apps built on `zero-ui` MUST follow the canonical [`DESKTOP_APP_ARCHITECTURE.md`](../../../docs/DESKTOP_APP_ARCHITECTURE.md) standard (modeled after `ZeroApps/ZView`):

- `src/platform/`: OS integration, config persistence, localization tables (`i18n`)
- `src/engine/`: Non-blocking background workers (`zero-concurrency`), caches, domain math
- `src/app/`: Algebraic state ADTs (`enum`), typed `enum AppCommand`, pure keybindings, MVU `update`
- `src/ui/`: Pure declarative views `(&App, &UiContext) -> Element` and reusable `ZWidget` components

For a compact single-crate walkthrough demonstrating partial view splitting across 6 files, see [`examples/zview_mini`](examples/zview_mini).

### Slim Binary Defaults
`zero-ui` and `zero-ui-render` depend on `zero-image` with `default-features = false, features = ["formats-core"]` (BMP, GIF, ICO, JPEG, PNG, TIFF, WebP + EXIF) and target-scoped `wgpu` features (`dx12` + `wgsl` on Windows, `metal` + `wgsl` on macOS). Apps that require full 36+ format support can opt into `zero-ui/formats-all` or individual `zero-image/format-*` features (see `A6` in [`DESKTOP_APP_ARCHITECTURE.md`](../../../docs/DESKTOP_APP_ARCHITECTURE.md): `6.48 MB` Core vs `10.06 MB` Full release binary on `ZView`).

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
