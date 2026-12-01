#![no_std]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]

#[cfg(any(feature = "std", test))]
extern crate std;

pub mod abi;
pub mod codec;
#[cfg(feature = "std")]
pub mod guard;
#[cfg(feature = "loader")]
pub mod loader;
#[cfg(feature = "loader")]
pub mod manifest;

pub use abi::{
    validate_descriptor, AbiError, ZextDescriptor, ZextEntryFn, ZextHostApi, ZextKind, ZextSlice,
    ZEXT_ABI_MAJOR, ZEXT_ABI_MINOR, ZEXT_ENTRY_SYMBOL, ZEXT_ERR_ABI_MISMATCH,
    ZEXT_ERR_CANCELLED, ZEXT_ERR_DECODE, ZEXT_ERR_INVALID_ARG, ZEXT_ERR_IO, ZEXT_ERR_PANIC,
    ZEXT_ERR_UNSUPPORTED, ZEXT_MAGIC, ZEXT_OK,
};
pub use codec::{ZextDecodedImage, ZextImageCodecVTable, ZextPixelBuffer};
#[cfg(feature = "std")]
pub use guard::{free_raw_vec, vec_into_raw_parts, zext_catch_unwind};
#[cfg(feature = "loader")]
pub use loader::{LoadError, LoadedExtension, ZextEntry, ZextRegistry};
#[cfg(feature = "loader")]
pub use manifest::{current_target_key, normalize_ext, ZextManifest, ZextManifestKind, ZextRuntime};

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;

    fn sample_descriptor() -> ZextDescriptor {
        static DUMMY_VTABLE: u8 = 1;
        ZextDescriptor {
            magic: ZEXT_MAGIC,
            abi_major: ZEXT_ABI_MAJOR,
            abi_minor: ZEXT_ABI_MINOR,
            struct_size: size_of::<ZextDescriptor>() as u32,
            kind: ZextKind::ImageCodec,
            id: ZextSlice::from_str("zext.codec.sample"),
            name: ZextSlice::from_str("Sample Codec"),
            version: ZextSlice::from_str("1.0.0"),
            init: None,
            shutdown: None,
            vtable: (&DUMMY_VTABLE as *const u8).cast(),
        }
    }

    #[test]
    fn descriptor_validation_enforces_magic_major_size_and_vtable() {
        let valid = sample_descriptor();
        assert_eq!(validate_descriptor(&valid), Ok(()));
        assert_eq!(unsafe { valid.id.as_str() }, Some("zext.codec.sample"));

        let mut bad_magic = sample_descriptor();
        bad_magic.magic = 0xDEAD_BEEF;
        assert_eq!(
            validate_descriptor(&bad_magic),
            Err(AbiError::InvalidMagic(0xDEAD_BEEF))
        );

        let mut bad_major = sample_descriptor();
        bad_major.abi_major = 2;
        assert_eq!(
            validate_descriptor(&bad_major),
            Err(AbiError::IncompatibleMajor {
                expected: 1,
                found: 2
            })
        );

        let mut truncated = sample_descriptor();
        truncated.struct_size = 8;
        assert!(matches!(
            validate_descriptor(&truncated),
            Err(AbiError::TruncatedStruct { .. })
        ));

        let mut empty_id = sample_descriptor();
        empty_id.id = ZextSlice::empty();
        assert_eq!(validate_descriptor(&empty_id), Err(AbiError::EmptyId));

        let mut null_vt = sample_descriptor();
        null_vt.vtable = core::ptr::null();
        assert_eq!(validate_descriptor(&null_vt), Err(AbiError::NullVTable));
    }

    #[cfg(feature = "std")]
    #[test]
    fn panic_firewall_and_raw_vec_roundtrip_work() {
        let ok = zext_catch_unwind(|| ZEXT_OK);
        assert_eq!(ok, ZEXT_OK);

        let panicked = zext_catch_unwind(|| panic!("boom inside FFI"));
        assert_eq!(panicked, ZEXT_ERR_PANIC);

        let buf = std::vec![10u8, 20, 30, 40];
        let (ptr, len, cap) = vec_into_raw_parts(buf);
        assert!(!ptr.is_null());
        assert_eq!(len, 4);
        unsafe { free_raw_vec(ptr, len, cap) };
    }

    #[cfg(feature = "loader")]
    #[test]
    fn manifest_discovery_targets_and_traversal_guards_work() {
        let raw_json = r#"{
            "id": "zext.codec.raw",
            "name": "ZeroImage RAW Codec",
            "version": "1.0.0",
            "abi": "1.0",
            "runtime": "native",
            "kind": "image_codec",
            "extensions": ["cr2", ".NEF"],
            "targets": {
                "windows-x86_64": "bin/win-x64/zext_codec_raw.dll",
                "linux-x86_64": "bin/linux-x64/libzext_codec_raw.so",
                "macos-aarch64": "bin/macos-arm64/libzext_codec_raw.dylib",
                "evil-parent": "../escape.dll"
            }
        }"#;
        let m = ZextManifest::parse_str(raw_json).expect("valid manifest");
        let root = std::path::Path::new("extensions/zext.codec.raw");
        assert!(m
            .resolve_binary_for(root, "windows-x86_64")
            .expect("win path")
            .ends_with("zext_codec_raw.dll"));
        assert!(matches!(
            m.resolve_binary_for(root, "evil-parent"),
            Err(LoadError::InvalidTargetPath(_))
        ));

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let temp_root = std::env::temp_dir().join(std::format!("zext_disc_{nanos}"));
        let plugin_dir = temp_root.join("zext.codec.raw");
        std::fs::create_dir_all(&plugin_dir).expect("mkdir");
        std::fs::write(plugin_dir.join("manifest.json"), raw_json).expect("write manifest");

        let mut reg = ZextRegistry::discover(&temp_root);
        assert_eq!(reg.entries().len(), 1);
        assert_eq!(reg.loaded_count(), 0);
        assert!(reg.supports_extension(".CR2"));
        assert!(reg.supports_extension("nef"));
        assert!(!reg.supports_extension(".png"));

        // Attempting to lazy-load a non-existent DLL fails cleanly without panicking.
        let host = ZextHostApi::empty();
        let res = reg.get_or_load_by_extension("cr2", &host);
        assert!(matches!(res, Some(Err(LoadError::LibraryLoad(_)))));

        let _ = std::fs::remove_dir_all(&temp_root);
    }
}
