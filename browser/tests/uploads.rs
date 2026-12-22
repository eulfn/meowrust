//! `<input type=file>`, tried on the engine itself: what the page and the site get of the files the user chose.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use dpi::PhysicalSize;
use servo::{
    DevicePoint, EmbedderControl, EventLoopWaker, InputEvent, JSValue, LoadStatus, MouseButton,
    MouseButtonAction, MouseButtonEvent, MouseMoveEvent, RenderingContext, ServoBuilder,
    SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate,
};
use url::Url;

struct NoWaker;

impl EventLoopWaker for NoWaker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(NoWaker)
    }

    fn wake(&self) {}
}

/// The user in front of the file chooser: `None` presses "cancel".
#[derive(Default)]
struct User(RefCell<Option<Vec<PathBuf>>>);

impl WebViewDelegate for User {
    fn show_embedder_control(&self, _: WebView, control: EmbedderControl) {
        if let EmbedderControl::FilePicker(mut picker) = control {
            match &*self.0.borrow() {
                Some(files) => {
                    picker.select(files);
                    picker.submit();
                },
                None => picker.dismiss(),
            }
        }
    }
}

/// Writes down every event with the number of files, and whether the row beside the button got wider for a long name.
/// Its handler also makes the input new, which is how pages forget a choice.
const PAGE: &str = "<!doctype html><body style='margin:0'><input type=file><script>
    const input = document.querySelector('input'), said = [], empty = input.offsetWidth;
    const say = what => said.push(`${what} ${input.files.length} ${input.offsetWidth > empty ? 'named' : 'empty'}`);
    input.oncancel = () => say('cancel');
    input.onchange = async () => {
        say('change');
        const text = await input.files[0].text();
        input.type = 'text';
        input.type = 'file';
        say(text);
    };
</script>";

#[test]
fn a_page_gets_the_files_the_user_chose_and_shows_their_name() {
    let folder = env::temp_dir().join(format!("meowrust-uploads-{}", process::id()));
    fs::create_dir_all(&folder).unwrap();
    let page = folder.join("page.html");
    let file = folder.join("a name that is much longer than no file.txt");
    fs::write(&page, PAGE).unwrap();
    fs::write(&file, "read").unwrap();

    meowrust::init_crypto();
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(900, 300)).unwrap());
    context.make_current().unwrap();
    let servo = ServoBuilder::default()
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
    let user = Rc::new(User::default());
    let tab = WebViewBuilder::new(&servo, context)
        .url(Url::from_file_path(&page).unwrap())
        .delegate(user.clone())
        .build();
    assert!(spin(10_000, &|| tab.load_status() == LoadStatus::Complete));

    let said = || {
        let answer = Rc::new(RefCell::new(None));
        let read = answer.clone();
        tab.evaluate_javascript("said.join()", move |value| *read.borrow_mut() = Some(value));
        spin(3000, &|| answer.borrow().is_some());
        match answer.take() {
            Some(Ok(JSValue::String(text))) => text,
            other => format!("{other:?}"),
        }
    };
    let choose = |files: Option<&PathBuf>| {
        *user.0.borrow_mut() = files.map(|file| vec![file.clone()]);
        tab.paint();
        let button = DevicePoint::new(30.0, 12.0).into();
        tab.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(button)));
        for action in [MouseButtonAction::Down, MouseButtonAction::Up] {
            let press = MouseButtonEvent::new(action, MouseButton::Primary, button);
            tab.notify_input_event(InputEvent::MouseButton(press));
        }
        spin(1000, &|| false);
    };

    choose(None);
    assert_eq!(said(), "cancel 0 empty");
    choose(Some(&file));
    assert_eq!(said(), "cancel 0 empty,change 1 named,read 0 empty");
    fs::remove_dir_all(&folder).unwrap();
}
