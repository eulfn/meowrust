//! Menus, editable boxes, the clipboard, drawings and caches, tried on the engine itself. The clipboard is one of the test's
//! own.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use dpi::PhysicalSize;
use euclid::{Box2D, Size2D};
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

const PAGE: &str = "<!doctype html><style>body > * { position: absolute; left: 0; width: 200px; height: 30px; margin: 0 }
body { color: color(srgb 0 1 0); --c: #0f0;
--m: url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 3'%3E%3Cpath d='M0 0h5v3H0z'/%3E%3C/svg%3E\") } .c { fill: #0f0 }</style>
<body><select style='top:0'><option>one<option>two</select><div contenteditable style='top:50px'></div>
<button style='top:100px'>copy</button><input style='top:240px'><p style='top:150px'>text</p>
<svg xmlns='http://www.w3.org/2000/svg' @click='x' x-on:click='x' style='top:200px' viewBox='0 0 20 3'>
<path d='M0 0h10v3H0z' fill='#f00'/><g><path d='M10 0h10v3H10z' fill='#f00'/></g></svg>
<svg style='top:200px; left:300px' viewBox='0 0 20 3'><path d='M0 0h6v3H0z' fill='currentColor'/>
<path d='M7 0h6v3H7z' fill='var(--c)'/><path d='M14 0h6v3h-6z' class='c'/></svg>
<i style='top:200px; left:600px; background:#0f0; -webkit-mask:var(--m) 50px 0/100px 30px no-repeat'></i>
<i style='top:200px; left:220.2px; width:40px; background:#0f0; mask:var(--m) 0 0/100% 100%'></i>
<svg style='width:0; height:0'><g id='itself'><use href='#itself' /><path d='M0 0h5v5H0z'/></g>
<g id='inner'><use href='#part' x='20' /></g></svg><svg style='width:0; height:0'><path id='part' d='M0 0h20v20H0z' fill='#0f0'/></svg>
<svg style='top:200px; left:500px; width:40px' viewBox='0 0 40 30'><use href='#itself' x='99' /><use href='#inner' /></svg>
<svg style='top:213px; left:810px; width:80px; height:40px' viewBox='-10 0 80 40'><foreignObject x=0 y=0 width=40 height=40
mask='url(#round)'><div style='height:40px; background:#00f'></div></foreignObject><rect x=45 y=0 width=20 height=20 fill='#f00'
mask='url(#round)'/></svg>
<svg style='top:200px; left:270px; width:20px' viewBox='0 0 20 30'><style>.own { fill: #f0f }</style><path class='own' d='M0 0h10v30H0z'/>
<path class='own' style='fill:var(--c)' d='M10 0h10v30H10z'/></svg><script>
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
    let tab = WebViewBuilder::new(&servo, context.clone())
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

    // An editor that writes the text itself, as Discord's does: it cancels what the browser would do and takes the event's word.
    ask("window.told = [], window.tell = event => {
        const { type, inputType, data, dataTransfer, isTrusted } = event, pasted = dataTransfer && dataTransfer.getData('text/plain');
        told.push([type, inputType, data, pasted, isTrusted].join(' '));
        return pasted || data;
    }, box.onbeforeinput = event => { event.preventDefault(); box.append(tell(event) || ''); getSelection().collapse(box, box.childNodes.length) }, box.oninput = tell");
    press(Key::Character("d".into()), Modifiers::empty());
    ctrl("v");
    press(Key::Named(NamedKey::Enter), Modifiers::empty());
    press(Key::Named(NamedKey::Backspace), Modifiers::empty());
    ctrl("a");
    ctrl("x");
    ask("document.body.style.height = '2000px'");
    press(Key::Character(" ".into()), Modifiers::empty());
    assert_eq!(ask("String(scrollY)"), "0");
    ask("told.pop(), box.lastChild.remove(), document.body.style.height = ''");
    assert_eq!(
        ask("[box.textContent, ...told].join()"),
        "dabc,beforeinput insertText d  true,beforeinput insertFromPaste  abc true,beforeinput insertParagraph   true,\
         beforeinput deleteContentBackward   true,beforeinput deleteByCut   true"
    );
    // One that lets the browser write is told the same afterwards; a box for plain text gets a paste as a field does.
    ask(
        "told = [], box.textContent = '', box.onbeforeinput = null, box.contentEditable = 'plaintext-only', box.focus()",
    );
    *desk.clipboard.borrow_mut() = "abc".into();
    press(Key::Character("d".into()), Modifiers::empty());
    ctrl("v");
    assert_eq!(
        ask("[box.textContent, ...told].join()"),
        "dabc,input insertText d  true,input insertFromPaste abc  true"
    );
    // Backspace, with the cursor where a page puts it: behind all that is in the box. At the start only the page may do something.
    ask("told = [], getSelection().collapse(box, box.childNodes.length)");
    press(Key::Named(NamedKey::Backspace), Modifiers::empty());
    ask("getSelection().collapse(box, 0), box.onbeforeinput = tell");
    press(Key::Named(NamedKey::Backspace), Modifiers::empty());
    assert_eq!(
        ask("[box.textContent, ...told].join()"),
        "dab,input deleteContentBackward   true,beforeinput deleteContentBackward   true"
    );
    // One that answers with a command of its own is not asked about that one.
    ask("told = [], box.textContent = '', box.onbeforeinput = event => {
        event.preventDefault(); document.execCommand('insertText', false, tell(event).toUpperCase()) }");
    press(Key::Character("e".into()), Modifiers::empty());
    assert_eq!(
        ask("[box.textContent, ...told].join()"),
        "E,beforeinput insertText e  true,input insertText E  true"
    );
    ask("box.onbeforeinput = box.oninput = null, box.contentEditable = true, box.textContent = ''");

    // What is typed over other text is as large as that was. What is cut keeps its lines.
    ask(
        "box.style.font = '14px monospace', box.textContent = 'ab cd', getSelection().setBaseAndExtent(box.firstChild, 3, box.firstChild, 5)",
    );
    press(Key::Character("x".into()), Modifiers::empty());
    assert_eq!(ask("box.innerHTML"), "ab x");
    ctrl("a");
    press(Key::Character("y".into()), Modifiers::empty());
    assert_eq!(ask("box.innerHTML"), "y");
    ask("box.innerHTML = '<div>a</div><div>b</div>'");
    ctrl("a");
    ctrl("x");
    assert_eq!(*desk.clipboard.borrow(), "a\nb");
    ctrl("v");
    assert_eq!(
        ask("box.innerText + box.querySelectorAll('font').length"),
        "a\nb0"
    );
    // A size that is no whole number, as a quoted mail can have, and one too large to count. They ended the tab.
    ask(
        "box.innerHTML = 'x<font size=\".5\">b</font>', getSelection().selectAllChildren(box.lastChild)",
    );
    press(Key::Named(NamedKey::Backspace), Modifiers::empty());
    press(Key::Character("y".into()), Modifiers::empty());
    assert_eq!(ask("box.textContent"), "xy");
    ctrl("a");
    assert_eq!(
        ask("String(document.execCommand('fontSize', false, '99999999999'))"),
        "false"
    );
    // The space at the start of what is copied is one that is seen, when the selection begins in the middle of a line.
    let select = |from: u32, to: u32| {
        ask(&format!(
            "box.textContent = 'one two three', getSelection().setBaseAndExtent(box.firstChild, {from}, box.firstChild, {to}), \
             JSON.stringify(String(getSelection()))"
        ))
    };
    assert_eq!(select(3, 4), "\" \"");
    assert_eq!(select(3, 7), "\" two\"");
    ctrl("x");
    assert_eq!(*desk.clipboard.borrow(), " two");
    assert_eq!(ask("box.textContent"), "one three");
    ask("box.textContent = box.style.font = ''");
    *desk.clipboard.borrow_mut() = "abc".into();
    // The text of a selection, as in other browsers.
    assert_eq!(
        ask("(() => {
            const at = document.body.appendChild(document.createElement('div')), all = getSelection();
            const read = html => { at.innerHTML = html, all.selectAllChildren(at); return JSON.stringify(String(all)); };
            const texts = ['<p>One  <b>two</b></p> <p>three</p>', 'a<br>b<br><br>c<div>d <div>e<br></div></div>f',
                '<table><tr><td>g<td>h<tr><td>i<td>j</table>', '<pre>k\\n  l</pre><ul><li>m<li>n</ul>',
                '<span>o</span> p<i style=float:left>q</i><i style=display:inline-block>r</i><i hidden>s</i><div hidden>t</div>u',
                'v <p>w</p> x <pre>  y  </pre>z', 'a<span style=display:contents>b</span>c'].map(read);
            at.innerHTML = '<ul><li>1<li>2</ul><section style=display:flex>3</section>4', texts.push(JSON.stringify(at.innerText));
            at.remove();
            return texts.join(' ');
        })()"),
        r#""One two\n\nthree" "a\nb\n\nc\nd\ne\nf" "g\th\ni\tj" "k\n  l\nm\nn" "o pqru" "v\nw\n\nx\n  y  \nz" "abc" "1\n2\n3\n4""#
    );

    // A space that a page does not let into its field does not scroll the page.
    ask(
        "document.body.style.height = '2000px', document.querySelector('input').onbeforeinput = event => event.preventDefault()",
    );
    ask("document.querySelector('input').focus()");
    press(Key::Character(" ".into()), Modifiers::empty());
    assert_eq!(ask("document.querySelector('input').value + scrollY"), "0");
    ask("document.body.style.height = '', document.querySelector('input').onbeforeinput = null");

    // Undo in a field: word by word, a paste and what was selected in one step, and forward again.
    ask(
        "window.field = document.querySelector('input'), window.heard = [], field.oninput = event => heard.push(event.inputType)",
    );
    click(255.0);
    let write = |text: &str| {
        for letter in text.chars() {
            for state in [KeyState::Down, KeyState::Up] {
                let key = Key::Character(letter.to_string());
                let event = KeyboardEvent::from_state_and_key(state, key);
                tab.notify_input_event(InputEvent::Keyboard(event));
            }
        }
        spin(300, &|| false);
    };
    let undo = || {
        ctrl("z");
        ask("field.value")
    };
    write("ab cd");
    press(Key::Named(NamedKey::Backspace), Modifiers::empty());
    press(Key::Named(NamedKey::Backspace), Modifiers::empty());
    ctrl("a");
    ctrl("v");
    assert_eq!(ask("field.value"), "abc");
    assert_eq!([(); 5].map(|()| undo()), ["ab ", "ab cd", "ab", "", ""]);
    ctrl("y");
    assert_eq!(ask("field.value"), "ab");
    press(
        Key::Character("Z".into()),
        Modifiers::CONTROL | Modifiers::SHIFT,
    );
    assert_eq!(ask("field.value"), "ab cd");
    write("e");
    ctrl("y");
    assert_eq!(ask("field.value"), "ab cde");
    assert_eq!(
        ask("heard.slice(-3).join()"),
        "historyRedo,historyRedo,insertText"
    );
    ask("field.value = 'new', field.setSelectionRange(3, 3)");
    assert_eq!(undo(), "new");
    // Letters that no longer fit are no steps, and a page may write back what stands there.
    ask("field.value = '', field.maxLength = 3");
    write("abcde");
    assert_eq!([ask("field.value"), undo()], ["abc", ""]);
    ask(
        "document.body.append(window.field = document.createElement('textarea')), field.oninput = () => { field.value = field.value }, field.focus()",
    );
    write("a b");
    assert_eq!([undo(), undo()], ["a", ""]);

    // A drawing that names its namespace, and one that changes when it is there.
    let colours = |at: &[u32]| {
        tab.paint();
        let picture = context
            .read_to_image(Box2D::from_size(Size2D::new(900, 300)))
            .unwrap();
        let colour = |x: &u32| picture.get_pixel(*x, 215).0[..3].to_vec();
        at.iter().map(colour).collect::<Vec<_>>()
    };
    spin(300, &|| false);
    assert_eq!(colours(&[50, 150]), [[255, 0, 0]; 2]);
    ask("document.querySelector('g path').setAttribute('fill', '#00f')");
    spin(500, &|| false);
    assert_eq!(colours(&[50, 150]), [[255, 0, 0], [0, 0, 255]]);

    // An icon takes its colours from the page: the text's, a variable's, a style sheet's. Also when they change.
    assert_eq!(colours(&[330, 400, 470]), [[0, 255, 0]; 3]);
    ask("document.body.style.color = '#00f'");
    spin(500, &|| false);
    assert_eq!(
        colours(&[330, 400, 470]),
        [[0, 0, 255], [0, 255, 0], [0, 255, 0]]
    );

    // A drawing with a style sheet of its own keeps those colours.
    assert_eq!(colours(&[275, 285]), [[255, 0, 255], [0, 255, 0]]);

    // A part of another drawing, which uses one of a third: drawn where it is used, and only there. The part that uses itself
    // took all the memory there was.
    let white = [255, 255, 255];
    assert_eq!(colours(&[510, 530]), [white, [0, 255, 0]]);

    // An icon that is a mask over a colour: the box shows where the black picture is, and only there. A picture that is not there
    // hides the box.
    assert_eq!(
        colours(&[625, 675, 725, 775]),
        [white, [0, 255, 0], white, white]
    );
    // One that may repeat and is just as large as its box, which at this place seems wider by a rounding error.
    assert_eq!(colours(&[230, 250]), [[0, 255, 0], white]);
    ask("document.body.style.setProperty('--m', 'url(data:,)')");
    spin(500, &|| false);
    assert_eq!(colours(&[675]), [white]);
    ask("document.body.style.setProperty('--m', 'url(#a-mask-in-the-page)')");
    spin(500, &|| false);
    assert_eq!(colours(&[625, 675]), [[0, 255, 0]; 2]);

    // A drawing with HTML in it, as Discord's avatars. Their mask is in another drawing, and comes later.
    let (blue, red) = ([0, 0, 255], [255, 0, 0]);
    assert_eq!(colours(&[824, 840]), [blue; 2]);
    ask("document.body.insertAdjacentHTML('beforeend', `<svg style='width:0; height:0'><mask id=round
        maskContentUnits=objectBoundingBox><circle fill=white cx=.5 cy=.5 r=.5 /></mask></svg>`)");
    spin(500, &|| false);
    assert_eq!(colours(&[824, 840, 866, 875]), [white, blue, white, red]);
    // A change beside the mask makes no new picture of the mask: the old ones stayed in memory. And a mask may use other parts.
    let mask = "getComputedStyle(document.querySelector('foreignObject')).maskImage";
    let before = ask(mask);
    assert!(before.starts_with("url("), "{before}");
    ask("document.querySelector('foreignObject + rect').setAttribute('fill', '#0f0')");
    spin(500, &|| false);
    assert_eq!(colours(&[824, 840, 875]), [white, blue, [0, 255, 0]]);
    assert_eq!(ask(mask), before);
    ask("document.body.insertAdjacentHTML('beforeend', `<svg style='width:0; height:0'><circle id=disc cx=20 cy=20 r=20 />
        <mask id=server><use href='#disc' fill=white /></mask></svg>`),
        document.querySelector('foreignObject').setAttribute('mask', 'url(#server)')");
    spin(500, &|| false);
    assert_eq!(colours(&[824, 840]), [white, blue]);
    assert!(ask(mask) != before);

    // Discord's module stops at the first of these that is not so.
    ask("(async () => {
        const store = await caches.open('a'), again = await caches.open('a'), out = [store instanceof Cache];
        await store.put('https://a.test/x?1', new Response('one', { status: 201, headers: { kind: 'k' } }));
        for (const from of [again, again, caches]) {
            const got = await from.match('https://a.test/x?1#part');
            out.push(await got.text(), got.status, got.headers.get('kind'));
        }
        out.push(await store.match('https://a.test/x'), (await store.match('https://a.test/x', { ignoreSearch: true })).status);
        await store.put('https://a.test/x?1', new Response('two'));
        out.push((await store.keys()).map(request => request.url), (await store.matchAll()).length, await caches.keys());
        out.push(await store.put('https://a.test/', new Response('', { status: 206 })).catch(error => error.name));
        out.push(await store.delete('https://a.test/x?1'), await store.delete('https://a.test/x?1'), (await store.keys()).length);
        out.push(await caches.delete('a'), await caches.has('a'));
        window.kept = out.join();
    })().catch(error => window.kept = String(error))");
    spin(1000, &|| false);
    assert_eq!(
        ask("String(window.kept)"),
        "true,one,201,k,one,201,k,one,201,k,,201,https://a.test/x?1,1,a,TypeError,true,false,0,true,false"
    );

    // Where a part of a text stands: in letters from the left, in lines from the top, and how many letters wide.
    ask("document.body.insertAdjacentHTML('afterbegin', `<div style='top:260px; width:600px; font:16px/20px monospace;
        white-space:pre-line'>one two\nthree <b>four</b> five<i style='display:none'>six</i></div>`)");
    assert_eq!(
        ask("(() => {
            const box = document.body.firstChild, [first, bold, last, hidden] = box.childNodes, range = document.createRange();
            const boxes = () => [...range.getClientRects()], out = [], [four] = bold.childNodes;
            range.setStart(first, 0), range.setEnd(first, 7);
            const [line] = boxes(), letter = line.width / 7;
            const places = () => boxes().map(({ left, top, width }) =>
                [(left - line.left) / letter, (top - line.top) / 20, width / letter].map(Math.round).join(' ')).join();
            const at = (from, start, to, end) => (range.setStart(from, start), range.setEnd(to, end), out.push(places()));
            at(first, 4, first, 7), at(first, 4, first, 11), at(first, 5, first, 5), at(first, 12, last, 3);
            at(box, 1, box, 2), at(hidden.firstChild, 0, hidden.firstChild, 3);
            box.style.height = '20px', box.style.overflow = 'hidden', box.scrollTop = 20;
            at(four, 1, four, 4);
            box.remove();
            return out.join(' | ');
        })()"),
        "4 0 3 | 4 0 3,0 1 3 | 5 0 0 | 4 1 2,6 1 4,10 1 3 | 6 1 4 |  | 7 0 3"
    );

    // The cursor in an editable box: over the seams between texts, line breaks and white space that is not shown, round a part
    // that cannot be edited, and up and down in the column it began in. Each place is the one Brave goes to.
    ask("document.body.insertAdjacentHTML('afterbegin', `<div contenteditable style='top:260px; width:22ch;
        font:16px/20px monospace'><div>one <b>two</b> three</div><div><br></div><div>a  b<br><br>four five six seven eight
        nine</div><div>last <i contenteditable=false>chip</i> end</div></div>`.replace(/\\s*\\n\\s*/g, ' ')),
        window.lines = document.body.firstChild, window.spots = [], lines.focus(), lines.onkeyup = () => {
            const all = getSelection(), { focusNode: node, focusOffset: at } = all;
            spots.push((node.data ? `${node.data.slice(0, at)}|${node.data.slice(at)}` : `${node.localName} ${at}`) +
                (all.isCollapsed ? '' : ` ${all.anchorOffset}`));
        }");
    let walk_from = |place: &str, keys: &str| {
        ask(&format!("spots = [], getSelection().collapse({place})"));
        for name in keys.split(' ') {
            let mut modifiers = Modifiers::empty();
            modifiers.set(Modifiers::CONTROL, name.starts_with('^'));
            modifiers.set(Modifiers::SHIFT, name.starts_with('+'));
            let key = match name.trim_start_matches(['^', '+']) {
                "left" => NamedKey::ArrowLeft,
                "right" => NamedKey::ArrowRight,
                "up" => NamedKey::ArrowUp,
                "down" => NamedKey::ArrowDown,
                "home" => NamedKey::Home,
                _ => NamedKey::End,
            };
            for state in [KeyState::Down, KeyState::Up] {
                let mut event = KeyboardEvent::from_state_and_key(state, Key::Named(key));
                event.event.modifiers = modifiers;
                tab.notify_input_event(InputEvent::Keyboard(event));
            }
        }
        spin(500, &|| false);
        ask("spots.join()")
    };
    let walk = |keys: &str| walk_from("lines.firstChild.firstChild, 0", keys);
    assert_eq!(
        walk("right right right right right right right right left left"),
        "o|ne ,on|e ,one| ,one |,t|wo,tw|o,two|, |three,two|,tw|o"
    );
    assert_eq!(
        walk("^right ^right ^right ^right ^right ^right ^left ^left ^left ^left"),
        "one| ,two|, three|,div 0,|a  b,a|  b,|a  b,div 0, three|, |three"
    );
    assert_eq!(
        walk("end down down end down down down end home down down down"),
        " three|,div 0,a  b|,a  b|,div 2,four five six| seven eight nine,four five six seven eight nine|,\
         four five six seven eight nine|,four five six seven |eight nine,|last , end|, end|"
    );
    assert_eq!(
        walk("end down down down down down down home down up up up up up up up"),
        " three|,div 0,a  b|,div 2,four five six| seven eight nine,four five six seven eight nine|, end|,|last , end|,\
         four five six seven |eight nine,|four five six seven eight nine,div 2,|a  b,div 0,|one ,|one "
    );
    assert_eq!(
        walk("+right +down left +end right up"),
        "o|ne  0,div 0 0,|one , three| 0, three|,|one "
    );
    // A long text that is not shown, as the style of a quoted mail, is passed over at once, also when the page put the cursor in it.
    ask(
        "lines.innerHTML = '<div>one</div><style>' + 'a { b: c }\\n'.repeat(20000) + '</style><div>two</div>'",
    );
    let start = Instant::now();
    assert_eq!(
        walk("end right left ^right down"),
        "one|,|two,one|,|two,two|"
    );
    let hidden = "lines.childNodes[1].firstChild, 5";
    assert_eq!(walk_from(hidden, "right"), "t|wo");
    assert_eq!(walk_from(hidden, "left"), "one|");
    assert!(start.elapsed() < Duration::from_secs(10));
    // Between two paragraphs, and behind the last one, where Ctrl+A and Right leave it.
    ask("lines.innerHTML = '<div>a</div><div>b</div>'");
    for (at, key, place) in [
        (0, "right", "a|"),
        (1, "right", "b|"),
        (1, "left", "a|"),
        (1, "up", "|a"),
        (2, "up", "a|"),
        (2, "home", "|b"),
    ] {
        assert_eq!(walk_from(&format!("lines, {at}"), key), place, "{at} {key}");
    }

    // The cursor stays in sight: in the page, in a box that scrolls, in a text right in that box, and when something is typed.
    ask("window.sight = () => {
        const { focusNode, focusOffset } = getSelection(), range = document.createRange();
        const box = lines.style.overflow ? lines.getBoundingClientRect() : { top: 0, bottom: innerHeight };
        range.setStart(focusNode, focusOffset);
        const { top, bottom } = range.getBoundingClientRect();
        const shown = bottom > top && top >= Math.max(0, box.top) && bottom <= Math.min(innerHeight, box.bottom);
        return `${focusNode.data} ${shown || [top, bottom, box.top, box.bottom]}`;
    }, window.many = (from, to, between) => Array.from({ length: 100 }, (_, line) => `${from}${line}${to}`).join(between)");
    let far = format!("end{}", " down".repeat(60));
    ask("lines.innerHTML = many('<div>', '</div>', '')");
    walk(&far);
    assert_eq!(ask("sight()"), "60 true");
    ask("scrollTo(0, 0)");
    press(Key::Character("x".into()), Modifiers::empty());
    assert_eq!(ask("sight()"), "6x0 true");
    ask("scrollTo(0, 0)");
    ctrl("z");
    assert_eq!(ask("sight()"), "60 true");
    ask("scrollTo(0, 0), lines.style.height = '100px', lines.style.overflow = 'auto'");
    walk(&far);
    assert_eq!(ask("sight()"), "60 true");
    ask("scrollTo(0, 0), lines.innerHTML = many('', '', '<br>'), lines.scrollTop = 0");
    walk_from("lines.firstChild, 0", &far);
    assert_eq!(ask("sight()"), "60 true");

    // With the focus somewhere else the keys are not for the box.
    ask(
        "scrollTo(0, 0), lines.innerHTML = '<div>one</div>', getSelection().collapse(lines.firstChild.firstChild, 1), button.focus()",
    );
    press(Key::Character("x".into()), Modifiers::empty());
    press(Key::Named(NamedKey::ArrowDown), Modifiers::empty());
    assert_eq!(
        ask("lines.innerHTML + getSelection().focusOffset"),
        "<div>one</div>1"
    );
    // But a page that puts the cursor in a box after that means the box.
    ask("button.focus(), getSelection().collapse(lines.firstChild.firstChild, 1)");
    press(Key::Character("x".into()), Modifiers::empty());
    assert_eq!(ask("lines.innerHTML"), "<div>oxne</div>");
    // A box in the box: the cursor walks in, and the keys go along, also when the outer one is given the focus again.
    for again in ["", "button.focus(), lines.focus()"] {
        ask(
            "lines.innerHTML = '<p>aa</p><div contenteditable=true>bb</div>', lines.focus(), getSelection().collapse(lines.firstChild.firstChild, 2)",
        );
        press(Key::Named(NamedKey::ArrowRight), Modifiers::empty());
        ask(again);
        press(Key::Character("x".into()), Modifiers::empty());
        assert_eq!(ask("lines.lastChild.textContent"), "xbb", "{again}");
    }
    ask("lines.remove()");

    // Undo in editable boxes: word by word as in fields, and everything else as in Brave. The cursor goes along, and what the
    // page itself has put in since stays.
    ask("document.body.insertAdjacentHTML('afterbegin', `<div style='top:260px'><p contenteditable>else</p></div>`),
        window.pair = document.body.firstChild, window.other = pair.firstChild, window.box = document.createElement('section'),
        box.contentEditable = true, pair.append(box), window.heard = [],
        window.state = () => {
            const all = getSelection(), place = (node, offset) => {
                const path = [];
                for (; node != box && node != other; node = node.parentNode)
                    path.unshift([...node.parentNode.childNodes].indexOf(node));
                return `${path.join('.')}:${offset}`;
            };
            return `${box.innerHTML} ${place(all.anchorNode, all.anchorOffset)}` +
                (all.isCollapsed ? '' : `-${place(all.focusNode, all.focusOffset)}`);
        },
        window.begin = (html, first, start, last = first, end = start) => {
            box.innerHTML = html, box.focus(), heard = [];
            const text = at => box.childNodes[at].firstChild;
            getSelection().setBaseAndExtent(text(first), start, text(last), end);
        },
        ['beforeinput', 'input'].forEach(type => pair.addEventListener(type,
            event => event.inputType.startsWith('history') && heard.push(`${type} ${event.inputType}`)))");
    // The state after each Ctrl+Z and Ctrl+Y, and before the first of them.
    let edit = |begin: &str, keys: &str| {
        ask(&format!("begin({begin})"));
        for name in keys.split(' ') {
            let control = name.starts_with('^');
            if control {
                spin(20, &|| false);
                ask("window.seen = [...(window.seen ?? []), state()], 'seen'");
            }
            let key = match name.trim_start_matches('^') {
                "enter" => Key::Named(NamedKey::Enter),
                "back" => Key::Named(NamedKey::Backspace),
                "space" => Key::Character(" ".into()),
                letter => Key::Character(letter.into()),
            };
            for state in [KeyState::Down, KeyState::Up] {
                let mut event = KeyboardEvent::from_state_and_key(state, key.clone());
                event.event.modifiers.set(Modifiers::CONTROL, control);
                tab.notify_input_event(InputEvent::Keyboard(event));
            }
        }
        spin(20, &|| false);
        ask(
            "(() => { const all = [...(window.seen ?? []), state()]; window.seen = []; return all.join(' | '); })()",
        )
    };
    assert_eq!(
        edit(
            "'<p>one</p>', 0, 3",
            "space t w space s i ^z ^z ^y ^y ^z x ^y ^z"
        ),
        "<p>one tw si</p> 0.0:9 | <p>one tw</p> 0.0:6 | <p>one</p> 0.0:3 | <p>one tw</p> 0.0:6 | <p>one tw si</p> 0.0:9 | \
         <p>one twx</p> 0.0:7 | <p>one twx</p> 0.0:7 | <p>one tw</p> 0.0:6"
    );
    assert_eq!(
        edit("'<p>one</p>', 0, 3", "a b back back back ^z ^z ^y"),
        "<p>on</p> 0.0:2 | <p>oneab</p> 0.0:5 | <p>one</p> 0.0:3 | <p>oneab</p> 0.0:5"
    );
    assert_eq!(
        edit("'<p>one</p>', 0, 1", "enter ^z ^y"),
        "<p>o</p><p>ne</p> 1.0:0 | <p>one</p> 0.0:1 | <p>o</p><p>ne</p> 1.0:0"
    );
    assert_eq!(
        edit("'<p>on<b>e</b></p>', 0, 2", "enter ^z"),
        "<p>on</p><p><b>e</b></p> 1.0.0:0 | <p>on<b>e</b></p> 0.0:2"
    );
    assert_eq!(
        edit("'<p>one</p>', 0, 3", "enter ^z"),
        "<p>one</p><p><br></p> 1:0 | <p>one</p> 0.0:3"
    );
    assert_eq!(
        edit("'<p>one</p><p>two</p>', 1, 0", "back ^z ^y"),
        "<p>onetwo</p> 0.0:3 | <p>one</p><p>two</p> 1.0:0 | <p>onetwo</p> 0.0:3"
    );
    assert_eq!(
        edit("'<p>one</p><p>two</p>', 1, 1", "back"),
        "<p>one</p><p>wo</p> 1.0:0"
    );
    // What is typed behind a link is no part of it.
    assert_eq!(
        edit("'<p>a<a href=\"x\">one</a></p><p>two</p>', 1, 0", "back y"),
        "<p>a<a href=\"x\">one</a>ytwo</p> 0.2:1"
    );
    // What is taken away goes back together, up to where two paragraphs were joined.
    assert_eq!(
        edit("'<p>one</p><p>two</p>', 1, 1", "back back back back ^z ^z"),
        "<p>owo</p> 0.0:1 | <p>onewo</p> 0.0:3 | <p>one</p><p>two</p> 1.0:1"
    );
    assert_eq!(
        edit("'<p>one</p><p>two</p><p>six</p>', 0, 1, 2, 2", "x ^z ^y"),
        "<p>oxx</p> 0.0:2 | <p>one</p><p>two</p><p>six</p> 0.0:1-2.0:2 | <p>oxx</p> 0.0:2"
    );
    assert_eq!(
        ask("heard.join()"),
        "beforeinput historyUndo,input historyUndo,beforeinput historyRedo,input historyRedo"
    );
    assert_eq!(
        ask("(() => {
            begin('<p>one</p>', 0, 3);
            const out = [], run = (...command) => out.push(document.execCommand(...command), state());
            run('insertText', false, 'x\\ny'), run('undo'), run('redo');
            begin('<p>one two</p>', 0, 0, 0, 3), run('bold'), run('undo'), run('redo');
            return [...out, heard].join(' | ');
        })()"),
        "true | <p>onex</p><p>y</p> 1.0:1 | true | <p>one</p> 0.0:3 | true | <p>onex</p><p>y</p> 1.0:1 | \
         true | <p><b>one</b> two</p> 0.0.0:0-0.0.0:3 | true | <p>one two</p> 0.0:0-0.0:3 | \
         true | <p><b>one</b> two</p> 0.0.0:0-0.0.0:3 | input historyUndo,input historyRedo"
    );
    // The page's own words stay, a page may say no, and the step is taken back in the box it was made in.
    ask("begin('<p>one</p>', 0, 3), document.execCommand('insertText', false, 'ab'), box.firstChild.firstChild.data += '!',
        box.append(document.createElement('hr'))");
    ask("pair.onbeforeinput = event => event.preventDefault()");
    ctrl("z");
    assert_eq!(ask("box.innerHTML"), "<p>oneab!</p><hr>");
    ask("pair.onbeforeinput = null, getSelection().selectAllChildren(other), other.focus()");
    ctrl("z");
    assert_eq!(
        ask("state() + (document.activeElement == box)"),
        "<p>one!</p><hr> 0.0:3true"
    );
    // What the page has replaced is not mixed with what was there before.
    ask(
        "begin('<p>one</p><p>two</p>', 1, 0), document.execCommand('delete'), box.innerHTML = '<p>new</p>', heard = []",
    );
    ctrl("z");
    assert_eq!(ask("box.innerHTML"), "<p>new</p>");
    assert_eq!(
        ask("[document.queryCommandEnabled('undo'), document.execCommand('undo'), heard].join()"),
        "false,false,beforeinput historyUndo"
    );
    ctrl("z");
    assert_eq!(ask("heard.length + box.innerHTML"), "1<p>new</p>");
    ask("pair.remove()");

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
