//! # Safe ZeroWire Protocol Engine
//!
//! Safe `#![no_std]` binary frame parser and encoder for ZeroWire framing
//! between MCU firmware (`ZeroC`) and real-time host/fieldbus nodes (`ZeroRust`).
//! Guarantees zero buffer overflows and optionally exposes C-ABI FFI symbols
//! when the `c-abi` feature is enabled.

use crate::ffi::FwStatus;

/// Start-of-frame byte 0 (`0xAA`).
pub const ZEROWIRE_SOF0: u8 = 0xAA;
/// Start-of-frame byte 1 (`0x55`).
pub const ZEROWIRE_SOF1: u8 = 0x55;
/// Wire header size in bytes (`[SOF0, SOF1, seq, msg_id, len_lo, len_hi]`).
pub const ZEROWIRE_HEADER_SIZE: usize = 6;
/// Trailing CRC16-CCITT size in bytes.
pub const ZEROWIRE_CRC_SIZE: usize = 2;
/// Maximum payload length per ZeroWire frame in bytes.
pub const ZEROWIRE_MAX_PAYLOAD: usize = 256;

/// C-ABI compatible ZeroWire frame container.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZerowireFrame {
    /// Monotonic frame sequence number.
    pub seq: u8,
    /// Application message type identifier.
    pub msg_id: u8,
    /// Active byte count in `payload` (`0..=ZEROWIRE_MAX_PAYLOAD`).
    pub length: u16,
    /// Fixed-size payload storage.
    pub payload: [u8; ZEROWIRE_MAX_PAYLOAD],
}

/// Legacy type alias retained for compatibility with migrated `ZeroEmbedded` callers.
pub type RustZerowireFrame = ZerowireFrame;

impl Default for ZerowireFrame {
    fn default() -> Self {
        Self::empty()
    }
}

impl ZerowireFrame {
    /// Creates a zero-initialized empty `ZerowireFrame`.
    pub const fn empty() -> Self {
        Self {
            seq: 0,
            msg_id: 0,
            length: 0,
            payload: [0u8; ZEROWIRE_MAX_PAYLOAD],
        }
    }
}

const fn generate_crc_table() -> [u16; 256] {
    let mut table = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        let mut curr = (i as u16) << 8;
        let mut j = 0;
        while j < 8 {
            if (curr & 0x8000) != 0 {
                curr = (curr << 1) ^ 0x1021;
            } else {
                curr <<= 1;
            }
            j += 1;
        }
        table[i] = curr;
        i += 1;
    }
    table
}

/// Precomputed CRC16-CCITT lookup table generated at compile-time.
pub const CRC16_TABLE: [u16; 256] = generate_crc_table();

/// Computes CRC16-CCITT (polynomial `0x1021`, initial `0xFFFF`) using a compile-time LUT.
pub fn crc16_ccitt(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        let idx = (((crc >> 8) as u8) ^ byte) as usize;
        crc = (crc << 8) ^ CRC16_TABLE[idx];
    }
    crc
}

/// Encodes a `ZerowireFrame` safely into `dst`, returning total encoded bytes.
pub fn encode_frame(frame: &ZerowireFrame, dst: &mut [u8]) -> Result<usize, FwStatus> {
    let payload_len = frame.length as usize;
    if payload_len > ZEROWIRE_MAX_PAYLOAD {
        return Err(FwStatus::ErrBufferOverflow);
    }

    let total_size = ZEROWIRE_HEADER_SIZE + payload_len + ZEROWIRE_CRC_SIZE;
    if dst.len() < total_size {
        return Err(FwStatus::ErrBufferOverflow);
    }

    dst[0] = ZEROWIRE_SOF0;
    dst[1] = ZEROWIRE_SOF1;
    dst[2] = frame.seq;
    dst[3] = frame.msg_id;
    dst[4] = (frame.length & 0xFF) as u8;
    dst[5] = ((frame.length >> 8) & 0xFF) as u8;

    if payload_len > 0 {
        dst[6..6 + payload_len].copy_from_slice(&frame.payload[..payload_len]);
    }

    let crc = crc16_ccitt(&dst[..ZEROWIRE_HEADER_SIZE + payload_len]);
    dst[total_size - 2] = (crc & 0xFF) as u8;
    dst[total_size - 1] = ((crc >> 8) & 0xFF) as u8;

    Ok(total_size)
}

