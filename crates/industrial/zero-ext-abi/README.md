# `zero-ext-abi`

Stable C-ABI vtable contract, panic firewall, `manifest.json` parser, and OS-aware lazy dynamic loader for **ZeroExtension (`ZEXT v1`)** plugins across `ZeroRust`, `ZeroApps`, and `ZeroPlatform` (.NET).

See [`../../docs/EXTENSION_STANDARD.md`](../../docs/EXTENSION_STANDARD.md) for the complete specification.

## Features

| Feature | Default | Dependencies | Purpose |
| --- | --- | --- | --- |
| `--no-default-features` | — | None (`#![no_std]`) | Core `#[repr(C)]` descriptors, error codes, and `validate_descriptor` |
| `std` | Yes | `std` only | Adds `zext_catch_unwind` and allocator handoff helpers (`vec_into_raw_parts`, `free_raw_vec`) for extension `cdylib`s |
| `loader` | No | `std`, `libloading`, `serde`, `serde_json` | Adds `ZextManifest`, path-traversal guard, and lazy `ZextRegistry` for host apps |
