# ZeroUI (Rust) vs WinForms (.NET 8) Benchmark Results

- Machine OS: Windows (win-x64)
- Date: 2026-11-30 19:16:15
- ZeroUI Binary: `bench_zeroui.exe` (7.77 MB standalone native)
- WinForms Binary: `WinFormsBench.exe` (0.16 MB framework-dependent single-file, requires .NET 8 Desktop Runtime)
- ZeroUI Present Mode: `Immediate` (Controls) / `Immediate` (Grid10k)
- WinForms Present Mode: `GDI+-DoubleBuffered` (`SuspendLayout/ResumeLayout`, `DataGridView VirtualMode=true`)

## Summary Comparison

| Scenario | Metric | ZeroUI (Rust) | WinForms (.NET 8) | Delta |
| --- | --- | ---: | ---: | ---: |
| Cold Startup (median of 5) | Startup Time (ms) | 240.878 | 111.508 | 0.46x |
| Cold Startup | Working Set / Private (MB) | 235.29 / 195.3 | 48.23 / 13.41 | - |
| 500 Live Controls (120f) | Avg Frame Time (ms) | 3.833 | 201.11 | 52.47x faster |
| 500 Live Controls (120f) | P95 Frame Time (ms) | 4.718 | 214.677 | 45.5x faster |
| 500 Live Controls (120f) | Throughput (FPS) | 260.9 | 5 | - |
| 500 Live Controls (120f) | Working Set / Private (MB) | 245.68 / 205.39 | 62.57 / 24.05 | - |
| 10k Virtual Grid Scroll+Filter | Avg Frame Time (ms) | 3.39 | 69.405 | 20.47x |
| 10k Virtual Grid Scroll+Filter | P95 Frame Time (ms) | 5.427 | 27.865 | - |
| 10k Virtual Grid Scroll+Filter | Throughput (FPS) | 294.9 | 14.4 | - |
| 10k Virtual Grid Scroll+Filter | Working Set / Private (MB) | 247.43 / 205.95 | 81.22 / 40.39 | - |

## Raw Engine Details

- ZeroUI Controls: `nodes=1647, culled=187, cpu_render_avg_ms=3.511`
- ZeroUI Grid10k: `nodes=306, culled=1, cpu_render_avg_ms=3.052`
- WinForms Controls: `controls=500`
- WinForms Grid10k: `rows=2502`
