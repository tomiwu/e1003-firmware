//! Icons drawn from primitives (ADR 0006, UI spec v6.0 section 6). No icon font.
//!
//! Each icon is a list of shapes on a grid (100 x 100 for most icons). [`draw`] scales the
//! grid to the requested size and sets every pixel whose centre is inside a shape. Pixels
//! outside all shapes are not touched, so the background shows through. No anti-aliasing:
//! the pixels are the same on every machine, which keeps the snapshots stable.

mod shape;
mod weather;

pub(crate) use shape::{P, Shape};

#[cfg(test)]
mod tests;

use alloc::vec::Vec;
use core::ops::Range;

use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::{Point, Size};
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};
use embedded_graphics_core::primitives::Rectangle;

use shape::bezier;

pub use weather::WeatherKind;

/// One icon. Values with a range are clamped (`percent` to 100, `bars` to 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// Info: circle with "i" (spec 6.2, S = 64).
    Info,
    /// Close: X (spec 6.3, S = 52-56).
    Close,
    /// Back arrow (spec 6.4, S = 52).
    Back,
    /// Previous: single left chevron (spec 6.4, S = 48).
    Prev,
    /// Next: single right chevron (spec 6.4, S = 48).
    Next,
    /// Frame of a navigation button, 88 x 88 grid (spec 6.4).
    NavFrame,
    /// Page dot, 16 x 16 grid (spec 6.5).
    PageDot {
        /// Filled when this is the current page.
        current: bool,
    },
    /// Hand in a ring with hold progress (spec 6.6, S = 84). Draw on a black button with
    /// [`Style::INVERTED`].
    HoldRing {
        /// Progress 0-100 %.
        percent: u8,
    },
    /// Full ring with a check mark: the "saved" state of the hold ring (spec 6.6).
    Saved,
    /// Skip: double chevron and bar (spec 6.7, S = 60).
    Skip,
    /// Clock: payment `pending` (spec 6.8, S = 64 or 48).
    Pending,
    /// Triangle with "!": payment `overdue`, also the warning icon (spec 6.9, S = 64).
    Overdue,
    /// Check in a circle: payment `paid` (spec 6.10, S = 64).
    Paid,
    /// Payment card, 64 x 44 grid (spec 6.11).
    Card,
    /// Birthday cake, 40 x 40 grid (spec 6.12, S = 44 or 38).
    Cake,
    /// Battery with level, 72 x 32 grid (body 64 x 32, stroke 4). Spec 6.13 / #170.
    Battery {
        /// Level 0-100 %.
        percent: u8,
        /// When true, outline plus centred "!" (no fill bar). When false, fill by `percent`.
        low: bool,
    },
    /// Wi-Fi fan with 0-4 active parts (status icon). Not drawn in spec v6.0.
    Wifi {
        /// Number of active parts: dot and 3 arcs.
        bars: u8,
    },
    /// Wi-Fi fan with a slash: no network (status icon). Not drawn in spec v6.0.
    Offline,
    /// Clock with "!": data is stale (status icon). Not drawn in spec v6.0.
    Stale,
    /// Activity dot, 14 x 14 grid (spec 6.15).
    ActivityDot,
    /// Weather picture (spec 6.14, S = 64 in the top bar).
    Weather {
        /// Which picture.
        kind: WeatherKind,
    },
    /// Typographic quote marks (status bar quote chip, #191).
    QuoteMarks,
    /// Temperature curve over a base line (status bar meteogram chip, #194).
    MeteogramCurve,
}

/// Colours of an icon. The spec uses three: ink (0), muted (85) and paper (255).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    /// Main lines and fills.
    pub ink: Gray4,
    /// Secondary lines (paid icon, hold ring track, inactive Wi-Fi parts).
    pub muted: Gray4,
    /// Fills in the paper colour (inside of frames, "!" in the triangle).
    pub paper: Gray4,
}