/// Decodes a `ZerowireFrame` from `src` with SOF, length, and CRC16-CCITT verification.
pub fn decode_frame(src: &[u8]) -> Result<ZerowireFrame, FwStatus> {
    if src.len() < ZEROWIRE_HEADER_SIZE + ZEROWIRE_CRC_SIZE {
        return Err(FwStatus::ErrNotFound);
    }

    if src[0] != ZEROWIRE_SOF0 || src[1] != ZEROWIRE_SOF1 {
        return Err(FwStatus::ErrCorrupted);
    }

    let payload_len = (src[4] as usize) | ((src[5] as usize) << 8);
    if payload_len > ZEROWIRE_MAX_PAYLOAD {
        return Err(FwStatus::ErrBufferOverflow);
    }

    let total_expected = ZEROWIRE_HEADER_SIZE + payload_len + ZEROWIRE_CRC_SIZE;
    if src.len() < total_expected {
        return Err(FwStatus::ErrNotFound);
    }

    let expected_crc = crc16_ccitt(&src[..ZEROWIRE_HEADER_SIZE + payload_len]);
    let actual_crc = (src[total_expected - 2] as u16) | ((src[total_expected - 1] as u16) << 8);

    if expected_crc != actual_crc {
        return Err(FwStatus::ErrCorrupted);
    }

    let mut frame = ZerowireFrame::empty();
    frame.seq = src[2];
    frame.msg_id = src[3];
    frame.length = payload_len as u16;

    if payload_len > 0 {
        frame.payload[..payload_len].copy_from_slice(&src[6..6 + payload_len]);
    }

    Ok(frame)
}

/* ========================================================================== */
/* C-ABI Exported Boundary (opt-in via `c-abi` feature)                       */
/* ========================================================================== */

/// Encodes a `ZerowireFrame` across the C ABI boundary.
///
/// # Safety
/// `frame`, `dst_ptr` (writable for `dst_len` bytes), and `out_written` must be valid,
/// non-null pointers.
#[cfg(feature = "c-abi")]
#[no_mangle]
pub unsafe extern "C" fn rust_zerowire_encode(
    frame: *const ZerowireFrame,
    dst_ptr: *mut u8,
    dst_len: usize,
    out_written: *mut usize,
) -> FwStatus {
    if frame.is_null() || dst_ptr.is_null() || out_written.is_null() {
        return FwStatus::ErrInvalidArgument;
    }

    let slice = core::slice::from_raw_parts_mut(dst_ptr, dst_len);
    match encode_frame(&*frame, slice) {
        Ok(bytes) => {
            *out_written = bytes;
            FwStatus::Ok
        }
        Err(err) => err,
    }
}

