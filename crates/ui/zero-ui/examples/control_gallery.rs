use zero_ui::{
    col, row, run, run_headless_smoke_test, slider_value_from_pointer, spacer, text, z_alert,
    z_badge, z_breadcrumb, z_button_danger, z_button_ghost, z_button_primary, z_button_secondary,
    z_card, z_checkbox, z_divider_h, z_empty_state, z_error_state, z_icon_button, z_kpi_card,
    z_list_item, z_progress_bar, z_radio_group, z_segmented_control, z_select, z_sidebar_item,
    z_skeleton_rows, z_slider_draggable, z_status_pill, z_switch, z_table_row, z_tabs,
    z_text_input_state, z_virtual_table, ActionId, AppEvent, Element, KeyCode, StatusTone,
    TableColumn, TextInputState, UiContext, ZApplication, ZTheme,
};

const ACT_NAV_CONTROLS: ActionId = 1;
const ACT_NAV_GRID: ActionId = 2;
const ACT_NAV_STATES: ActionId = 3;
const ACT_TOGGLE_THEME: ActionId = 4;
const ACT_SEARCH_FOCUS: ActionId = 5;
const ACT_TOGGLE_CHECK: ActionId = 6;
const ACT_TOGGLE_SWITCH: ActionId = 7;
const ACT_RADIO_0: ActionId = 8;
const ACT_RADIO_1: ActionId = 9;
const ACT_RADIO_2: ActionId = 10;
const ACT_SLIDER_DEC: ActionId = 11;
const ACT_SLIDER_INC: ActionId = 12;
const ACT_SELECT_TOGGLE: ActionId = 13;
const ACT_SELECT_OPT_0: ActionId = 14;
const ACT_SELECT_OPT_1: ActionId = 15;
const ACT_SELECT_OPT_2: ActionId = 16;
const ACT_SEG_0: ActionId = 17;
const ACT_SEG_1: ActionId = 18;
const ACT_SEG_2: ActionId = 19;
const ACT_CLEAR_FILTER: ActionId = 20;
const ACT_GRID_SCROLL_UP: ActionId = 21;
const ACT_GRID_SCROLL_DN: ActionId = 22;
const ACT_SLIDER_TRACK: ActionId = 23;
const ACT_GRID_ROW_BASE: ActionId = 10_000;

struct InventoryItem {
    sku: String,
    name: String,
    warehouse: &'static str,
    stock: String,
    price: String,
    ok: bool,
}

struct ControlGalleryApp {
    active_page: usize,
    search_input: TextInputState,
    auto_cache: bool,
    telemetry_enabled: bool,
    radio_idx: usize,
    quality: f32,
    select_expanded: bool,
    region_idx: usize,
    segment_idx: usize,
    list_selected: usize,
    scroll_row: usize,
    selected_row: usize,
    rows: Vec<InventoryItem>,
    filtered_indices: Vec<usize>,
    last_action_msg: String,
}

impl ControlGalleryApp {
    fn new() -> Self {
        let warehouses = ["HCM-A1", "HN-B2", "DN-C3", "BD-D4"];
        let families = ["ZeroServo", "EtherCAT I/O", "Vision Cam", "Edge PLC", "PowerPSU"];
        let mut rows = Vec::with_capacity(10_000);
        for i in 0..10_000usize {
            let fam = families[i % families.len()];
            let wh = warehouses[(i / 3) % warehouses.len()];
            rows.push(InventoryItem {
                sku: format!("SKU-{:05}", i + 1),
                name: format!("{fam} Series-{}", (i % 90) + 10),
                warehouse: wh,
                stock: format!("{}", (i * 13 + 7) % 420),
                price: format!("${}.{:02}", 28 + (i % 190), (i * 17) % 100),
                ok: i % 9 != 0,
            });
        }
        let filtered_indices = (0..rows.len()).collect();
        Self {
            active_page: 0,
            search_input: TextInputState::default(),
            auto_cache: true,
            telemetry_enabled: true,
            radio_idx: 0,
            quality: 84.0,
            select_expanded: false,
            region_idx: 0,
            segment_idx: 0,
            list_selected: 0,
            scroll_row: 0,
            selected_row: 0,
            rows,
            filtered_indices,
            last_action_msg: "Ready — click controls or switch to 10k DataGrid".to_string(),
        }
    }

