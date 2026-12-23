//! Video that the page hands over itself (`MediaSource`), as YouTube does: the picture and the sound in two buffers.

use std::cell::RefCell;
use std::io::Write;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use dpi::PhysicalSize;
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

/// Each clip is 6 seconds, with a piece a second. The page cuts them, as a server would.
const SCRIPT: &str = "
const video = document.querySelector('video'), log = [], times = [];
for (const name of ['waiting', 'playing', 'canplay', 'seeked', 'ended', 'error', 'pause'])
    video.addEventListener(name, () => { log.push(name); times.push(`${name} at ${video.currentTime.toFixed(2)} state ${video.readyState} have ${ranges(video)}`); });
const bytes = text => Uint8Array.from(atob(text), letter => letter.charCodeAt(0));
const pieces = (data, webm) => {
    const mark = webm ? [0x1f, 0x43, 0xb6, 0x75] : [0x6d, 0x6f, 0x6f, 0x66], at = [];
    for (let i = 0; i < data.length; i++)
        if (mark.every((byte, n) => data[i + n] === byte)) at.push(webm ? i : i - 4);
    return [data.slice(0, at[0]), ...at.map((from, n) => data.slice(from, at[n + 1]))];
};
const heard = (target, name) => new Promise(done => target.addEventListener(name, done, { once: true }));
const until = async (what, test) => {
    const start = performance.now();
    while (!test()) {
        if (performance.now() - start > 6000)
            throw `${what}: time ${video.currentTime}, state ${video.readyState}, seeking ${video.seeking}, ${log}`;
        await new Promise(done => setTimeout(done, 20));
    }
};
const add = async (buffer, ...parts) => {
    for (const part of parts) { buffer.appendBuffer(part); await heard(buffer, 'updateend'); }
};
const ranges = ({ buffered }) =>
    Array.from({ length: buffered.length }, (_, i) => `${Math.round(buffered.start(i))}-${Math.round(buffered.end(i))}`).join();
const is = (what, got, wanted) => { if (got !== wanted) throw `${what}: ${got}, not ${wanted}`; };
const fails = (what, name, work) => {
    try { work(); } catch (error) { return is(what, error.name, name); }
    throw `${what}: no error`;
};
const near = (what, got, wanted) => { if (Math.abs(got - wanted) > 0.3) throw `${what}: ${got}, not ${wanted}`; };

