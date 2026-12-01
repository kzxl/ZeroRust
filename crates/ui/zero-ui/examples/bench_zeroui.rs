use std::mem::size_of;
use std::path::PathBuf;
use std::time::Instant;
use zero_ui::{
    box_el, col, reuse_memo, row, run_with_options, text, z_badge, z_checkbox, z_progress_bar,
    z_table_row, z_virtual_table, AppEvent, Element, RunOptions, StatusTone, TableColumn, UiContext,
    ZApplication,
};

#[cfg(target_os = "windows")]
#[repr(C)]
#[allow(non_snake_case)]
struct ProcessMemoryCountersEx {
    cb: u32,
    PageFaultCount: u32,
    PeakWorkingSetSize: usize,
    WorkingSetSize: usize,
    QuotaPeakPagedPoolUsage: usize,
    QuotaPagedPoolUsage: usize,
    QuotaPeakNonPagedPoolUsage: usize,
    QuotaNonPagedPoolUsage: usize,
    PagefileUsage: usize,
    PeakPagefileUsage: usize,
    PrivateUsage: usize,
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> isize;
    fn K32GetProcessMemoryInfo(
        process: isize,
        ppsmem_counters: *mut ProcessMemoryCountersEx,
        cb: u32,
    ) -> i32;
}

fn sample_memory_mb() -> (f64, f64) {
    #[cfg(target_os = "windows")]
    unsafe {
        let mut pmc = std::mem::zeroed::<ProcessMemoryCountersEx>();
        pmc.cb = size_of::<ProcessMemoryCountersEx>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) != 0 {
            let mb = 1024.0 * 1024.0;
            return (
                pmc.WorkingSetSize as f64 / mb,
                pmc.PrivateUsage as f64 / mb,
            );
        }
    }
    (0.0, 0.0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BenchMode {
    Startup,
    Controls,
    ControlsMemo,
    Grid10k,
}

impl BenchMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Startup => "startup",
            Self::Controls => "controls",
            Self::ControlsMemo => "controls_memo",
            Self::Grid10k => "grid10k",
        }
    }
}

struct InventoryRow {
    sku: String,
    name: String,
    warehouse: &'static str,
    stock: String,
    price: String,
    ok: bool,
}

struct BenchApp {
    mode: BenchMode,
    target_frames: usize,
    warmup_frames: usize,
    out_path: Option<PathBuf>,
    profile: bool,
    process_start: Instant,
    last_frame_done: Option<Instant>,
    tick: u64,
    frame_wall_ms: Vec<f64>,
    frame_render_ms: Vec<f64>,
    prof_view_ms: f64,
    prof_layout_ms: f64,
    prof_collect_ms: f64,
    prof_acquire_ms: f64,
    prof_quad_ms: f64,
    prof_text_ms: f64,
    prof_atlas_ms: f64,
    prof_submit_ms: f64,
    prof_present_ms: f64,
    prof_atlas_uploads: usize,
    prof_last_quads: usize,
    prof_last_texts: usize,
    control_values: Vec<(String, String, f32, bool)>,
    rows: Vec<InventoryRow>,
    filtered: Vec<usize>,
    scroll_row: usize,
    filter_idx: usize,
}

