# ZeroDesktop [Rust]

> **High-speed, low-footprint Windows Desktop Automation engine (`zero-desktop-win`) and standalone NDJSON stdio host (`zvision-host`) powering `z-vision`.**

---

## Crates Overview

| Crate | Capabilities | Role |
| :--- | :--- | :--- |
| **[`zero-desktop-win`](crates/zero-desktop-win)** | Dedicated MTA `CUIAutomation8` worker (`TreeScope_Subtree` single-IPC cache, Win32 `ComboBox` & `#32770` file dialogs, virtualized table extraction), cached zero-copy WinRT OCR (`IMemoryBufferByteAccess`), `SetLayeredWindowAttributes` + `WM_PAINT` HUD overlays (`WDA_EXCLUDEFROMCAPTURE` + `Condvar` sync), DWM Window Manager & geometry primitives | Reusable Windows desktop automation engine |
| **[`zvision-host`](crates/zvision-host)** | 20-command NDJSON stdio RPC binary with 100% protocol parity to `ZVisionHost.cs`: parallel UIA + capture `observe`, template cache, direct BGRA JPEG encoding, 1-RPC `plan_batch`, and 8-lane `parallel` actuation | Standalone native host for `z-vision` |

---

## Build, Test & Deploy

From the `ZeroRust` workspace root:

```powershell
# Run unit & live Windows automation tests
cargo test --manifest-path "ZeroDesktop-rs\Cargo.toml" -p zero-desktop-win

# Build lean native release binary (~1.6 MB) and deploy to z-vision
cargo build --profile zext-release --manifest-path "ZeroDesktop-rs\Cargo.toml" -p zvision-host
Copy-Item -Force "target\zext-release\zvision-host.exe" "$env:USERPROFILE\.z-plugin\z-vision\bin\zvision-host.exe"
```

---

## Verified Performance (WinForms `640x420` Probe)

Measured with `ZVISION_HOST_BACKEND` comparing `csharp` (`ZVisionHost.cs`) vs `rust` (`zvision-host.exe`):

| Metric | C# Host | Rust Host (`zext-release`) | Speedup / Savings |
| :--- | ---: | ---: | :--- |
| Standalone Binary | `129 KB` (requires .NET 4.x + `csc.exe`) | **`1619.5 KB`** (0 runtime deps) | Self-contained AOT |
| Cold Startup + `status` | `715.12 ms` | **`82.97 ms`** | **~8.6x faster** |
| Working Set RAM | `45.25 MB` | **`22.04 MB`** | **-51.3% RAM** |
| `observe` (`image + UIA`) | `163.96 ms` | **`109.87 ms`** | **~1.49x faster** |
| `ocr` (WinRT) | `51.13 ms` | **`50.23 ms`** | Parity (`IMemoryBufferByteAccess`) |
| `match_template` (3 scales) | `151.87 ms` | **`69.93 ms`** | **~2.17x faster** |

---

## License

Licensed under the [MIT License](../LICENSE).
