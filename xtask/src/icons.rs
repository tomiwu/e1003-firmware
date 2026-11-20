//! `xtask icons`: rasterises the Lucide "baby" icon (`assets/icons/lucide-baby.svg`) to the
//! 110 x 110 4 bpp mask of the child-safe mark (PRD voice-ask VA-D10, VA-D11).
//!
//! The paths are stroked with zeno (the rasteriser of swash, already used for the font atlas):
//! round caps, round joins, the stroke width of the SVG. The mask uses the atlas packing
//! ([`crate::fonts::pack`]): 4-bit coverage, left pixel in the high nibble.
use std::path::Path;

use e1003_core::ask::answer::BABY_PX;
use swash::zeno::{Cap, Join, Mask, Stroke, Transform};

use crate::fonts::pack;

/// The icon source, from the workspace root.
pub const SVG_PATH: &str = "assets/icons/lucide-baby.svg";
/// The generated mask, from the workspace root.
pub const MASK_PATH: &str = "crates/e1003-core/src/ask/answer/baby.4bpp";

/// The number value of the first attribute `name` (for example `width="24"`).
#[must_use]
pub fn attr(svg: &str, name: &str) -> Option<f32> {
    let rest = svg.split(&format!(" {name}=\"")).nth(1)?;
    rest.split('"').next()?.parse().ok()
}

/// The `d` values of all `<path>` elements, in order.
#[must_use]
pub fn paths(svg: &str) -> Vec<&str> {
    svg.split(" d=\"")
        .skip(1)
        .filter_map(|s| s.split('"').next())
        .collect()
}

/// Writes each implicit repeat of an arc command (`a2 2 0 0 1 0 3.6 9 9 0 0 1-17.6 0`) with
/// its own letter, because zeno 0.3 reads only the first arc after a letter. Other commands
/// are kept. Numbers end at a letter, a space, a comma, a `-` or a second `.`.
#[must_use]
pub fn explicit_arcs(d: &str) -> String {
    let (mut out, mut num) = (String::new(), String::new());
    let (mut cmd, mut args) = (' ', 0);
    for c in d.chars().chain([' ']) {
        let gap = c.is_whitespace() || c == ',';
        let ends = c.is_ascii_alphabetic() || gap || c == '-' || (c == '.' && num.contains('.'));
        if ends && !num.is_empty() {
            if matches!(cmd, 'a' | 'A') && args > 0 && args % 7 == 0 {
                out.push(cmd);
            }
            out.push_str(&num);
            out.push(' ');
            num.clear();
            args += 1;
        }
        if c.is_ascii_alphabetic() {
            (cmd, args) = (c, 0);
            out.push(c);
        } else if !gap {
            num.push(c);
        }
    }
    out.trim_end().to_string()
}

/// Strokes all paths of a square SVG (view size = `width`) into a `px` x `px` packed mask.
///
/// # Errors
/// When the SVG has no `width` or no `stroke-width`.
pub fn rasterize(svg: &str, px: u16) -> Result<Vec<u8>, String> {
    let view = attr(svg, "width").ok_or("the SVG has no width")?;
    let width = attr(svg, "stroke-width").ok_or("the SVG has no stroke-width")?;
    let n = usize::from(px);
    let scale = f32::from(px) / view;
    let mut stroke = Stroke::new(width);
    stroke.cap(Cap::Round).join(Join::Round);
    let mut coverage = vec![0u8; n * n];
    for d in paths(svg) {
        let d = explicit_arcs(d);
        let (mask, _) = Mask::new(d.as_str())
            .style(stroke)
            .transform(Some(Transform::scale(scale, scale)))
            .size(u32::from(px), u32::from(px))
            .render();
        for (c, m) in coverage.iter_mut().zip(mask) {
            *c = (*c).max(m);
        }
    }
    Ok(pack(&coverage, n))
}

/// Writes the mask under the workspace `root`. Returns a report line.
///
/// # Errors
/// When the SVG cannot be read or rasterised, or the mask cannot be written.
pub fn run(root: &Path) -> Result<String, String> {
    let path = root.join(SVG_PATH);
    let svg = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mask = rasterize(&svg, BABY_PX)?;
    std::fs::write(root.join(MASK_PATH), &mask).map_err(|e| e.to_string())?;
    Ok(format!(
        "baby mask: {BABY_PX} x {BABY_PX} px, {} bytes",
        mask.len()
    ))
}

#[cfg(test)]
mod tests;
