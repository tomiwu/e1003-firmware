use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;

use embedded_graphics_core::pixelcolor::GrayColor;

use super::*;
use crate::ask::contract::{Event, parse_body};

type Frame = FrameBuffer<Box<[u8]>>;

/// An invented short question with Polish letters.
const QUESTION: &str = "Ile nóg ma pająk?";
const MARK: ((u16, u16), (u16, u16)) = ((60, 170), (42, 152));

fn luma(fb: &Frame, x: u16, y: u16) -> u8 {
    fb.pixel(x, y).map_or(99, |p| p.luma())
}

/// Count of pixels with luma < 8 in the columns `x0..x1` and the rows `y0..y1`.
fn ink(fb: &Frame, (x0, x1): (u16, u16), (y0, y1): (u16, u16)) -> usize {
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| luma(fb, x, y) < 8)
        .count()
}

fn base(style: Style, question: &str) -> Frame {
    let mut fb = FrameBuffer::new_boxed();
    draw_base(&mut fb, style, question);
    fb
}

/// The style and the answer of the answer event fields `fields` (JSON with `'` for `"`).
fn parsed(fields: &str) -> (Style, Answer) {
    let body = format!(
        "{{'v':1,'id':'a','event':'transcript','question':'{QUESTION}'}}\n\
         {{'v':1,'id':'a','event':'answer',{fields}}}\n"
    );
    match parse_body(body.replace('\'', "\"").as_bytes(), "a")
        .unwrap()
        .pop()
    {
        Some(Event::Answer { style, answer, .. }) => (style, answer),
        other => panic!("no answer: {other:?}"),
    }
}

fn answer(fields: &str) -> Frame {
    let (style, answer) = parsed(fields);
    let mut fb = FrameBuffer::new_boxed();
    draw_answer(&mut fb, style, QUESTION, &answer);
    fb
}

#[test]
fn the_base_has_a_4_px_frame_a_10_px_rule_and_the_close_mark() {
    let fb = base(Style::Regular, "");
    for (x, y) in [
        (0, 700),
        (3, 700),
        (1868, 700),
        (1871, 700),
        (936, 0),
        (936, 1403),
    ] {
        assert_eq!(luma(&fb, x, y), 0, "({x}, {y})");
    }
    for (x, y) in [(4, 700), (1867, 700), (936, 4), (936, 1399), (936, 700)] {
        assert_eq!(luma(&fb, x, y), 15, "({x}, {y})");
    }
    assert_eq!(ink(&fb, (4, 1868), (189, 201)), 1864 * 10);
    assert!(ink(&fb, (60, 160), (1264, 1364)) > 500, "the clock");
    assert!(ink(&fb, (184, 400), (1264, 1364)) > 500, "3 min");
    assert_eq!(ink(&fb, (400, 1868), (1200, 1400)), 0);
    assert_eq!(BABY.len(), usize::from(BABY_PX) * 55);
}

#[test]
fn only_child_safe_shows_the_baby_mark_and_moves_the_question_to_x_215() {
    assert!(ink(&base(Style::ChildSafe, ""), MARK.0, MARK.1) > 500);
    assert_eq!(ink(&base(Style::ChildSafe, ""), (4, 60), (4, 190)), 0);
    assert_eq!(ink(&base(Style::Regular, ""), MARK.0, MARK.1), 0);
    assert_eq!(
        (question_x(Style::ChildSafe), question_x(Style::Regular)),
        (215, 60)
    );
    let child = base(Style::ChildSafe, QUESTION);
    assert_eq!(ink(&child, (175, 212), (4, 190)), 0);
    assert!(ink(&child, (215, 260), (4, 190)) > 100);
    assert!(ink(&base(Style::Regular, QUESTION), (60, 100), (4, 190)) > 100);
}

#[test]
fn a_long_question_is_cut_to_one_line() {
    let long = "Dlaczego żółwie morskie wracają na tę samą plażę, żeby złożyć jaja w piasku?";
    let fb = base(Style::ChildSafe, long);
    assert!(ink(&fb, (1700, 1812), (4, 190)) > 0);
    assert_eq!(ink(&fb, (1812, 1868), (4, 190)), 0);
}

#[test]
fn a_missing_style_renders_as_child_safe() {
    let missing = answer("'answer':{'type':'number','value':'8'}");
    let child = answer("'style':'child_safe','answer':{'type':'number','value':'8'}");
    assert!(missing.bytes().iter().eq(child.bytes()));
    assert!(ink(&missing, MARK.0, MARK.1) > 500);
}

