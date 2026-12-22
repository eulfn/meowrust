//! Menus, editable boxes and the clipboard, tried on the engine itself. The clipboard is one of the test's own.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use dpi::PhysicalSize;
use servo::{
    ClipboardDelegate, DevicePoint, EmbedderControl, EmbedderControlId, EventLoopWaker, InputEvent,
    JSValue, Key, KeyState, KeyboardEvent, LoadStatus, Modifiers, MouseButton, MouseButtonAction,
    MouseButtonEvent, MouseMoveEvent, NamedKey, Preferences, RenderingContext, SelectElement,
    ServoBuilder, SoftwareRenderingContext, StringRequest, WebView, WebViewBuilder,
    WebViewDelegate,
};
use url::Url;

struct NoWaker;

impl EventLoopWaker for NoWaker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(NoWaker)
    }

    fn wake(&self) {}
}

/// The menu on the screen, and the clipboard.
#[derive(Default)]
struct Desk {
    menu: RefCell<Option<SelectElement>>,
    clipboard: RefCell<String>,
    reads: Cell<usize>,
}

impl WebViewDelegate for Desk {
    fn show_embedder_control(&self, _: WebView, control: EmbedderControl) {
        if let EmbedderControl::SelectElement(menu) = control {
            *self.menu.borrow_mut() = Some(menu);
        }
    }

    fn hide_embedder_control(&self, _: WebView, id: EmbedderControlId) {
        self.menu.borrow_mut().take_if(|menu| menu.id() == id);
    }
}

impl ClipboardDelegate for Desk {
    fn get_text(&self, _: WebView, request: StringRequest) {
        self.reads.set(self.reads.get() + 1);
        request.success(self.clipboard.borrow().clone());
    }

    fn set_text(&self, _: WebView, text: String) {
        *self.clipboard.borrow_mut() = text;
    }
}

const PAGE: &str = "<!doctype html><style>body > * { position: absolute; left: 0; width: 200px; height: 30px; margin: 0 }</style>
<body><select style='top:0'><option>one<option>two</select><div contenteditable style='top:50px'></div>
<button style='top:100px'>copy</button><p style='top:150px'>text</p><script>
    const [menu, box, button] = document.body.children, said = [], clipboard = navigator.clipboard;
    const note = (what, promise) => promise.then(() => said.push(what), error => said.push(`${what} ${error.name}`));
    note('write', clipboard.writeText('unasked'));
    note('read', clipboard.readText());
    button.onclick = () => { note('write', clipboard.writeText('a button')); note('read', clipboard.readText()); };
</script>";

#[test]
fn menus_open_at_once_and_an_editable_box_takes_text_and_paste() {
    let page = env::temp_dir().join(format!("meowrust-controls-{}.html", process::id()));
    fs::write(&page, PAGE).unwrap();
    meowrust::init_crypto();
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(900, 300)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
        .preferences(Preferences {
            dom_exec_command_enabled: true,
            dom_async_clipboard_enabled: true,
            ..Default::default()
        })
        .event_loop_waker(Box::new(NoWaker))
        .build();
    let spin = |for_ms: u64, done: &dyn Fn() -> bool| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(for_ms) && !done() {
            servo.spin_event_loop();
            thread::sleep(Duration::from_millis(1));
        }
        done()
    };
    let desk = Rc::new(Desk::default());
    let tab = WebViewBuilder::new(&servo, context)
        .url(Url::from_file_path(&page).unwrap())
        .delegate(desk.clone())
        .clipboard_delegate(desk.clone())
        .build();
    assert!(spin(10_000, &|| tab.load_status() == LoadStatus::Complete));

    let ask = |script: &str| {
        let answer = Rc::new(RefCell::new(None));
        let read = answer.clone();
        tab.evaluate_javascript(script, move |value| *read.borrow_mut() = Some(value));
        spin(3000, &|| answer.borrow().is_some());
        match answer.take() {
            Some(Ok(JSValue::String(text))) => text,
            other => format!("{other:?}"),
        }
    };
    let click = |y: f32| {
        tab.paint();
        let point = DevicePoint::new(30.0, y).into();
        tab.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(point)));
        for action in [MouseButtonAction::Down, MouseButtonAction::Up] {
            let press = MouseButtonEvent::new(action, MouseButton::Primary, point);
            tab.notify_input_event(InputEvent::MouseButton(press));
        }
        spin(500, &|| false);
    };
    let press = |key: Key, modifiers: Modifiers| {
        for state in [KeyState::Down, KeyState::Up] {
            let mut event = KeyboardEvent::from_state_and_key(state, key.clone());
            event.event.modifiers = modifiers;
            tab.notify_input_event(InputEvent::Keyboard(event));
        }
        spin(300, &|| false);
    };
    let ctrl = |letter: &str| press(Key::Character(letter.into()), Modifiers::CONTROL);
    let menu_is_open = || desk.menu.borrow().is_some();

    // Without a click a page neither writes nor reads.
    assert_eq!(
        ask("said.join()"),
        "write NotAllowedError,read NotAllowedError"
    );
    assert_eq!(*desk.clipboard.borrow(), "");

    click(12.0);
    assert!(menu_is_open(), "the first click opens the menu");
    let mut menu = desk.menu.take().unwrap();
    menu.select(vec![1]);
    menu.submit();
    spin(300, &|| false);
    assert_eq!(ask("menu.value"), "two");
    press(Key::Named(NamedKey::ArrowDown), Modifiers::empty());
    assert!(menu_is_open(), "a key opens it");
    click(65.0);
    assert!(!menu_is_open(), "it goes when the page moves on");

    press(Key::Character("a".into()), Modifiers::empty());
    *desk.clipboard.borrow_mut() = "bc".into();
    ctrl("v");
    assert_eq!(ask("box.textContent"), "abc");
    ctrl("a");
    ctrl("x");
    assert_eq!(ask("box.textContent"), "");
    assert_eq!(*desk.clipboard.borrow(), "abc");

    // Text that is not in such a box stays.
    let reads = desk.reads.get();
    click(115.0);
    assert_eq!(*desk.clipboard.borrow(), "a button");
    assert_eq!(
        ask("said.slice(2).sort().join()"),
        "read NotAllowedError,write"
    );
    assert_eq!(desk.reads.get(), reads);
    ask("getSelection().selectAllChildren(document.querySelector('p'))");
    ctrl("x");
    assert_eq!(ask("document.querySelector('p').textContent"), "text");
    fs::remove_file(&page).unwrap();
}
