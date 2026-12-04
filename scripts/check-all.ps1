$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$Repos = @(
    "ZeroCore-rs",
    "ZeroMedia-rs",
    "ZeroCompute-rs",
    "ZeroIndustrial-rs",
    "ZeroEdge-rs",
    "ZeroConn-rs",
    "ZeroUI-rs",
    "ZeroDesktop-rs"
)

$Results = @()

foreach ($repo in $Repos) {
    $manifest = Join-Path $Root "$repo\Cargo.toml"
    Write-Host "`n=== Testing $repo ===" -ForegroundColor Cyan
    cargo test --workspace --manifest-path $manifest
    if ($LASTEXITCODE -ne 0) {
        throw "cargo test failed for $repo (exit $LASTEXITCODE)"
    }
    if ($repo -eq "ZeroCompute-rs") {
        Write-Host "=== Testing ZeroCompute-rs (zero-compute-ffi --features graphics) ===" -ForegroundColor Cyan
        cargo test -p zero-compute-ffi --features graphics --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) {
            throw "cargo test --features graphics failed for ZeroCompute-rs (exit $LASTEXITCODE)"
        }
    }
    if ($repo -eq "ZeroMedia-rs") {
        Write-Host "=== Building ZeroMedia-rs ZEXT plugins ===" -ForegroundColor Cyan
        cargo build --profile zext-release --manifest-path $manifest -p zero-ext-codecs -p zero-ext-wic
        if ($LASTEXITCODE -ne 0) {
            throw "zext-release build failed for ZeroMedia-rs (exit $LASTEXITCODE)"
        }
    }
    $Results += [PSCustomObject]@{ Repository = $repo; Status = "PASS" }
}

Write-Host "`n=== Summary ===" -ForegroundColor Green
$Results | Format-Table -AutoSize
