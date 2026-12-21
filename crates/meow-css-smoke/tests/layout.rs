//! Each case is a page fragment with one element `id=t` and the box (x, y, width, height) CSS says it
//! gets at an 800x600 viewport with no body margin. Expected values were derived by hand from the
//! specs before the first run, never copied from the engine. A case the engine gets wrong goes in
//! [`EXPECTED_FAILURES`] with the reason; the test fails only on a regression (a case not listed that
//! fails) and says so when a listed case starts passing.

use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;

struct Case {
    name: &'static str,
    html: &'static str,
    /// x, y, width, height of `#t`'s border box in page coordinates.
    expect: [f32; 4],
}

const fn c(name: &'static str, html: &'static str, expect: [f32; 4]) -> Case {
    Case { name, html, expect }
}

/// Cases the engine does not get right yet: (name, reason). Keep the reasons specific.
const EXPECTED_FAILURES: &[(&str, &str)] = &[];

const CASES: &[Case] = &[
    // --- box model ---
    c(
        "block_fills_width",
        r#"<div id=t style="height:50px"></div>"#,
        [0., 0., 800., 50.],
    ),
    c(
        "explicit_size",
        r#"<div id=t style="width:200px;height:100px"></div>"#,
        [0., 0., 200., 100.],
    ),
    c(
        "margin_offsets_box",
        r#"<div id=t style="margin:10px 20px;width:100px;height:40px"></div>"#,
        [20., 10., 100., 40.],
    ),
    c(
        "content_box_adds_padding_and_border",
        r#"<div id=t style="width:100px;height:50px;padding:10px;border:5px solid"></div>"#,
        [0., 0., 130., 80.],
    ),
    c(
        "border_box_includes_padding_and_border",
        r#"<div id=t style="box-sizing:border-box;width:100px;height:50px;padding:10px;border:5px solid"></div>"#,
        [0., 0., 100., 50.],
    ),
    c(
        "percent_padding_uses_container_width",
        r#"<div style="width:400px"><div id=t style="padding:10%"></div></div>"#,
        [0., 0., 400., 80.],
    ),
    // --- display ---
    c(
        "display_none_takes_no_space",
        r#"<div style="display:none;height:100px"></div><div id=t style="height:20px"></div>"#,
        [0., 0., 800., 20.],
    ),
    c(
        "display_block_on_a_span",
        r#"<span id=t style="display:block;height:30px"></span>"#,
        [0., 0., 800., 30.],
    ),
    c(
        "inline_block_keeps_its_size",
        r#"<div style="width:300px"><span id=t style="display:inline-block;width:100px;height:40px"></span></div>"#,
        [0., 0., 100., 40.],
    ),
    c(
        "inline_blocks_sit_side_by_side",
        r#"<div style="width:300px"><span style="display:inline-block;width:100px;height:40px"></span><span id=t style="display:inline-block;width:100px;height:40px"></span></div>"#,
        [100., 0., 100., 40.],
    ),
    // --- flexbox ---
    c(
        "flex_row_items_stretch",
        r#"<div style="display:flex;height:100px"><div style="width:100px"></div><div id=t style="width:100px"></div></div>"#,
        [100., 0., 100., 100.],
    ),
    c(
        "flex_row_gap",
        r#"<div style="display:flex;gap:20px;height:100px"><div style="width:100px"></div><div style="width:100px"></div><div id=t style="width:100px"></div></div>"#,
        [240., 0., 100., 100.],
    ),
    c(
        "flex_column_gap",
        r#"<div style="display:flex;flex-direction:column;gap:10px"><div style="height:50px"></div><div id=t style="height:50px"></div></div>"#,
        [0., 60., 800., 50.],
    ),
    c(
        "flex_grow_shares_space",
        r#"<div style="display:flex;width:400px;height:50px"><div style="flex:1"></div><div id=t style="flex:1"></div></div>"#,
        [200., 0., 200., 50.],
    ),
    c(
        "flex_justify_center",
        r#"<div style="display:flex;justify-content:center"><div id=t style="width:200px;height:50px"></div></div>"#,
        [300., 0., 200., 50.],
    ),
    c(
        "flex_align_items_center",
        r#"<div style="display:flex;align-items:center;height:100px"><div id=t style="width:60px;height:40px"></div></div>"#,
        [0., 30., 60., 40.],
    ),
    c(
        "flex_wrap_starts_a_new_line",
        r#"<div style="display:flex;flex-wrap:wrap;width:250px"><div style="width:100px;height:20px"></div><div style="width:100px;height:20px"></div><div id=t style="width:100px;height:20px"></div></div>"#,
        [0., 20., 100., 20.],
    ),
    // --- percentages ---
    c(
        "percent_width",
        r#"<div style="width:400px"><div id=t style="width:50%;height:10px"></div></div>"#,
        [0., 0., 200., 10.],
    ),
    c(
        "percent_height_of_a_fixed_parent",
        r#"<div style="width:100px;height:200px"><div id=t style="height:25%"></div></div>"#,
        [0., 0., 100., 50.],
    ),
    // --- margin collapsing ---
    c(
        "sibling_margins_collapse_to_the_larger",
        r#"<div style="height:50px;margin-bottom:30px"></div><div id=t style="height:50px;margin-top:20px"></div>"#,
        [0., 80., 800., 50.],
    ),
    c(
        "child_margin_collapses_through_parent",
        r#"<div id=t><div style="margin-top:40px;height:10px"></div></div>"#,
        [0., 40., 800., 10.],
    ),
    c(
        "padding_stops_margin_collapse",
        r#"<div id=t style="padding-top:1px"><div style="margin-top:40px;height:10px"></div></div>"#,
        [0., 0., 800., 51.],
    ),
    c(
        "overflow_hidden_contains_child_margin",
        r#"<div id=t style="overflow:hidden"><div style="margin-top:40px;height:10px"></div></div>"#,
        [0., 0., 800., 50.],
    ),
    // --- positioning ---
    c(
        "absolute_inside_relative",
        r#"<div style="position:relative;margin:30px 0 0 50px;width:300px;height:200px"><div id=t style="position:absolute;left:10px;top:20px;width:40px;height:40px"></div></div>"#,
        [60., 50., 40., 40.],
    ),
    c(
        "absolute_right_bottom",
        r#"<div style="position:relative;width:300px;height:200px"><div id=t style="position:absolute;right:0;bottom:0;width:50px;height:50px"></div></div>"#,
        [250., 150., 50., 50.],
    ),
    c(
        "absolute_is_out_of_flow",
        r#"<div style="position:absolute;height:100px;width:10px"></div><div id=t style="height:20px"></div>"#,
        [0., 0., 800., 20.],
    ),
    // --- overflow ---
    c(
        "overflow_hidden_keeps_fixed_height",
        r#"<div id=t style="height:50px;overflow:hidden"><div style="height:300px"></div></div>"#,
        [0., 0., 800., 50.],
    ),
    // --- text ---
    c(
        "text_align_center_inline_block",
        r#"<div style="width:400px;text-align:center"><span id=t style="display:inline-block;width:100px;height:20px"></span></div>"#,
        [150., 0., 100., 20.],
    ),
    c(
        "line_height_sets_one_line_height",
        r#"<div id=t style="line-height:40px;font-size:16px">x</div>"#,
        [0., 0., 800., 40.],
    ),
    c(
        "line_height_two_lines",
        r#"<div id=t style="line-height:20px;font-size:16px">a<br>b</div>"#,
        [0., 0., 800., 40.],
    ),
    // --- second set: grid, flex wrap/align, floats, text wrapping, min/max, box-sizing, fixed/sticky ---
    c(
        "grid_fixed_columns",
        r#"<div style="display:grid;grid-template-columns:100px 200px"><div style="height:50px"></div><div id=t style="height:50px"></div></div>"#,
        [100., 0., 200., 50.],
    ),
    c(
        "grid_fr_columns",
        r#"<div style="display:grid;grid-template-columns:1fr 3fr;width:400px"><div style="height:50px"></div><div id=t style="height:50px"></div></div>"#,
        [100., 0., 300., 50.],
    ),
    c(
        "grid_gap_rows_and_columns",
        r#"<div style="display:grid;grid-template-columns:100px 100px;gap:20px 10px"><div style="height:30px"></div><div style="height:30px"></div><div style="height:30px"></div><div id=t style="height:30px"></div></div>"#,
        [110., 50., 100., 30.],
    ),
    c(
        "grid_column_span",
        r#"<div style="display:grid;grid-template-columns:repeat(3,100px)"><div id=t style="grid-column:span 2;height:40px"></div></div>"#,
        [0., 0., 200., 40.],
    ),
    c(
        "grid_row_span",
        r#"<div style="display:grid;grid-template-columns:100px 100px;grid-template-rows:50px 50px"><div id=t style="grid-row:span 2"></div></div>"#,
        [0., 0., 100., 100.],
    ),
    c(
        "grid_explicit_placement",
        r#"<div style="display:grid;grid-template-columns:100px 100px;grid-template-rows:30px 30px"><div id=t style="grid-column:2;grid-row:2"></div></div>"#,
        [100., 30., 100., 30.],
    ),
    c(
        "grid_align_items_center",
        r#"<div style="display:grid;grid-template-columns:100px;grid-template-rows:100px;align-items:center"><div id=t style="height:40px"></div></div>"#,
        [0., 30., 100., 40.],
    ),
    c(
        "flex_wrap_row_gap",
        r#"<div style="display:flex;flex-wrap:wrap;gap:10px;width:250px"><div style="width:100px;height:20px"></div><div style="width:100px;height:20px"></div><div id=t style="width:100px;height:20px"></div></div>"#,
        [0., 30., 100., 20.],
    ),
    c(
        "flex_align_items_flex_end",
        r#"<div style="display:flex;align-items:flex-end;height:100px"><div id=t style="width:50px;height:30px"></div></div>"#,
        [0., 70., 50., 30.],
    ),
    c(
        "flex_align_self_overrides",
        r#"<div style="display:flex;align-items:flex-start;height:100px"><div id=t style="align-self:center;width:50px;height:20px"></div></div>"#,
        [0., 40., 50., 20.],
    ),
    c(
        "flex_items_shrink_equally",
        r#"<div style="display:flex;width:200px"><div style="width:150px;height:20px"></div><div id=t style="width:150px;height:20px"></div></div>"#,
        [100., 0., 100., 20.],
    ),
    c(
        "flex_basis_no_grow_no_shrink",
        r#"<div style="display:flex;width:400px"><div style="width:50px;height:20px"></div><div id=t style="flex:0 0 100px;height:20px"></div></div>"#,
        [50., 0., 100., 20.],
    ),
    c(
        "float_right",
        r#"<div style="width:400px"><div id=t style="float:right;width:100px;height:50px"></div></div>"#,
        [300., 0., 100., 50.],
    ),
    c(
        "float_clear_moves_below",
        r#"<div style="float:left;width:100px;height:50px"></div><div id=t style="clear:left;height:20px"></div>"#,
        [0., 50., 800., 20.],
    ),
    c(
        "floats_sit_side_by_side",
        r#"<div style="float:left;width:100px;height:50px"></div><div id=t style="float:left;width:100px;height:50px"></div>"#,
        [100., 0., 100., 50.],
    ),
    c(
        "float_does_not_move_a_following_block_box",
        r#"<div style="float:left;width:100px;height:50px"></div><div id=t style="height:20px"></div>"#,
        [0., 0., 800., 20.],
    ),
    c(
        "overflow_hidden_contains_a_float",
        r#"<div id=t style="overflow:hidden"><div style="float:left;width:100px;height:50px"></div></div>"#,
        [0., 0., 800., 50.],
    ),
    c(
        "text_wraps_each_word_in_a_1px_box",
        r#"<div id=t style="width:1px;line-height:20px;font-size:16px">aa bb cc</div>"#,
        [0., 0., 1., 60.],
    ),
    c(
        "short_text_fits_one_line",
        r#"<div id=t style="line-height:20px;font-size:16px">hello world</div>"#,
        [0., 0., 800., 20.],
    ),
    c(
        "nowrap_keeps_one_line",
        r#"<div id=t style="width:1px;white-space:nowrap;line-height:20px;font-size:16px">aa bb cc</div>"#,
        [0., 0., 1., 20.],
    ),
    c(
        "max_width_caps_width",
        r#"<div id=t style="width:500px;max-width:300px;height:10px"></div>"#,
        [0., 0., 300., 10.],
    ),
    c(
        "min_width_floors_width",
        r#"<div id=t style="width:100px;min-width:200px;height:10px"></div>"#,
        [0., 0., 200., 10.],
    ),
    c(
        "max_width_percent",
        r#"<div style="width:400px"><div id=t style="max-width:50%;height:10px"></div></div>"#,
        [0., 0., 200., 10.],
    ),
    c(
        "max_height_caps_height",
        r#"<div id=t style="height:100px;max-height:30px"></div>"#,
        [0., 0., 800., 30.],
    ),
    c(
        "border_box_percent_width",
        r#"<div style="width:400px"><div id=t style="box-sizing:border-box;width:50%;padding:10px;border:5px solid"></div></div>"#,
        [0., 0., 200., 30.],
    ),
    c(
        "flex_item_margins_do_not_collapse",
        r#"<div style="display:flex;flex-direction:column"><div style="height:50px;margin:20px 0"></div><div id=t style="height:50px;margin:20px 0"></div></div>"#,
        [0., 110., 800., 50.],
    ),
    c(
        "flex_container_stops_margin_collapse",
        r#"<div id=t style="display:flex;flex-direction:column"><div style="margin-top:40px;height:10px"></div></div>"#,
        [0., 0., 800., 50.],
    ),
    c(
        "fixed_is_placed_in_the_viewport",
        r#"<div style="margin:100px"><div id=t style="position:fixed;top:10px;left:20px;width:30px;height:30px"></div></div>"#,
        [20., 10., 30., 30.],
    ),
    c(
        "fixed_right_bottom_of_the_viewport",
        r#"<div id=t style="position:fixed;right:0;bottom:0;width:50px;height:50px"></div>"#,
        [750., 550., 50., 50.],
    ),
    c(
        "sticky_stays_in_flow_at_scroll_zero",
        r#"<div style="height:40px"></div><div id=t style="position:sticky;top:0;height:30px"></div>"#,
        [0., 40., 800., 30.],
    ),
];

