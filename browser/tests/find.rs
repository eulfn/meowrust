//! Find in page (D605): the script of `src/find.rs` in a page of the engine.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use dpi::PhysicalSize;
use meowrust::find::question;
use servo::{
    EventLoopWaker, JSValue, LoadStatus, RenderingContext, ServoBuilder, SoftwareRenderingContext,
    WebViewBuilder,
};
use url::Url;

struct NoWaker;

impl EventLoopWaker for NoWaker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(NoWaker)
    }

    fn wake(&self) {}
}

/// Four times "needle" to find, and many that are not on the page or not in one line.
const PAGE: &str = "<!doctype html><style>p { margin: 0; font: 16px/20px monospace }</style>
<body><script>const needle = 'needle'</script><p id=a>One Needle, and a nee<b>dle</b> in \"two\" parts</p><p>ends with nee</p>
<p>dle begins</p><p style='display:none'>needle</p><p style='visibility:hidden'>needle</p><textarea>needle</textarea>
<p>nee<br>dle</p><p style='height:2000px'></p><pre id=far>far   NEEDLE\nhere</pre>
<div id=box style='height:60px; overflow:auto'><p style='height:500px'></p><p>a [needle] (x)</p></div><p style='height:900px'></p>";

#[test]
fn a_text_is_found_where_a_person_sees_it() {
    let page = env::temp_dir().join(format!("meowrust-find-{}.html", process::id()));
    fs::write(&page, PAGE).unwrap();
    meowrust::init_crypto();
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(600, 300)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .event_loop_waker(Box::new(NoWaker))
        .build();
    let spin = |done: &dyn Fn() -> bool| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) && !done() {
            servo.spin_event_loop();
            thread::sleep(Duration::from_millis(1));
        }
        assert!(done());
    };
    let tab = WebViewBuilder::new(&servo, context.clone())
        .url(Url::from_file_path(&page).unwrap())
        .build();
    spin(&|| tab.load_status() == LoadStatus::Complete);

    let ask = |script: &str| {
        let answer = Rc::new(RefCell::new(None));
        let read = answer.clone();
        tab.evaluate_javascript(script, move |value| *read.borrow_mut() = Some(value));
        spin(&|| answer.borrow().is_some());
        answer.take().unwrap().unwrap()
    };
    let find = |text: &str, step: i8| match ask(&question(text, step)) {
        JSValue::Array(said) => match said[..] {
            [JSValue::Number(which), JSValue::Number(of)] => (which as u32, of as u32),
            _ => panic!("{said:?}"),
        },
        other => panic!("{other:?}"),
    };
    let selected = || match ask("String(getSelection())") {
        JSValue::String(text) => text,
        other => panic!("{other:?}"),
    };
    // Whether the match can be seen, in the window and in the box it may be in.
    let in_view = || {
        ask("(() => {
            const { top, bottom } = getSelection().getRangeAt(0).getBoundingClientRect(), view = box.getBoundingClientRect();
            const inBox = !box.contains(getSelection().anchorNode) || (top >= view.top && bottom <= view.bottom);
            return bottom > top && top >= 0 && bottom <= innerHeight && inBox;
        })()") == JSValue::Boolean(true)
    };

    ask("far.textContent = '\\n'.repeat(60) + far.textContent");
    // The same match while more of it is typed, then on and round, and back.
    assert_eq!((find("needle", 0), selected()), ((1, 4), "Needle".into()));
    assert_eq!(find("needle, and", 0), (1, 1));
    assert_eq!(find("needle", 0), (1, 4));
    assert_eq!((find("needle", 1), selected()), ((2, 4), "needle".into()));
    assert!(in_view());
    assert_eq!((find("needle", 1), selected()), ((3, 4), "NEEDLE".into()));
    assert!(in_view(), "far down, and deep in one text");
    assert_eq!((find("needle", 1), in_view()), ((4, 4), true));
    assert_eq!((find("needle", 1), in_view()), ((1, 4), true));
    assert_eq!((find("needle", -1), in_view()), ((4, 4), true));
    assert_eq!(find("needle", -1), (3, 4));

    // Spaces as they are seen, signs that mean something in a pattern or a script, and what is not there.
    assert_eq!(find("far needle here", 0), (1, 1));
    assert_eq!(find("[needle] (", 0), (1, 1));
    assert_eq!(find("in \"two\"", 0), (1, 1));
    assert_eq!(find("ends with needle", 0), (0, 0));
    assert_eq!((find("nowhere", 1), selected()), ((0, 0), String::new()));

    // With nothing selected, from what is in the window on.
    ask("getSelection().removeAllRanges(), far.scrollIntoView()");
    assert_eq!(find("needle", 0), (3, 4));
    fs::remove_file(&page).unwrap();
}
