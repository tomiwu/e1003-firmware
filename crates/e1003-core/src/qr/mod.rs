use alloc::string::String;
use alloc::vec::Vec;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use qrcodegen_no_heap::{QrCode, QrCodeEcc, Version};

use crate::framebuffer::FrameBuffer;
use crate::layout::Rect;
use crate::status::{fnv1a, fnv1a_from};

#[cfg(test)]
pub(crate) mod tests;

pub const ENCODE_VERSION_MAX: Version = Version::new(20);

pub const QUIET: u16 = 4;
const SIZE_MIN: u8 = 21;
const SIZE_MAX: u8 = 177;

/// Why a matrix is not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QrError {
    Size(u32),
    RowCount,
    RowLength(usize),
    Base64(usize),
}

impl core::fmt::Display for QrError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Size(n) => write!(f, "QR size {n} is not valid"),
            Self::RowCount => f.write_str("QR row count is not the size"),
            Self::RowLength(i) => write!(f, "QR row {i} has a wrong length"),
            Self::Base64(i) => write!(f, "QR row {i} is not base64"),
        }
    }
}

impl core::error::Error for QrError {}

/// Why [`QrMatrix::from_hex_bits`] failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitsError {
    Size(u32),
    Hex,
    Length(usize),
}

impl core::fmt::Display for BitsError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Size(n) => write!(f, "QR size {n} is not valid"),
            Self::Hex => f.write_str("QR bits are not hex"),
            Self::Length(n) => write!(f, "QR bits have {n} bytes, which is wrong"),
        }
    }
}

impl core::error::Error for BitsError {}

/// Why [`encode_payload`] failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeError {
    TooLong,
}

impl core::fmt::Display for EncodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TooLong => f.write_str("QR payload too long"),
        }
    }
}

impl core::error::Error for EncodeError {}

/// A square bit matrix. A set bit is a dark module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrMatrix {
    size: u8,
    bits: Vec<u8>,
}

impl QrMatrix {
    /// Builds a matrix from the contract fields.
    ///
    /// # Errors
    /// [`QrError`] when the size, the row count, a row length or the base64 is wrong.
    pub fn parse(size: u32, rows: &[String]) -> Result<Self, QrError> {
        let n = valid_size(size)?;
        if rows.len() != usize::from(n) {
            return Err(QrError::RowCount);
        }
        let stride = stride(n);
        let mut bits = Vec::with_capacity(stride * rows.len());
        for (i, row) in rows.iter().enumerate() {
            let bytes = decode_base64(row).ok_or(QrError::Base64(i))?;
            if bytes.len() != stride {
                return Err(QrError::RowLength(i));
            }
            bits.extend_from_slice(&bytes);
        }
        Ok(Self { size: n, bits })
    }

    /// Builds a matrix from the server fields `qr.size` and `qr.bits`: `size * size` modules,
    /// row by row with no row padding, first module in the top bit of a byte, as hex.
    ///
    /// # Errors
    /// [`BitsError`] when the size is wrong, the text is not hex or the byte count is wrong.
    pub fn from_hex_bits(size: u32, bits: &str) -> Result<Self, BitsError> {
        let n = valid_size(size).map_err(|_| BitsError::Size(size))?;
        let packed = decode_hex(bits).ok_or(BitsError::Hex)?;
        let count = usize::from(n) * usize::from(n);
        if packed.len() != count.div_ceil(8) {
            return Err(BitsError::Length(packed.len()));
        }
        Ok(Self {
            size: n,
            bits: repack_rows(&packed, n),
        })
    }

    /// Modules on one side.
    #[must_use]
    pub fn size(&self) -> u8 {
        self.size
    }

    /// A hash of the size and the modules. Two equal hashes mean the same code.
    #[must_use]
    pub fn fingerprint(&self) -> u64 {
        fnv1a_from(fnv1a(&[self.size]), &self.bits)
    }