impl BenchApp {
    fn new(
        mode: BenchMode,
        target_frames: usize,
        out_path: Option<PathBuf>,
        profile: bool,
        start: Instant,
    ) -> Self {
        let mut control_values = Vec::with_capacity(125);
        for i in 0..125 {
            control_values.push((
                format!("Axis #{:03}", i + 1),
                format!("{}%", (i * 7) % 100),
                ((i * 7) % 100) as f32 / 100.0,
                i % 2 == 0,
            ));
        }

        let warehouses = ["HCM-A1", "HN-B2", "DN-C3", "BD-D4"];
        let families = ["ZeroServo", "EtherCAT I/O", "Vision Cam", "Edge PLC", "PowerPSU"];
        let mut rows = Vec::with_capacity(10_000);
        if mode == BenchMode::Grid10k {
            for i in 0..10_000usize {
                rows.push(InventoryRow {
                    sku: format!("SKU-{:05}", i + 1),
                    name: format!("{} Series-{}", families[i % families.len()], (i % 90) + 10),
                    warehouse: warehouses[(i / 3) % warehouses.len()],
                    stock: format!("{}", (i * 13 + 7) % 420),
                    price: format!("${}.{:02}", 28 + (i % 190), (i * 17) % 100),
                    ok: i % 9 != 0,
                });
            }
        }
        let filtered = (0..rows.len()).collect();

        Self {
            mode,
            target_frames,
            warmup_frames: 15,
            out_path,
            profile,
            process_start: start,
            last_frame_done: None,
            tick: 0,
            frame_wall_ms: Vec::with_capacity(target_frames),
            frame_render_ms: Vec::with_capacity(target_frames),
            prof_view_ms: 0.0,
            prof_layout_ms: 0.0,
            prof_collect_ms: 0.0,
            prof_acquire_ms: 0.0,
            prof_quad_ms: 0.0,
            prof_text_ms: 0.0,
            prof_atlas_ms: 0.0,
            prof_submit_ms: 0.0,
            prof_present_ms: 0.0,
            prof_atlas_uploads: 0,
            prof_last_quads: 0,
            prof_last_texts: 0,
            control_values,
            rows,
            filtered,
            scroll_row: 0,
            filter_idx: 0,
        }
    }

    fn apply_filter(&mut self, query: &str) {
        self.filtered.clear();
        if query.is_empty() {
            self.filtered.extend(0..self.rows.len());
        } else {
            for (idx, r) in self.rows.iter().enumerate() {
                if r.name.contains(query) || r.warehouse.contains(query) {
                    self.filtered.push(idx);
                }
            }
        }
    }

