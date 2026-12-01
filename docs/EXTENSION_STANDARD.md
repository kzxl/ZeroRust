# ZeroExtension (`ZEXT v1`) Native Plugin Standard

This document defines the canonical dynamic extension standard (**`ZEXT v1`**) for `ZeroRust`, `ZeroApps`, and `ZeroPlatform` (.NET). It lets desktop applications ship a lean core executable (`A6` in [`DESKTOP_APP_ARCHITECTURE.md`](DESKTOP_APP_ARCHITECTURE.md)) while loading heavy decoders, filters, compute kernels, or device drivers lazily at runtime with C-ABI stability.

---

## 1. Architecture & Lazy Lifecycle

```mermaid
flowchart LR
    Boot["App Startup (UiInit)"] --> Scan["Read extensions/*/manifest.json (<1 ms)"]
    Scan --> Index["Extension Index (.cr2 -> zext.codec.raw)"]
    Index --> Trigger["User Opens Heavy Format / Tool"]
    Trigger --> Lazy["ZextRegistry::get_or_load() on Worker"]
    Lazy --> Entry["Load cdylib + Call zext_entry()"]
    Entry --> Check["Verify Magic + ABI Major + StructSize + init()"]
    Check --> VTable["Dispatch via Typed VTable (Zero-Copy Slice)"]
    VTable --> Free["Extension Frees Own Allocations (free_*)"]
```

---

## 2. Package Layout & Cross-OS Distribution

Native `cdylib` binaries target a single OS/CPU ABI (`PE` on Windows, `ELF` on Linux, `Mach-O` on macOS). To ship unified extensions safely across platforms, every extension lives in its own directory under `extensions/<id>/`:

```text
ZView/
├── zview.exe                                # Lean core binary (~6.48 MB)
└── extensions/
    └── zext.codec.raw/
        ├── manifest.json                    # Declarative metadata + OS/arch routing
        └── bin/
            ├── win-x64/zext_codec_raw.dll   # Loaded on windows-x86_64
            ├── linux-x64/libzext_codec_raw.so
            └── macos-arm64/libzext_codec_raw.dylib
```

- **Per-OS Installer Packaging**: Package only the `bin/<target>/` folder matching the installer OS so users never download foreign-OS binaries.
- **Portable / Multi-OS Bundle**: Keep all `bin/<target>/` directories side by side; `ZextRegistry` resolves `current_target_key()` automatically at runtime.

---

## 3. `manifest.json` Schema (`ZEXT v1`)

Startup scans ONLY `manifest.json` files without calling `LoadLibrary` / `dlopen`:

```json
{
  "id": "zext.codec.raw",
  "name": "ZeroImage Camera RAW Codec",
  "version": "1.0.0",
  "abi": "1.0",
  "runtime": "native",
  "kind": "image_codec",
  "extensions": [".cr2", ".cr3", ".nef", ".arw", ".dng"],
  "targets": {
    "windows-x86_64": "bin/win-x64/zext_codec_raw.dll",
    "windows-aarch64": "bin/win-arm64/zext_codec_raw.dll",
    "linux-x86_64": "bin/linux-x64/libzext_codec_raw.so",
    "linux-aarch64": "bin/linux-arm64/libzext_codec_raw.so",
    "macos-aarch64": "bin/macos-arm64/libzext_codec_raw.dylib",
    "macos-x86_64": "bin/macos-x86_64/libzext_codec_raw.dylib"
  }
}
```

| Field | Required | Rules |
| --- | --- | --- |
| `id` | Yes | Reverse-dot identifier (non-empty, unique, e.g. `zext.codec.raw`) |
| `abi` | Yes | `"<major>.<minor>"`; Host requires `major == 1` (`ZEXT_ABI_MAJOR`) |
| `runtime` | Optional | Defaults to `"native"`; `"wasm"` reserved for future sandboxed plugins |
| `kind` | Yes | `image_codec` \| `image_filter` \| `compute_kernel` \| `tool_action` |
| `extensions` | Optional | File extensions indexed at startup (normalized to lowercase `.ext`) |
| `targets` | Yes | Relative paths **only**; absolute paths and `..` traversal are rejected |

---

## 4. C-ABI Contract (`zero-ext-abi`)

All extensions import `zero-ext-abi` (which provides `#![no_std]`-clean `#[repr(C)]` contracts):

1. **Single Exported Entrypoint**:
   ```rust
   #[no_mangle]
   pub extern "C" fn zext_entry() -> *const zero_ext_abi::ZextDescriptor {
       &DESCRIPTOR
   }
   ```
