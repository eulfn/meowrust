//! `<canvas>` text (D377): `fillText`/`strokeText` draw glyphs from the page's own fonts, laid out by
//! the same text engine as the page, and `measureText` answers that layout's width and metrics.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::start;

fn out(script: &str) -> String {
    let url = "http://127.0.0.1:1/page.html";
    let html = format!(
        r#"<canvas id="c" width="300" height="100"></canvas><p id="o">waiting</p><script>
          function out(t) {{ document.getElementById("o").textContent = String(t); }}
          var c = document.getElementById("c");
          var ctx = c.getContext("2d");
          // The ink's columns: the leftmost and rightmost x with any alpha in rows y0..y1.
          function ink(y0, y1) {{
            var d = ctx.getImageData(0, y0, c.width, y1 - y0).data, lo = -1, hi = -1;
            for (var i = 3; i < d.length; i += 4) if (d[i] > 0) {{
              var x = ((i - 3) / 4) % c.width;
              if (lo < 0 || x < lo) lo = x;
              if (x > hi) hi = x;
            }}
            return [lo, hi];
          }}
          try {{ {script} }} catch (e) {{ out("threw " + e.name + ": " + e.message); }}
        </script>"#
    );
    let mut doc: BaseDocument = HtmlDocument::from_html(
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
    doc.get_node(node).unwrap().text_content()
}

#[test]
fn fill_text_puts_ink_where_the_text_is() {
    let got = out(r##"
      ctx.font = "30px sans-serif";
      ctx.fillStyle = "#000";
      ctx.fillText("Hello", 20, 50);
      var row = ink(20, 60), above = ink(0, 15), below = ink(62, 100);
      var w = ctx.measureText("Hello").width;
      out([row[0] >= 20 && row[0] < 30, row[1] > 60 && row[1] <= 20 + w + 2, above[0], below[0]].join(" "));
    "##);
    assert_eq!(got, "true true -1 -1");
}

#[test]
fn measure_text_follows_the_text_and_the_font() {
    let got = out(r##"
      ctx.font = "20px sans-serif";
      var a = ctx.measureText("i").width, b = ctx.measureText("WWWW").width;
      ctx.font = "bold 40px serif";
      var big = ctx.measureText("WWWW");
      out([a > 0, b > a * 4, big.width > b * 1.5, big.actualBoundingBoxAscent > 20, big.fontBoundingBoxDescent > 0, ctx.font].join(" "));
    "##);
    assert_eq!(got, "true true true true true bold 40px serif");
}

#[test]
fn align_and_baseline_move_the_text() {
    let got = out(r##"
      ctx.font = "30px sans-serif";
      ctx.textAlign = "right";
      ctx.fillText("Hi", 150, 50);
      var right = ink(20, 60);
      ctx.clearRect(0, 0, 300, 100);
      ctx.textAlign = "center";
      ctx.textBaseline = "top";
      ctx.fillText("Hi", 150, 10);
      var top = ink(0, 9), mid = ink(10, 50), centre = ink(0, 100);
      out([right[1] <= 150, right[1] > 120, top[0], mid[0] > 0, centre[0] < 150 && centre[1] > 150].join(" "));
    "##);
    assert_eq!(got, "true true -1 true true");
}

#[test]
fn stroke_text_and_max_width_and_a_bad_font_is_ignored() {
    let got = out(r##"
      ctx.font = "40px sans-serif";
      ctx.font = "not a font";
      var kept = ctx.font;
      ctx.strokeStyle = "red";
      ctx.strokeText("O", 10, 60);
      var stroked = ink(20, 70)[0] >= 10;
      ctx.clearRect(0, 0, 300, 100);
      ctx.fillText("WWWWWWWW", 10, 60, 50);
      var squeezed = ink(20, 70);
      out([kept, stroked, squeezed[1] <= 61].join(" | "));
    "##);
    assert_eq!(got, "40px sans-serif | true | true");
}
