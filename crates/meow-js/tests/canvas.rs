//! `<canvas>` 2D drawing (D376): `getContext("2d")` draws into the canvas's own pixels — rectangles,
//! paths, arcs, transforms, gradients, other canvases, pixel reads and writes, PNG export — and those
//! pixels become the canvas element's image, which is what the painter draws on screen.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::start;

/// Runs `script` on a page with one 300x150 canvas `#c`, and answers the page and `#o`'s text.
fn run(script: &str) -> (BaseDocument, String) {
    let url = "http://127.0.0.1:1/page.html";
    let html = format!(
        r#"<canvas id="c"></canvas><p id="o">waiting</p><script>
          function out(t) {{ document.getElementById("o").textContent = String(t); }}
          var c = document.getElementById("c");
          function px(ctx, x, y) {{ return Array.from(ctx.getImageData(x, y, 1, 1).data).join(","); }}
          try {{ {script} }} catch (e) {{ out("threw " + e.name + ": " + e.message); }}
        </script>"#
    );
    let mut doc = HtmlDocument::from_html(
        &html,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = start(&mut doc, Some(url));
    assert!(errors.is_empty(), "{errors:?}");
    drop(js);
    let node = doc.get_element_by_id("o").expect("output");
    let text = doc.get_node(node).unwrap().text_content();
    (doc, text)
}

fn out(script: &str) -> String {
    run(script).1
}

#[test]
fn get_context_answers_one_2d_context_per_canvas() {
    assert_eq!(
        out(r##"
          var a = c.getContext("2d"), b = c.getContext("2d");
          out([a === b, a.canvas === c, a instanceof CanvasRenderingContext2D, String(c.getContext("webgl")), c.width, c.height].join(" "));
        "##),
        "true true true null 300 150"
    );
}

#[test]
fn rectangles_fill_clear_and_blend_with_global_alpha() {
    assert_eq!(
        out(r##"
          var ctx = c.getContext("2d");
          ctx.fillStyle = "#ff0000";
          ctx.fillRect(0, 0, 50, 50);
          var red = px(ctx, 10, 10);
          ctx.clearRect(5, 5, 10, 10);
          var cleared = px(ctx, 10, 10);
          ctx.globalAlpha = 0.5;
          ctx.fillStyle = "rgb(0, 0, 255)";
          ctx.fillRect(20, 20, 10, 10);
          out([red, cleared, px(ctx, 25, 25), px(ctx, 100, 100), ctx.fillStyle].join(" | "));
        "##),
        "255,0,0,255 | 0,0,0,0 | 127,0,128,255 | 0,0,0,0 | #0000ff"
    );
}

#[test]
fn paths_arcs_and_strokes_draw_where_they_should() {
    assert_eq!(
        out(r##"
          var ctx = c.getContext("2d");
          ctx.beginPath();
          ctx.arc(50, 50, 20, 0, Math.PI * 2);
          ctx.fillStyle = "lime";
          ctx.fill();
          ctx.beginPath();
          ctx.moveTo(100, 10);
          ctx.lineTo(200, 10);
          ctx.lineWidth = 4;
          ctx.strokeStyle = "black";
          ctx.stroke();
          out([px(ctx, 50, 50), px(ctx, 50, 25), px(ctx, 33, 33), px(ctx, 150, 10), px(ctx, 150, 20)].join(" | "));
        "##),
        "0,255,0,255 | 0,0,0,0 | 0,0,0,0 | 0,0,0,255 | 0,0,0,0"
    );
}

#[test]
fn transforms_move_drawing_and_restore_undoes_them() {
    assert_eq!(
        out(r##"
          var ctx = c.getContext("2d");
          ctx.fillStyle = "#00f";
          ctx.save();
          ctx.translate(100, 0);
          ctx.scale(2, 2);
          ctx.fillRect(0, 0, 10, 10);
          var m = ctx.getTransform();
          ctx.restore();
          ctx.fillRect(0, 100, 10, 10);
          out([px(ctx, 115, 15), px(ctx, 5, 5), px(ctx, 5, 105), m.a + "," + m.e, ctx.getTransform().a].join(" | "));
        "##),
        "0,0,255,255 | 0,0,0,0 | 0,0,255,255 | 2,100 | 1"
    );
}

#[test]
fn image_data_round_trips_and_png_export_is_a_png() {
    assert_eq!(
        out(r##"
          var ctx = c.getContext("2d");
          var img = ctx.createImageData(2, 1);
          img.data.set([10, 20, 30, 255, 200, 100, 50, 255]);
          ctx.putImageData(img, 7, 3);
          var made = new ImageData(new Uint8ClampedArray(4), 1, 1);
          var url = c.toDataURL();
          out([px(ctx, 7, 3), px(ctx, 8, 3), img.width + "x" + img.height, made.data.length, url.slice(0, 33)].join(" | "));
        "##),
        "10,20,30,255 | 200,100,50,255 | 2x1 | 4 | data:image/png;base64,iVBORw0KGgo"
    );
}

#[test]
fn gradients_and_drawing_another_canvas() {
    assert_eq!(
        out(r##"
          var ctx = c.getContext("2d");
          var g = ctx.createLinearGradient(0, 0, 100, 0);
          g.addColorStop(0, "#000");
          g.addColorStop(1, "#fff");
          ctx.fillStyle = g;
          ctx.fillRect(0, 0, 100, 10);
          var left = ctx.getImageData(1, 5, 1, 1).data[0], right = ctx.getImageData(98, 5, 1, 1).data[0];
          var other = document.createElement("canvas");
          other.width = 4; other.height = 4;
          var o = other.getContext("2d");
          o.fillStyle = "red";
          o.fillRect(0, 0, 4, 4);
          ctx.drawImage(other, 200, 100);
          ctx.drawImage(other, 0, 0, 2, 2, 250, 100, 20, 20);
          out([left < 20, right > 235, px(ctx, 202, 102), px(ctx, 260, 110), px(ctx, 275, 110)].join(" | "));
        "##),
        "true | true | 255,0,0,255 | 255,0,0,255 | 0,0,0,0"
    );
}

#[test]
fn conic_gradient_starts_at_three_oclock_and_turns_clockwise() {
    assert_eq!(
        out(r##"
          var ctx = c.getContext("2d");
          function draw(angle) {
            var g = ctx.createConicGradient(angle, 75.5, 75.5);
            g.addColorStop(0, "red");
            g.addColorStop(0.5, "#00ff00");
            g.addColorStop(0.99, "blue");
            ctx.fillStyle = g;
            ctx.fillRect(0, 0, 150, 150);
          }
          draw(0);
          // The colour at a point is the angle from the centre, and zero is three o'clock: right is
          // the red stop's end, and straight down — a quarter turn clockwise — is a mix of red and
          // green, not the green stop. A sample sits a fraction of a degree past the stop, so "red"
          // is red-dominant rather than exactly (255, 0, 0).
          function redAt(x, y) { var d = ctx.getImageData(x, y, 1, 1).data; return d[0] > 250 && d[1] < 5 && d[2] < 5; }
          function mixedAt(x, y) { var d = ctx.getImageData(x, y, 1, 1).data; return d[0] > 60 && d[0] < 200 && d[1] > 60 && d[1] < 200 && d[2] < 10; }
          var samples = ["start-red=" + redAt(145, 76), "quarter-mixed=" + mixedAt(75, 145)];
          draw(Math.PI / 2);
          // A start angle of a quarter turn puts the red stop straight down, so the right side is no
          // longer red.
          samples.push("turned-red=" + redAt(75, 145), "turned-right-red=" + redAt(145, 76));
          out(samples.join(" | "));
        "##),
        "start-red=true | quarter-mixed=true | turned-red=true | turned-right-red=false"
    );
}

#[test]
fn conic_single_stop_and_a_nonfinite_angle_throws() {
    assert_eq!(
        out(r#"
          var ctx = c.getContext("2d");
          var g = ctx.createConicGradient(0, 5, 5);
          g.addColorStop(0.4, "blue");
          ctx.fillStyle = g;
          ctx.fillRect(0, 0, 10, 10);
          var filled = px(ctx, 0, 0);
          // A gradient with nothing finite to put a start ray at is a mistake in the page's code, as
          // the other gradient constructors treat it, not a style that quietly draws nothing.
          var threw = [];
          for (var args of [[NaN, 0, 0], [0, Infinity, 0], []]) {
            try { ctx.createConicGradient.apply(ctx, args); threw.push("no throw"); }
            catch (e) { threw.push(e.name); }
          }
          out([filled, threw.join(", "), px(ctx, 0, 0)].join(" | "));
        "#),
        "0,0,255,255 | TypeError, TypeError, TypeError | 0,0,255,255"
    );
}

#[test]
fn radial_gradient_clamps_outside_the_circle() {
    assert_eq!(
        out(r#"
          var ctx = c.getContext("2d");
          var g = ctx.createRadialGradient(5.5, 5.5, 0, 5.5, 5.5, 4);
          g.addColorStop(0, "red");
          g.addColorStop(1, "blue");
          ctx.fillStyle = g;
          ctx.fillRect(0, 0, 12, 12);
          out([px(ctx, 5, 5), px(ctx, 10, 5)].join(" | "));
        "#),
        "255,0,0,255 | 0,0,255,255"
    );
}

#[test]
fn resizing_clears_the_bitmap_and_the_state() {
    assert_eq!(
        out(r##"
          var ctx = c.getContext("2d");
          ctx.fillStyle = "red";
          ctx.translate(5, 5);
          ctx.fillRect(0, 0, 10, 10);
          c.width = 40;
          out([c.width, c.height, px(ctx, 7, 7), ctx.fillStyle, ctx.getTransform().e, ctx.measureText("hello").width > 0].join(" | "));
        "##),
        "40 | 150 | 0,0,0,0 | #000000 | 0 | true"
    );
}

#[test]
fn the_pixels_become_the_canvas_elements_image() {
    let (doc, text) = run(r##"
      var ctx = c.getContext("2d");
      ctx.fillStyle = "#ff0000";
      ctx.fillRect(10, 10, 5, 5);
      out("drawn");
    "##);
    assert_eq!(text, "drawn");
    let id = doc.get_element_by_id("c").expect("canvas");
    let element = doc.get_node(id).unwrap().element_data().unwrap();
    let image = element
        .raster_image_data()
        .expect("the canvas has an image");
    assert_eq!((image.width, image.height), (300, 150));
    let bytes = image.data.as_ref();
    let at = (12 * 300 + 12) * 4;
    assert_eq!(&bytes[at..at + 4], &[255, 0, 0, 255]);
    assert_eq!(&bytes[0..4], &[0, 0, 0, 0]);
}

#[test]
fn a_canvas_past_the_size_cap_draws_nothing_and_stays_usable() {
    assert_eq!(
        out(r##"
          c.width = 100000; c.height = 100000;
          var ctx = c.getContext("2d");
          ctx.fillRect(0, 0, 10, 10);
          out([ctx !== null, px(ctx, 1, 1)].join(" | "));
        "##),
        "true | 0,0,0,0"
    );
}

#[test]
fn path2d_takes_svg_path_data_and_restore_drops_the_clip_and_the_style() {
    assert_eq!(
        out(r##"
          var ctx = c.getContext("2d");
          ctx.fillStyle = "#0f0";
          ctx.fill(new Path2D("M10 10 h20 v20 h-20 z"));
          ctx.fill(new Path2D("M100 50 a 10 10 0 1 0 0.01 0"));
          ctx.save();
          ctx.beginPath();
          ctx.rect(200, 0, 10, 10);
          ctx.clip();
          ctx.fillStyle = "#f00";
          ctx.fillRect(195, 0, 30, 30);
          ctx.restore();
          ctx.fillRect(250, 0, 5, 5);
          out([px(ctx, 20, 20), px(ctx, 35, 20), px(ctx, 100, 60), px(ctx, 205, 5), px(ctx, 215, 5), px(ctx, 252, 2)].join(" | "));
        "##),
        "0,255,0,255 | 0,0,0,0 | 0,255,0,255 | 255,0,0,255 | 0,0,0,0 | 0,255,0,255"
    );
}

#[test]
fn patterns_tile_a_canvas_and_follow_their_transform() {
    assert_eq!(
        out(r##"
          var ctx = c.getContext("2d");
          var tile = document.createElement("canvas");
          tile.width = 4; tile.height = 4;
          var t = tile.getContext("2d");
          t.fillStyle = "red"; t.fillRect(0, 0, 2, 4);
          t.fillStyle = "blue"; t.fillRect(2, 0, 2, 4);
          ctx.fillStyle = ctx.createPattern(tile, "repeat");
          ctx.fillRect(0, 0, 16, 16);
          var tiled = [px(ctx, 1, 1), px(ctx, 3, 1), px(ctx, 5, 1)];
          ctx.clearRect(0, 0, 300, 150);
          ctx.fillStyle = ctx.createPattern(tile, "no-repeat");
          ctx.fillRect(0, 0, 16, 16);
          var once = px(ctx, 5, 1);
          var big = ctx.createPattern(tile, "repeat");
          big.setTransform({ a: 2, b: 0, c: 0, d: 2, e: 0, f: 0 });
          ctx.fillStyle = big;
          ctx.fillRect(0, 20, 16, 16);
          out(tiled.concat([once, px(ctx, 5, 21), (function () { try { ctx.createPattern(tile, "sideways"); return "made"; } catch (e) { return e.name; } })()]).join(" | "));
        "##),
        "255,0,0,255 | 0,0,255,255 | 255,0,0,255 | 0,0,0,0 | 0,0,255,255 | SyntaxError"
    );
}

#[test]
fn points_are_tested_against_paths_and_strokes() {
    assert_eq!(
        out(r##"
          var ctx = c.getContext("2d");
          ctx.translate(10, 10);
          ctx.beginPath();
          ctx.rect(0, 0, 20, 20);
          ctx.rect(5, 5, 10, 10);
          var inside = ctx.isPointInPath(15, 15), outside = ctx.isPointInPath(5, 5);
          var evenodd = ctx.isPointInPath(20, 20, "evenodd"), nonzero = ctx.isPointInPath(20, 20);
          var p = new Path2D(); p.rect(0, 0, 10, 10);
          var viaPath = ctx.isPointInPath(p, 15, 15) + "," + ctx.isPointInPath(p, 5, 5);
          ctx.resetTransform();
          ctx.beginPath(); ctx.moveTo(0, 50); ctx.lineTo(100, 50); ctx.lineWidth = 10;
          out([inside, outside, evenodd, nonzero, viaPath, ctx.isPointInStroke(50, 53), ctx.isPointInStroke(50, 60)].join(" "));
        "##),
        "true false false true true,false true false"
    );
}

#[test]
fn shapes_text_and_images_cast_shadows() {
    assert_eq!(
        out(r##"
          var ctx = c.getContext("2d");
          ctx.shadowColor = "rgba(0, 0, 255, 1)";
          ctx.shadowOffsetX = 20;
          ctx.shadowOffsetY = 10;
          ctx.fillStyle = "red";
          ctx.fillRect(10, 10, 10, 10);
          var hard = [px(ctx, 15, 15), px(ctx, 35, 25), px(ctx, 45, 25)];
          ctx.clearRect(0, 0, 300, 150);
          ctx.shadowOffsetX = 0;
          ctx.shadowOffsetY = 0;
          ctx.shadowBlur = 10;
          ctx.fillRect(100, 50, 20, 20);
          var soft = ctx.getImageData(124, 60, 1, 1).data;
          var far = px(ctx, 150, 60);
          ctx.clearRect(0, 0, 300, 150);
          ctx.shadowBlur = 0;
          ctx.shadowOffsetX = 30;
          ctx.shadowColor = "transparent";
          ctx.fillRect(10, 10, 10, 10);
          var none = px(ctx, 45, 15);
          out(hard.concat([soft[2] > 0 && soft[3] > 0 && soft[3] < 255, far, none]).join(" | "));
        "##),
        "255,0,0,255 | 0,0,255,255 | 0,0,0,0 | true | 0,0,0,0 | 0,0,0,0"
    );
}

/// `save()` keeps the clip for `restore()`, and a clip is a mask the canvas's size (1 MiB at
/// 1024x1024): what the saved states hold is capped like the bitmaps are, so a page that clips and
/// saves in a loop cannot make them hold the canvas's size a thousand times over.
#[test]
fn saved_clips_are_capped_in_bytes() {
    let url = "http://127.0.0.1:1/page.html";
    let mut doc = HtmlDocument::from_html(
        r#"<canvas id="c" width="1024" height="1024"></canvas><script>
          var ctx = document.getElementById("c").getContext("2d");
          ctx.rect(0, 0, 10, 10);
          ctx.clip();
          for (var i = 0; i < 100; i++) ctx.save();
        </script>"#,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = start(&mut doc, Some(url));
    assert!(errors.is_empty(), "{errors:?}");
    let held = js.expect("engine").canvas_saved_clip_bytes();
    assert!(
        held <= 64 << 20,
        "100 saves of a 1 MiB clip hold {} MiB",
        held >> 20
    );
}

/// `ImageData`'s width and height are plain properties a page can rewrite: `putImageData` with a
/// forged size is refused, and its work is bounded by the canvas, not by the size the page claims.
#[test]
fn put_image_data_with_a_forged_size_is_refused_at_once() {
    let started = std::time::Instant::now();
    let got = out(r#"
        c.width = 1; c.height = 1;
        var ctx = c.getContext("2d");
        var im = new ImageData(1, 1);
        im.width = im.height = 4294967295;
        try { ctx.putImageData(im, 1e15, 0); out("done"); } catch (e) { out(e.name); }
    "#);
    let took = started.elapsed();
    assert_eq!(got, "RangeError");
    assert!(
        took < std::time::Duration::from_secs(1),
        "putImageData took {took:?}"
    );
}

/// Far-off coordinates read and write nothing and never overflow.
#[test]
fn image_data_at_far_off_coordinates_reads_and_writes_nothing() {
    let got = out(r#"
        var ctx = c.getContext("2d");
        var read = ctx.getImageData(1e300, 0, 2, 1).data.length;
        ctx.putImageData(new ImageData(2, 1), 1e300, 0);
        ctx.putImageData(new ImageData(2, 1), -1e300, -1e300);
        out(read + ":" + px(ctx, 0, 0));
    "#);
    assert_eq!(got, "8:0,0,0,0");
}

/// A shadowed draw blurs the whole canvas in Rust, where the script interrupt cannot stop it; each
/// call asks the deadline first, so a loop of them ends at the script's budget, not at its own count.
#[test]
fn a_loop_of_shadowed_draws_ends_at_the_script_budget() {
    let url = "http://127.0.0.1:1/page.html";
    let mut doc = HtmlDocument::from_html(
        r#"<canvas id="c" width="1024" height="1024"></canvas><script>
          var ctx = document.getElementById("c").getContext("2d");
          ctx.shadowColor = "black";
          ctx.shadowBlur = 50;
          for (var i = 0; i < 100000; i++) ctx.fillRect(0, 0, 10, 10);
        </script>"#,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let started = std::time::Instant::now();
    let (_js, errors) = start(&mut doc, Some(url));
    let took = started.elapsed();
    assert!(!errors.is_empty(), "the loop ran to its end in {took:?}");
    assert!(
        took < std::time::Duration::from_secs(10),
        "shadowed draws held the thread {took:?}"
    );
}