2. **Handshake Descriptor**: `ZextDescriptor` validates `magic == 0x5A45_5854` (`"ZEXT"`), `abi_major == 1`, `struct_size >= size_of::<ZextDescriptor>()`, non-empty UTF-8 `id`, and non-null typed `vtable`.
3. **Standard Status Codes**: `ZEXT_OK (0)`, `ZEXT_ERR_INVALID_ARG (-1)`, `ZEXT_ERR_IO (-2)`, `ZEXT_ERR_DECODE (-3)`, `ZEXT_ERR_UNSUPPORTED (-4)`, `ZEXT_ERR_ABI_MISMATCH (-5)`, `ZEXT_ERR_CANCELLED (-6)`, `ZEXT_ERR_PANIC (-99)`.

---

## 5. Five Mandatory Extension Invariants (`E1`–`E5`)

| Invariant | Requirement |
| --- | --- |
| **`E1` — Allocator Ownership** | Whoever allocates frees. Returned buffers (such as `ZextDecodedImage`) MUST be released via the extension's own `vtable.free_decoded` (`free_raw_vec`), never dropped on the Host heap. |
| **`E2` — Panic Firewall** | Every `extern "C"` entrypoint MUST wrap work in `zero_ext_abi::zext_catch_unwind`, converting Rust panics into `ZEXT_ERR_PANIC (-99)` so unwinding never crosses FFI. |
| **`E3` — Strict Handshake & Path Safety** | Host MUST verify `ZextManifest::resolve_binary_for` (no path traversal) and `validate_descriptor` before casting `vtable`, and call `shutdown()` before unloading the dynamic library. |
| **`E4` — Off-UI Execution** | All extension calls MUST run inside `src/engine/` background workers (`DedicatedWorker` + `GenerationGate`), never on the UI thread (`A4`). |
| **`E5` — Zero UI Coupling** | Extensions depend solely on `zero-ext-abi` and domain logic (`zero-image`, `zero-photo`, `zero-tinyai`) — never on `zero-ui`, OS window handles, or Host internal structs. |

---

## 6. Build Hygiene & Cross-Language Consumption

- **Windows**: Compile `cdylib` with MSVC toolchain (`x86_64-pc-windows-msvc` / `aarch64-pc-windows-msvc`).
- **Linux**: Build on an LTS `glibc` baseline (for example Ubuntu 22.04 LTS) for forward distro compatibility.
- **macOS**: Sign `.dylib` artifacts (`codesign -s -` ad-hoc internally, Developer ID for distribution) so Gatekeeper permits `dlopen`.
- **.NET (`ZeroPlatform`) Interop**: Because `ZextDescriptor` and every VTable use pure `#[repr(C)]` pointers and POD integers, C# hosts can bind directly via `[LibraryImport]` + `[UnmanagedFunctionPointer]` with the same extension packages used by native Rust `ZeroApps`.

---

## 7. Reference Implementation

- **Host & Contract**: [`zero-ext-abi`](../crates/industrial/zero-ext-abi) (`ZextRegistry`, `LoadedExtension`, `ZextImageCodecVTable`, `zext_catch_unwind`).
- **Lean Extension Build Profile (`--profile zext-release`)**: Defined in [`Cargo.toml`](../Cargo.toml) (`opt-level = "s"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`, plus `opt-level = 3` overrides on `zero-simd`, `zero-image`, `fast_image_resize`).
- **Pro Codec Plugin (`zext.codec.pro`)**: [`zero-ext-codecs`](../crates/media/zero-ext-codecs) compiles `zext_codec_pro.dll` (`5.39 MB` with `zext-release`, down **-53.4%** from `11.56 MB` unoptimized release) bundling SVG, JXL, RAW, EXR, PSD, HDR, QOI, TGA, DDS, PNM, and Farbfeld.
- **Platform WIC Plugin (`zext.codec.wic`)**: [`zero-ext-wic`](../crates/media/zero-ext-wic) compiles `zext_codec_wic.dll` (**`107 KB`**) enabling `.heic`, `.heif`, `.avif`, and `.jxr` decoding through Windows Imaging Component (`IWICImagingFactory`).
- **Verified Modular `ZView`**: Core `zview.exe` with `ZextCodecHost` + Settings UI inspector is **`6.57 MB` win-x64**, stays at `0` loaded DLLs (`Idle`) at startup, and lazily loads codecs on demand.