const pause = ms => new Promise(done => setTimeout(done, ms));
// After the end, and it does not start by itself.
const goes_back = async (to) => {
    log.length = 0;
    video.currentTime = to;
    await until('goes back', () => log.includes('seeked'));
    await pause(700);
    near('stays there', video.currentTime, to);
};
// What a page may count on at `loadedmetadata`, also when many videos load at once: the length, and that it can jump.
// They are taken away in the middle of the jump, which froze the page now and then.
const known = async () => {
    const all = Array.from({ length: 16 }, () => document.createElement('video'));
    const got = await Promise.all(all.map(one => new Promise(done => {
        one.muted = true;
        one.onloadedmetadata = () => { const length = one.duration; one.currentTime = 2; done(`length ${length > 5} jumps ${one.seeking}`); };
        one.onerror = () => done('error');
        one.src = FILE;
    })));
    for (const one of all) { one.removeAttribute('src'); one.load(); }
    is('at loadedmetadata', [...new Set(got)].join(), 'length true jumps true');
};
// In Ogg a jump lands where a page of the file begins, two seconds long here, and is over all the same. In an MP4 in pieces it
// is an error, unless the player keeps the file.
const arrives = async (file, to) => {
    log.length = 0;
    video.src = FILE.replace('video.webm', file);
    await until(`${file} can be sought`, () => video.seekable.length && video.readyState > 2);
    video.currentTime = to;
    await until(`the jump in ${file} is over`, () => log.includes('seeked') && !video.seeking);
    is(`an error in ${file}`, video.error, null);
};
// One that the browser fetches itself.
const plain = async () => {
    for (let round = 0; round < 10; round++) await known();
    log.length = 0;
    video.src = FILE;
    await until('can be sought', () => video.seekable.length && video.readyState > 2);
    // A progress bar asks for the time at every picture, and is not to jump.
    await video.play();
    await until('plays', () => video.currentTime > 0.1);
    const seen = new Set();
    for (const start = performance.now(); performance.now() - start < 1000; await pause(10)) seen.add(video.currentTime);
    if (seen.size < 10) throw `the time in one second: ${[...seen]}`;
    // The speed is set all the time while jumps end: the two waited for each other, and the page stood still for good.
    for (const start = performance.now(); performance.now() - start < 4000;) {
        video.currentTime = video.currentTime > 3 ? 1 : 4;
        for (let n = 0; n < 40; n++) {
            for (let i = 0; i < 100; i++) video.playbackRate = i % 2 ? 1 : 1.5;
            await pause(0);
        }
        await until('a jump among many is over', () => !video.seeking);
    }
    video.currentTime = 5;
    await until('a plain one ends', () => log.includes('ended'));
    await pause(300);
    near('a plain one at its end', video.currentTime, 6);
    await goes_back(2);
};
const play = async (webm) => {
    const kind = webm ? 'webm' : 'mp4', codecs = webm ? ['vp9', 'opus'] : ['avc1.42c00a', 'mp4a.40.2'];
    const [picture, sound] = [pieces(bytes(CLIPS[`video.${kind}`]), webm), pieces(bytes(CLIPS[`audio.${kind}`]), webm)];
    const source = new MediaSource(), url = URL.createObjectURL(source);
    log.length = 0;
    is('state', source.readyState, 'closed');
    fails('too early', 'InvalidStateError', () => source.addSourceBuffer(`video/${kind}; codecs=\"${codecs[0]}\"`));
    video.src = url;
    await heard(source, 'sourceopen');
    URL.revokeObjectURL(url);
    fails('unknown', 'NotSupportedError', () => source.addSourceBuffer('video/mp4; codecs=\"nothing\"'));
    const one = source.addSourceBuffer(`video/${kind}; codecs=\"${codecs[0]}\"`);
    const two = source.addSourceBuffer(`audio/${kind}; codecs=\"${codecs[1]}\"`);
    is('buffers', source.sourceBuffers.length, 2);

    // The first bytes alone tell how large it is.
    source.duration = 6;
    one.appendBuffer(picture[0]);
    is('updating', one.updating, true);
    fails('busy', 'InvalidStateError', () => one.appendBuffer(picture[0]));
    await heard(one, 'updateend');
    is('without sound', video.readyState, 0);
    const known = heard(video, 'loadedmetadata');
    await add(two, sound[0]);
    await known;
    is('size', `${video.videoWidth}x${video.videoHeight}`, '160x90');
    is('duration', video.duration, 6);
    is('active', source.activeSourceBuffers.length, 2);
    is('state with nothing to show', video.readyState, 1);

    // Further away than any time is: nothing of it is kept. It ended the whole browser.
    one.timestampOffset = 9223372036;
    await add(one, picture[1]);
    is('too far away', ranges(one), '');
    one.timestampOffset = 0;

    // Live streams count from 1970; the page moves them to where it wants them, or plays them there.
    if (!webm) {
        const late = piece => {
            const copy = piece.slice(), at = copy.findIndex((_, i) => [0x74, 0x66, 0x64, 0x74].every((byte, n) => copy[i + n] === byte));
            const view = new DataView(copy.buffer), scale = 10240n; // the clip's; its `tfdt` has version 1: 64 bits
            view.setBigUint64(at + 8, view.getBigUint64(at + 8) + 1766000000n * scale);
            return copy;
        };
        one.timestampOffset = -1766000000;
        await add(one, late(picture[1]));
        is('counted from 1970', ranges(one), '0-1');
        one.timestampOffset = 0;
        await add(one, late(picture[1]));
        is('left at 1970', ranges(one), '0-1,1766000000-1766000001');
        one.remove(0, Infinity);
        await heard(one, 'updateend');
        source.duration = 6;
    }

    // It plays up to the end of what is there, waits, and goes on by itself.
    video.play();
    await add(one, ...picture.slice(1, 3));
    await add(two, ...sound.slice(1));
    is('there', ranges(video), '0-2');
    await until('plays', () => video.currentTime > 0.4);
    log.length = 0; // `play()` with nothing there was a wait too
    video.play();
    await until('goes on when it is told to play again', () => video.currentTime > 0.9);
    await until('runs dry', () => log.includes('waiting'));
    if (video.currentTime > 2.2 || video.readyState > 2) throw `ran on: ${video.currentTime} ${video.readyState}`;
    log.length = 0; // before there is more: on a busy computer it has run dry again by the time that this looks
    await add(one, picture[3]);
    await until('goes on', () => video.currentTime > 2.4);

    // A seek to where nothing is yet, and the player has no next picture either.
    await until('runs dry again', () => log.includes('waiting'));
    log.length = 0;
    video.currentTime = 4.5;
    is('seeking', video.seeking, true);
    await until('has nothing there', () => video.readyState === 1);
    await add(one, picture[5]);
    await until('arrives', () => log.includes('seeked'));
    near('time', video.currentTime, 4.5);
    is('two parts', ranges(one), '0-3,4-5');
    await add(one, picture[4], picture[6]);

    // Another quality in the middle, and a part taken away.
    if (webm) {
        const larger = pieces(bytes(CLIPS['larger.webm']), true);
        // First the data: what the player has read ahead already stays as it was, up to the next key frame.
        await add(one, larger[0], ...larger.slice(5));
        video.currentTime = 3;
        await until('has the old size', () => !video.seeking && video.videoWidth === 160);
        await until('has the other size', () => video.videoWidth === 320);
        near('the other size', video.currentTime, 4);
    }
    one.remove(0, 2);
    await heard(one, 'updateend');
    is('taken away', ranges(one), '2-6');

    source.endOfStream();
    near('the end is known', video.duration, 6);
    await until('ends', () => log.includes('ended'));
    await pause(300);
    is('time at the end', video.currentTime, video.duration);

    // Back again, although it has ended.
    await goes_back(3);
    await video.play();
    await until('plays again', () => video.currentTime > 3.3 && video.currentTime < 5);
    // To the very end while it plays, as with a video's bar, or nearly.
    for (const before of [0, 0.2, 0, 0.2]) {
        log.length = 0;
        video.currentTime = video.duration - before;
        await until(`ends after a jump to ${before} before it`, () => log.includes('ended'));
        video.currentTime = 3;
        await video.play();
        await until('plays once more', () => video.currentTime > 3.1 && video.currentTime < 5);
    }
    is('errors', video.error, null);
    video.removeAttribute('src');
    video.load();
    is('closed', source.readyState, 'closed');
    is('gone', source.sourceBuffers.length, 0);
};
// A jump to a time that is none. It ended the page, and all that share its thread.
const far = async () => {
    const source = new MediaSource(), known = heard(video, 'loadedmetadata');
    video.src = URL.createObjectURL(source);
    await heard(source, 'sourceopen');
    await add(source.addSourceBuffer('video/mp4; codecs=\"avc1.42c00a\"'), pieces(bytes(CLIPS['video.mp4']))[0]);
    await known;
    source.duration = 1e11;
    video.currentTime = 1e11;
    await pause(500);
};
let result = '';
(async () => { await play(true); await play(false); await far(); await arrives('sound.ogg', 1); await plain(); await arrives('video.mp4', 4); })().then(() => result = 'fine', error => result = `${error} ${error?.stack ?? ''}`);
";