#[test]
fn the_number_font_is_the_largest_size_with_all_glyphs() {
    assert_eq!(number_font("3,5"), FontId::CardAmountFull);
    assert_eq!(number_font("-5"), FontId::WeatherNowFull);
    assert_eq!(number_font("1/2"), FontId::MonthTitle);
}

#[test]
fn a_number_without_a_drawing_is_centred_on_the_screen() {
    let fb = answer("'style':'regular','answer':{'type':'number','value':'8'}");
    assert!(ink(&fb, (900, 972), (600, 730)) > 300);
    assert_eq!(ink(&fb, (4, 860), (210, 1100)), 0);
    assert_eq!(ink(&fb, (1012, 1868), (210, 1100)), 0);
}

#[test]
fn a_number_with_a_drawing_is_left_of_the_drawing_area() {
    let fb = answer(
        "'answer':{'type':'number','value':'8','unit':'nóg','caption':'Pająk to nie owad.',\
         'drawing':{'shapes':[{'kind':'circle','x':500,'y':500,'r':100,'fill':'black'}]}}",
    );
    assert_eq!(luma(&fb, DRAWING.x + 425, DRAWING.y + 425), 0, "the circle");
    assert_eq!(luma(&fb, DRAWING.x + 10, DRAWING.y + 10), 15);
    assert!(ink(&fb, (300, 491), (600, 730)) > 300, "the number");
    assert!(ink(&fb, (491, 922), (600, 730)) > 300, "the unit");
    assert!(ink(&fb, (500, 1372), (1120, 1200)) > 300, "the caption");
}

#[test]
fn a_picture_fills_a_square_centred_under_the_header_and_has_one_caption_line() {
    let fb = answer(
        "'answer':{'type':'picture','caption':'Okrągłe słońce nad morzem.',\
         'drawing':{'shapes':[{'kind':'rect','x':0,'y':0,'w':1000,'h':1000,'fill':'dark'}]}}",
    );
    let Area { x, y, w, h } = PICTURE;
    let side = w.min(h);
    let left = x + (w - side) / 2;
    assert_eq!(side, h);
    assert_eq!(
        luma(&fb, left + 1, y + 1),
        0,
        "the stroke at the top-left corner"
    );
    assert_eq!(luma(&fb, left + side / 2, y + side / 2), 5, "the middle");
    assert_eq!(luma(&fb, left - 1, y + side / 2), 15, "left of the square");
    assert_eq!(
        luma(&fb, left + side, y + side / 2),
        15,
        "right of the square"
    );
    assert_eq!(luma(&fb, left + side / 2, y - 1), 15, "under the rule");
    assert!(ink(&fb, (500, 1372), (1120, 1200)) > 300, "the caption");
}

#[test]
fn a_long_caption_is_cut_to_one_line() {
    let caption = "WWWWWWWW ".repeat(9);
    let fb = answer(&format!(
        "'answer':{{'type':'picture','caption':'{}',\
         'drawing':{{'shapes':[{{'kind':'circle','x':500,'y':500,'r':10}}]}}}}",
        caption.trim_end()
    ));
    assert_eq!(ink(&fb, (4, 60), (1120, 1200)), 0, "inside the margin");
    assert!(ink(&fb, (60, 1812), (1120, 1200)) > 1000);
}

#[test]
fn the_renderer_draws_at_most_64_shapes_and_512_points() {
    use crate::ask::contract::{Geometry, Grey, Point, Shape};
    let dot = |x: u16| Shape {
        geometry: Geometry::Circle { x, y: 500, r: 5 },
        fill: Some(Grey::Black),
        stroke: Grey::Black,
    };
    let big = Shape {
        geometry: Geometry::Rect {
            x: 0,
            y: 0,
            w: 1000,
            h: 1000,
        },
        fill: Some(Grey::Black),
        stroke: Grey::Black,
    };
    let draw = |shapes| {
        let mut fb = FrameBuffer::new_boxed();
        let _ = fb.clear(Gray4::WHITE);
        draw_drawing(&mut fb, DRAWING, &Drawing { shapes });
        luma(&fb, DRAWING.x + 10, DRAWING.y + 10)
    };
    let mut shapes: alloc::vec::Vec<_> = (0..63).map(|i| dot(10 * i + 100)).collect();
    shapes.push(big.clone());
    assert_eq!(draw(shapes.clone()), 0, "shape 64 is drawn");
    shapes.insert(0, dot(50));
    assert_eq!(draw(shapes), 15, "shape 65 is not drawn");
    let line = |n: u16| Shape {
        geometry: Geometry::Line {
            points: (0..n)
                .map(|i| Point {
                    x: 900,
                    y: i % 1000,
                })
                .collect(),
            width: 1,
        },
        fill: None,
        stroke: Grey::Black,
    };
    let at_limit = alloc::vec![line(511), big.clone()];
    assert_eq!(draw(at_limit), 0, "point 512 is drawn");
    let over = alloc::vec![line(512), big];
    assert_eq!(draw(over), 15, "point 513 is not drawn");
}

