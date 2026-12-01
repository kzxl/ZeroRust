//! # ZeroCore
//!
//! Deterministic `#![no_std]` foundation primitives for the ZeroRust ecosystem:
//! - Lock-free SPSC Ring Buffers
//! - Zero-copy binary span readers and writers
//! - Deterministic fixed-point arithmetic (`Q16_16`)
//! - Unified error model

#![cfg_attr(not(feature = "std"), no_std)]
#![warn(missing_docs)]

pub mod buffer;
pub mod error;
pub mod ffi;
pub mod fixed_point;
pub mod ring_buffer;
pub mod span;
pub mod sync;
pub mod zerowire;

pub use buffer::StaticBuffer;
pub use error::{ZeroError, ZeroResult};
pub use ffi::{FwSpan, FwStatus, FwStringView};
pub use fixed_point::Q16_16;
pub use ring_buffer::SpscRingBuffer;
pub use span::{ByteReader, ByteWriter};
pub use sync::SpinLockFlag;
pub use zerowire::{crc16_ccitt, decode_frame, encode_frame, ZerowireFrame};
