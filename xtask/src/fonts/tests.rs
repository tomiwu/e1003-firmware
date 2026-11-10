use super::*;

fn fonts_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/fonts")
}

#[test]
fn quantize_maps_ends_and_rounds() {
    assert_eq!(quantize(0), 0);
    assert_eq!(quantize(255), 15);
    assert_eq!(quantize(8), 0);
    assert_eq!(quantize(9), 1);
    assert_eq!(quantize(128), 8);
}

#[test]
fn pack_puts_the_left_pixel_in_the_high_nibble_and_pads_odd_rows() {
    assert_eq!(
        pack(&[255, 0, 255, 0, 255, 255], 3),
        vec![0xF0, 0xF0, 0x0F, 0xF0]
    );
    assert_eq!(pack(&[], 0), Vec::<u8>::new());
}

#[test]
fn plan_groups_roles_by_face_and_size() {
    let (strikes, role_strike) = plan();
    assert_eq!(role_strike.len(), ROLES.len());
    for (role, index) in ROLES.iter().zip(&role_strike) {
        let s = &strikes[*index];
        assert_eq!((s.face, s.px), (role.face, role.px));
        assert!(role.chars.chars().all(|c| s.chars.contains(&c)));
    }
    let mut keys: Vec<_> = strikes.iter().map(|s| (s.face, s.px)).collect();
    keys.dedup();
    assert_eq!(keys.len(), strikes.len());
}

#[test]
fn every_face_file_exists() {
    for face in [
        Face::SerifBold,
        Face::SansRegular,
        Face::SansSemiBold,
        Face::SansBold,
    ] {
        assert!(fonts_dir().join(face_file(face)).is_file(), "{face:?}");
    }
}

#[test]
fn missing_glyph_is_none_and_present_glyph_has_metrics() {
    let font = load(&fonts_dir(), Face::SansRegular).unwrap();
    assert_eq!(rasterize(&font, '\u{E000}', 40).unwrap(), None);
    let g = rasterize(&font, 'H', 40).unwrap().unwrap();
    assert!(g.w > 10 && g.h > 20 && g.top == i16::try_from(g.h).unwrap());
    assert_eq!(
        g.data.len(),
        usize::from(g.w).div_ceil(2) * usize::from(g.h)
    );
}

#[test]
fn load_reports_a_missing_file() {
    let err = load(Path::new("/nonexistent"), Face::SansBold).unwrap_err();
    assert!(err.contains("cannot read"));
}

#[test]
fn committed_atlas_is_up_to_date_and_small() {
    let out = generate(&fonts_dir()).unwrap();
    assert!(out.atlas.len() < MAX_ATLAS_BYTES);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/e1003-core/src/text");
    let atlas = std::fs::read(dir.join("atlas.4bpp")).unwrap();
    assert!(
        atlas == out.atlas,
        "atlas.4bpp is old: run `cargo run -p xtask -- fonts`"
    );
    let source = std::fs::read_to_string(dir.join("atlas_gen.rs")).unwrap();
    let squash = |t: &str| t.split_whitespace().collect::<String>().replace(",]", "]");
    assert_eq!(squash(&source), squash(&out.source));
}
