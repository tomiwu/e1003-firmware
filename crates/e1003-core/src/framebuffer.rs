//! The Gray4 frame buffer, the front and back frame pair, and the damage areas.
//!
//! A frame has [`WIDTH`] x [`HEIGHT`] pixels at 4 bits per pixel. One row is [`ROW_BYTES`]
//! bytes. The left pixel of a byte is in the high nibble. This is the source format of the
//! IT8951 4bpp area load.
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use core::convert::Infallible;

use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::{OriginDimensions, Point, Size};
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};
use embedded_graphics_core::primitives::Rectangle;

/// Frame width in pixels.
pub const WIDTH: u16 = 1872;
/// Frame height in pixels.
pub const HEIGHT: u16 = 1404;
/// Bytes in one frame row (two pixels in each byte).
pub const ROW_BYTES: usize = WIDTH as usize / 2;
/// Bytes in one frame.
pub const FRAME_BYTES: usize = ROW_BYTES * HEIGHT as usize;
/// Most damage areas before [`damage`] gives one bounding box.
pub const MAX_AREAS: usize = 8;
/// Pixel alignment of the x edges of a damage area.
const X_ALIGN: usize = 4;

/// A rectangle in frame pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    /// Left edge.
    pub x: u16,
    /// Top edge.
    pub y: u16,
    /// Width.
    pub w: u16,
    /// Height.
    pub h: u16,
}

impl Area {
    /// The whole frame.
    pub const FULL: Self = Self {
        x: 0,
        y: 0,
        w: WIDTH,
        h: HEIGHT,
    };

    /// Tells if the pixel at `x`, `y` is in the area.
    #[must_use]
    pub fn contains(self, x: u16, y: u16) -> bool {
        let in_x = x >= self.x && usize::from(x) < self.right();
        in_x && y >= self.y && usize::from(y) < self.bottom()
    }

    /// The first column after the area.
    fn right(self) -> usize {
        usize::from(self.x) + usize::from(self.w)
    }

    /// The first row after the area.
    fn bottom(self) -> usize {
        usize::from(self.y) + usize::from(self.h)
    }
}

/// Reasons why a buffer cannot be a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// The buffer length is not [`FRAME_BYTES`].
    WrongLength {
        /// The length of the buffer.
        actual: usize,
    },
}

impl core::fmt::Display for FrameError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let Self::WrongLength { actual } = self;
        write!(f, "frame buffer has {actual} bytes, expected {FRAME_BYTES}")
    }
}

impl core::error::Error for FrameError {}

/// A 4bpp Gray4 frame on a byte buffer that the caller owns.
///
/// The buffer is `&mut [u8]` or `Box<[u8]>`, so the firmware can put it in PSRAM.
/// Pixels outside the frame are clipped.
#[derive(Debug)]
pub struct FrameBuffer<B> {
    buf: B,
}

impl FrameBuffer<Box<[u8]>> {
    /// Makes a white frame on the heap.
    #[must_use]
    pub fn new_boxed() -> Self {
        Self {
            buf: vec![0xFF; FRAME_BYTES].into_boxed_slice(),
        }
    }
}

impl<B: AsRef<[u8]> + AsMut<[u8]>> FrameBuffer<B> {
    /// Uses `buf` as the frame. The content of `buf` stays.
    ///
    /// # Errors
    /// [`FrameError::WrongLength`] when `buf` does not have [`FRAME_BYTES`] bytes.
    pub fn new(buf: B) -> Result<Self, FrameError> {
        let actual = buf.as_ref().len();
        if actual == FRAME_BYTES {
            Ok(Self { buf })
        } else {
            Err(FrameError::WrongLength { actual })
        }
    }

    /// The packed frame bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        self.buf.as_ref()
    }

    /// Copies every pixel from `other` into this frame (partial redraw, issue 214).
    pub fn copy_from<A: AsRef<[u8]>>(&mut self, other: &FrameBuffer<A>) {
        self.buf.as_mut().copy_from_slice(other.buf.as_ref());
    }

    /// The grey level of a pixel, or `None` outside the frame.
    #[must_use]
    pub fn pixel(&self, x: u16, y: u16) -> Option<Gray4> {
        let (x, y) = in_frame(i32::from(x), i32::from(y))?;
        let byte = self.bytes().get(byte_index(x, y))?;
        Some(Gray4::new(get_nibble(*byte, x)))
    }

    /// Mixes `luma` into one pixel with a 4-bit `coverage` (0 = no change, 15 = `luma`).
    /// A pixel outside the frame is ignored.
    pub fn blend(&mut self, point: Point, luma: u8, coverage: u8) {
        if coverage == 0 {
            return;
        }
        let Some(bg) = in_frame(point.x, point.y).and_then(|(x, y)| self.pixel(x, y)) else {
            return;
        };
        self.set(point, mix(bg.luma(), luma, coverage));
    }

    /// Sets one pixel. A pixel outside the frame is ignored.
    fn set(&mut self, point: Point, luma: u8) {
        if let Some((x, y)) = in_frame(point.x, point.y)
            && let Some(byte) = self.buf.as_mut().get_mut(byte_index(x, y))
        {
            *byte = put_nibble(*byte, x, luma);
        }
    }
}