fn measure(html: &str) -> Result<[f32; 4], String> {
    let page =
        format!("<!doctype html><style>html,body{{margin:0;padding:0}}</style><body>{html}</body>");
    let mut doc = HtmlDocument::from_html(&page, DocumentConfig::default());
    let mut viewport = doc.viewport().clone();
    viewport.window_size = (800, 600);
    doc.set_viewport(viewport);
    doc.resolve_at_time_origin();
    let id = doc.get_element_by_id("t").ok_or("no #t")?;
    let node = doc.get_node(id).ok_or("no node")?;
    let at = node.absolute_position(0.0, 0.0);
    let size = node.final_layout().size;
    Ok([at.x, at.y, size.width, size.height])
}

fn same(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 0.5)
}

/// Every length that reaches layout is held to stylo_taffy's 2^25 px clamp (Huge CSS lengths are
/// clamped before layout). These five page-controlled text lengths reached parley without it: an
/// inline-block's box came out at `f32::MAX` (3.4e38, text-indent, letter-spacing, line-height) or
/// 1e34 (font-size), which no later paint, scroll or hit-test arithmetic can hold.
#[test]
fn a_pages_huge_text_lengths_stay_inside_the_layout_clamp() {
    // A box is a clamped length plus one glyph advance and line rounding, so twice the clamp is the
    // bound; a value that skipped the clamp lands at 3.4e38 or 1e34, far outside it.
    const BOUND: f32 = 2.0 * 33_554_432.0;
    for (what, html) in [
        (
            "text-indent",
            r#"<span id=t style="display:inline-block;text-indent:1e308px">x</span>"#,
        ),
        (
            "letter-spacing",
            r#"<span id=t style="display:inline-block;letter-spacing:1e308px">x</span>"#,
        ),
        (
            "word-spacing",
            r#"<span id=t style="display:inline-block;white-space:nowrap;word-spacing:1e308px">x y</span>"#,
        ),
        (
            "font-size",
            r#"<span id=t style="display:inline-block;font-size:1e308px">x</span>"#,
        ),
        (
            "line-height",
            r#"<span id=t style="display:inline-block;line-height:1e308px">x</span>"#,
        ),
        (
            "line-height number",
            r#"<span id=t style="display:inline-block;font-size:1e308px;line-height:1e30">x</span>"#,
        ),
        (
            "vertical-align percentage",
            r#"<span id=t style="display:inline-block;font-size:1e308px;vertical-align:1e30%">x</span>"#,
        ),
    ] {
        let got = measure(html).unwrap();
        assert!(
            got.iter().all(|v| v.is_finite() && v.abs() <= BOUND),
            "{what}: {got:?} is outside twice the 2^25 px layout clamp"
        );
    }
}

