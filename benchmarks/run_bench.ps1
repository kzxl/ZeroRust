$ErrorActionPreference = "Stop"

$ZeroRustRoot = Split-Path -Parent $PSScriptRoot
$BenchDir = $PSScriptRoot
$OutDir = Join-Path $BenchDir "results"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Write-Host "==> Building ZeroUI release binaries..."
cargo build --release --manifest-path (Join-Path $ZeroRustRoot "Cargo.toml") -p zero-ui --example bench_zeroui --example control_gallery
if ($LASTEXITCODE -ne 0) { throw "ZeroUI release build failed" }

Write-Host "==> Publishing WinForms (.NET 8) single-file Release (R_PUB)..."
$WinFormsProj = Join-Path $BenchDir "winforms_bench\WinFormsBench.csproj"
$WinFormsPub = Join-Path $BenchDir "winforms_bench\publish"
dotnet publish $WinFormsProj -c Release -r win-x64 --self-contained false -p:PublishSingleFile=true -o $WinFormsPub
if ($LASTEXITCODE -ne 0) { throw "WinForms publish failed" }

$ZeroExe = Join-Path $ZeroRustRoot "target\release\examples\bench_zeroui.exe"
$WinExe = Join-Path $WinFormsPub "WinFormsBench.exe"

function Invoke-BenchRun {
    param(
        [string]$ExePath,
        [string]$Mode,
        [int]$Frames,
        [string]$OutJson
    )
    if (Test-Path $OutJson) { Remove-Item $OutJson -Force }
    $psi = [System.Diagnostics.ProcessStartInfo]::new($ExePath)
    $psi.UseShellExecute = $false
    $psi.ArgumentList.Add("--mode")
    $psi.ArgumentList.Add($Mode)
    $psi.ArgumentList.Add("--frames")
    $psi.ArgumentList.Add("$Frames")
    $psi.ArgumentList.Add("--out")
    $psi.ArgumentList.Add($OutJson)
    $proc = [System.Diagnostics.Process]::Start($psi)
    $proc.WaitForExit()
    if ($proc.ExitCode -ne 0) { throw "$ExePath failed ($Mode) exit=$($proc.ExitCode)" }
    if (-not (Test-Path $OutJson)) { throw "Missing benchmark output: $OutJson" }
    return (Get-Content $OutJson -Raw | ConvertFrom-Json)
}

Write-Host "==> Running Cold Startup benchmark (5 iterations each, taking median)..."
$zeroStartups = @()
$winStartups = @()
for ($i = 1; $i -le 5; $i++) {
    $zeroStartups += Invoke-BenchRun -ExePath $ZeroExe -Mode "startup" -Frames 1 -OutJson (Join-Path $OutDir "zero_startup_$i.json")
    $winStartups += Invoke-BenchRun -ExePath $WinExe -Mode "startup" -Frames 1 -OutJson (Join-Path $OutDir "win_startup_$i.json")
}

$zeroStartupMed = ($zeroStartups | Sort-Object startup_ms)[2]
$winStartupMed = ($winStartups | Sort-Object startup_ms)[2]

Write-Host "==> Running 500-Control Dashboard benchmark (15 warmup + 120 measured frames)..."
$zeroControls = Invoke-BenchRun -ExePath $ZeroExe -Mode "controls" -Frames 120 -OutJson (Join-Path $OutDir "zero_controls.json")
$winControls = Invoke-BenchRun -ExePath $WinExe -Mode "controls" -Frames 120 -OutJson (Join-Path $OutDir "win_controls.json")

Write-Host "==> Running 10,000-Row Virtual DataGrid scroll+filter benchmark (15 warmup + 120 frames)..."
$zeroGrid = Invoke-BenchRun -ExePath $ZeroExe -Mode "grid10k" -Frames 120 -OutJson (Join-Path $OutDir "zero_grid10k.json")
$winGrid = Invoke-BenchRun -ExePath $WinExe -Mode "grid10k" -Frames 120 -OutJson (Join-Path $OutDir "win_grid10k.json")