impl<B> OriginDimensions for FrameBuffer<B> {
    fn size(&self) -> Size {
        Size::new(u32::from(WIDTH), u32::from(HEIGHT))
    }
}

impl<B: AsRef<[u8]> + AsMut<[u8]>> DrawTarget for FrameBuffer<B> {
    type Color = Gray4;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(point, color) in pixels {
            self.set(point, color.luma());
        }
        Ok(())
    }

    /// Fills whole bytes of each row (issue 236). The result is equal to the per-pixel fill.
    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        let (xs, ys) = (
            clip_span(area.top_left.x, area.size.width, WIDTH),
            clip_span(area.top_left.y, area.size.height, HEIGHT),
        );
        let (rows, _) = self.buf.as_mut().as_chunks_mut::<ROW_BYTES>();
        for row in rows.iter_mut().take(ys.end).skip(ys.start) {
            fill_row(row, xs.clone(), color.luma());
        }
        Ok(())
    }

    fn clear(&mut self, color: Self::Color) -> Result<(), Self::Error> {
        let luma = color.luma() & 0x0F;
        self.buf.as_mut().fill((luma << 4) | luma);
        Ok(())
    }
}

/// The part of `start..start + len` that is inside `0..limit`. It can be empty.
fn clip_span(start: i32, len: u32, limit: u16) -> core::ops::Range<usize> {
    let end = i64::from(start) + i64::from(len);
    let clamp = |v: i64| usize::try_from(v.clamp(0, i64::from(limit))).unwrap_or(0);
    clamp(i64::from(start))..clamp(end)
}

/// Sets the pixels `xs` of one row to `luma`: a half byte at an odd edge, whole bytes between.
fn fill_row(row: &mut [u8], xs: core::ops::Range<usize>, luma: u8) {
    if xs.is_empty() {
        return;
    }
    let luma = luma & 0x0F;
    let (first, last) = (xs.start.div_ceil(2), xs.end / 2);
    if let Some(bytes) = row.get_mut(first..last) {
        bytes.fill((luma << 4) | luma);
    }
    if let Some(byte) = row.get_mut(xs.start / 2).filter(|_| xs.start % 2 == 1) {
        *byte = (*byte & 0xF0) | luma;
    }
    if let Some(byte) = row.get_mut(last).filter(|_| xs.end % 2 == 1) {
        *byte = (*byte & 0x0F) | (luma << 4);
    }
}

/// The frame pixel for a point, or `None` outside the frame.
fn in_frame(x: i32, y: i32) -> Option<(u16, u16)> {
    let x = u16::try_from(x).ok().filter(|x| *x < WIDTH)?;
    let y = u16::try_from(y).ok().filter(|y| *y < HEIGHT)?;
    Some((x, y))
}

/// `bg` and `fg` (4-bit levels) mixed by a 4-bit coverage, rounded to the nearest level.
fn mix(bg: u8, fg: u8, coverage: u8) -> u8 {
    let c = u16::from(coverage.min(15));
    let level = (u16::from(bg & 0x0F) * (15 - c) + u16::from(fg & 0x0F) * c + 7) / 15;
    u8::try_from(level).unwrap_or(15)
}

fn byte_index(x: u16, y: u16) -> usize {
    usize::from(y) * ROW_BYTES + usize::from(x / 2)
}

fn get_nibble(byte: u8, x: u16) -> u8 {
    if x.is_multiple_of(2) {
        byte >> 4
    } else {
        byte & 0x0F
    }
}

fn put_nibble(byte: u8, x: u16, luma: u8) -> u8 {
    let luma = luma & 0x0F;
    if x.is_multiple_of(2) {
        (byte & 0x0F) | (luma << 4)
    } else {
        (byte & 0xF0) | luma
    }
}

