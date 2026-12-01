# `zero-ext-codecs` (`zext.codec.pro`)

Reference **ZEXT v1** native C-ABI codec pack (`cdylib`) providing lazy-loaded decoders for heavy and specialty image formats (`SVG`, `JXL`, `PSD`, `EXR`, `HDR`, `RAW`, `QOI`, `TGA`, `DDS`, `PNM`, `Farbfeld`).

## Building

```powershell
cargo build --release -p zero-ext-codecs
```

Outputs `target/release/zext_codec_pro.dll` (Windows), `libzext_codec_pro.so` (Linux), or `libzext_codec_pro.dylib` (macOS). Pair with `manifest.json` under `<app>/extensions/zext.codec.pro/bin/<os>-<arch>/`. See [`../../docs/EXTENSION_STANDARD.md`](../../docs/EXTENSION_STANDARD.md).