$zeroSizeMb = [Math]::Round(((Get-Item $ZeroExe).Length / 1MB), 2)
$winSizeMb = [Math]::Round(((Get-Item $WinExe).Length / 1MB), 2)

$ReportPath = Join-Path $BenchDir "BENCHMARK_RESULTS.md"
$report = @"
# ZeroUI (Rust) vs WinForms (.NET 8) Benchmark Results

- Machine OS: Windows (`win-x64`)
- Date: $(Get-Date -Format "yyyy-MM-dd HH:mm:ss")
- ZeroUI Binary: ``bench_zeroui.exe`` (${zeroSizeMb} MB standalone native)
- WinForms Binary: ``WinFormsBench.exe`` (${winSizeMb} MB framework-dependent single-file, requires .NET 8 Desktop Runtime)
- ZeroUI Present Mode: ``$($zeroControls.present_mode)`` (Controls) / ``$($zeroGrid.present_mode)`` (Grid10k)
- WinForms Present Mode: ``GDI+-DoubleBuffered`` (``SuspendLayout/ResumeLayout``, ``DataGridView VirtualMode=true``)

## Summary Comparison

| Scenario | Metric | ZeroUI (Rust) | WinForms (.NET 8) | Delta |
| --- | --- | ---: | ---: | ---: |
| Cold Startup (median of 5) | Startup Time (ms) | $($zeroStartupMed.startup_ms) | $($winStartupMed.startup_ms) | $([Math]::Round($winStartupMed.startup_ms / [Math]::Max($zeroStartupMed.startup_ms, 0.001), 2))x |
| Cold Startup | Working Set / Private (MB) | $($zeroStartupMed.working_set_mb) / $($zeroStartupMed.private_mb) | $($winStartupMed.working_set_mb) / $($winStartupMed.private_mb) | - |
| 500 Live Controls (120f) | Avg Frame Time (ms) | $($zeroControls.avg_ms) | $($winControls.avg_ms) | $([Math]::Round($winControls.avg_ms / [Math]::Max($zeroControls.avg_ms, 0.001), 2))x faster |
| 500 Live Controls (120f) | P95 Frame Time (ms) | $($zeroControls.p95_ms) | $($winControls.p95_ms) | $([Math]::Round($winControls.p95_ms / [Math]::Max($zeroControls.p95_ms, 0.001), 2))x faster |
| 500 Live Controls (120f) | Throughput (FPS) | $($zeroControls.fps) | $($winControls.fps) | - |
| 500 Live Controls (120f) | Working Set / Private (MB) | $($zeroControls.working_set_mb) / $($zeroControls.private_mb) | $($winControls.working_set_mb) / $($winControls.private_mb) | - |
| 10k Virtual Grid Scroll+Filter | Avg Frame Time (ms) | $($zeroGrid.avg_ms) | $($winGrid.avg_ms) | $([Math]::Round($winGrid.avg_ms / [Math]::Max($zeroGrid.avg_ms, 0.001), 2))x |
| 10k Virtual Grid Scroll+Filter | P95 Frame Time (ms) | $($zeroGrid.p95_ms) | $($winGrid.p95_ms) | - |
| 10k Virtual Grid Scroll+Filter | Throughput (FPS) | $($zeroGrid.fps) | $($winGrid.fps) | - |
| 10k Virtual Grid Scroll+Filter | Working Set / Private (MB) | $($zeroGrid.working_set_mb) / $($zeroGrid.private_mb) | $($winGrid.working_set_mb) / $($winGrid.private_mb) | - |

## Raw Engine Details

- ZeroUI Controls: ``$($zeroControls.detail)``
- ZeroUI Grid10k: ``$($zeroGrid.detail)``
- WinForms Controls: ``$($winControls.detail)``
- WinForms Grid10k: ``$($winGrid.detail)``
"@

Set-Content -Path $ReportPath -Value $report -Encoding UTF8
Write-Host ""
Write-Host $report
