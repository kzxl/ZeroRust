# ZeroUI (Rust) vs WinForms (.NET 8) Benchmark Results

- Machine OS: Windows (win-x64)
- Date: 2026-11-30 17:14:44
- ZeroUI Binary: `bench_zeroui.exe` (7.7 MB standalone native)
- WinForms Binary: `WinFormsBench.exe` (0.16 MB framework-dependent single-file, requires .NET 8 Desktop Runtime)
- ZeroUI Present Mode: `Immediate` (Controls) / `Immediate` (Grid10k)
- WinForms Present Mode: `GDI+-DoubleBuffered` (`SuspendLayout/ResumeLayout`, `DataGridView VirtualMode=true`)

## Summary Comparison

| Scenario | Metric | ZeroUI (Rust) | WinForms (.NET 8) | Delta |
| --- | --- | ---: | ---: | ---: |
| Cold Startup (median of 5) | Startup Time (ms) | 322.683 | 112.491 | 0.35x |
| Cold Startup | Working Set / Private (MB) | 239.96 / 199.71 | 48.11 / 13.25 | - |
| 500 Live Controls (120f) | Avg Frame Time (ms) | 5.045 | 201.446 | 39.93x faster |
| 500 Live Controls (120f) | P95 Frame Time (ms) | 6.337 | 211.424 | 33.36x faster |
| 500 Live Controls (120f) | Throughput (FPS) | 198.2 | 5 | - |
| 500 Live Controls (120f) | Working Set / Private (MB) | 247.09 / 207.43 | 62.8 / 25.35 | - |
| 10k Virtual Grid Scroll+Filter | Avg Frame Time (ms) | 6.466 | 70.241 | 10.86x |
| 10k Virtual Grid Scroll+Filter | P95 Frame Time (ms) | 9.498 | 27.403 | - |
| 10k Virtual Grid Scroll+Filter | Throughput (FPS) | 154.7 | 14.2 | - |
| 10k Virtual Grid Scroll+Filter | Working Set / Private (MB) | 250.75 / 209.71 | 81.3 / 40.55 | - |

## Raw Engine Details

- ZeroUI Controls: `nodes=1647, culled=187, cpu_render_avg_ms=4.749`
- ZeroUI Grid10k: `nodes=306, culled=1, cpu_render_avg_ms=6.111`
- WinForms Controls: `controls=500`
- WinForms Grid10k: `rows=2502`