/// The shown frame (`front`) and the frame that the next render draws into (`back`).
#[derive(Debug)]
pub struct Frames<B> {
    /// The frame that the panel shows.
    pub front: FrameBuffer<B>,
    /// The frame for the next render.
    pub back: FrameBuffer<B>,
}

impl<B: AsRef<[u8]> + AsMut<[u8]>> Frames<B> {
    /// The areas where `back` is different from `front`. See [`damage`].
    #[must_use]
    pub fn damage(&self) -> Vec<Area> {
        damage(&self.front, &self.back)
    }

    /// Copies `back` to `front` in the given areas. Rows outside the frame are ignored.
    pub fn commit(&mut self, areas: &[Area]) {
        for area in areas {
            copy_area(self.front.buf.as_mut(), self.back.buf.as_ref(), *area);
        }
    }
}

fn copy_area(front: &mut [u8], back: &[u8], area: Area) {
    let start_x = usize::from(area.x) / 2;
    let end_x = area.right().div_ceil(2).min(ROW_BYTES).max(start_x);
    for row in usize::from(area.y)..area.bottom().min(usize::from(HEIGHT)) {
        let range = row * ROW_BYTES + start_x..row * ROW_BYTES + end_x;
        if let (Some(dst), Some(src)) = (front.get_mut(range.clone()), back.get(range)) {
            dst.copy_from_slice(src);
        }
    }
}

/// The areas where `back` is different from `front`, with the default limit [`MAX_AREAS`].
#[must_use]
pub fn damage<A, B>(front: &FrameBuffer<A>, back: &FrameBuffer<B>) -> Vec<Area>
where
    A: AsRef<[u8]> + AsMut<[u8]>,
    B: AsRef<[u8]> + AsMut<[u8]>,
{
    damage_with_limit(front, back, MAX_AREAS)
}

/// The areas where `back` is different from `front`.
///
/// The changed bytes of each row give one span. The x edges are aligned down and up to 4
/// pixels. Spans of adjacent rows that overlap merge into one rectangle. When there are
/// more than `max` rectangles, the result is their one bounding box.
#[must_use]
pub fn damage_with_limit<A, B>(
    front: &FrameBuffer<A>,
    back: &FrameBuffer<B>,
    max: usize,
) -> Vec<Area>
where
    A: AsRef<[u8]> + AsMut<[u8]>,
    B: AsRef<[u8]> + AsMut<[u8]>,
{
    let (front_rows, _) = front.bytes().as_chunks::<ROW_BYTES>();
    let (back_rows, _) = back.bytes().as_chunks::<ROW_BYTES>();
    let mut rects: Vec<Rect> = Vec::new();
    for (y, (f, b)) in (0..HEIGHT).zip(front_rows.iter().zip(back_rows)) {
        if let Some(span) = row_span(f, b) {
            add_row(&mut rects, y, span);
        }
    }
    limit(rects, max).into_iter().map(Rect::area).collect()
}

/// The areas where `back` is different from `front`, inside `region` only (issue 231).
///
/// The function compares the rows of `region` byte by byte, so rows that did not change
/// are not sent. The x edges of `region` and of the result are aligned to 4 pixels. Spans
/// merge as in [`damage_with_limit`]. When there are more than [`MAX_AREAS`] rectangles,
/// the two neighbours whose union adds the fewest pixels join, until [`MAX_AREAS`] are left
/// (issue 246). One bounding box sent 710 KB for a tap on the device, and the display of a
/// tap is one rectangle for each waveform anyway.
#[must_use]
pub fn damage_in<A, B>(front: &FrameBuffer<A>, back: &FrameBuffer<B>, region: Area) -> Vec<Area>
where
    A: AsRef<[u8]> + AsMut<[u8]>,
    B: AsRef<[u8]> + AsMut<[u8]>,
{
    let x0 = usize::from(region.x) / X_ALIGN * X_ALIGN;
    let x1 = region
        .right()
        .next_multiple_of(X_ALIGN)
        .min(usize::from(WIDTH));
    let bytes = x0 / 2..x1.max(x0) / 2;
    let (front_rows, _) = front.bytes().as_chunks::<ROW_BYTES>();
    let (back_rows, _) = back.bytes().as_chunks::<ROW_BYTES>();
    let mut rects: Vec<Rect> = Vec::new();
    let rows = front_rows.iter().zip(back_rows).zip(0..HEIGHT);
    for ((f, b), y) in rows.skip(usize::from(region.y)).take(usize::from(region.h)) {
        let span = f.get(bytes.clone()).zip(b.get(bytes.clone()));
        if let Some((sx0, sx1)) = span.and_then(|(f, b)| row_span(f, b)) {
            add_row(&mut rects, y, (sx0 + to_px(x0), sx1 + to_px(x0)));
        }
    }
    join_nearest(rects, MAX_AREAS)
        .into_iter()
        .map(Rect::area)
        .collect()
}