#[test]
fn a_page_hands_over_picture_and_sound_in_two_buffers() {
    let clips = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media");
    let file = Url::from_file_path(clips.join("video.webm")).unwrap();
    let clips: Vec<String> = [
        "video.webm",
        "audio.webm",
        "larger.webm",
        "video.mp4",
        "audio.mp4",
    ]
    .iter()
    .map(|name| {
        format!(
            "'{name}': '{}'",
            base64(&fs::read(clips.join(name)).unwrap())
        )
    })
    .collect();
    let page = env::temp_dir().join(format!("meowrust-media-{}.html", process::id()));
    let html = format!(
        "<!doctype html><video muted></video><script>const FILE = '{file}', CLIPS = {{ {} }};{SCRIPT}</script>",
        clips.join(",")
    );
    fs::write(&page, html).unwrap();
    meowrust::init_crypto();
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(400, 300)).unwrap());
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
    let tab = WebViewBuilder::new(&servo, context.clone())
        .url(Url::from_file_path(&page).unwrap())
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
    let mut result = String::new();
    for _ in 0..240 {
        tab.paint();
        spin(250, &|| false);
        result = ask("result");
        if !result.is_empty() {
            break;
        }
    }
    let _ = fs::remove_file(&page);
    if cfg!(target_os = "linux") && result == "fine" {
        // The last video is still open, and its file has no name any more: a crash leaves nothing behind.
        let cache = env::var("XDG_CACHE_HOME").map_or_else(
            |_| Path::new(&env::var("HOME").unwrap()).join(".cache"),
            Into::into,
        );
        let open: Vec<_> = fs::read_dir("/proc/self/fd")
            .unwrap()
            .filter_map(|file| fs::read_link(file.ok()?.path()).ok())
            .filter(|path| path.parent() == Some(&cache))
            .collect();
        if open.is_empty()
            || open
                .iter()
                .any(|path| !path.to_string_lossy().ends_with(" (deleted)"))
        {
            result = format!("files in the cache folder: {open:?}");
        }
    }
    if result != "fine" {
        // Not a panic: with a frozen page the engine would never let go, and the test never end.
        let _ = writeln!(std::io::stderr(), "{result}; {}", ask("times.join('; ')"));
        process::abort();
    }
}

fn base64(data: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for three in data.chunks(3) {
        let bits = three
            .iter()
            .fold(0u32, |bits, byte| bits << 8 | u32::from(*byte))
            << (8 * (3 - three.len()));
        for n in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * n)) as usize & 63] as char;
            text.push(if n <= three.len() { letter } else { '=' });
        }
    }
    text
}
