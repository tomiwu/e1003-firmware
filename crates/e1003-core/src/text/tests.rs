use super::*;
use alloc::boxed::Box;
use alloc::vec::Vec;

fn white() -> FrameBuffer<Box<[u8]>> {
    FrameBuffer::new_boxed()
}

fn ink(fb: &FrameBuffer<Box<[u8]>>) -> Vec<(u16, u16)> {
    let mut out = Vec::new();
    for y in 0..200 {
        for x in 0..800 {
            if fb.pixel(x, y) != Some(Gray4::WHITE) {
                out.push((x, y));
            }
        }
    }
    out
}

#[test]
fn roles_are_in_font_id_order() {
    for (i, role) in ROLES.iter().enumerate() {
        assert_eq!(role.id as usize, i);
        assert_eq!(px(role.id), role.px);
    }
}

#[test]
fn weekday_role_is_sans_bold_44_px() {
    let role = &ROLES[FontId::Weekday as usize];
    assert_eq!(role.face, Face::SansBold);
    assert_eq!(role.px, 44);
    assert_eq!(px(FontId::Weekday), 44);
}

#[test]
fn month_quote_bio_and_today_button_use_sans_bold() {
    use super::Face;
    const IDS: [FontId; 5] = [
        FontId::MonthTitle,
        FontId::ButtonToday,
        FontId::Quote,
        FontId::QuoteMark,
        FontId::BioTitle,
    ];
    for id in IDS {
        assert_eq!(
            ROLES[id as usize].face,
            Face::SansBold,
            "{id:?} must use DM Sans Bold (issue 143)"
        );
    }
}

#[test]
fn every_role_has_a_glyph_for_each_of_its_characters() {
    for role in &ROLES {
        for ch in role.chars.chars() {
            assert!(has_glyph(role.id, ch), "{:?} has no {ch:?}", role.id);
        }
    }
}

#[test]
fn polish_letters_are_in_the_text_roles() {
    for ch in POLISH.chars().chain(EXTRA.chars()) {
        assert!(has_glyph(FontId::EventTitle, ch), "{ch:?}");
        assert!(has_glyph(FontId::Quote, ch), "{ch:?}");
    }
}

#[test]
fn atlas_is_smaller_than_one_mib() {
    assert!(atlas_bytes() > 0 && atlas_bytes() < 1024 * 1024);
}

#[test]
fn line_metrics_are_plausible() {
    let f = FontId::EventTitle;
    assert!(ascent(f) > 0 && descent(f) < 0);
    assert!(line_height(f) >= u32::from(px(f)));
}

#[test]
fn measure_adds_the_advances() {
    let f = FontId::EventTitle;
    assert_eq!(measure(f, ""), 0);
    assert_eq!(measure(f, "ab"), advance(f, 'a') + advance(f, 'b'));
    assert!(measure(f, "WWW") > measure(f, "iii"));
}

#[test]
fn missing_glyph_has_the_box_width() {
    assert!(!has_glyph(FontId::Day, 'x'));
    assert_eq!(advance(FontId::Day, 'x'), 24);
}

#[test]
fn draw_text_left_starts_at_the_position() {
    let mut fb = white();
    let w = draw_text(
        &mut fb,
        FontId::EventTitle,
        Point::new(10, 100),
        Align::Left,
        Gray4::BLACK,
        "Hi",
    );
    assert_eq!(w, measure(FontId::EventTitle, "Hi"));
    let ink = ink(&fb);
    assert_ne!(ink.len(), 0);
    let min_x = ink.iter().map(|p| p.0).min().unwrap();
    let max_y = ink.iter().map(|p| p.1).max().unwrap();
    assert!((10..20).contains(&min_x), "{min_x}");
    assert!(max_y < 100, "the glyphs sit on the baseline");
    assert!(
        ink.iter()
            .any(|&(x, y)| fb.pixel(x, y) == Some(Gray4::BLACK))
    );
}

#[test]
fn draw_text_center_and_right_shift_by_the_width() {
    let f = FontId::Day;
    let w = i32::try_from(measure(f, "12")).unwrap();
    let mut left = white();
    let mut right = white();
    let mut center = white();
    draw_text(
        &mut left,
        f,
        Point::new(100, 100),
        Align::Left,
        Gray4::BLACK,
        "12",
    );
    draw_text(
        &mut right,
        f,
        Point::new(100 + w, 100),
        Align::Right,
        Gray4::BLACK,
        "12",
    );
    draw_text(
        &mut center,
        f,
        Point::new(100 + w / 2, 100),
        Align::Center,
        Gray4::BLACK,
        "12",
    );
    assert_eq!(left.bytes(), right.bytes());
    assert_eq!(left.bytes(), center.bytes());
}