    fn rebuild_filter(&mut self) {
        let q = self.search_input.value.trim().to_ascii_lowercase();
        self.filtered_indices.clear();
        if q.is_empty() {
            self.filtered_indices.extend(0..self.rows.len());
        } else {
            for (idx, item) in self.rows.iter().enumerate() {
                if item.sku.to_ascii_lowercase().contains(&q)
                    || item.name.to_ascii_lowercase().contains(&q)
                    || item.warehouse.to_ascii_lowercase().contains(&q)
                {
                    self.filtered_indices.push(idx);
                }
            }
        }
        self.scroll_row = 0;
    }

    fn region_label(&self) -> &'static str {
        match self.region_idx {
            0 => "ap-southeast-1 (VN)",
            1 => "ap-northeast-1 (JP)",
            _ => "eu-central-1 (DE)",
        }
    }
}

impl ZApplication for ControlGalleryApp {
    fn update(&mut self, event: AppEvent, ctx: &mut UiContext) {
        match event {
            AppEvent::Click(id) => match id {
                ACT_NAV_CONTROLS => self.active_page = 0,
                ACT_NAV_GRID => self.active_page = 1,
                ACT_NAV_STATES => self.active_page = 2,
                ACT_TOGGLE_THEME => {
                    ctx.theme = if ctx.theme.is_dark {
                        ZTheme::clean_light()
                    } else {
                        ZTheme::obsidian_dark()
                    };
                }
                ACT_SEARCH_FOCUS => {
                    self.search_input.set_focused(true);
                }
                ACT_TOGGLE_CHECK => {
                    self.auto_cache = !self.auto_cache;
                    self.last_action_msg = format!("Glyph cache toggled: {}", self.auto_cache);
                }
                ACT_TOGGLE_SWITCH => {
                    self.telemetry_enabled = !self.telemetry_enabled;
                    self.last_action_msg = format!("Telemetry: {}", self.telemetry_enabled);
                }
                ACT_RADIO_0..=ACT_RADIO_2 => self.radio_idx = (id - ACT_RADIO_0) as usize,
                ACT_SLIDER_DEC => self.quality = (self.quality - 8.0).clamp(0.0, 100.0),
                ACT_SLIDER_INC => self.quality = (self.quality + 8.0).clamp(0.0, 100.0),
                ACT_SELECT_TOGGLE => self.select_expanded = !self.select_expanded,
                ACT_SELECT_OPT_0..=ACT_SELECT_OPT_2 => {
                    self.region_idx = (id - ACT_SELECT_OPT_0) as usize;
                    self.select_expanded = false;
                }
                ACT_SEG_0..=ACT_SEG_2 => self.segment_idx = (id - ACT_SEG_0) as usize,
                ACT_CLEAR_FILTER => {
                    self.search_input.clear();
                    self.rebuild_filter();
                }
                ACT_GRID_SCROLL_UP => self.scroll_row = self.scroll_row.saturating_sub(15),
                ACT_GRID_SCROLL_DN => {
                    let max_s = self.filtered_indices.len().saturating_sub(18);
                    self.scroll_row = (self.scroll_row + 15).min(max_s);
                }
                100..=103 => self.list_selected = (id - 100) as usize,
                _ if id >= ACT_GRID_ROW_BASE => {
                    self.selected_row = (id - ACT_GRID_ROW_BASE) as usize;
                    if let Some(&orig) = self.filtered_indices.get(self.selected_row) {
                        self.last_action_msg = format!("Selected {}", self.rows[orig].sku);
                    }
                }
                _ => self.last_action_msg = format!("Triggered action #{id}"),
            },
            AppEvent::PointerDown {
                action: ACT_SLIDER_TRACK,
                x,
                rect,
                ..
            }
            | AppEvent::PointerDrag {
                action: ACT_SLIDER_TRACK,
                x,
                rect,
                ..
            } => {
                self.quality = slider_value_from_pointer(x, rect, 0.0, 100.0);
            }
            AppEvent::PointerDown {
                action: ACT_SEARCH_FOCUS,
                ..
            }
            | AppEvent::PointerDrag {
                action: ACT_SEARCH_FOCUS,
                ..
            }
            | AppEvent::DoubleClick {
                action: Some(ACT_SEARCH_FOCUS),
                ..
            } => {
                let _ = self
                    .search_input
                    .handle_event_for_action(ACT_SEARCH_FOCUS, &event, ctx.modifiers);
            }
            AppEvent::KeyPress(_) | AppEvent::TextInput(_) | AppEvent::ImePreedit { .. } | AppEvent::ImeCommit(_) => {
                if self.search_input.focused {
                    if self.search_input.handle_event(&event, ctx.modifiers) {
                        self.rebuild_filter();
                    }
                } else if let AppEvent::KeyPress(code) = event {
                    if self.active_page == 1 {
                        match code {
                            KeyCode::ArrowDown | KeyCode::PageDown => {
                                let max_s = self.filtered_indices.len().saturating_sub(18);
                                self.scroll_row = (self.scroll_row + 10).min(max_s);
                            }
                            KeyCode::ArrowUp | KeyCode::PageUp => {
                                self.scroll_row = self.scroll_row.saturating_sub(10);
                            }
                            _ => {}
                        }
                    }
                }
            }
            AppEvent::MouseWheel { delta_y, .. } => {
                if self.active_page == 1 {
                    let max_s = self.filtered_indices.len().saturating_sub(18);
                    if delta_y < 0.0 {
                        self.scroll_row = (self.scroll_row + 6).min(max_s);
                    } else if delta_y > 0.0 {
                        self.scroll_row = self.scroll_row.saturating_sub(6);
                    }
                }
            }
            _ => {}
        }
    }