    fn write_report(&self, startup_ms: f64, ctx: &UiContext) {
        let (ws_mb, priv_mb) = sample_memory_mb();
        let (avg_ms, p50_ms, p95_ms, fps, render_avg) = if self.frame_wall_ms.is_empty() {
            (startup_ms, startup_ms, startup_ms, 0.0, startup_ms)
        } else {
            let mut sorted = self.frame_wall_ms.clone();
            sorted.sort_by(|a, b| a.total_cmp(b));
            let sum: f64 = sorted.iter().sum();
            let avg = sum / sorted.len() as f64;
            let p50 = sorted[sorted.len() / 2];
            let p95_idx = ((sorted.len() as f64) * 0.95) as usize;
            let p95 = sorted[p95_idx.min(sorted.len() - 1)];
            let fps = if avg > 0.0001 { 1000.0 / avg } else { 0.0 };
            let r_avg = self.frame_render_ms.iter().sum::<f64>()
                / self.frame_render_ms.len().max(1) as f64;
            (avg, p50, p95, fps, r_avg)
        };

        let detail = format!(
            "nodes={}, culled={}, cpu_render_avg_ms={:.3}",
            ctx.node_count, ctx.culled_count, render_avg
        );
        let json = format!(
            "{{\"engine\":\"ZeroUI-Rust\",\"mode\":\"{}\",\"frames\":{},\"startup_ms\":{:.3},\"avg_ms\":{:.3},\"p50_ms\":{:.3},\"p95_ms\":{:.3},\"fps\":{:.1},\"working_set_mb\":{:.2},\"private_mb\":{:.2},\"present_mode\":\"{}\",\"detail\":\"{}\"}}",
            self.mode.as_str(),
            self.frame_wall_ms.len(),
            startup_ms,
            avg_ms,
            p50_ms,
            p95_ms,
            fps,
            ws_mb,
            priv_mb,
            ctx.present_mode,
            detail
        );
        println!("{json}");
        if self.profile {
            let n = self.frame_wall_ms.len().max(1) as f64;
            let sp = &ctx.startup_profile;
            let prof_json = if self.frame_wall_ms.is_empty() {
                let fp = &ctx.last_frame_profile;
                let gd = &sp.gpu_init_detail;
                format!(
                    "{{\"profile_mode\":\"{}\",\"font_init_ms\":{:.3},\"window_create_ms\":{:.3},\"gpu_init_ms\":{:.3},\"gpu_backend\":\"{}\",\"gpu_instance_ms\":{:.3},\"gpu_adapter_ms\":{:.3},\"gpu_device_ms\":{:.3},\"gpu_surface_ms\":{:.3},\"gpu_pipeline_ms\":{:.3},\"gpu_preinit\":{},\"gpu_cache_hit\":{},\"first_view_ms\":{:.3},\"first_layout_ms\":{:.3},\"first_collect_ms\":{:.3},\"first_acquire_ms\":{:.3},\"first_quad_ms\":{:.3},\"first_text_ms\":{:.3},\"first_atlas_ms\":{:.3},\"first_submit_ms\":{:.3},\"first_present_ms\":{:.3}}}",
                    self.mode.as_str(),
                    sp.font_init_ms,
                    sp.window_create_ms,
                    sp.gpu_init_ms,
                    gd.backend,
                    gd.instance_ms,
                    gd.adapter_ms,
                    gd.device_ms,
                    gd.surface_ms,
                    gd.pipeline_ms,
                    gd.preinit_used,
                    gd.cache_hit,
                    fp.view_ms,
                    fp.layout_ms,
                    fp.collect_ms,
                    fp.render.acquire_ms,
                    fp.render.quad_prep_ms,
                    fp.render.text_layout_ms,
                    fp.render.atlas_upload_ms,
                    fp.render.gpu_submit_ms,
                    fp.render.present_ms,
                )
            } else {
                format!(
                    "{{\"profile_mode\":\"{}\",\"frames\":{},\"nodes\":{},\"quads\":{},\"text_instances\":{},\"atlas_uploads\":{},\"font_init_ms\":{:.3},\"gpu_init_ms\":{:.3},\"view_ms\":{:.4},\"layout_ms\":{:.4},\"collect_ms\":{:.4},\"acquire_ms\":{:.4},\"quad_prep_ms\":{:.4},\"text_layout_ms\":{:.4},\"atlas_upload_ms\":{:.4},\"gpu_submit_ms\":{:.4},\"present_ms\":{:.4},\"sum_measured_ms\":{:.4}}}",
                    self.mode.as_str(),
                    self.frame_wall_ms.len(),
                    ctx.node_count,
                    self.prof_last_quads,
                    self.prof_last_texts,
                    self.prof_atlas_uploads,
                    sp.font_init_ms,
                    sp.gpu_init_ms,
                    self.prof_view_ms / n,
                    self.prof_layout_ms / n,
                    self.prof_collect_ms / n,
                    self.prof_acquire_ms / n,
                    self.prof_quad_ms / n,
                    self.prof_text_ms / n,
                    self.prof_atlas_ms / n,
                    self.prof_submit_ms / n,
                    self.prof_present_ms / n,
                    (self.prof_view_ms
                        + self.prof_layout_ms
                        + self.prof_collect_ms
                        + self.prof_acquire_ms
                        + self.prof_quad_ms
                        + self.prof_text_ms
                        + self.prof_atlas_ms
                        + self.prof_submit_ms
                        + self.prof_present_ms)
                        / n,
                )
            };
            println!("{prof_json}");
        }
        if let Some(ref p) = self.out_path {
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(p, json);
        }
    }
}

impl ZApplication for BenchApp {
    fn on_init(&mut self, ctx: &mut UiContext) {
        if self.mode != BenchMode::Startup {
            ctx.set_continuous_redraw(true);
        }
    }