#[test]
fn white_text_on_black_mixes_with_the_background() {
    let mut fb = white();
    let area = Rectangle::new(Point::new(0, 0), Size::new(800, 200));
    fb.fill_solid(&area, Gray4::BLACK).unwrap();
    draw_text(
        &mut fb,
        FontId::DayToday,
        Point::new(10, 100),
        Align::Left,
        Gray4::WHITE,
        "8",
    );
    assert!(ink(&fb).len() < 800 * 200, "some pixels are white now");
}

#[test]
fn missing_glyph_draws_a_box_and_does_not_panic() {
    let mut fb = white();
    let w = draw_text(
        &mut fb,
        FontId::Day,
        Point::new(10, 100),
        Align::Left,
        Gray4::BLACK,
        "\u{E000}",
    );
    assert_eq!(w, 24);
    assert_eq!(fb.pixel(12, 99), Some(Gray4::BLACK));
    assert_eq!(fb.pixel(20, 80), Some(Gray4::WHITE));
}

#[test]
fn text_outside_the_frame_is_clipped() {
    let mut fb = white();
    draw_text(
        &mut fb,
        FontId::QuoteMark,
        Point::new(-30, 5),
        Align::Left,
        Gray4::BLACK,
        "„x",
    );
    draw_text(
        &mut fb,
        FontId::Quote,
        Point::new(1860, 1420),
        Align::Left,
        Gray4::BLACK,
        "Ąg",
    );
}

#[test]
fn fit_ellipsis_keeps_a_short_text() {
    assert_eq!(fit_ellipsis(FontId::EventTitle, "Basen", 1000), "Basen");
}

#[test]
fn fit_ellipsis_cuts_a_long_text_and_fits() {
    let f = FontId::EventTitle;
    let text = "Zażółć gęślą jaźń i jeszcze więcej";
    let max = measure(f, "Zażółć gęślą") + advance(f, ELLIPSIS);
    let out = fit_ellipsis(f, text, max);
    assert_eq!(out, "Zażółć gęślą…");
    assert!(measure(f, &out) <= max);
}

#[test]
fn fit_ellipsis_removes_spaces_before_the_ellipsis() {
    let f = FontId::EventTitle;
    let max = measure(f, "ab ") + advance(f, ELLIPSIS);
    assert_eq!(fit_ellipsis(f, "ab cd", max), "ab…");
}

#[test]
fn fit_ellipsis_gives_only_the_ellipsis_or_nothing_when_narrow() {
    let f = FontId::EventTitle;
    let e = advance(f, ELLIPSIS);
    assert_eq!(fit_ellipsis(f, "Wwwww", e), "…");
    assert_eq!(fit_ellipsis(f, "Wwwww", e - 1), "");
}

#[test]
fn blend_mixes_levels() {
    let mut fb = white();
    fb.blend(Point::new(0, 0), 0, 15);
    fb.blend(Point::new(1, 0), 0, 8);
    fb.blend(Point::new(2, 0), 0, 0);
    fb.blend(Point::new(-1, 0), 0, 15);
    assert_eq!(fb.pixel(0, 0), Some(Gray4::new(0)));
    assert_eq!(fb.pixel(1, 0), Some(Gray4::new(7)));
    assert_eq!(fb.pixel(2, 0), Some(Gray4::WHITE));
}

#[test]
fn draw_text_scaled_at_one_equals_draw_text() {
    let (mut a, mut b) = (white(), white());
    let pos = Point::new(20, 100);
    let w = draw_text(
        &mut a,
        FontId::MonthTitle,
        pos,
        Align::Left,
        Gray4::BLACK,
        "Ab",
    );
    let ws = draw_text_scaled(&mut b, FontId::MonthTitle, pos, Align::Left, 1, "Ab");
    assert_eq!((w, ink(&a)), (ws, ink(&b)));
}

#[test]
fn draw_text_scaled_doubles_the_width_and_the_height() {
    let font = FontId::MonthTitle;
    let mut fb = white();
    let w = draw_text_scaled(&mut fb, font, Point::new(10, 190), Align::Left, 2, "H");
    assert_eq!(w, 2 * measure(font, "H"));
    let pts = ink(&fb);
    let rows = |p: &[(u16, u16)]| {
        let ys = p.iter().map(|&(_, y)| y);
        ys.clone().max().unwrap() - ys.min().unwrap() + 1
    };
    let mut one = white();
    draw_text(
        &mut one,
        font,
        Point::new(10, 190),
        Align::Left,
        Gray4::BLACK,
        "H",
    );
    assert_eq!(rows(&pts), 2 * rows(&ink(&one)));
}

#[test]
fn fit_scale_takes_the_largest_scale_that_fits() {
    let font = FontId::MonthTitle;
    let w = measure(font, "AB");
    assert_eq!(fit_scale(font, "AB", 3 * w, 3), 3);
    assert_eq!(fit_scale(font, "AB", 3 * w - 1, 3), 2);
    assert_eq!(fit_scale(font, "AB", 0, 3), 1);
}