/// Decodes a `ZerowireFrame` across the C ABI boundary.
///
/// # Safety
/// `src_ptr` (readable for `src_len` bytes) and `out_frame` must be valid, non-null pointers.
#[cfg(feature = "c-abi")]
#[no_mangle]
pub unsafe extern "C" fn rust_zerowire_decode(
    src_ptr: *const u8,
    src_len: usize,
    out_frame: *mut ZerowireFrame,
) -> FwStatus {
    if src_ptr.is_null() || out_frame.is_null() {
        return FwStatus::ErrInvalidArgument;
    }

    let slice = core::slice::from_raw_parts(src_ptr, src_len);
    match decode_frame(slice) {
        Ok(frame) => {
            *out_frame = frame;
            FwStatus::Ok
        }
        Err(err) => err,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_empty_payload_roundtrip() {
        let frame = ZerowireFrame {
            seq: 7,
            msg_id: 0x10,
            length: 0,
            payload: [0u8; ZEROWIRE_MAX_PAYLOAD],
        };
        let mut wire = [0u8; 32];
        let written = encode_frame(&frame, &mut wire).unwrap();
        assert_eq!(written, ZEROWIRE_HEADER_SIZE + ZEROWIRE_CRC_SIZE);

        let decoded = decode_frame(&wire[..written]).unwrap();
        assert_eq!(decoded.seq, 7);
        assert_eq!(decoded.msg_id, 0x10);
        assert_eq!(decoded.length, 0);
    }

    #[test]
    fn test_payload_roundtrip() {
        let mut frame = ZerowireFrame::empty();
        frame.seq = 42;
        frame.msg_id = 0x22;
        frame.length = 5;
        frame.payload[..5].copy_from_slice(b"HELLO");

        let mut wire = [0u8; 64];
        let written = encode_frame(&frame, &mut wire).unwrap();
        assert_eq!(written, 13);

        let decoded = decode_frame(&wire[..written]).unwrap();
        assert_eq!(decoded.seq, 42);
        assert_eq!(decoded.msg_id, 0x22);
        assert_eq!(decoded.length, 5);
        assert_eq!(&decoded.payload[..5], b"HELLO");
    }

    #[test]
    fn test_corrupted_crc_and_invalid_sof() {
        let mut frame = ZerowireFrame::empty();
        frame.length = 3;
        frame.payload[..3].copy_from_slice(&[1, 2, 3]);

        let mut wire = [0u8; 32];
        let written = encode_frame(&frame, &mut wire).unwrap();

        let mut bad_crc = wire;
        bad_crc[written - 1] ^= 0xFF;
        assert_eq!(decode_frame(&bad_crc[..written]), Err(FwStatus::ErrCorrupted));

        let mut bad_sof = wire;
        bad_sof[0] = 0x00;
        assert_eq!(decode_frame(&bad_sof[..written]), Err(FwStatus::ErrCorrupted));
    }

    #[test]
    fn test_truncated_and_oversized_frames() {
        assert_eq!(decode_frame(&[0xAA, 0x55, 1, 2]), Err(FwStatus::ErrNotFound));

        let mut frame = ZerowireFrame::empty();
        frame.length = (ZEROWIRE_MAX_PAYLOAD + 1) as u16;
        let mut wire = [0u8; 512];
        assert_eq!(encode_frame(&frame, &mut wire), Err(FwStatus::ErrBufferOverflow));

        // Frame declares 10 payload bytes, but slice only contains header + CRC length.
        let truncated = [ZEROWIRE_SOF0, ZEROWIRE_SOF1, 1, 2, 10, 0, 0, 0];
        assert_eq!(decode_frame(&truncated), Err(FwStatus::ErrNotFound));
    }

    #[cfg(feature = "c-abi")]
    #[test]
    fn test_c_abi_roundtrip() {
        let mut frame = ZerowireFrame::empty();
        frame.seq = 9;
        frame.msg_id = 3;
        frame.length = 4;
        frame.payload[..4].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF]);

        let mut wire = [0u8; 64];
        let mut written = 0usize;
        // SAFETY: Valid pointers and buffer capacity.
        let status = unsafe { rust_zerowire_encode(&frame, wire.as_mut_ptr(), wire.len(), &mut written) };
        assert_eq!(status, FwStatus::Ok);
        assert_eq!(written, 12);

        let mut out = ZerowireFrame::empty();
        // SAFETY: Valid encoded slice and destination frame.
        let decode_status = unsafe { rust_zerowire_decode(wire.as_ptr(), written, &mut out) };
        assert_eq!(decode_status, FwStatus::Ok);
        assert_eq!(out, frame);
    }
}