    fn update(&mut self, event: AppEvent, ctx: &mut UiContext) {
        if let AppEvent::FrameRendered { frame_index, frame_ms } = event {
            let now = Instant::now();
            if self.mode == BenchMode::Startup {
                let startup_ms = self.process_start.elapsed().as_secs_f64() * 1000.0;
                self.write_report(startup_ms, ctx);
                ctx.request_exit();
                return;
            }

            if let Some(prev) = self.last_frame_done {
                if frame_index as usize > self.warmup_frames {
                    let wall_ms = now.duration_since(prev).as_secs_f64() * 1000.0;
                    self.frame_wall_ms.push(wall_ms);
                    self.frame_render_ms.push(frame_ms);
                    if self.profile {
                        let fp = &ctx.last_frame_profile;
                        self.prof_view_ms += fp.view_ms;
                        self.prof_layout_ms += fp.layout_ms;
                        self.prof_collect_ms += fp.collect_ms;
                        self.prof_acquire_ms += fp.render.acquire_ms;
                        self.prof_quad_ms += fp.render.quad_prep_ms;
                        self.prof_text_ms += fp.render.text_layout_ms;
                        self.prof_atlas_ms += fp.render.atlas_upload_ms;
                        self.prof_submit_ms += fp.render.gpu_submit_ms;
                        self.prof_present_ms += fp.render.present_ms;
                        if fp.render.atlas_uploaded {
                            self.prof_atlas_uploads += 1;
                        }
                        self.prof_last_quads = fp.render.quad_count;
                        self.prof_last_texts = fp.render.text_instance_count;
                    }
                }
            }
            self.last_frame_done = Some(now);
            self.tick = frame_index;

            if self.frame_wall_ms.len() >= self.target_frames {
                let elapsed_ms = self.process_start.elapsed().as_secs_f64() * 1000.0;
                self.write_report(elapsed_ms, ctx);
                ctx.request_exit();
                return;
            }

            match self.mode {
                BenchMode::Controls | BenchMode::ControlsMemo => {
                    let limit = if self.mode == BenchMode::ControlsMemo {
                        10
                    } else {
                        self.control_values.len()
                    };
                    for (idx, item) in self.control_values.iter_mut().take(limit).enumerate() {
                        let pct = ((idx * 7 + frame_index as usize * 3) % 100) as f32;
                        item.1 = format!("{pct:.0}%");
                        item.2 = pct / 100.0;
                        item.3 = ((idx + frame_index as usize) % 2) == 0;
                    }
                }
                BenchMode::Grid10k => {
                    if frame_index % 20 == 0 {
                        self.filter_idx = (self.filter_idx + 1) % 4;
                        let q = match self.filter_idx {
                            0 => "",
                            1 => "ZeroServo",
                            2 => "HCM-A1",
                            _ => "Edge PLC",
                        };
                        self.apply_filter(q);
                    }
                    let max_s = self.filtered.len().saturating_sub(22).max(1);
                    self.scroll_row = ((frame_index as usize) * 37) % max_s;
                }
                BenchMode::Startup => {}
            }
        }
    }