#[test]
fn a_short_text_is_one_line_in_the_largest_font() {
    assert_eq!(
        text_lines("Osiem."),
        (TEXT_FONTS[0], alloc::vec![String::from("Osiem.")])
    );
    let fb = answer("'style':'regular','answer':{'type':'text','text':'Osiem.'}");
    assert!(
        ink(&fb, (60, 400), (600, 730)) > 300,
        "left-aligned at the margin"
    );
    assert_eq!(ink(&fb, (400, 1868), (210, 1200)), 0);
}

#[test]
fn a_text_of_200_characters_wraps_to_at_most_4_lines() {
    let words = "Pająki mają osiem nóg, a owady mają sześć nóg. ".repeat(5);
    let long: String = words.chars().take(200).collect();
    let long = long.trim_end();
    assert!(long.chars().count() >= 199, "{long}");
    let (font, lines) = text_lines(long);
    assert!((2..=4).contains(&lines.len()), "{lines:?}");
    assert_eq!(lines.join(" "), long);
    assert!(lines.iter().all(|l| text::measure(font, l) <= TEXT_W));
    let fb = answer(&format!("'answer':{{'type':'text','text':'{long}'}}"));
    assert!(ink(&fb, (60, 1812), (210, 1200)) > 5000);
}

#[test]
fn a_text_that_does_not_fit_has_an_ellipsis_at_the_end_of_line_4() {
    let wide = "WWWWWWW ".repeat(25);
    let (font, lines) = text_lines(wide.trim_end());
    assert_eq!(font, TEXT_FONTS[TEXT_FONTS.len() - 1]);
    assert_eq!(lines.len(), 4);
    assert!(lines[3].ends_with(text::ELLIPSIS), "{lines:?}");
    assert!(lines.iter().all(|l| text::measure(font, l) <= TEXT_W));
}

/// The drawing of a `number` answer with the shapes `json` (JSON with `'`).
fn drawing(json: &str) -> Drawing {
    let (_, answer) = parsed(&format!(
        "'answer':{{'type':'number','value':'1','drawing':{{'shapes':[{json}]}}}}"
    ));
    let Answer::Number {
        drawing: Some(drawing),
        ..
    } = answer
    else {
        panic!("the drawing is dropped");
    };
    drawing
}

/// Draws the shapes (JSON with `'`) in a 200 x 200 area at (100, 100) of a white frame.
fn shapes(json: &str) -> Frame {
    let mut fb = FrameBuffer::new_boxed();
    let _ = fb.clear(Gray4::WHITE);
    draw_drawing(
        &mut fb,
        Area {
            x: 100,
            y: 100,
            w: 200,
            h: 200,
        },
        &drawing(json),
    );
    fb
}

/// The lumas at canvas points of [`shapes`] (5 canvas units per pixel).
fn at<const N: usize>(fb: &Frame, points: [(u16, u16); N]) -> [u8; N] {
    points.map(|(x, y)| luma(fb, 100 + x / 5, 100 + y / 5))
}

#[test]
fn circles_and_rects_have_a_fill_and_a_stroke() {
    let fb = shapes("{'kind':'circle','x':500,'y':500,'r':300,'fill':'light'}");
    assert_eq!(at(&fb, [(500, 500), (800, 500), (900, 500)]), [10, 0, 15]);
    let fb = shapes("{'kind':'rect','x':100,'y':200,'w':600,'h':400,'stroke':'dark'}");
    assert_eq!(
        at(&fb, [(102, 400), (400, 202), (400, 400), (50, 400)]),
        [5, 5, 15, 15]
    );
}

#[test]
fn lines_are_open_and_concave_polygons_fill_only_their_inside() {
    let fb = shapes("{'kind':'line','points':[[100,100],[900,100],[900,900]],'width':40}");
    assert_eq!(at(&fb, [(500, 100), (900, 500), (500, 500)]), [0, 0, 15]);
    let fb = shapes(
        "{'kind':'polygon','points':[[100,100],[900,100],[900,900],[500,300],[100,900]],\
         'fill':'dark','stroke':'white'}",
    );
    assert_eq!(at(&fb, [(500, 200), (500, 700), (300, 100)]), [5, 15, 15]);
}

