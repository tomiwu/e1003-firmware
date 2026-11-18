//! Answer types, the vector drawing and their limits (PRD voice-ask section 10).
use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::{AskError, Field};

/// Width and height of the drawing canvas, in canvas units.
pub const CANVAS: u16 = 1000;
/// Most shapes in one drawing.
pub const MAX_SHAPES: usize = 64;
/// Most points in one drawing. `circle`, `rect` and `arc` count as one point each.
pub const MAX_POINTS: usize = 512;

/// One of the four greys of a shape. The default stroke is black.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grey {
    #[default]
    Black,
    Dark,
    Light,
    White,
}

/// One point on the canvas. The contract sends `[x, y]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Point {
    pub x: u16,
    pub y: u16,
}

/// The kind and the geometry of a shape, in canvas units. Angles are in degrees, 0-360.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Geometry {
    Circle {
        x: u16,
        y: u16,
        r: u16,
    },
    Rect {
        x: u16,
        y: u16,
        w: u16,
        h: u16,
    },
    Line {
        points: Vec<Point>,
        width: u16,
    },
    Polygon {
        points: Vec<Point>,
    },
    Arc {
        x: u16,
        y: u16,
        r: u16,
        start: u16,
        end: u16,
        width: u16,
    },
}

impl Geometry {
    /// Points that count for [`MAX_POINTS`].
    #[must_use]
    pub fn point_count(&self) -> usize {
        match self {
            Self::Line { points, .. } | Self::Polygon { points } => points.len(),
            _ => 1,
        }
    }

    fn in_limits(&self) -> bool {
        let c = u32::from;
        match *self {
            Self::Circle { x, y, r } => on_canvas(&[c(x), c(y), c(r)]),
            Self::Rect { x, y, w, h } => on_canvas(&[c(x) + c(w), c(y) + c(h)]),
            Self::Line { ref points, width } => points.len() >= 2 && on_points(points, width),
            Self::Polygon { ref points } => points.len() >= 3 && on_points(points, 1),
            Self::Arc {
                x,
                y,
                r,
                start,
                end,
                width,
            } => on_canvas(&[c(x), c(y), c(r)]) && start.max(end) <= 360 && width > 0,
        }
    }
}

fn on_canvas(values: &[u32]) -> bool {
    values.iter().all(|&v| v <= u32::from(CANVAS))
}

/// All points on the canvas, and a stroke width of 1 or more.
fn on_points(points: &[Point], width: u16) -> bool {
    width > 0 && points.iter().all(|p| p.x <= CANVAS && p.y <= CANVAS)
}

/// One shape of a drawing. `fill` `None` = no fill.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Shape {
    #[serde(flatten)]
    pub geometry: Geometry,
    pub fill: Option<Grey>,
    #[serde(default)]
    pub stroke: Grey,
}

/// A vector drawing on the [`CANVAS`] (ADR 0010, VA-D8): 1 to [`MAX_SHAPES`] shapes in draw
/// order, [`MAX_POINTS`] points or less.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Drawing {
    pub shapes: Vec<Shape>,
}

impl Drawing {
    fn in_limits(&self) -> bool {
        let points: usize = self.shapes.iter().map(|s| s.geometry.point_count()).sum();
        (1..=MAX_SHAPES).contains(&self.shapes.len())
            && points <= MAX_POINTS
            && self.shapes.iter().all(|s| s.geometry.in_limits())
    }
}

/// Bar chart or line chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChartKind {
    Bar,
    Line,
}

/// The body of an `answer` event. Limits in characters:
/// - `number`: `value` 1-8, `unit` 0-8, `caption` 0-80. A drawing outside the limits is dropped.
/// - `chart`: 2-12 points, one label (1-4) and one value each; `unit` 0-8, `caption` 0-80;
///   `highlight` is a point index.
/// - `picture`: `caption` 1-80, one line. A drawing outside the limits is an error; a drawing
///   that does not parse is an [`Field::Answer`] error.
/// - `text`: 1-200.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Answer {
    Number {
        value: String,
        #[serde(default)]
        unit: String,
        #[serde(default, deserialize_with = "drawing_or_none")]
        drawing: Option<Drawing>,
        #[serde(default)]
        caption: String,
    },
    Chart {
        kind: ChartKind,
        labels: Vec<String>,
        values: Vec<f64>,
        #[serde(default)]
        unit: String,
        highlight: Option<usize>,
        #[serde(default)]
        caption: String,
    },
    Picture {
        drawing: Drawing,
        caption: String,
    },
    Text {
        text: String,
    },
}

/// Any value: a drawing that does not parse or is outside the limits gives `None`.
fn drawing_or_none<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Drawing>, D::Error> {
    let value = Value::deserialize(d)?;
    Ok(serde_json::from_value::<Drawing>(value)
        .ok()
        .filter(Drawing::in_limits))
}

/// Parses and checks the `answer` object.
pub(super) fn parse(value: Value) -> Result<Answer, AskError> {
    let answer: Answer =
        serde_json::from_value(value).map_err(|_| AskError::Invalid(Field::Answer))?;
    let (ok, field) = match &answer {
        Answer::Number {
            value,
            unit,
            caption,
            ..
        } => (
            chars(value, 1, 8) && chars(unit, 0, 8) && chars(caption, 0, 80),
            Field::Number,
        ),
        Answer::Chart {
            labels,
            values,
            unit,
            highlight,
            caption,
            ..
        } => {
            let n = labels.len();
            let ok = (2..=12).contains(&n)
                && values.len() == n
                && labels.iter().all(|l| chars(l, 1, 4))
                && highlight.is_none_or(|h| h < n)
                && chars(unit, 0, 8)
                && chars(caption, 0, 80);
            (ok, Field::Chart)
        }
        Answer::Picture { caption, .. } if !chars(caption, 1, 80) || caption.contains('\n') => {
            (false, Field::Picture)
        }
        Answer::Picture { drawing, .. } => (drawing.in_limits(), Field::Drawing),
        Answer::Text { text } => (chars(text, 1, 200), Field::Text),
    };
    if ok {
        Ok(answer)
    } else {
        Err(AskError::Invalid(field))
    }
}

/// True when `text` has `min` to `max` characters.
pub(super) fn chars(text: &str, min: usize, max: usize) -> bool {
    (min..=max).contains(&text.chars().count())
}