    /// True when the module is dark. False outside the matrix.
    #[must_use]
    pub fn module(&self, x: u8, y: u8) -> bool {
        if x >= self.size || y >= self.size {
            return false;
        }
        let at = usize::from(y) * stride(self.size) + usize::from(x / 8);
        self.bits
            .get(at)
            .is_some_and(|b| b & (0x80 >> (x % 8)) != 0)
    }
}

/// Row-padded storage from packed bits with no row padding.
fn repack_rows(packed: &[u8], n: u8) -> Vec<u8> {
    let (side, row_bytes) = (usize::from(n), stride(n));
    let mut rows = alloc::vec![0u8; row_bytes * side];
    for i in (0..side * side).filter(|&i| bit_is_set(packed, i)) {
        let (y, x) = (i / side, i % side);
        if let Some(cell) = rows.get_mut(y * row_bytes + x / 8) {
            *cell |= 0x80 >> (x % 8);
        }
    }
    rows
}

fn valid_size(size: u32) -> Result<u8, QrError> {
    u8::try_from(size)
        .ok()
        .filter(|n| (SIZE_MIN..=SIZE_MAX).contains(n) && (n - SIZE_MIN).is_multiple_of(4))
        .ok_or(QrError::Size(size))
}

fn bit_is_set(packed: &[u8], index: usize) -> bool {
    packed
        .get(index / 8)
        .is_some_and(|b| b & (0x80 >> (index % 8)) != 0)
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    bytes
        .chunks(2)
        .map(|pair| match *pair {
            [hi, lo] => Some(hex_digit(hi)? << 4 | hex_digit(lo)?),
            _ => None,
        })
        .collect()
}

fn hex_digit(c: u8) -> Option<u8> {
    char::from(c)
        .to_digit(16)
        .and_then(|d| u8::try_from(d).ok())
}

fn stride(size: u8) -> usize {
    usize::from(size).div_ceil(8)
}

/// Encodes `payload` on the device. ECC L, `boostecl` false, versions 1..=20, automatic mask.
///
/// # Errors
/// [`EncodeError::TooLong`] when the text does not fit at those limits.
pub fn encode_payload(payload: &str) -> Result<QrMatrix, EncodeError> {
    let cap = ENCODE_VERSION_MAX.buffer_len();
    let mut temp = [0u8; 1536];
    let mut out = [0u8; 1536];
    let (temp, out) = (
        temp.get_mut(..cap).ok_or(EncodeError::TooLong)?,
        out.get_mut(..cap).ok_or(EncodeError::TooLong)?,
    );
    // ECC L (ZBP Standard 2D); do not raise the level (`boostecl` false).
    let code = QrCode::encode_text(
        payload,
        temp,
        out,
        QrCodeEcc::Low,
        Version::MIN,
        ENCODE_VERSION_MAX,
        None,
        false,
    )
    .map_err(|_| EncodeError::TooLong)?;
    Ok(matrix_from_code(&code))
}

fn matrix_from_code(code: &QrCode) -> QrMatrix {
    let n = code.size();
    let size = u8::try_from(n).unwrap_or(SIZE_MIN);
    let stride = stride(size);
    let mut bits = Vec::with_capacity(stride * usize::from(size));
    for y in 0..size {
        let mut row = alloc::vec![0u8; stride];
        for x in 0..size {
            let (xi, yi) = (i32::from(x), i32::from(y));
            if code.get_module(xi, yi)
                && let Some(cell) = row.get_mut(usize::from(x / 8))
            {
                *cell |= 0x80 >> (x % 8);
            }
        }
        bits.extend_from_slice(&row);
    }
    QrMatrix { size, bits }
}

/// Matrix for drawing: encode `qr_payload`, or use a legacy `qr` matrix when the payload is absent.
#[must_use]
pub fn matrix_for_payment(payload: Option<&str>, legacy: Option<&QrMatrix>) -> Option<QrMatrix> {
    payload_from_payment(payload)
        .and_then(|text| encode_payload(text).ok())
        .or_else(|| legacy.cloned())
}