    fn view(&self, ctx: &UiContext) -> Element {
        let t = &ctx.theme;
        let title_bar = row()
            .w_full()
            .h(44.0)
            .px(14.0)
            .gap(10.0)
            .bg(t.bg_card)
            .border(1.0, t.border_subtle)
            .items_center()
            .child(z_badge("ZEROUI 2.0", t.primary_accent, t.selection_fg))
            .child(
                text("Control Gallery & 10k Virtual DataGrid")
                    .font_size(13.5)
                    .bold()
                    .color(t.text_primary),
            )
            .child(spacer())
            .child(
                text(&self.last_action_msg)
                    .font_size(11.5)
                    .mono()
                    .color(t.text_muted),
            )
            .child(z_button_ghost(
                if t.is_dark { "Light Theme" } else { "Dark Theme" },
                ACT_TOGGLE_THEME,
                t,
            ));

        let sidebar = col()
            .w(230.0)
            .h_full()
            .p(10.0)
            .gap(6.0)
            .bg(t.bg_card)
            .border(1.0, t.border_subtle)
            .no_shrink()
            .child(
                text("NAVIGATION")
                    .font_size(11.0)
                    .bold()
                    .mono()
                    .color(t.text_muted),
            )
            .child(z_sidebar_item(
                "Controls & Inputs",
                Some(25),
                self.active_page == 0,
                ACT_NAV_CONTROLS,
                t,
            ))
            .child(z_sidebar_item(
                "10k Virtual DataGrid",
                Some(self.filtered_indices.len()),
                self.active_page == 1,
                ACT_NAV_GRID,
                t,
            ))
            .child(z_sidebar_item(
                "4-State Matrix",
                Some(4),
                self.active_page == 2,
                ACT_NAV_STATES,
                t,
            ))
            .child(z_divider_h(t))
            .child(
                text("QUICK FILTER")
                    .font_size(11.0)
                    .bold()
                    .mono()
                    .color(t.text_muted),
            )
            .child(z_text_input_state(
                &self.search_input,
                "Search SKU (IME/Ctrl+V)...",
                ACT_SEARCH_FOCUS,
                t,
            ))
            .child(z_button_secondary("Clear Filter", ACT_CLEAR_FILTER, t))
            .child(spacer())
            .child(
                text(format!("Nodes: {} | Culled: {}", ctx.node_count, ctx.culled_count))
                    .font_size(11.0)
                    .mono()
                    .color(t.text_muted),
            );

        let content = match self.active_page {
            0 => self.view_controls(t),
            1 => self.view_grid(t),
            _ => self.view_states(t),
        };

        let status = row()
            .w_full()
            .h(26.0)
            .px(12.0)
            .bg(t.bg_card)
            .border(1.0, t.border_subtle)
            .items_center()
            .justify_between()
            .child(
                text("ZeroUI Pure-Rust Engine (winit + wgpu SDF + taffy + cosmic-text)")
                    .font_size(11.0)
                    .color(t.text_muted),
            )
            .child(
                text(format!("Present: {} | {:.0} FPS", ctx.present_mode, ctx.fps))
                    .font_size(11.0)
                    .mono()
                    .color(t.primary_accent),
            );

        col()
            .fill()
            .bg(t.bg_primary)
            .child(title_bar)
            .child(
                row()
                    .w_full()
                    .flex_1()
                    .child(sidebar)
                    .child(col().flex_1().h_full().p(14.0).gap(12.0).child(content)),
            )
            .child(status)
    }
}