/// [`damage_in`] for each of `regions`, in order (issue 231: the row diff of a tap).
#[must_use]
pub fn damage_in_all<A, B>(
    front: &FrameBuffer<A>,
    back: &FrameBuffer<B>,
    regions: &[Area],
) -> Vec<Area>
where
    A: AsRef<[u8]> + AsMut<[u8]>,
    B: AsRef<[u8]> + AsMut<[u8]>,
{
    regions
        .iter()
        .flat_map(|r| damage_in(front, back, *r))
        .collect()
}

/// A rectangle with exclusive right and bottom edges.
#[derive(Debug, Clone, Copy)]
struct Rect {
    x0: u16,
    x1: u16,
    y0: u16,
    y1: u16,
}

impl Rect {
    fn row(y: u16, (x0, x1): (u16, u16)) -> Self {
        Self {
            x0,
            x1,
            y0: y,
            y1: y + 1,
        }
    }

    fn joins(self, y: u16, (x0, x1): (u16, u16)) -> bool {
        self.y1 == y && x0 <= self.x1 && x1 >= self.x0
    }

    fn union(self, other: Self) -> Self {
        Self {
            x0: self.x0.min(other.x0),
            x1: self.x1.max(other.x1),
            y0: self.y0.min(other.y0),
            y1: self.y1.max(other.y1),
        }
    }

    fn pixels(self) -> u32 {
        u32::from(self.x1 - self.x0) * u32::from(self.y1 - self.y0)
    }

    /// The pixels that the union with `other` adds to the two rectangles.
    fn join_cost(self, other: Self) -> u32 {
        self.union(other)
            .pixels()
            .saturating_sub(self.pixels().saturating_add(other.pixels()))
    }

    fn area(self) -> Area {
        Area {
            x: self.x0,
            y: self.y0,
            w: self.x1 - self.x0,
            h: self.y1 - self.y0,
        }
    }
}

/// The aligned pixel span of the changed bytes in one row.
fn row_span(front: &[u8], back: &[u8]) -> Option<(u16, u16)> {
    let first = front.iter().zip(back).position(|(f, b)| f != b)?;
    let last = front.iter().zip(back).rposition(|(f, b)| f != b)?;
    let x0 = first * 2 / X_ALIGN * X_ALIGN;
    let x1 = (last * 2 + 2).next_multiple_of(X_ALIGN);
    Some((to_px(x0), to_px(x1)))
}

/// A pixel column as `u16`. Row spans are never wider than [`WIDTH`].
fn to_px(x: usize) -> u16 {
    u16::try_from(x).map_or(WIDTH, |x| x.min(WIDTH))
}

fn add_row(rects: &mut Vec<Rect>, y: u16, span: (u16, u16)) {
    match rects.last_mut() {
        Some(last) if last.joins(y, span) => *last = last.union(Rect::row(y, span)),
        _ => rects.push(Rect::row(y, span)),
    }
}

/// Joins the cheapest pair of neighbours (in row order) until at most `max` rectangles are
/// left.
fn join_nearest(mut rects: Vec<Rect>, max: usize) -> Vec<Rect> {
    while rects.len() > max.max(1)
        && let Some(i) = cheapest_pair(&rects)
    {
        let next = rects.remove(i + 1);
        if let Some(r) = rects.get_mut(i) {
            *r = r.union(next);
        }
    }
    rects
}

/// The index of the first rectangle of the neighbour pair with the lowest join cost.
fn cheapest_pair(rects: &[Rect]) -> Option<usize> {
    rects
        .iter()
        .zip(rects.iter().skip(1))
        .map(|(a, b)| a.join_cost(*b))
        .enumerate()
        .min_by_key(|&(_, cost)| cost)
        .map(|(i, _)| i)
}

fn limit(rects: Vec<Rect>, max: usize) -> Vec<Rect> {
    if rects.len() <= max {
        return rects;
    }
    rects.into_iter().reduce(Rect::union).into_iter().collect()
}

#[cfg(test)]
mod tests;