impl Style {
    /// Black on white: ink 0, muted 85, paper 255.
    pub const NORMAL: Style = Style {
        ink: Gray4::BLACK,
        muted: Gray4::new(5),
        paper: Gray4::WHITE,
    };
    /// White on black: ink 255, muted 85, paper 0. For the hold ring and active buttons.
    pub const INVERTED: Style = Style {
        ink: Gray4::WHITE,
        muted: Gray4::new(5),
        paper: Gray4::BLACK,
    };
}

impl Default for Style {
    fn default() -> Self {
        Style::NORMAL
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ink {
    Main,
    Muted,
    Paper,
}

pub(crate) type Prim = (Shape, Ink);

/// Grid width and height of the icon, in grid units.
const fn grid(icon: Icon) -> (u16, u16) {
    match icon {
        Icon::NavFrame => (88, 88),
        Icon::PageDot { .. } => (16, 16),
        Icon::Card => (64, 44),
        Icon::Cake => (40, 40),
        Icon::Battery { .. } => (72, 32),
        Icon::ActivityDot => (14, 14),
        Icon::Weather { kind } => (weather::grid(kind), weather::grid(kind)),
        _ => (100, 100),
    }
}

/// Pixel size of the icon for the width `size`. Height keeps the grid aspect (card: 44/64).
#[must_use]
pub fn icon_size(icon: Icon, size: u16) -> Size {
    let (gw, gh) = grid(icon);
    let h = u32::from(size) * u32::from(gh) / u32::from(gw);
    Size::new(u32::from(size), h)
}

/// Draws `icon` with its top-left corner at `origin`, `size` pixels wide.
/// Returns the box of the icon.
///
/// # Errors
/// The error of the draw target.
pub fn draw<D>(
    target: &mut D,
    icon: Icon,
    origin: Point,
    size: u16,
    style: Style,
) -> Result<Rectangle, D::Error>
where
    D: DrawTarget<Color = Gray4>,
{
    let bounds = Rectangle::new(origin, icon_size(icon, size));
    let scale = f32::from(grid(icon).0) / f32::from(size.max(1));
    paint(target, bounds, scale, &shapes(icon, size), style)?;
    Ok(bounds)
}

/// Sets each pixel of `bounds` whose centre (in grid units: pixels times `scale`) is in a
/// shape. The last shape that contains the pixel gives its colour.
pub(crate) fn paint<D>(
    target: &mut D,
    bounds: Rectangle,
    scale: f32,
    prims: &[Prim],
    style: Style,
) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Gray4>,
{
    let h = i32::try_from(bounds.size.height).unwrap_or(0);
    paint_rows(target, bounds, 0..h, scale, prims, style)
}

/// [`paint`] for the local rows `rows` of `bounds` only.
fn paint_rows<D>(
    target: &mut D,
    bounds: Rectangle,
    rows: Range<i32>,
    scale: f32,
    prims: &[Prim],
    style: Style,
) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Gray4>,
{
    let origin = bounds.top_left;
    let w = i32::try_from(bounds.size.width).unwrap_or(0);
    let pixels = rows
        .flat_map(|y| (0..w).map(move |x| Point::new(x, y)))
        .filter_map(|local| {
            Some(Pixel(
                origin + local,
                pixel_colour(local, scale, prims, style)?,
            ))
        });
    target.draw_iter(pixels)
}

/// The colour of the local pixel, or `None` when no shape contains its centre.
fn pixel_colour(local: Point, scale: f32, prims: &[Prim], style: Style) -> Option<Gray4> {
    let p = P(to_grid(local.x, scale), to_grid(local.y, scale));
    let hit = prims.iter().rev().find(|(s, _)| s.contains(p))?;
    Some(colour(hit.1, style))
}

/// Paints the local rows `rows` of `bounds` when every row has the pixels of the first row
/// (issue 236). One shape test for each column, then one fill for each run of one colour.
fn paint_equal_rows<D>(
    target: &mut D,
    bounds: Rectangle,
    rows: Range<i32>,
    prims: &[Prim],
    style: Style,
) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Gray4>,
{
    let w = i32::try_from(bounds.size.width).unwrap_or(0);
    let cells: Vec<Option<Gray4>> = (0..w)
        .map(|x| pixel_colour(Point::new(x, rows.start), 1.0, prims, style))
        .collect();
    let height = u32::try_from(rows.end - rows.start).unwrap_or(0);
    let mut x = 0;
    for run in cells.chunk_by(|a, b| a == b) {
        let len = u32::try_from(run.len()).unwrap_or(0);
        if let Some(colour) = run.first().copied().flatten() {
            let top_left = bounds.top_left + Point::new(x, rows.start);
            target.fill_solid(&Rectangle::new(top_left, Size::new(len, height)), colour)?;
        }
        x += i32::try_from(len).unwrap_or(0);
    }
    Ok(())
}

fn one_colour(colour: Gray4) -> Style {
    Style {
        ink: colour,
        muted: colour,
        paper: colour,
    }
}

/// A filled circle of diameter `d` around `centre`.
///
/// # Errors
/// The error of the draw target.
pub fn disc<D>(target: &mut D, centre: Point, d: u16, colour: Gray4) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Gray4>,
{
    let r = f32::from(d) / 2.0;
    let prims = [(Shape::Disc { c: P(r, r), r }, Ink::Main)];
    paint(target, square(centre, d), 1.0, &prims, one_colour(colour))
}

/// A circle line of outer diameter `d` and width `line` around `centre`.
///
/// # Errors
/// The error of the draw target.
pub fn ring<D>(
    target: &mut D,
    centre: Point,
    d: u16,
    line: u16,
    colour: Gray4,
) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Gray4>,
{
    let r = f32::from(d) / 2.0;
    let w = f32::from(line);
    let prims = [(
        Shape::Ring {
            c: P(r, r),
            r: r - w / 2.0,
            w,
        },
        Ink::Main,
    )];
    paint(target, square(centre, d), 1.0, &prims, one_colour(colour))
}

fn square(centre: Point, d: u16) -> Rectangle {
    let half = i32::from(d / 2);
    Rectangle::new(
        centre - Point::new(half, half),
        Size::new(u32::from(d), u32::from(d)),
    )
}

/// A button box: rounded rectangle filled with `fill`, with a frame of width `line` in
/// `frame` inside the box. `line` 0 draws no frame.
///
/// The rows between the corner bands have equal pixels: the corner circles and the top and
/// bottom frame lines do not reach them. These rows are painted as runs (issue 236).
///
/// # Errors
/// The error of the draw target.
pub fn button<D>(
    target: &mut D,
    area: Rectangle,
    radius: u16,
    line: u16,
    fill: Gray4,
    frame: Gray4,
) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Gray4>,
{
    let (prims, style) = button_prims(area, radius, line, fill, frame);
    let h = i32::try_from(area.size.height).unwrap_or(0);
    let band = i32::from(radius.max(line)).min(h / 2);
    paint_rows(target, area, 0..band, 1.0, &prims, style)?;
    paint_equal_rows(target, area, band..h - band, &prims, style)?;
    paint_rows(target, area, h - band..h, 1.0, &prims, style)
}

/// The shapes and the colours of a button box.
fn button_prims(
    area: Rectangle,
    radius: u16,
    line: u16,
    fill: Gray4,
    frame: Gray4,
) -> (Vec<Prim>, Style) {
    let (w, h) = (to_f32(area.size.width), to_f32(area.size.height));
    let rad = f32::from(radius);
    let lw = f32::from(line);
    let mut prims = alloc::vec![(
        Shape::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
            rad
        },
        Ink::Paper
    )];
    if line > 0 {
        prims.push((
            Shape::Frame {
                x: 0.0,
                y: 0.0,
                w,
                h,
                rad,
                lw,
            },
            Ink::Main,
        ));
    }
    let style = Style {
        ink: frame,
        muted: frame,
        paper: fill,
    };
    (prims, style)
}

#[allow(clippy::cast_precision_loss)] // screen sizes are < 2^16, exact in f32.
fn to_f32(v: u32) -> f32 {
    v as f32
}

/// Grid coordinate of the centre of pixel `v`.
#[allow(clippy::cast_precision_loss)] // icon pixel offsets are < 2^16, exact in f32.
fn to_grid(v: i32, scale: f32) -> f32 {
    (v as f32 + 0.5) * scale
}

fn colour(ink: Ink, style: Style) -> Gray4 {
    match ink {
        Ink::Main => style.ink,
        Ink::Muted => style.muted,
        Ink::Paper => style.paper,
    }
}

fn seg(a: (f32, f32), b: (f32, f32), w: f32) -> Shape {
    Shape::Seg {
        a: P(a.0, a.1),
        b: P(b.0, b.1),
        w,
    }
}

/// A line through the points, as segments (round joins come from the round ends).
fn poly(points: &[(f32, f32)], w: f32) -> Vec<Prim> {
    points
        .windows(2)
        .filter_map(|p| Some((seg(*p.first()?, *p.get(1)?, w), Ink::Main)))
        .collect()
}

fn ink(shapes: &[Shape]) -> Vec<Prim> {
    shapes.iter().map(|s| (*s, Ink::Main)).collect()
}

fn shapes(icon: Icon, size: u16) -> Vec<Prim> {
    match icon {
        Icon::Info => info(),
        Icon::Close => ink(&[
            seg((20.0, 20.0), (80.0, 80.0), 11.0),
            seg((80.0, 20.0), (20.0, 80.0), 11.0),
        ]),
        Icon::Back => {
            let mut v = poly(&[(48.0, 18.0), (16.0, 50.0), (48.0, 82.0)], 11.0);
            v.push((seg((18.0, 50.0), (86.0, 50.0), 11.0), Ink::Main));
            v
        }
        Icon::Prev => poly(&[(66.0, 14.0), (30.0, 50.0), (66.0, 86.0)], 11.0),
        Icon::Next => poly(&[(34.0, 14.0), (70.0, 50.0), (34.0, 86.0)], 11.0),
        Icon::NavFrame => nav_frame(),
        Icon::PageDot { current } => page_dot(current),
        Icon::HoldRing { percent } => hold_ring(percent),
        Icon::Saved => saved(),
        Icon::Skip => skip(),
        Icon::Pending => pending(size),
        Icon::Overdue => overdue(),
        Icon::Paid => paid(),
        Icon::Card => card(),
        Icon::Cake => cake(),
        Icon::Battery { percent, low } => battery(percent, low),
        Icon::Wifi { bars } => wifi(bars, false),
        Icon::Offline => wifi(0, true),
        Icon::Stale => stale(),
        Icon::Weather { kind } => weather::shapes(kind),
        Icon::QuoteMarks => quote_marks(),
        Icon::MeteogramCurve => meteogram_curve(),
        Icon::ActivityDot => ink(&[Shape::Disc {
            c: P(7.0, 7.0),
            r: 7.0,
        }]),
    }
}

const C: P = P(50.0, 50.0);

fn info() -> Vec<Prim> {
    ink(&[
        Shape::Ring {
            c: C,
            r: 44.0,
            w: 8.0,
        },
        Shape::Disc {
            c: P(50.0, 28.0),
            r: 7.0,
        },
        Shape::Rect {
            x: 43.0,
            y: 42.0,
            w: 14.0,
            h: 36.0,
            rad: 3.0,
        },
    ])
}

fn nav_frame() -> Vec<Prim> {
    vec_of(&[
        (
            Shape::Rect {
                x: 0.0,
                y: 0.0,
                w: 88.0,
                h: 88.0,
                rad: 8.0,
            },
            Ink::Paper,
        ),
        (
            Shape::Frame {
                x: 0.0,
                y: 0.0,
                w: 88.0,
                h: 88.0,
                rad: 8.0,
                lw: 4.0,
            },
            Ink::Main,
        ),
    ])
}

fn vec_of(prims: &[Prim]) -> Vec<Prim> {
    prims.to_vec()
}

fn page_dot(current: bool) -> Vec<Prim> {
    let c = P(8.0, 8.0);
    if current {
        return ink(&[Shape::Disc { c, r: 8.0 }]);
    }
    vec_of(&[
        (Shape::Disc { c, r: 8.0 }, Ink::Paper),
        (Shape::Ring { c, r: 6.0, w: 4.0 }, Ink::Main),
    ])
}

/// Hand outline from the mockup path `hand()`, scaled 0.78 around the centre.
fn hand() -> Vec<Prim> {
    const K: f32 = 0.78;
    let t = |x: f32, y: f32| P(50.0 + (x - 50.0) * K, 50.0 + (y - 50.0) * K);
    let w = 5.0 * K;
    let up = P(0.0, -1.0);
    let mut s = Vec::new();
    let line = |a: P, b: P| Shape::Seg { a, b, w };
    let top = |x: f32, y: f32, r: f32| Shape::Half {
        c: t(x, y),
        r: r * K,
        w,
        dir: up,
    };
    s.push(line(t(42.0, 72.0), t(42.0, 36.0)));
    s.push(top(47.0, 36.0, 5.0));
    s.push(line(t(52.0, 30.0), t(52.0, 56.0)));
    s.push(top(57.0, 30.0, 5.0));
    s.push(line(t(62.0, 30.0), t(62.0, 56.0)));
    s.push(top(67.0, 34.0, 5.0));
    s.push(line(t(72.0, 34.0), t(72.0, 58.0)));
    s.push(top(76.5, 42.0, 4.5));
    s.push(line(t(81.0, 42.0), t(81.0, 66.0)));
    bezier(
        t(81.0, 66.0),
        t(81.0, 80.0),
        t(72.0, 86.0),
        t(60.0, 86.0),
        12,
        w,
        &mut s,
    );
    s.push(line(t(60.0, 86.0), t(54.0, 86.0)));
    bezier(
        t(54.0, 86.0),
        t(46.0, 86.0),
        t(40.0, 82.0),
        t(36.0, 76.0),
        12,
        w,
        &mut s,
    );
    s.push(line(t(36.0, 76.0), t(26.0, 62.0)));
    s.push(Shape::Half {
        c: t(30.0, 59.0),
        r: 5.0 * K,
        w,
        dir: P(-0.6, -0.8),
    });
    s.push(line(t(34.0, 56.0), t(42.0, 64.0)));
    ink(&s)
}

fn hold_ring(percent: u8) -> Vec<Prim> {
    let frac = f32::from(percent.min(100)) / 100.0;
    let mut v = vec_of(&[
        (
            Shape::Ring {
                c: C,
                r: 44.0,
                w: 8.0,
            },
            Ink::Muted,
        ),
        (
            Shape::Arc {
                c: C,
                r: 44.0,
                w: 12.0,
                frac,
            },
            Ink::Main,
        ),
    ]);
    v.extend(hand());
    v
}

fn saved() -> Vec<Prim> {
    let mut v = ink(&[Shape::Ring {
        c: C,
        r: 44.0,
        w: 12.0,
    }]);
    v.extend(poly(&[(28.0, 52.0), (44.0, 68.0), (74.0, 34.0)], 11.0));
    v
}

fn skip() -> Vec<Prim> {
    let mut v = poly(&[(14.0, 18.0), (46.0, 50.0), (14.0, 82.0)], 10.0);
    v.extend(poly(&[(46.0, 18.0), (78.0, 50.0), (46.0, 82.0)], 10.0));
    v.push((seg((88.0, 16.0), (88.0, 84.0), 10.0), Ink::Main));
    v
}

/// Clock. Spec 6.8 gives the lines in px: ring 4 (S = 64) or 3 (S = 48), hands 6 or 5.
fn pending(size: u16) -> Vec<Prim> {
    let px = 100.0 / f32::from(size.max(1));
    let ring = f32::from(size / 16) * px;
    let hands = f32::from(size / 16 + 2) * px;
    vec_of(&[
        (
            Shape::Ring {
                c: C,
                r: 42.0,
                w: ring,
            },
            Ink::Main,
        ),
        (seg((50.0, 50.0), (50.0, 24.0), hands), Ink::Main),
        (seg((50.0, 50.0), (70.0, 60.0), hands), Ink::Main),
    ])
}

fn overdue() -> Vec<Prim> {
    vec_of(&[
        (
            Shape::Tri {
                a: P(50.0, 6.0),
                b: P(96.0, 90.0),
                c: P(4.0, 90.0),
            },
            Ink::Main,
        ),
        (
            Shape::Rect {
                x: 44.0,
                y: 34.0,
                w: 12.0,
                h: 32.0,
                rad: 0.0,
            },
            Ink::Paper,
        ),
        (
            Shape::Rect {
                x: 44.0,
                y: 72.0,
                w: 12.0,
                h: 11.0,
                rad: 0.0,
            },
            Ink::Paper,
        ),
    ])
}

/// Paid. Spec 6.10 gives px at S = 64: ring 4, check 7 (grid 6.25 and 10.9).
fn paid() -> Vec<Prim> {
    let mut v = vec_of(&[(
        Shape::Ring {
            c: C,
            r: 46.0,
            w: 6.25,
        },
        Ink::Muted,
    )]);
    let check = poly(&[(26.0, 52.0), (43.0, 69.0), (74.0, 34.0)], 10.9);
    v.extend(check.into_iter().map(|(s, _)| (s, Ink::Muted)));
    v
}

fn card() -> Vec<Prim> {
    ink(&[
        Shape::Frame {
            x: 0.0,
            y: 0.0,
            w: 64.0,
            h: 44.0,
            rad: 6.0,
            lw: 4.0,
        },
        Shape::Rect {
            x: 0.0,
            y: 10.0,
            w: 64.0,
            h: 8.0,
            rad: 0.0,
        },
        Shape::Rect {
            x: 12.8,
            y: 31.0,
            w: 19.2,
            h: 4.0,
            rad: 0.0,
        },
    ])
}

fn cake() -> Vec<Prim> {
    let w = 3.5;
    let down = P(0.0, 1.0);
    ink(&[
        Shape::Frame {
            x: 5.0,
            y: 20.0,
            w: 30.0,
            h: 16.0,
            rad: 2.0,
            lw: w,
        },
        Shape::Half {
            c: P(10.0, 27.0),
            r: 5.0,
            w,
            dir: down,
        },
        Shape::Half {
            c: P(20.0, 27.0),
            r: 5.0,
            w,
            dir: down,
        },
        Shape::Half {
            c: P(30.0, 27.0),
            r: 5.0,
            w,
            dir: down,
        },
        Shape::Seg {
            a: P(20.0, 10.0),
            b: P(20.0, 20.0),
            w,
        },
        Shape::Disc {
            c: P(20.0, 6.5),
            r: 3.5,
        },
        Shape::Tri {
            a: P(16.5, 6.5),
            b: P(23.5, 6.5),
            c: P(20.0, 2.0),
        },
    ])
}

fn battery(percent: u8, low: bool) -> Vec<Prim> {
    // Grid 72 x 32: body, stroke, then a small pad inside the stroke for the fill.
    const BODY_W: f32 = 64.0;
    const BODY_H: f32 = 32.0;
    const STROKE: f32 = 4.0;
    const PAD: f32 = 2.0;
    const NUB_W: f32 = 8.0;
    const NUB_H: f32 = 12.0;
    const FILL_INSET: f32 = STROKE + PAD;
    const FILL_MAX_W: f32 = BODY_W - 2.0 * FILL_INSET;
    const FILL_H: f32 = BODY_H - 2.0 * FILL_INSET;
    let mut v = ink(&[
        Shape::Frame {
            x: 0.0,
            y: 0.0,
            w: BODY_W,
            h: BODY_H,
            rad: 0.0,
            lw: STROKE,
        },
        Shape::Rect {
            x: BODY_W,
            y: (BODY_H - NUB_H) / 2.0,
            w: NUB_W,
            h: NUB_H,
            rad: 0.0,
        },
    ]);
    if low {
        // Outline only: centred "!" mark, no fill bar.
        v.extend(ink(&battery_low_mark()));
        return v;
    }
    if percent > 0 {
        let level = FILL_MAX_W * f32::from(percent.min(100)) / 100.0;
        v.push((
            Shape::Rect {
                x: FILL_INSET,
                y: FILL_INSET,
                w: level,
                h: FILL_H,
                rad: 0.0,
            },
            Ink::Main,
        ));
    }
    v
}

/// Stem and dot of the "!" mark, centred in the 64 x 32 body.
fn battery_low_mark() -> [Shape; 2] {
    const MARK_X: f32 = 28.0;
    const MARK_W: f32 = 8.0;
    const STEM_Y: f32 = 5.0;
    const STEM_H: f32 = 12.0;
    const DOT_Y: f32 = 22.0;
    const DOT_H: f32 = 6.0;
    [
        Shape::Rect {
            x: MARK_X,
            y: STEM_Y,
            w: MARK_W,
            h: STEM_H,
            rad: 0.0,
        },
        Shape::Rect {
            x: MARK_X,
            y: DOT_Y,
            w: MARK_W,
            h: DOT_H,
            rad: 0.0,
        },
    ]
}

/// Two comma-shaped quote marks on a 100 x 100 grid (#191).
fn quote_marks() -> Vec<Prim> {
    let mut shapes = alloc::vec::Vec::new();
    for cx in [33.0, 67.0] {
        shapes.push(Shape::Disc {
            c: P(cx, 34.0),
            r: 13.0,
        });
        shapes.push(Shape::Rect {
            x: cx - 10.0,
            y: 34.0,
            w: 20.0,
            h: 30.0,
            rad: 10.0,
        });
    }
    ink(&shapes)
}

/// A rising and falling temperature line with dots at the turns, over a base line.
fn meteogram_curve() -> Vec<Prim> {
    let turns = [
        (14.0, 62.0),
        (34.0, 34.0),
        (54.0, 50.0),
        (72.0, 24.0),
        (88.0, 40.0),
    ];
    let mut v = poly(&turns, 9.0);
    v.push((seg((10.0, 84.0), (90.0, 84.0), 8.0), Ink::Main));
    v.extend(
        turns
            .iter()
            .map(|&(x, y)| (Shape::Disc { c: P(x, y), r: 8.0 }, Ink::Main)),
    );
    v
}

/// Wi-Fi fan: dot and 3 arcs. Active parts in ink, the rest muted.
/// Offline (`slash`) draws every part in ink with a thick slash (#170).
fn wifi(bars: u8, slash: bool) -> Vec<Prim> {
    const ARC_W: f32 = 12.0;
    const SLASH_W: f32 = 14.0;
    let c = P(50.0, 88.0);
    let parts = [
        Shape::Disc { c, r: 9.0 },
        Shape::Fan {
            c,
            r: 26.0,
            w: ARC_W,
        },
        Shape::Fan {
            c,
            r: 46.0,
            w: ARC_W,
        },
        Shape::Fan {
            c,
            r: 66.0,
            w: ARC_W,
        },
    ];
    let active = usize::from(bars.min(4));
    let mut v: Vec<Prim> = parts
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let tone = if slash || i < active {
                Ink::Main
            } else {
                Ink::Muted
            };
            (*s, tone)
        })
        .collect();
    if slash {
        v.push((seg((12.0, 8.0), (88.0, 92.0), SLASH_W), Ink::Main));
    }
    v
}

fn stale() -> Vec<Prim> {
    let c = P(40.0, 52.0);
    ink(&[
        Shape::Ring { c, r: 32.0, w: 8.0 },
        Shape::Seg {
            a: c,
            b: P(40.0, 32.0),
            w: 8.0,
        },
        Shape::Seg {
            a: c,
            b: P(54.0, 60.0),
            w: 8.0,
        },
        Shape::Rect {
            x: 84.0,
            y: 14.0,
            w: 12.0,
            h: 52.0,
            rad: 2.0,
        },
        Shape::Rect {
            x: 84.0,
            y: 76.0,
            w: 12.0,
            h: 12.0,
            rad: 2.0,
        },
    ])
}