    fn view(&self, ctx: &UiContext) -> Element {
        let t = &ctx.theme;
        match self.mode {
            BenchMode::Startup => col()
                .fill()
                .p(16.0)
                .gap(10.0)
                .bg(t.bg_primary)
                .child(
                    row()
                        .w_full()
                        .h(40.0)
                        .px(12.0)
                        .rounded(6.0)
                        .bg(t.bg_card)
                        .border(1.0, t.border_subtle)
                        .items_center()
                        .justify_between()
                        .child(text("ZeroUI Startup Benchmark").font_size(14.0).bold().color(t.text_primary))
                        .child(z_badge("READY", t.primary_accent, t.selection_fg)),
                )
                .child(z_progress_bar("Engine Initialization", 1.0, StatusTone::Success, t)),

            BenchMode::Controls | BenchMode::ControlsMemo => {
                // 125 compact cards x 4 controls (card + label + badge + progress/checkbox) = 500 live controls
                let is_memo_mode = self.mode == BenchMode::ControlsMemo;
                let mut root = col().fill().p(6.0).gap(4.0).bg(t.bg_primary);
                for r in 0..25 {
                    let mut line = row().w_full().flex_1().gap(4.0);
                    for c in 0..5 {
                        let idx = r * 5 + c;
                        let memo_key = 0xC000 + idx as u64;
                        let card = if is_memo_mode && idx >= 10 && self.tick > 0 {
                            reuse_memo(memo_key)
                        } else {
                            let (ref title, ref pct_str, ratio, checked) = self.control_values[idx];
                            row()
                                .flex_1()
                                .h(26.0)
                                .px(6.0)
                                .gap(6.0)
                                .rounded(4.0)
                                .bg(t.bg_card)
                                .border(1.0, t.border_subtle)
                                .items_center()
                                .when(is_memo_mode && idx >= 10, |el| el.memo(memo_key))
                                .child(text(title.as_str()).font_size(10.5).mono().color(t.text_primary))
                                .child(box_el().flex_1().child(z_progress_bar("", ratio, StatusTone::Info, t)))
                                .child(z_badge(pct_str.as_str(), t.selection_bg, t.primary_accent))
                                .child(z_checkbox("", checked, (idx + 1) as u64, t))
                        };
                        line = line.child(card);
                    }
                    root = root.child(line);
                }
                root
            }

            BenchMode::Grid10k => {
                let cols = [
                    TableColumn { title: "SKU", width: Some(110.0), mono: true },
                    TableColumn { title: "Product", width: None, mono: false },
                    TableColumn { title: "Warehouse", width: Some(100.0), mono: true },
                    TableColumn { title: "Stock", width: Some(80.0), mono: true },
                    TableColumn { title: "Price", width: Some(90.0), mono: true },
                    TableColumn { title: "Status", width: Some(80.0), mono: true },
                ];
                col().fill().p(10.0).gap(8.0).bg(t.bg_primary).child(z_virtual_table(
                    &cols,
                    self.filtered.len(),
                    self.scroll_row,
                    22,
                    26.0,
                    t,
                    |vis_idx, striped| {
                        let row_data = &self.rows[self.filtered[vis_idx]];
                        z_table_row(
                            &[
                                (&row_data.sku, Some(110.0), true),
                                (&row_data.name, None, false),
                                (row_data.warehouse, Some(100.0), true),
                                (&row_data.stock, Some(80.0), true),
                                (&row_data.price, Some(90.0), true),
                                (if row_data.ok { "READY" } else { "LOW" }, Some(80.0), true),
                            ],
                            false,
                            striped,
                            26.0,
                            None,
                            t,
                        )
                    },
                ))
            }
        }
    }
}

fn main() {
    let process_start = Instant::now();
    let args: Vec<String> = std::env::args().collect();
    let mut mode = BenchMode::Startup;
    let mut frames = 120usize;
    let mut out_path: Option<PathBuf> = None;
    let mut profile = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--mode" if i + 1 < args.len() => {
                mode = match args[i + 1].as_str() {
                    "controls" => BenchMode::Controls,
                    "controls_memo" => BenchMode::ControlsMemo,
                    "grid10k" => BenchMode::Grid10k,
                    _ => BenchMode::Startup,
                };
                i += 1;
            }
            "--frames" if i + 1 < args.len() => {
                frames = args[i + 1].parse().unwrap_or(120).max(10);
                i += 1;
            }
            "--out" if i + 1 < args.len() => {
                out_path = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--profile" => {
                profile = true;
            }
            _ => {}
        }
        i += 1;
    }

    let app = BenchApp::new(mode, frames, out_path, profile, process_start);
    if let Err(err) = run_with_options(
        RunOptions {
            title: format!("ZeroUI Bench - {}", mode.as_str()),
            width: 1280,
            height: 800,
            vsync: false,
            ..Default::default()
        },
        app,
    ) {
        eprintln!("ZeroUI bench error: {err}");
        std::process::exit(1);
    }
}