impl ControlGalleryApp {
    fn view_controls(&self, t: &ZTheme) -> Element {
        col()
            .fill()
            .gap(12.0)
            .child(z_breadcrumb(
                &[("ZeroUI", Some(ACT_NAV_CONTROLS)), ("Widget Gallery", None)],
                t,
            ))
            .child(z_tabs(
                &[
                    ("Overview", ACT_NAV_CONTROLS),
                    ("Virtual DataGrid (10k)", ACT_NAV_GRID),
                    ("4-State Matrix", ACT_NAV_STATES),
                ],
                self.active_page,
                t,
            ))
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .memo(0x4B50_4900 + u64::from(t.is_dark))
                    .child(z_kpi_card("Widgets Active", "26+", "Native", StatusTone::Info, t))
                    .child(z_kpi_card("Render Pass", "2 Calls", "SDF+Tex", StatusTone::Success, t))
                    .child(z_kpi_card("Data Rows", "10,000", "O(1) DOM", StatusTone::Warning, t))
                    .child(z_kpi_card("Shaping Cache", "Hit >99%", "Atlas", StatusTone::Success, t)),
            )
            .child(
                row()
                    .w_full()
                    .flex_1()
                    .gap(12.0)
                    .child(
                        z_card(
                            Some("Buttons, Segmented & Inputs"),
                            Some("1px hairline borders with Living Slate tokens"),
                            t,
                        )
                        .flex_1()
                        .child(
                            row()
                                .gap(8.0)
                                .items_center()
                                .child(z_button_primary("Primary", 200, t))
                                .child(z_button_secondary("Secondary", 201, t))
                                .child(z_button_danger("Danger", 202, t))
                                .child(z_button_ghost("Ghost", 203, t))
                                .child(z_icon_button("+", true, 204, t)),
                        )
                        .child(z_segmented_control(
                            &[("Compact", ACT_SEG_0), ("Standard", ACT_SEG_1), ("Audit", ACT_SEG_2)],
                            self.segment_idx,
                            t,
                        ))
                        .child(z_checkbox("Enable persistent glyph atlas", self.auto_cache, ACT_TOGGLE_CHECK, t))
                        .child(z_switch("Real-time telemetry stream", self.telemetry_enabled, ACT_TOGGLE_SWITCH, t))
                        .child(z_slider_draggable(
                            "Render Scale (%)",
                            self.quality,
                            0.0,
                            100.0,
                            ACT_SLIDER_TRACK,
                            ACT_SLIDER_DEC,
                            ACT_SLIDER_INC,
                            t,
                        )),
                    )
                    .child(
                        z_card(
                            Some("Selectors, Progress & List"),
                            Some("Keyboard & mouse state bindings"),
                            t,
                        )
                        .flex_1()
                        .child(z_radio_group(
                            &[
                                ("Immediate (Uncapped)", ACT_RADIO_0),
                                ("Mailbox (Low-Latency)", ACT_RADIO_1),
                                ("AutoVsync (Tear-Free)", ACT_RADIO_2),
                            ],
                            self.radio_idx,
                            t,
                        ))
                        .child(z_select(
                            "Deployment Region",
                            self.region_label(),
                            self.select_expanded,
                            ACT_SELECT_TOGGLE,
                            &[
                                ("ap-southeast-1 (VN)", ACT_SELECT_OPT_0),
                                ("ap-northeast-1 (JP)", ACT_SELECT_OPT_1),
                                ("eu-central-1 (DE)", ACT_SELECT_OPT_2),
                            ],
                            t,
                        ))
                        .child(z_progress_bar("Shader Pipeline Warmup", self.quality / 100.0, StatusTone::Info, t))
                        .child(z_list_item(
                            "Servo Axis-X Controller",
                            "EtherCAT 1kHz · CoE CiA-402",
                            "0.14 ms",
                            self.list_selected == 0,
                            100,
                            t,
                        ))
                        .child(z_list_item(
                            "Optical Inspection Cam",
                            "ZeroImage AVX2 + GPU Upload",
                            "2.8 ms",
                            self.list_selected == 1,
                            101,
                            t,
                        )),
                    ),
            )
    }

    fn view_grid(&self, t: &ZTheme) -> Element {
        let cols = [
            TableColumn {
                title: "SKU",
                width: Some(110.0),
                mono: true,
            },
            TableColumn {
                title: "Product Name",
                width: None,
                mono: false,
            },
            TableColumn {
                title: "Warehouse",
                width: Some(100.0),
                mono: true,
            },
            TableColumn {
                title: "Stock",
                width: Some(80.0),
                mono: true,
            },
            TableColumn {
                title: "Unit Price",
                width: Some(90.0),
                mono: true,
            },
            TableColumn {
                title: "State",
                width: Some(80.0),
                mono: true,
            },
        ];

        col()
            .fill()
            .gap(10.0)
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(z_breadcrumb(
                        &[("ZeroUI", Some(ACT_NAV_CONTROLS)), ("10k Virtual DataGrid", None)],
                        t,
                    ))
                    .child(
                        row()
                            .gap(6.0)
                            .items_center()
                            .child(z_status_pill(
                                &format!("{} rows matched", self.filtered_indices.len()),
                                StatusTone::Info,
                                t,
                            ))
                            .child(z_button_secondary("Page Up", ACT_GRID_SCROLL_UP, t))
                            .child(z_button_secondary("Page Down", ACT_GRID_SCROLL_DN, t)),
                    ),
            )
            .child(if self.filtered_indices.is_empty() {
                z_empty_state(
                    "No matching inventory SKU",
                    "Adjust filter or clear search query to restore all 10,000 rows.",
                    Some(("Reset Filter", ACT_CLEAR_FILTER)),
                    t,
                )
            } else {
                z_virtual_table(
                    &cols,
                    self.filtered_indices.len(),
                    self.scroll_row,
                    18,
                    26.0,
                    t,
                    |vis_idx, striped| {
                        let orig_idx = self.filtered_indices[vis_idx];
                        let item = &self.rows[orig_idx];
                        let state = if item.ok { "READY" } else { "LOW" };
                        z_table_row(
                            &[
                                (&item.sku, Some(110.0), true),
                                (&item.name, None, false),
                                (item.warehouse, Some(100.0), true),
                                (&item.stock, Some(80.0), true),
                                (&item.price, Some(90.0), true),
                                (state, Some(80.0), true),
                            ],
                            vis_idx == self.selected_row,
                            striped,
                            26.0,
                            Some(ACT_GRID_ROW_BASE + vis_idx as u64),
                            t,
                        )
                    },
                )
            })
    }

    fn view_states(&self, t: &ZTheme) -> Element {
        col()
            .fill()
            .gap(10.0)
            .child(z_breadcrumb(
                &[("ZeroUI", Some(ACT_NAV_CONTROLS)), ("4-State Matrix", None)],
                t,
            ))
            .child(z_alert(
                "ZeroUI GPU Validation Healthy",
                "All WGSL fragment shaders validated before discard with 0 validation errors.",
                StatusTone::Success,
                t,
            ))
            .child(z_error_state(
                "Error State Contract",
                "Actionable diagnostic message with Retry CTA and zero stack trace clutter.",
                Some(("Retry", ACT_CLEAR_FILTER)),
                t,
            ))
            .child(
                z_card(Some("Loading Skeleton Rows"), Some("Displayed >300ms async work"), t)
                    .child(z_skeleton_rows(4, t)),
            )
            .child(z_empty_state(
                "No Offline Cameras Found",
                "All connected industrial vision devices are streaming normally.",
                Some(("Return to Controls", ACT_NAV_CONTROLS)),
                t,
            ))
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let app = ControlGalleryApp::new();
    if args.iter().any(|a| a == "--smoke-test") {
        let ctx = UiContext::new(ZTheme::clean_light());
        let (nodes, quads, texts, imgs) = run_headless_smoke_test(&app, &ctx, 1280.0, 820.0);
        println!("control_gallery smoke-test OK: nodes={nodes}, quads={quads}, texts={texts}, images={imgs}");
        return;
    }

    if let Err(err) = run("ZeroUI 2.0 — Control Gallery", 1280, 820, app) {
        eprintln!("ZeroUI Gallery error: {err}");
        std::process::exit(1);
    }
}
