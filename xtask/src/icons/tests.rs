use super::*;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

const SVG: &str = r#"<svg
  width="24"
  stroke-width="2"
>
  <path d="M2 12h20" />
  <path d="M12 2v20" />
</svg>"#;

#[test]
fn attributes_and_paths_are_read_from_the_svg() {
    assert_eq!(attr(SVG, "width"), Some(24.0));
    assert_eq!(attr(SVG, "stroke-width"), Some(2.0));
    assert_eq!(attr(SVG, "height"), None);
    assert_eq!(paths(SVG), vec!["M2 12h20", "M12 2v20"]);
}

#[test]
fn implicit_arc_repeats_get_their_own_letter() {
    assert_eq!(
        explicit_arcs("M20.8 10.2a2 2 0 0 1 0 3.6 9 9 0 0 1-17.6 0"),
        "M20.8 10.2 a2 2 0 0 1 0 3.6 a9 9 0 0 1 -17.6 0"
    );
    assert_eq!(
        explicit_arcs("M10 16c.5.3 1.2.5 2 .5s-.9 2.5-2 2.5h.01"),
        "M10 16 c.5 .3 1.2 .5 2 .5 s-.9 2.5 -2 2.5 h.01"
    );
}

#[test]
fn rasterize_gives_a_square_4bpp_mask_of_all_paths() {
    let mask = rasterize(SVG, 24).unwrap();
    assert_eq!(mask.len(), 12 * 24);
    let row = |y: usize| &mask[y * 12..(y + 1) * 12];
    assert!(
        row(12)[1..11].iter().all(|&b| b == 0xFF),
        "the line across, x 2-22"
    );
    assert_eq!(row(5)[6] & 0xF0, 0xF0, "the line down, pixel 12");
    assert_eq!(row(0)[0], 0, "outside both lines");
}

#[test]
fn rasterize_reports_a_missing_size_or_stroke() {
    assert!(
        rasterize("<svg stroke-width=\"2\">", 24)
            .unwrap_err()
            .contains("width")
    );
    assert!(
        rasterize("<svg width=\"24\">", 24)
            .unwrap_err()
            .contains("stroke-width")
    );
}

#[test]
fn committed_baby_mask_is_up_to_date() {
    let svg = std::fs::read_to_string(root().join(SVG_PATH)).unwrap();
    let mask = rasterize(&svg, BABY_PX).unwrap();
    assert_eq!(mask.len(), 6050);
    assert!(mask.iter().any(|&b| b != 0));
    let committed = std::fs::read(root().join(MASK_PATH)).unwrap();
    assert!(
        committed == mask,
        "baby.4bpp is old: run `cargo run -p xtask -- icons`"
    );
}

#[test]
fn run_reports_a_missing_svg() {
    assert!(
        run(Path::new("/nonexistent"))
            .unwrap_err()
            .contains("cannot read")
    );
}
