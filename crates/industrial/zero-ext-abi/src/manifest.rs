use crate::abi::{AbiError, ZextKind, ZEXT_ABI_MAJOR};
use crate::loader::LoadError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::string::{String, ToString};
use std::vec::Vec;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ZextRuntime {
    #[default]
    Native,
    Wasm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ZextManifestKind {
    ImageCodec,
    ImageFilter,
    ComputeKernel,
    ToolAction,
}

impl ZextManifestKind {
    pub const fn to_abi_kind(self) -> ZextKind {
        match self {
            Self::ImageCodec => ZextKind::ImageCodec,
            Self::ImageFilter => ZextKind::ImageFilter,
            Self::ComputeKernel => ZextKind::ComputeKernel,
            Self::ToolAction => ZextKind::ToolAction,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ZextManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub abi: String,
    #[serde(default)]
    pub runtime: ZextRuntime,
    pub kind: ZextManifestKind,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub targets: BTreeMap<String, String>,
}

/// Returns the canonical `{os}-{arch}` target key used by `manifest.json`.
pub fn current_target_key() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x86_64",
        ("windows", "aarch64") => "windows-aarch64",
        ("linux", "x86_64") => "linux-x86_64",
        ("linux", "aarch64") => "linux-aarch64",
        ("macos", "aarch64") => "macos-aarch64",
        ("macos", "x86_64") => "macos-x86_64",
        _ => "unknown",
    }
}

/// Normalizes a file extension token into lowercase dot-prefixed form (e.g. `".cr2"`).
pub fn normalize_ext(ext: &str) -> String {
    let trimmed = ext.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed.starts_with('.') {
        trimmed
    } else {
        std::format!(".{trimmed}")
    }
}

impl ZextManifest {
    pub fn parse_str(json: &str) -> Result<Self, LoadError> {
        let parsed: Self =
            serde_json::from_str(json).map_err(|e| LoadError::ManifestParse(e.to_string()))?;
        parsed.validate_abi()?;
        if parsed.id.trim().is_empty() {
            return Err(LoadError::Abi(AbiError::EmptyId));
        }
        Ok(parsed)
    }

    pub fn from_file(path: &Path) -> Result<Self, LoadError> {
        let raw = std::fs::read_to_string(path).map_err(|e| LoadError::Io(e.to_string()))?;
        Self::parse_str(&raw)
    }

    pub fn validate_abi(&self) -> Result<(), LoadError> {
        let mut parts = self.abi.split('.');
        let major = parts
            .next()
            .and_then(|s| s.parse::<u16>().ok())
            .ok_or_else(|| LoadError::ManifestParse(std::format!("invalid abi '{}'", self.abi)))?;
        if major != ZEXT_ABI_MAJOR {
            return Err(LoadError::Abi(AbiError::IncompatibleMajor {
                expected: ZEXT_ABI_MAJOR,
                found: major,
            }));
        }
        Ok(())
    }

    pub fn resolve_binary_for(
        &self,
        manifest_dir: &Path,
        target_key: &str,
    ) -> Result<PathBuf, LoadError> {
        if self.runtime != ZextRuntime::Native {
            return Err(LoadError::UnsupportedRuntime(self.runtime));
        }
        let rel_str = self
            .targets
            .get(target_key)
            .ok_or_else(|| LoadError::MissingTarget(target_key.to_string()))?;
        let rel = Path::new(rel_str);
        if rel_str.trim().is_empty()
            || rel.is_absolute()
            || rel.components().any(|c| matches!(c, Component::ParentDir))
        {
            return Err(LoadError::InvalidTargetPath(rel_str.clone()));
        }
        Ok(manifest_dir.join(rel))
    }
}
