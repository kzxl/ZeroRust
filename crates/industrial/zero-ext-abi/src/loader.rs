use crate::abi::{
    validate_descriptor, AbiError, ZextDescriptor, ZextEntryFn, ZextHostApi, ZextKind,
    ZEXT_ENTRY_SYMBOL, ZEXT_OK,
};
use crate::codec::ZextImageCodecVTable;
use crate::manifest::{current_target_key, normalize_ext, ZextManifest, ZextRuntime};
use core::fmt;
use core::mem::size_of;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::string::{String, ToString};
use std::vec::Vec;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    Io(String),
    ManifestParse(String),
    Abi(AbiError),
    UnsupportedRuntime(ZextRuntime),
    MissingTarget(String),
    InvalidTargetPath(String),
    LibraryLoad(String),
    SymbolMissing(String),
    InitFailed(i32),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "manifest I/O error: {e}"),
            Self::ManifestParse(e) => write!(f, "manifest parse error: {e}"),
            Self::Abi(e) => write!(f, "ABI error: {e}"),
            Self::UnsupportedRuntime(rt) => write!(f, "unsupported ZEXT runtime: {rt:?}"),
            Self::MissingTarget(t) => write!(f, "no binary declared for target '{t}'"),
            Self::InvalidTargetPath(p) => write!(f, "unsafe relative target path '{p}'"),
            Self::LibraryLoad(e) => write!(f, "failed to load native library: {e}"),
            Self::SymbolMissing(e) => write!(f, "missing entry symbol `zext_entry`: {e}"),
            Self::InitFailed(code) => write!(f, "extension init failed with code {code}"),
        }
    }
}

impl std::error::Error for LoadError {}

pub struct LoadedExtension {
    manifest: ZextManifest,
    descriptor: *const ZextDescriptor,
    _library: libloading::Library,
}

// SAFETY: `descriptor` points to a static `'static` C-ABI descriptor owned by `_library`
// (`libloading::Library` is Send+Sync) and unloaded only in `Drop`.
unsafe impl Send for LoadedExtension {}
unsafe impl Sync for LoadedExtension {}

impl Drop for LoadedExtension {
    fn drop(&mut self) {
        if !self.descriptor.is_null() {
            unsafe {
                if let Some(shutdown) = (*self.descriptor).shutdown {
                    shutdown();
                }
            }
        }
    }
}

impl LoadedExtension {
    pub fn load(
        manifest: ZextManifest,
        binary_path: &Path,
        host_api: &ZextHostApi,
    ) -> Result<Self, LoadError> {
        let library = unsafe { libloading::Library::new(binary_path) }
            .map_err(|e| LoadError::LibraryLoad(e.to_string()))?;

        let descriptor = unsafe {
            let entry: libloading::Symbol<'_, ZextEntryFn> = library
                .get(ZEXT_ENTRY_SYMBOL)
                .map_err(|e| LoadError::SymbolMissing(e.to_string()))?;
            entry()
        };

        let desc_ref = unsafe { descriptor.as_ref() }.ok_or(LoadError::Abi(AbiError::NullDescriptor))?;
        validate_descriptor(desc_ref).map_err(LoadError::Abi)?;

        if desc_ref.kind != manifest.kind.to_abi_kind() {
            return Err(LoadError::ManifestParse(std::format!(
                "descriptor kind {:?} != manifest kind {:?}",
                desc_ref.kind,
                manifest.kind
            )));
        }

        if let Some(init) = desc_ref.init {
            let rc = unsafe { init(host_api as *const ZextHostApi) };
            if rc != ZEXT_OK {
                return Err(LoadError::InitFailed(rc));
            }
        }

        Ok(Self {
            manifest,
            descriptor,
            _library: library,
        })
    }

    pub fn manifest(&self) -> &ZextManifest {
        &self.manifest
    }

    pub fn descriptor(&self) -> &ZextDescriptor {
        unsafe { &*self.descriptor }
    }

    pub fn as_image_codec(&self) -> Option<&ZextImageCodecVTable> {
        let desc = self.descriptor();
        if desc.kind != ZextKind::ImageCodec || desc.vtable.is_null() {
            return None;
        }
        let vt = unsafe { &*(desc.vtable as *const ZextImageCodecVTable) };
        if vt.struct_size < size_of::<ZextImageCodecVTable>() as u32 {
            return None;
        }
        Some(vt)
    }
}

#[derive(Debug, Clone)]
pub struct ZextEntry {
    pub manifest: ZextManifest,
    pub dir: PathBuf,
}

#[derive(Default)]
pub struct ZextRegistry {
    entries: BTreeMap<String, ZextEntry>,
    ext_index: BTreeMap<String, String>,
    loaded: BTreeMap<String, LoadedExtension>,
    scan_errors: Vec<String>,
}

impl ZextRegistry {
    /// Discovers `<root_dir>/*/manifest.json` without loading any native binaries into RAM.
    pub fn discover(root_dir: &Path) -> Self {
        let mut reg = Self::default();
        let Ok(read_dir) = std::fs::read_dir(root_dir) else {
            return reg;
        };
        for item in read_dir.flatten() {
            let dir = item.path();
            if !dir.is_dir() {
                continue;
            }
            let manifest_path = dir.join("manifest.json");
            if !manifest_path.is_file() {
                continue;
            }
            match ZextManifest::from_file(&manifest_path) {
                Ok(manifest) => {
                    let id = manifest.id.clone();
                    for ext in &manifest.extensions {
                        let norm = normalize_ext(ext);
                        if !norm.is_empty() {
                            reg.ext_index.entry(norm).or_insert_with(|| id.clone());
                        }
                    }
                    reg.entries.insert(id, ZextEntry { manifest, dir });
                }
                Err(err) => {
                    reg.scan_errors
                        .push(std::format!("{}: {err}", manifest_path.display()));
                }
            }
        }
        reg
    }

    pub fn entries(&self) -> &BTreeMap<String, ZextEntry> {
        &self.entries
    }

    pub fn scan_errors(&self) -> &[String] {
        &self.scan_errors
    }

    pub fn loaded_count(&self) -> usize {
        self.loaded.len()
    }

    pub fn is_loaded(&self, id: &str) -> bool {
        self.loaded.contains_key(id)
    }

    pub fn supports_extension(&self, ext: &str) -> bool {
        let norm = normalize_ext(ext);
        self.ext_index.contains_key(&norm)
    }

    pub fn get_or_load_by_extension(
        &mut self,
        ext: &str,
        host_api: &ZextHostApi,
    ) -> Option<Result<&LoadedExtension, LoadError>> {
        let norm = normalize_ext(ext);
        let id = self.ext_index.get(&norm)?.clone();
        Some(self.get_or_load(&id, host_api))
    }

    pub fn get_or_load(
        &mut self,
        id: &str,
        host_api: &ZextHostApi,
    ) -> Result<&LoadedExtension, LoadError> {
        if !self.loaded.contains_key(id) {
            let entry = self
                .entries
                .get(id)
                .ok_or_else(|| LoadError::MissingTarget(id.to_string()))?;
            let bin = entry
                .manifest
                .resolve_binary_for(&entry.dir, current_target_key())?;
            let ext = LoadedExtension::load(entry.manifest.clone(), &bin, host_api)?;
            self.loaded.insert(id.to_string(), ext);
        }
        self.loaded
            .get(id)
            .ok_or_else(|| LoadError::MissingTarget(id.to_string()))
    }
}