/// Like [`matrix_for_payment`], but logs when the encoded payload does not fit.
#[must_use]
pub fn matrix_for_payment_draw(
    payload: Option<&str>,
    legacy: Option<&QrMatrix>,
) -> Option<QrMatrix> {
    match payload_from_payment(payload) {
        Some(text) => match encode_payload(text) {
            Ok(m) => Some(m),
            Err(EncodeError::TooLong) => {
                log::info!("qr: too long");
                None
            }
        },
        None => legacy.cloned(),
    }
}

fn payload_from_payment(payload: Option<&str>) -> Option<&str> {
    payload.filter(|s| !s.is_empty())
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let last = bytes.len().saturating_sub(4);
    for (start, quad) in (0..).step_by(4).zip(bytes.chunks(4)) {
        let pad = quad.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 || (pad > 0 && start != last) {
            return None;
        }
        let mut n = 0u32;
        for &c in quad.iter().take(4 - pad) {
            n = (n << 6) | u32::from(sextet(c)?);
        }
        n <<= 6 * pad;
        out.extend_from_slice(n.to_be_bytes().get(1..4 - pad)?);
    }
    Some(out)
}

fn sextet(c: u8) -> Option<u8> {
    match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub const FILL_MIN_PERCENT: u32 = 95;

/// Modules on one side with the quiet zone.
#[must_use]
pub fn modules_with_quiet(size: u8) -> u16 {
    u16::from(size) + 2 * QUIET
}

/// Module size in px: the largest whole number that keeps the code inside `box_px` and, when
/// possible, fills at least [`FILL_MIN_PERCENT`] of the box. At least 1. A one-step bump may
/// clip less than one quiet module so short codes still meet the fill target.
#[must_use]
pub fn module_px(size: u8, box_px: u16) -> u16 {
    let modules = modules_with_quiet(size);
    let fit = (box_px / modules).max(1);
    if fills_enough(fit, modules, box_px) {
        return fit;
    }
    let up = fit.saturating_add(1);
    if quiet_clip_allows_bump(size, up, modules, box_px) {
        return up;
    }
    fit
}

/// Side in px of the code with its quiet zone, capped to the box.
#[must_use]
pub fn drawn_side(size: u8, box_px: u16) -> u16 {
    let total = module_px(size, box_px).saturating_mul(modules_with_quiet(size));
    total.min(box_px)
}

fn fills_enough(module: u16, modules: u16, box_px: u16) -> bool {
    u32::from(module) * u32::from(modules) * 100 >= u32::from(box_px) * FILL_MIN_PERCENT
}

fn quiet_clip_allows_bump(size: u8, module: u16, modules: u16, box_px: u16) -> bool {
    let total = module.saturating_mul(modules);
    let data = u16::from(size).saturating_mul(module);
    data < box_px && total > box_px && total - box_px < module
}

/// Draws the matrix in a white square of `box_px` at (`x`, `y`). The code with its quiet
/// zone is centred in the square. Dark modules are black.
pub fn draw_qr<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    matrix: &QrMatrix,
    x: i32,
    y: i32,
    box_px: u16,
) {
    let side = i32::from(box_px);
    let _ = fb.fill_solid(&Rect::new(x, y, side, side).rectangle(), Gray4::WHITE);
    let m = i32::from(module_px(matrix.size, box_px));
    let total = i32::from(modules_with_quiet(matrix.size)) * m;
    let origin = i32::from(QUIET) * m + (side - total) / 2;
    for row in 0..matrix.size {
        for col in (0..matrix.size).filter(|&col| matrix.module(col, row)) {
            let at = Rect::new(
                x + origin + i32::from(col) * m,
                y + origin + i32::from(row) * m,
                m,
                m,
            );
            let _ = fb.fill_solid(&at.rectangle(), Gray4::BLACK);
        }
    }
}
