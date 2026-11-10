//! `xtask fonts`: rasterises the font roles of `e1003_core::text::ROLES` to a 4-bit atlas.
//!
//! Output: `crates/e1003-core/src/text/atlas.4bpp` (glyph coverage, two pixels in each byte,
//! left pixel in the high nibble) and `atlas_gen.rs` (strike and glyph tables).
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use e1003_core::text::{Face, ROLES};

/// Most atlas bytes (acceptance criterion of issue 010).
pub const MAX_ATLAS_BYTES: usize = 1024 * 1024;

/// The font file of a face, in `assets/fonts/`.
#[must_use]
pub fn face_file(face: Face) -> &'static str {
    match face {
        Face::SerifBold => "IBMPlexSerif-Bold.ttf",
        Face::SansRegular => "DMSans-Regular.ttf",
        Face::SansSemiBold => "DMSans-SemiBold.ttf",
        Face::SansBold => "DMSans-Bold.ttf",
    }
}

/// One face at one pixel size, with the union of the characters of its roles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrikeSpec {
    /// The face.
    pub face: Face,
    /// Pixel size.
    pub px: u16,
    /// Characters to rasterise.
    pub chars: BTreeSet<char>,
}

/// Groups the roles by face and size. Returns the strikes and, per role, its strike index.
#[must_use]
pub fn plan() -> (Vec<StrikeSpec>, Vec<usize>) {
    let mut map: BTreeMap<(Face, u16), BTreeSet<char>> = BTreeMap::new();
    for r in &ROLES {
        map.entry((r.face, r.px))
            .or_default()
            .extend(r.chars.chars());
    }
    let keys: Vec<(Face, u16)> = map.keys().copied().collect();
    let role_strike = ROLES
        .iter()
        .map(|r| keys.iter().position(|k| *k == (r.face, r.px)).unwrap_or(0))
        .collect();
    let strikes = map
        .into_iter()
        .map(|((face, px), chars)| StrikeSpec { face, px, chars })
        .collect();
    (strikes, role_strike)
}

/// An 8-bit coverage value as a 4-bit level (0 = no ink, 15 = full ink).
#[must_use]
pub fn quantize(coverage: u8) -> u8 {
    u8::try_from((u16::from(coverage) * 15 + 127) / 255).unwrap_or(15)
}

/// Packs 8-bit coverage rows of width `w` to 4 bits per pixel, left pixel in the high nibble.
#[must_use]
pub fn pack(coverage: &[u8], w: usize) -> Vec<u8> {
    coverage
        .chunks(w.max(1))
        .flat_map(|row| {
            row.chunks(2).map(|p| {
                let hi = quantize(p.first().copied().unwrap_or(0));
                let lo = quantize(p.get(1).copied().unwrap_or(0));
                (hi << 4) | lo
            })
        })
        .collect()
}

/// One rasterised glyph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlyphOut {
    /// The character.
    pub ch: char,
    /// Bitmap width.
    pub w: u16,
    /// Bitmap height.
    pub h: u16,
    /// Left side bearing.
    pub left: i16,
    /// Top of the bitmap above the baseline.
    pub top: i16,
    /// Advance width.
    pub advance: u16,
    /// Packed 4-bit coverage.
    pub data: Vec<u8>,
}

fn num<T: TryFrom<i64>>(v: i64) -> Result<T, String> {
    T::try_from(v).map_err(|_| format!("glyph metric {v} out of range"))
}

/// One loaded font face: the file bytes and the swash offset/key.
#[derive(Debug)]
pub struct LoadedFont {
    data: Vec<u8>,
    offset: u32,
    key: swash::CacheKey,
}

impl LoadedFont {
    /// Parses the font file bytes (first face).
    ///
    /// # Errors
    /// When the bytes are not a font.
    pub fn from_bytes(data: Vec<u8>) -> Result<Self, String> {
        let font = swash::FontRef::from_index(&data, 0).ok_or("not a font file")?;
        let (offset, key) = (font.offset, font.key);
        Ok(Self { data, offset, key })
    }

    fn font(&self) -> swash::FontRef<'_> {
        swash::FontRef {
            data: &self.data,
            offset: self.offset,
            key: self.key,
        }
    }
}