#[test]
fn arcs_go_clockwise_from_12_o_clock_and_can_pass_it() {
    let arc = |start: u16, end: u16| {
        shapes(&format!(
            "{{'kind':'arc','x':500,'y':500,'r':300,'start':{start},'end':{end},'width':40}}"
        ))
    };
    let (top, right_low, bottom, left_low) = ((500, 200), (712, 712), (500, 800), (288, 712));
    assert_eq!(at(&arc(90, 180), [right_low, top, left_low]), [0, 15, 15]);
    assert_eq!(at(&arc(270, 90), [top, bottom]), [0, 15]);
    assert!(arc(90, 90).bytes().iter().all(|&b| b == 0xFF));
}

#[test]
fn shapes_are_drawn_in_order_and_stay_in_the_area() {
    let fb = shapes(
        "{'kind':'circle','x':0,'y':0,'r':1000,'fill':'black'},\
         {'kind':'rect','x':0,'y':0,'w':500,'h':500,'fill':'white','stroke':'white'}",
    );
    assert_eq!(at(&fb, [(250, 250), (600, 300)]), [15, 0]);
    let outside = [(99, 150), (150, 99), (300, 150), (150, 300)].map(|(x, y)| luma(&fb, x, y));
    assert_eq!(outside, [15; 4]);
}

