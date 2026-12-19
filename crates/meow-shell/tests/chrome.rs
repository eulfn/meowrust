//! The shell's own drawing over the page: the loading bar along the top of the window.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyrender::recording::RenderCommand;
use anyrender::{PaintScene, RenderContext, Scene, WindowHandle, WindowRenderer};
use kurbo::{Rect, Shape};
use meow_shell::chrome::{BAR_HEIGHT, ChromeRenderer, ChromeState, bar_fraction, paint_chrome};
use peniko::Color;

/// The rectangles a scene filled, in the order they were drawn.
fn fills(scene: &Scene) -> Vec<Rect> {
    scene
        .commands
        .iter()
        .filter_map(|cmd| match cmd {
            RenderCommand::Fill(fill) => Some(fill.shape.bounding_box()),
            _ => None,
        })
        .collect()
}

#[test]
fn nothing_is_drawn_when_no_page_is_loading() {
    let mut scene = Scene::new();
    let state = ChromeState::default();
    paint_chrome(&mut scene, &state, 800, Instant::now());
    assert!(scene.commands.is_empty(), "{:?}", fills(&scene));
}

#[test]
fn a_loading_page_draws_a_thin_bar_from_the_left_edge() {
    let since = Instant::now();
    let state = ChromeState {
        loading_since: Some(since),
        scale: 2.0,
    };
    let mut scene = Scene::new();
    paint_chrome(&mut scene, &state, 1000, since + Duration::from_secs(1));
    let rects = fills(&scene);
    assert_eq!(rects.len(), 1, "{rects:?}");
    let bar = rects[0];
    assert_eq!((bar.x0, bar.y0), (0.0, 0.0));
    // The height is in CSS pixels, so a 2x screen doubles it.
    assert!((bar.y1 - BAR_HEIGHT * 2.0).abs() < 1e-9, "{bar:?}");
    let want = 1000.0 * bar_fraction(Duration::from_secs(1));
    assert!((bar.x1 - want).abs() < 1e-6, "{bar:?} vs {want}");
}

#[test]
fn the_bar_grows_with_time_but_never_reaches_the_right_edge() {
    let mut last = 0.0;
    for secs in [0, 1, 2, 5, 10, 60, 3600] {
        let f = bar_fraction(Duration::from_secs(secs));
        assert!(
            f > 0.0,
            "a load that just started is still shown: {secs}s gave {f}"
        );
        assert!(
            f >= last,
            "the bar never shrinks: {secs}s gave {f} after {last}"
        );
        assert!(f < 1.0, "a full bar would read as done: {secs}s gave {f}");
        last = f;
    }
    assert!(bar_fraction(Duration::from_secs(10)) > 0.8);
}

/// A window renderer that records into a [`Scene`], standing in for the GPU one.
#[derive(Default)]
struct Recorder {
    scene: Scene,
    size: (u32, u32),
}

impl RenderContext for Recorder {}

impl WindowRenderer for Recorder {
    type ScenePainter<'a> = Scene;

    fn resume<F: FnOnce() + 'static>(
        &mut self,
        _window: Arc<dyn WindowHandle>,
        width: u32,
        height: u32,
        on_ready: F,
    ) {
        self.size = (width, height);
        on_ready();
    }
    fn complete_resume(&mut self) -> bool {
        true
    }
    fn suspend(&mut self) {}
    fn is_active(&self) -> bool {
        true
    }
    fn set_size(&mut self, width: u32, height: u32) {
        self.size = (width, height);
    }
    fn render<F: FnOnce(&mut Scene)>(&mut self, draw_fn: F) {
        self.scene.reset();
        draw_fn(&mut self.scene);
    }
}

fn page(scene: &mut Scene) {
    scene.fill(
        peniko::Fill::NonZero,
        kurbo::Affine::IDENTITY,
        Color::WHITE,
        None,
        &Rect::new(0.0, 0.0, 640.0, 480.0),
        anyrender::AntiAliasing::Enabled,
    );
}

#[test]
fn the_window_renderer_paints_the_bar_over_the_page_while_loading() {
    let mut renderer = ChromeRenderer::new(Recorder::default());
    renderer.set_size(640, 480);
    assert_eq!(
        renderer.inner().size,
        (640, 480),
        "the size reaches the real renderer"
    );

    renderer.render(page);
    assert_eq!(
        fills(&renderer.inner().scene).len(),
        1,
        "idle: the page alone"
    );

    renderer.state.loading_since = Some(Instant::now());
    renderer.render(page);
    let rects = fills(&renderer.inner().scene);
    assert_eq!(rects.len(), 2, "{rects:?}");
    assert_eq!(
        rects[0],
        Rect::new(0.0, 0.0, 640.0, 480.0),
        "the page comes first"
    );
    assert!(
        rects[1].y1 <= BAR_HEIGHT + 1e-9 && rects[1].x1 <= 640.0,
        "{:?}",
        rects[1]
    );

    renderer.state.loading_since = None;
    renderer.render(page);
    assert_eq!(
        fills(&renderer.inner().scene).len(),
        1,
        "a finished load leaves no bar"
    );
}