#[test]
fn layout_matches_the_hand_derived_boxes() {
    assert_eq!(
        CASES.len(),
        60,
        "the smoke set is 60 cases (30 + 30 in css-smoke-2)"
    );
    for (name, _) in EXPECTED_FAILURES {
        assert!(
            CASES.iter().any(|c| c.name == *name),
            "unknown xfail {name}"
        );
    }
    let (mut regressions, mut fixed) = (vec![], vec![]);
    for case in CASES {
        let got = measure(case.html);
        let ok = got.as_ref().is_ok_and(|g| same(*g, case.expect));
        let listed = EXPECTED_FAILURES.iter().any(|(n, _)| *n == case.name);
        println!(
            "{:<44} {} got {:?} want {:?}",
            case.name,
            if ok { "ok  " } else { "FAIL" },
            got,
            case.expect
        );
        match (ok, listed) {
            (false, false) => regressions.push(format!(
                "{}: got {:?}, want {:?}",
                case.name, got, case.expect
            )),
            (true, true) => fixed.push(case.name),
            _ => {}
        }
    }
    if !fixed.is_empty() {
        println!("NOW PASSING, remove from EXPECTED_FAILURES: {fixed:?}");
    }
    assert!(
        regressions.is_empty(),
        "layout regressions:\n{}",
        regressions.join("\n")
    );
}
