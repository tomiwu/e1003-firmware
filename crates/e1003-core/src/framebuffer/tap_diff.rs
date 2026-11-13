//! Tight load areas for the row diff of a tap (issue 251).
//!
//! The firmware loads each area over SPI and then starts one display for each waveform, so
//! the load areas do not change the waveform count. A load costs its bytes and a fixed setup
//! time. [`AREA_COST_PX`] is that setup time in pixels. Rows join into one area only when
//! this is cheaper than one more load, and an area splits at a wide unchanged column gap.

use alloc::vec;
use alloc::vec::Vec;

use super::{AREA_COST_PX, ROW_BYTES, Rect, X_ALIGN};

/// Most rows that the last area of a row segmentation can have. A taller band of the same
/// width becomes more areas here; [`crate::refresh_policy::merge_damage`] joins them again.
const LOOKBACK: usize = 128;
/// Width of one column cell in pixels: the x alignment of the loads.
const CELL_PX: u16 = 4;

/// The lowest total cost of the rows before an index, and the first row of the last area
/// (`None` when the row before the index did not change).
type Best = (u32, Option<usize>);

/// The areas of the changed rows `spans` (row `i` is `y0 + i`), with the lowest cost: the
/// pixels of each area plus [`AREA_COST_PX`] for each area. Top to bottom.
pub(super) fn segment_rows(spans: &[Option<(u16, u16)>], y0: u16) -> Vec<Rect> {
    let mut best: Vec<Best> = vec![(0, None); spans.len() + 1];
    for (i, span) in spans.iter().enumerate() {
        let choice = if span.is_some() {
            cheapest_last_area(spans, &best, i + 1)
        } else {
            (cost_before(&best, i), None)
        };
        if let Some(slot) = best.get_mut(i + 1) {
            *slot = choice;
        }
    }
    let mut out = Vec::new();
    let mut end = spans.len();
    while end > 0 {
        match best.get(end).and_then(|b| b.1) {
            Some(start) => {
                out.extend(band(spans, start, end, y0));
                end = start;
            }
            None => end -= 1,
        }
    }
    out.reverse();
    out
}

fn cost_before(best: &[Best], i: usize) -> u32 {
    best.get(i).map_or(u32::MAX, |b| b.0)
}

/// The cheapest last area that ends before row `end` (a changed row), with the total cost.
/// A start on an unchanged row costs more than the start one row lower, so it never wins.
fn cheapest_last_area(spans: &[Option<(u16, u16)>], best: &[Best], end: usize) -> Best {
    let (mut lo, mut hi) = (u16::MAX, 0_u16);
    let mut out: Best = (u32::MAX, None);
    for start in (end.saturating_sub(LOOKBACK)..end).rev() {
        if let Some(Some((x0, x1))) = spans.get(start) {
            lo = lo.min(*x0);
            hi = hi.max(*x1);
        }
        let rows = u32::try_from(end - start).unwrap_or(u32::MAX);
        let pixels = u32::from(hi.saturating_sub(lo)).saturating_mul(rows);
        let cost = cost_before(best, start)
            .saturating_add(AREA_COST_PX)
            .saturating_add(pixels);
        if cost < out.0 {
            out = (cost, Some(start));
        }
    }
    out
}

/// The bounding box of the changed rows `start..end`.
fn band(spans: &[Option<(u16, u16)>], start: usize, end: usize, y0: u16) -> Option<Rect> {
    let rows = spans.get(start..end)?;
    let x0 = rows.iter().flatten().map(|s| s.0).min()?;
    let x1 = rows.iter().flatten().map(|s| s.1).max()?;
    let row = |i: usize| y0.saturating_add(u16::try_from(i).unwrap_or(u16::MAX));
    Some(Rect {
        x0,
        x1,
        y0: row(start),
        y1: row(end),
    })
}

/// Splits `seg` at the unchanged column gaps that cost more than one more load. Each part
/// has the rows of its own changes. Left to right.
pub(super) fn split_columns(front: &[u8], back: &[u8], seg: Rect) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    for run in column_runs(front, back, seg) {
        match out.last_mut() {
            Some(last) if last.join_cost(run) <= AREA_COST_PX => *last = last.union(run),
            _ => out.push(run),
        }
    }
    out
}

/// The runs of adjacent changed 4-pixel columns of `seg`, each with its changed rows.
fn column_runs(front: &[u8], back: &[u8], seg: Rect) -> Vec<Rect> {
    let mut cols: Vec<Option<(u16, u16)>> = vec![None; usize::from(seg.x1 - seg.x0) / X_ALIGN];
    let bytes = usize::from(seg.x0) / 2..usize::from(seg.x1) / 2;
    for y in seg.y0..seg.y1 {
        let row = usize::from(y) * ROW_BYTES;
        let range = row + bytes.start..row + bytes.end;
        let (Some(f), Some(b)) = (front.get(range.clone()), back.get(range)) else {
            continue;
        };
        let cells = f.as_chunks::<{ X_ALIGN / 2 }>().0.iter();
        let cells = cells.zip(b.as_chunks::<{ X_ALIGN / 2 }>().0);
        for ((f, b), col) in cells.zip(cols.iter_mut()) {
            if f != b {
                *col = Some((col.map_or(y, |c| c.0), y + 1));
            }
        }
    }
    runs(&cols, seg.x0)
}

/// Joins adjacent changed columns (`cols`, the first at pixel `x0`) into rectangles.
fn runs(cols: &[Option<(u16, u16)>], x0: u16) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    let mut joined = false;
    let mut x = x0;
    for col in cols {
        if let Some((y0, y1)) = *col {
            let cell = Rect {
                x0: x,
                x1: x + CELL_PX,
                y0,
                y1,
            };
            match out.last_mut() {
                Some(last) if joined => *last = last.union(cell),
                _ => out.push(cell),
            }
        }
        joined = col.is_some();
        x += CELL_PX;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_cell_is_the_load_alignment() {
        assert_eq!(usize::from(CELL_PX), X_ALIGN);
    }

    #[test]
    fn rows_without_a_change_give_no_area() {
        assert_eq!(segment_rows(&[None, None], 10).len(), 0);
        assert!(band(&[None], 0, 1, 0).is_none());
    }
}