/// Rasterises one character. `None` when the font has no glyph for it.
///
/// # Errors
/// When a metric does not fit the table types.
pub fn rasterize(font: &LoadedFont, ch: char, px: u16) -> Result<Option<GlyphOut>, String> {
    use swash::scale::{Render, ScaleContext, Source};
    use swash::zeno::Format;
    let f = font.font();
    let id = f.charmap().map(ch);
    if id == 0 {
        return Ok(None);
    }
    let size = f32::from(px);
    let mut ctx = ScaleContext::new();
    let mut scaler = ctx.builder(f).size(size).hint(false).build();
    let image = Render::new(&[Source::Outline])
        .format(Format::Alpha)
        .render(&mut scaler, id)
        .ok_or_else(|| format!("cannot render {ch:?}"))?;
    let p = image.placement;
    let w: u16 = num(i64::from(p.width))?;
    let h: u16 = num(i64::from(p.height))?;
    #[allow(clippy::cast_possible_truncation)] // advance of a glyph at <= 120 px; checked by num().
    let advance = f.glyph_metrics(&[]).scale(size).advance_width(id).round() as i64;
    Ok(Some(GlyphOut {
        ch,
        w,
        h,
        left: num(i64::from(p.left))?,
        top: num(i64::from(p.top))?,
        advance: num(advance)?,
        data: pack(&image.data, usize::from(w)),
    }))
}

/// Line metrics of a strike: ascent, descent (negative) and line height, rounded.
fn line_metrics(font: &LoadedFont, px: u16) -> (i64, i64, i64) {
    let m = font.font().metrics(&[]).scale(f32::from(px));
    #[allow(clippy::cast_possible_truncation)] // pixel metrics of a <= 120 px font.
    (
        m.ascent.round() as i64,
        -(m.descent.round() as i64),
        (m.ascent + m.descent + m.leading).round() as i64,
    )
}

/// The generated atlas bytes and the Rust source of the tables.
#[derive(Debug)]
pub struct Generated {
    /// `atlas.4bpp`.
    pub atlas: Vec<u8>,
    /// `atlas_gen.rs`.
    pub source: String,
    /// Number of glyphs.
    pub glyphs: usize,
}

/// Rasterises all strikes with the fonts in `fonts_dir`.
///
/// # Errors
/// When a font file cannot be read or parsed, or a metric is out of range.
pub fn generate(fonts_dir: &Path) -> Result<Generated, String> {
    let (strikes, role_strike) = plan();
    let mut atlas = Vec::new();
    let mut strike_src = String::new();
    let mut glyph_src = String::new();
    let mut count = 0usize;
    for s in &strikes {
        let font = load(fonts_dir, s.face)?;
        let first = count;
        for ch in &s.chars {
            let Some(g) = rasterize(&font, *ch, s.px)? else {
                continue;
            };
            let _ = writeln!(
                glyph_src,
                "    g({:?}, {}, {}, {}, {}, {}, {}),",
                g.ch,
                atlas.len(),
                g.w,
                g.h,
                g.left,
                g.top,
                g.advance
            );
            atlas.extend_from_slice(&g.data);
            count += 1;
        }
        let (ascent, descent, line) = line_metrics(&font, s.px);
        let _ = writeln!(
            strike_src,
            "    s({}, {ascent}, {descent}, {line}, {first}, {}),",
            s.px,
            count - first
        );
    }
    let roles: Vec<String> = role_strike.iter().map(ToString::to_string).collect();
    let source = format!(
        "// Generated by `cargo run -p xtask -- fonts`. Do not edit.\n\
         use super::{{Glyph, Strike, g, s}};\n\n\
         pub(super) static ATLAS: &[u8] = include_bytes!(\"atlas.4bpp\");\n\n\
         pub(super) static ROLE_STRIKE: [u8; {}] = [{}];\n\n\
         pub(super) static STRIKES: [Strike; {}] = [\n{strike_src}];\n\n\
         pub(super) static GLYPHS: [Glyph; {count}] = [\n{glyph_src}];\n",
        roles.len(),
        roles.join(", "),
        strikes.len(),
    );
    Ok(Generated {
        atlas,
        source,
        glyphs: count,
    })
}

fn load(fonts_dir: &Path, face: Face) -> Result<LoadedFont, String> {
    let path = fonts_dir.join(face_file(face));
    let bytes = std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    LoadedFont::from_bytes(bytes).map_err(|e| format!("cannot parse {}: {e}", path.display()))
}

/// Generates and writes the atlas files under the workspace `root`. Returns a report line.
///
/// # Errors
/// When generation fails, the atlas is too large, or a file cannot be written.
pub fn run(root: &Path) -> Result<String, String> {
    let out = generate(&root.join("assets/fonts"))?;
    if out.atlas.len() >= MAX_ATLAS_BYTES {
        return Err(format!(
            "atlas is {} bytes, limit {MAX_ATLAS_BYTES}",
            out.atlas.len()
        ));
    }
    let dir = root.join("crates/e1003-core/src/text");
    std::fs::write(dir.join("atlas.4bpp"), &out.atlas).map_err(|e| e.to_string())?;
    let source = dir.join("atlas_gen.rs");
    std::fs::write(&source, &out.source).map_err(|e| e.to_string())?;
    let _ = std::process::Command::new("rustfmt")
        .args(["--edition", "2024"])
        .arg(&source)
        .status();
    Ok(format!(
        "atlas: {} glyphs, {} bytes",
        out.glyphs,
        out.atlas.len()
    ))
}

#[cfg(test)]
mod tests;