#[test]
fn a_polygon_at_the_point_limit_fills_the_drawing_area_fast() {
    extern crate std;
    // A square, 128 points on each side.
    let corner = |k: u16, i: u16| match k {
        0 => (100 + 6 * i, 100),
        1 => (868, 100 + 6 * i),
        2 => (868 - 6 * i, 868),
        _ => (100, 868 - 6 * i),
    };
    let points = (0..4)
        .flat_map(|k| (0..128).map(move |i| corner(k, i)))
        .map(|(x, y)| format!("[{x},{y}]"))
        .collect::<alloc::vec::Vec<_>>()
        .join(",");
    let drawing = drawing(&format!(
        "{{'kind':'polygon','points':[{points}],'fill':'dark'}}"
    ));
    let mut fb = FrameBuffer::new_boxed();
    let start = std::time::Instant::now();
    draw_drawing(&mut fb, DRAWING, &drawing);
    assert!(
        start.elapsed() < core::time::Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
    let (x, y) = (DRAWING.x, DRAWING.y);
    assert_eq!(luma(&fb, x + 425, y + 425), 5, "inside");
    assert_eq!(luma(&fb, x + 85, y + 425), 0, "the left edge");
    assert_eq!(luma(&fb, x + 40, y + 425), 15, "outside");
}

#[test]
fn an_arc_outside_the_contract_limits_draws_nothing_and_does_not_panic() {
    use crate::ask::contract::{Geometry, Grey, Shape};
    let geometry = Geometry::Arc {
        x: 500,
        y: 500,
        r: 300,
        start: 400,
        end: 10,
        width: 40,
    };
    let shapes = alloc::vec![Shape {
        geometry,
        fill: None,
        stroke: Grey::Black,
    }];
    let mut fb = FrameBuffer::new_boxed();
    let _ = fb.clear(Gray4::WHITE);
    draw_drawing(&mut fb, DRAWING, &Drawing { shapes });
    assert!(fb.bytes().iter().all(|&b| b == 0xFF));
}

/// The answer screen of a chart (JSON with `'`) with the labels `l1`, `l2`, ... for `values`.
fn chart(kind: &str, values: &[&str], more: &str) -> Frame {
    let labels = (1..=values.len())
        .map(|i| format!("'l{i}'"))
        .collect::<alloc::vec::Vec<_>>()
        .join(",");
    answer(&format!(
        "'style':'regular','answer':{{'type':'chart','kind':'{kind}','labels':[{labels}],\
         'values':[{}]{more}}}",
        values.join(",")
    ))
}

#[test]
fn the_scale_puts_the_largest_value_at_the_top_and_zero_at_the_bottom() {
    let s = Scale::new(&[2.0, 0.5, 4.0]);
    assert_eq!((s.y(4.0), s.y(0.0), s.y(2.0)), (PLOT_TOP, PLOT_BOTTOM, 660));
    let s = Scale::new(&[-2.0, 2.0]);
    assert_eq!(
        (s.y(2.0), s.y(0.0), s.y(-2.0)),
        (PLOT_TOP, 660, PLOT_BOTTOM)
    );
    let s = Scale::new(&[-1.0, -3.0]);
    assert_eq!((s.y(0.0), s.y(-3.0)), (PLOT_TOP, PLOT_BOTTOM));
    let s = Scale::new(&[0.0, 0.0]);
    assert_eq!((s.y(0.0), s.y(1.0)), (PLOT_BOTTOM, PLOT_TOP));
    let s = Scale::new(&[1e300, -1e300]);
    assert_eq!((s.y(1e300), s.y(-1e300)), (PLOT_TOP, PLOT_BOTTOM));
}

#[test]
fn values_use_a_decimal_comma_a_minus_sign_and_at_most_2_decimals() {
    let text = [2.5, -3.0, 1.0 / 3.0, -0.001, 1200.0, 1e20].map(value_text);
    let big = "100000000000000000000";
    assert_eq!(text, ["2,5", "−3", "0,33", "0", "1200", big]);
}

#[test]
fn a_bar_chart_with_2_points_has_2_wide_bars_on_the_zero_line() {
    let fb = chart("bar", &["1", "2"], "");
    let (left, right) = (60 + 876 / 2, 60 + 876 * 3 / 2);
    assert_eq!(luma(&fb, left, 800), 0);
    assert_eq!(luma(&fb, left, 600), 15, "half height");
    assert_eq!(luma(&fb, right, 400), 0);
    assert_eq!(luma(&fb, 936, 800), 15, "the gap between the bars");
    assert_eq!(luma(&fb, 936, 939), 0, "the zero line");
    assert!(ink(&fb, (400, 600), (1040, 1110)) > 100, "the label");
    assert!(ink(&fb, (400, 600), (560, 655)) > 100, "the value");
}

#[test]
fn a_bar_chart_with_12_points_shows_all_bars_labels_and_values() {
    let values = [
        "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12",
    ];
    let fb = chart("bar", &values, "");
    for i in 0..12 {
        let x = 60 + 146 * i + 73;
        assert_eq!(luma(&fb, x, 930), 0, "bar {i}");
        assert!(ink(&fb, (x - 70, x + 70), (1040, 1110)) > 50, "label {i}");
    }
    assert!(ink(&fb, (1739, 1812), (300, 375)) > 50, "the value 12");
}

#[test]
fn negative_bars_go_down_from_the_zero_line() {
    let fb = chart("bar", &["2", "-2"], "");
    let (left, right) = (60 + 876 / 2, 60 + 876 * 3 / 2);
    assert_eq!((luma(&fb, left, 500), luma(&fb, left, 800)), (0, 15));
    assert_eq!((luma(&fb, right, 500), luma(&fb, right, 800)), (15, 0));
    assert_eq!(luma(&fb, 936, 659), 0, "the zero line");
    assert!(
        ink(&fb, (right - 100, right + 100), (945, 1000)) > 100,
        "−2 under the bar"
    );
}

#[test]
fn the_highlight_is_light_grey_with_a_black_outline_and_the_unit_is_at_the_top() {
    let fb = chart("bar", &["4", "4"], ",'unit':'mm','highlight':1");
    let right = 60 + 876 * 3 / 2;
    assert_eq!(luma(&fb, 60 + 876 / 2, 700), 0);
    assert_eq!(luma(&fb, right, 700), 10);
    assert_eq!(luma(&fb, right - 876 * 3 / 10 + 2, 700), 0, "the outline");
    assert!(ink(&fb, (60, 200), (215, 290)) > 100, "the unit");
    assert_eq!(
        ink(&chart("bar", &["4", "4"], ""), (60, 200), (215, 290)),
        0
    );
}

#[test]
fn a_line_chart_joins_the_points_and_marks_the_highlight() {
    let fb = chart(
        "line",
        &["0", "2", "0"],
        ",'highlight':1,'caption':'Szczyt.'",
    );
    let (mid, top) = (60 + 584 * 3 / 2, u16::try_from(PLOT_TOP).unwrap());
    assert_eq!(luma(&fb, mid, top), 10, "the highlight");
    assert_eq!(luma(&fb, mid, top + 24), 0, "its outline");
    assert_eq!(luma(&fb, (60 + 292 + mid) / 2, 660), 0, "the line");
    assert_eq!(luma(&fb, mid, 800), 15, "no bar");
    assert!(ink(&fb, (500, 1372), (1120, 1200)) > 100, "the caption");
}
