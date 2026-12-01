use core::ffi::c_void;
use core::fmt;
use core::mem::size_of;

pub const ZEXT_MAGIC: u32 = 0x5A45_5854;
pub const ZEXT_ABI_MAJOR: u16 = 1;
pub const ZEXT_ABI_MINOR: u16 = 0;
pub const ZEXT_ENTRY_SYMBOL: &[u8] = b"zext_entry\0";

pub const ZEXT_OK: i32 = 0;
pub const ZEXT_ERR_INVALID_ARG: i32 = -1;
pub const ZEXT_ERR_IO: i32 = -2;
pub const ZEXT_ERR_DECODE: i32 = -3;
pub const ZEXT_ERR_UNSUPPORTED: i32 = -4;
pub const ZEXT_ERR_ABI_MISMATCH: i32 = -5;
pub const ZEXT_ERR_CANCELLED: i32 = -6;
pub const ZEXT_ERR_PANIC: i32 = -99;

/// Borrowed UTF-8 or byte slice passed across the C-ABI without requiring null termination.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ZextSlice {
    pub ptr: *const u8,
    pub len: usize,
}

impl Default for ZextSlice {
    fn default() -> Self {
        Self::empty()
    }
}

impl ZextSlice {
    #[inline]
    pub const fn empty() -> Self {
        Self {
            ptr: core::ptr::null(),
            len: 0,
        }
    }

    #[inline]
    pub const fn from_str(s: &'static str) -> Self {
        Self {
            ptr: s.as_ptr(),
            len: s.len(),
        }
    }

    #[inline]
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self {
            ptr: if bytes.is_empty() {
                core::ptr::null()
            } else {
                bytes.as_ptr()
            },
            len: bytes.len(),
        }
    }

    /// Reconstructs a byte slice from a valid `ZextSlice`.
    ///
    /// # Safety
    /// When `self.len > 0`, `self.ptr` must remain valid and immutable for `'a`.
    #[inline]
    pub unsafe fn as_bytes<'a>(&self) -> &'a [u8] {
        if self.ptr.is_null() || self.len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(self.ptr, self.len)
        }
    }

    /// Reconstructs a UTF-8 string slice from a valid `ZextSlice`.
    ///
    /// # Safety
    /// When `self.len > 0`, `self.ptr` must remain valid and immutable for `'a`.
    #[inline]
    pub unsafe fn as_str<'a>(&self) -> Option<&'a str> {
        core::str::from_utf8(self.as_bytes()).ok()
    }
}

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZextKind {
    ImageCodec = 1,
    ImageFilter = 2,
    ComputeKernel = 3,
    ToolAction = 4,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ZextHostApi {
    pub struct_size: u32,
    pub log: Option<unsafe extern "C" fn(level: u32, msg: ZextSlice)>,
    pub is_cancelled: Option<unsafe extern "C" fn(token: u64) -> u32>,
}

impl Default for ZextHostApi {
    fn default() -> Self {
        Self::empty()
    }
}

impl ZextHostApi {
    #[inline]
    pub const fn empty() -> Self {
        Self {
            struct_size: size_of::<Self>() as u32,
            log: None,
            is_cancelled: None,
        }
    }
}

#[repr(C)]
pub struct ZextDescriptor {
    pub magic: u32,
    pub abi_major: u16,
    pub abi_minor: u16,
    pub struct_size: u32,
    pub kind: ZextKind,
    pub id: ZextSlice,
    pub name: ZextSlice,
    pub version: ZextSlice,
    pub init: Option<unsafe extern "C" fn(host: *const ZextHostApi) -> i32>,
    pub shutdown: Option<unsafe extern "C" fn()>,
    pub vtable: *const c_void,
}

unsafe impl Sync for ZextDescriptor {}

pub type ZextEntryFn = unsafe extern "C" fn() -> *const ZextDescriptor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbiError {
    NullDescriptor,
    InvalidMagic(u32),
    IncompatibleMajor { expected: u16, found: u16 },
    TruncatedStruct { min: u32, found: u32 },
    EmptyId,
    NullVTable,
}

impl fmt::Display for AbiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NullDescriptor => write!(f, "extension returned null ZextDescriptor"),
            Self::InvalidMagic(m) => write!(f, "invalid ZEXT magic 0x{m:08X}"),
            Self::IncompatibleMajor { expected, found } => {
                write!(f, "incompatible ZEXT ABI major: expected {expected}, found {found}")
            }
            Self::TruncatedStruct { min, found } => {
                write!(f, "truncated ZextDescriptor: min {min} bytes, found {found}")
            }
            Self::EmptyId => write!(f, "extension descriptor has empty id"),
            Self::NullVTable => write!(f, "extension descriptor has null vtable"),
        }
    }
}

pub fn validate_descriptor(desc: &ZextDescriptor) -> Result<(), AbiError> {
    if desc.magic != ZEXT_MAGIC {
        return Err(AbiError::InvalidMagic(desc.magic));
    }
    if desc.abi_major != ZEXT_ABI_MAJOR {
        return Err(AbiError::IncompatibleMajor {
            expected: ZEXT_ABI_MAJOR,
            found: desc.abi_major,
        });
    }
    let min = size_of::<ZextDescriptor>() as u32;
    if desc.struct_size < min {
        return Err(AbiError::TruncatedStruct {
            min,
            found: desc.struct_size,
        });
    }
    if desc.id.ptr.is_null() || desc.id.len == 0 {
        return Err(AbiError::EmptyId);
    }
    if desc.vtable.is_null() {
        return Err(AbiError::NullVTable);
    }
    Ok(())
}
