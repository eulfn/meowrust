use anyrender::{
    RegisterResourceErrorKind, RenderContext, ResourceId, WindowHandle, WindowRenderer,
};
use debug_timer::debug_timer;
use futures_channel::oneshot;
use peniko::{Color, ImageData};
use rustc_hash::FxHashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};
use vello::{
    AaConfig, RenderParams, Renderer as VelloRenderer, RendererOptions,
    Scene as VelloScene,
};
use wgpu::{
    CompositeAlphaMode, Features, Limits, PipelineCache, PresentMode, Texture, TextureFormat,
    TextureUsages,
};
use wgpu_context::{
    AlphaConversion, DeviceHandle, SurfaceRenderer, SurfaceRendererConfiguration,
    TextureConfiguration, WGPUContext,
};

use crate::{DEFAULT_THREADS, VelloScenePainter};

/// Drive the wgpu init future. On wasm32 we spawn it onto the JS microtask
/// queue (blocking is not allowed). On native we drive it inline with
/// `pollster::block_on` — there's no ambient async runtime to spawn onto, and
/// `on_ready` then fires before `resume` returns.
#[cfg(target_arch = "wasm32")]
fn spawn_init<F: Future<Output = ()> + 'static>(f: F) {
    wasm_bindgen_futures::spawn_local(f);
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_init<F: Future<Output = ()>>(f: F) {
    pollster::block_on(f);
}

struct ActiveRenderState {
    renderer: VelloRenderer,
    render_surface: SurfaceRenderer<'static>,
}

/// Result of a successful asynchronous resume; both the active state and the
/// `WGPUContext` are returned so the renderer can reclaim the context.
struct InitOutput {
    active: ActiveRenderState,
}

#[allow(clippy::large_enum_variant)]
enum RenderState {
    Suspended,
    Pending {
        receiver: oneshot::Receiver<InitOutput>,
    },
    Active(ActiveRenderState),
}

#[derive(Clone)]
#[non_exhaustive]
pub struct VelloRendererOptions {
    pub features: Option<Features>,
    pub limits: Option<Limits>,
    pub base_color: Color,
    pub antialiasing_method: AaConfig,
    /// Alpha mode used when compositing the window surface.
    pub composite_alpha_mode: anyrender::CompositeAlphaMode,
    /// Cache that wgpu may reuse compiled pipelines from, avoiding shader
    /// compilation on start-up. Creating it, persisting its data and deciding
    /// when it is stale are all the caller's responsibility.
    pub pipeline_cache: Option<PipelineCache>,
    /// Maximum number of frames the presentation engine may queue ahead of the
    /// display. Each queued frame requires a window-sized swapchain surface, so
    /// lower values reduce memory usage and input latency at the cost of less
    /// buffering to absorb slow frames.
    pub desired_maximum_frame_latency: u32,
}

impl Default for VelloRendererOptions {
    fn default() -> Self {
        Self::new()
    }
}

impl VelloRendererOptions {
    pub const fn new() -> Self {
        Self {
            features: None,
            limits: None,
            base_color: Color::WHITE,
            antialiasing_method: AaConfig::Msaa16,
            composite_alpha_mode: anyrender::CompositeAlphaMode::Auto,
            pipeline_cache: None,
            desired_maximum_frame_latency: 1,
        }
    }

    pub fn features(self, features: Features) -> Self {
        Self {
            features: Some(features),
            ..self
        }
    }

    pub fn limits(self, limits: Limits) -> Self {
        Self {
            limits: Some(limits),
            ..self
        }
    }

    pub fn base_color(self, base_color: Color) -> Self {
        Self { base_color, ..self }
    }

    pub fn antialiasing_method(self, antialiasing_method: AaConfig) -> Self {
        Self {
            antialiasing_method,
            ..self
        }
    }

    pub fn composite_alpha_mode(
        self,
        composite_alpha_mode: anyrender::types::CompositeAlphaMode,
    ) -> Self {
        Self {
            composite_alpha_mode,
            ..self
        }
    }

    pub fn pipeline_cache(self, pipeline_cache: PipelineCache) -> Self {
        Self {
            pipeline_cache: Some(pipeline_cache),
            ..self
        }
    }

    pub fn desired_maximum_frame_latency(self, desired_maximum_frame_latency: u32) -> Self {
        Self {
            desired_maximum_frame_latency,
            ..self
        }
    }
}

impl From<anyrender::RendererConfig> for VelloRendererOptions {
    fn from(config: anyrender::RendererConfig) -> Self {
        Self {
            base_color: config.base_color.unwrap_or(Color::WHITE),
            composite_alpha_mode: config.composite_alpha_mode.unwrap_or_default(),
            ..Default::default()
        }
    }
}

/// The step of a frame whose failure decides whether the run ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameStep {
    /// The surface handed out no texture this frame: a timeout, an occluded or out-of-date surface, or a
    /// validation error from an acquire. The surface API's own advice is to skip the frame and try again.
    SurfaceUnavailable,
    /// Drawing the scene into the surface texture failed.
    RenderFailed,
    /// The device poll failed: the device is lost.
    PollFailed,
}

/// The reason a frame step ends the run, or `None` when the step only skips the frame. A missing
/// surface texture is the transient case: a timeout while the window is hidden, another workspace or
/// a resize, an occluded surface, or an acquire the surface reports as out of date. Ending the run
/// there would close the browser on a state the next frame recovers from; the surface API's advice is
/// to skip the frame and try again.
pub fn frame_outcome(step: FrameStep) -> Option<&'static str> {
    match step {
        FrameStep::SurfaceUnavailable => None,
        FrameStep::RenderFailed => Some("failed to render to texture"),
        FrameStep::PollFailed => Some("device poll failed"),
    }
}

/// How many frames in a row may present nothing before the run ends. A resize or a workspace switch
/// recovers within a frame or two, and an occluded window draws none at all on X11, so this is far
/// past either. Wayland never reports occlusion (winit's `Occluded` event is unsupported there), so a
/// window on another workspace or minimised keeps rendering and each acquire times out after wgpu's
/// frame timeout; such a slow acquire is not counted here, so the hidden window cannot trip the limit.
/// Only fast failures — an `Outdated`/`Lost` surface — count, so a surface that never recovers ends the
/// run instead of leaving a blank window that only Ctrl+C closes.
pub const SURFACE_UNAVAILABLE_LIMIT: u32 = 180;

/// A failed surface acquire at least this slow is wgpu's frame timeout on a hidden surface: wgpu's
/// `FRAME_TIMEOUT_MS` is one second, while an `Outdated`/`Lost` failure returns at once.
const SLOW_ACQUIRE: Duration = Duration::from_millis(500);

/// The reason a surface that presented nothing for [`SURFACE_UNAVAILABLE_LIMIT`] frames in a row gives.
pub const SURFACE_UNAVAILABLE_REASON: &str =
    "the surface stayed unavailable for 180 frames in a row";

/// Counts the fast frames in a row that presented nothing, so a surface that never recovers ends the
/// run instead of leaving a blank window that only Ctrl+C closes. A hidden Wayland window's timed-out
/// acquire is slow and leaves the count unchanged.
#[derive(Debug, Default)]
pub struct PresentWatch {
    unavailable: u32,
}

impl PresentWatch {
    /// The reason this step ends the run, or `None` while the frame may be skipped. A render or device
    /// failure keeps its own reason at once; a fast run of frames that present nothing ends the run
    /// once it reaches the limit. `took` is how long the failed surface call waited: at or past
    /// [`SLOW_ACQUIRE`] it was a hidden window's acquire timeout, so it neither counts nor clears the
    /// fast failures before it.
    pub fn step(&mut self, step: FrameStep, took: Duration) -> Option<&'static str> {
        if let Some(reason) = frame_outcome(step) {
            return Some(reason);
        }
        if took >= SLOW_ACQUIRE {
            return None;
        }
        self.unavailable += 1;
        (self.unavailable >= SURFACE_UNAVAILABLE_LIMIT).then_some(SURFACE_UNAVAILABLE_REASON)
    }

    /// A frame reached the screen.
    pub fn presented(&mut self) {
        self.unavailable = 0;
    }

    /// Start the count over: the surface was resized, suspended or resumed, so the fast failures
    /// counted before belong to a surface that is gone. Without this, a switch that recovers can
    /// end the run on the old count.
    pub fn reset(&mut self) {
        self.unavailable = 0;
    }
}

/// Records what a frame step means for the run: a fatal step stores the error the shell exits on, and
/// a frame-only step leaves `present` alone so the next frame tries again. `took` is how long the
/// failed surface call waited, as [`PresentWatch::step`] reads it.
fn record_outcome(
    present: &mut Result<(), &'static str>,
    watch: &mut PresentWatch,
    step: FrameStep,
    took: Duration,
) {
    if let Some(reason) = watch.step(step, took) {
        *present = Err(reason);
    }
}

/// Meowrust: the device and the compiled shaders, made on a thread of their own before there is a
/// window to draw in (`warm_up`). `None` when no device could be made without a surface.
struct Warm(Option<std::thread::JoinHandle<Option<(DeviceHandle, VelloRenderer)>>>);

impl Warm {
    fn take(&mut self) -> Option<(DeviceHandle, VelloRenderer)> {
        self.0.take()?.join().ok().flatten()
    }
}

/// A run that ends before its window opened waits for the thread: a driver at work on it must not
/// meet the process's exit handlers.
impl Drop for Warm {
    fn drop(&mut self) {
        self.take();
    }
}

/// The shader set for `method` alone: Vello compiles one for each method asked for, whether or not a
/// frame ever uses it, and that is most of a first launch.
fn renderer_options(method: AaConfig, pipeline_cache: Option<PipelineCache>) -> RendererOptions {
    RendererOptions {
        antialiasing_support: [method].into_iter().collect(),
        use_cpu: false,
        num_init_threads: DEFAULT_THREADS,
        pipeline_cache,
    }
}

pub struct VelloWindowRenderer {
    // The fields MUST be in this order, so that the surface is dropped before the window
    // Window is cached even when suspended so that it can be reused when the app is resumed after being suspended
    render_state: RenderState,
    present_result: Result<(), &'static str>,
    watch: PresentWatch,
    window_handle: Option<Arc<dyn WindowHandle>>,
    warm: Option<Warm>,

    wgpu_context: WGPUContext,
    scene: VelloScene,
    config: VelloRendererOptions,

    // Resources
    texture_handles: FxHashMap<ResourceId, ImageData>,
}

impl VelloWindowRenderer {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self::with_options(VelloRendererOptions::default())
    }

    pub fn with_options(config: impl Into<VelloRendererOptions>) -> Self {
        let config = config.into();
        Self {
            render_state: RenderState::Suspended,
            present_result: Ok(()),
            watch: PresentWatch::default(),
            wgpu_context: build_wgpu_context(&config),
            config,
            window_handle: None,
            warm: None,
            scene: VelloScene::new(),
            texture_handles: FxHashMap::default(),
        }
    }

    pub fn present_result(&self) -> Result<(), &'static str> {
        self.present_result
    }

    /// Meowrust: the instance this renderer draws through, so a caller that asks which adapter there is
    /// does not start the graphics stack a second time.
    pub fn instance(&self) -> &wgpu::Instance {
        &self.wgpu_context.instance
    }

    /// Meowrust: start making the device and compiling the shaders now, on a thread, for the first
    /// `resume` to take. Without a surface the adapter is the default one; `resume` makes its own when
    /// that adapter cannot draw in the window.
    pub fn warm_up(&mut self) {
        let instance = self.wgpu_context.instance.clone();
        let extra_features = self.wgpu_context.extra_features();
        let override_limits = self.wgpu_context.override_limits();
        let options =
            renderer_options(self.config.antialiasing_method, self.config.pipeline_cache.clone());
        let warming = std::thread::Builder::new()
            .name("meow-gpu-warm".into())
            .spawn(move || {
                let device = pollster::block_on(DeviceHandle::new_from_compatible_surface(
                    instance,
                    None,
                    extra_features,
                    override_limits,
                ))
                .ok()?;
                let renderer = VelloRenderer::new(&device.device, options).ok()?;
                Some((device, renderer))
            });
        self.warm = Some(Warm(warming.ok()));
    }

    pub fn current_device_handle(&self) -> Option<&DeviceHandle> {
        match &self.render_state {
            RenderState::Active(active) => Some(&active.render_surface.device_handle),
            _ => None,
        }
    }
}

impl RenderContext for VelloWindowRenderer {
    fn try_register_custom_resource(
        &mut self,
        resource: Box<dyn std::any::Any>,
    ) -> Result<ResourceId, anyrender::RegisterResourceError> {
        let RenderState::Active(active) = &mut self.render_state else {
            return Err(RegisterResourceErrorKind::NotActive.into());
        };

        if let Ok(texture) = resource.downcast::<Texture>() {
            let id = ResourceId::new();
            self.texture_handles
                .insert(id, active.renderer.register_texture(*texture));
            Ok(id)
        } else {
            Err(anyrender::RegisterResourceErrorKind::UnsupportedResourceKind.into())
        }
    }

    fn unregister_resource(&mut self, resource_id: ResourceId) {
        let RenderState::Active(active) = &mut self.render_state else {
            return;
        };

        if let Some(handle) = self.texture_handles.remove(&resource_id) {
            active.renderer.unregister_texture(handle);
        }
    }

    fn renderer_specific_context(&self) -> Option<Box<dyn std::any::Any>> {
        match &self.render_state {
            RenderState::Active(active) => {
                Some(Box::new(active.render_surface.device_handle.clone()))
            }
            RenderState::Pending { .. } => None,
            RenderState::Suspended => None,
        }
    }
}

fn build_wgpu_context(config: &VelloRendererOptions) -> WGPUContext {
    let features =
        config.features.unwrap_or_default() | Features::CLEAR_TEXTURE | Features::PIPELINE_CACHE;
    WGPUContext::with_features_and_limits(Some(features), config.limits.clone())
}

impl WindowRenderer for VelloWindowRenderer {
    type ScenePainter<'a>
        = VelloScenePainter<'a, 'a>
    where
        Self: 'a;

    fn is_active(&self) -> bool {
        matches!(self.render_state, RenderState::Active { .. })
    }

    fn is_pending(&self) -> bool {
        matches!(self.render_state, RenderState::Pending { .. })
    }

    fn resume<F: FnOnce() + 'static>(
        &mut self,
        window_handle: Arc<dyn WindowHandle>,
        width: u32,
        height: u32,
        on_ready: F,
    ) {
        // Each `resume` must be preceded by `suspend` (or be the first call after
        // construction). Calling while `Pending` or `Active` is a state-machine bug
        // in the embedder: it would orphan the in-flight init's `WGPUContext` and
        // pay for a fresh adapter+device init on the fallback path below.
        if !matches!(self.render_state, RenderState::Suspended) {
            // #[cfg(feature = "tracing")]
            // tracing::warn!("WindowRenderer::resume called from non-Suspended state");
            return;
        }

        let (sender, receiver) = oneshot::channel();
        self.render_state = RenderState::Pending { receiver };
        self.watch.reset();
        self.window_handle = Some(window_handle.clone());

        let surface = self
            .wgpu_context
            .create_surface(window_handle)
            .expect("Error creating surface");
        let instance = self.wgpu_context.instance.clone();
        let extra_features = self.wgpu_context.extra_features();
        let override_limits = self.wgpu_context.override_limits();
        let mut composite_alpha_mode = match self.config.composite_alpha_mode {
            anyrender::CompositeAlphaMode::Auto => CompositeAlphaMode::Auto,
            anyrender::CompositeAlphaMode::Opaque => CompositeAlphaMode::Opaque,
            anyrender::CompositeAlphaMode::Transparent => {
                #[cfg(target_vendor = "apple")]
                {
                    // wgpu is lying in apple's case it uses PreMultiplied in reality
                    // (do not modify shaders for PostMultiplied)
                    CompositeAlphaMode::PostMultiplied
                }
                #[cfg(not(target_vendor = "apple"))]
                {
                    CompositeAlphaMode::PreMultiplied
                }
            }
        };
        let desired_maximum_frame_latency = self.config.desired_maximum_frame_latency;
        let existing_device_handle = self
            .wgpu_context
            .find_compatible_device_handle(Some(&surface));

        let warm = self.warm.take();
        let options =
            renderer_options(self.config.antialiasing_method, self.config.pipeline_cache.clone());

        spawn_init(async move {
            let (warm_device, warm_renderer) = warm
                .and_then(|mut warm| warm.take())
                .filter(|(device, _)| device.adapter.is_surface_supported(&surface))
                .unzip();
            let device_handle = match warm_device.or(existing_device_handle) {
                Some(device_handle) => device_handle,
                None => DeviceHandle::new_from_compatible_surface(
                    instance,
                    Some(&surface),
                    extra_features,
                    override_limits,
                )
                .await
                .expect("Error creating DeviceHandle"),
            };

            let adapter = &device_handle.adapter;
            let caps = surface.get_capabilities(adapter);
            let mut alpha_modes = caps.alpha_modes;

            if !alpha_modes.contains(&composite_alpha_mode) {
                alpha_modes.sort_unstable_by(
                    |first: &CompositeAlphaMode, second: &CompositeAlphaMode| {
                        let first_num = match *first {
                            CompositeAlphaMode::PreMultiplied => 0,
                            CompositeAlphaMode::PostMultiplied => 1,
                            CompositeAlphaMode::Opaque
                            | CompositeAlphaMode::Inherit
                            | CompositeAlphaMode::Auto => 2,
                        };
                        let second_num = match *second {
                            CompositeAlphaMode::PreMultiplied => 0,
                            CompositeAlphaMode::PostMultiplied => 1,
                            CompositeAlphaMode::Opaque
                            | CompositeAlphaMode::Inherit
                            | CompositeAlphaMode::Auto => 2,
                        };
                        first_num.cmp(&second_num)
                    },
                );
                composite_alpha_mode = alpha_modes
                    .first()
                    .copied()
                    .expect("Surface didn't report any alpha modes");
            }

            #[cfg(not(target_vendor = "apple"))]
            let texture_config = Some(TextureConfiguration {
                usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
                format: TextureFormat::Rgba8Unorm,
                alpha_conversion: (composite_alpha_mode == CompositeAlphaMode::PreMultiplied)
                    .then_some(AlphaConversion::Premultiply),
            });
            // TODO: Remove below once gfx-rs/wgpu#9896 gets fixed
            #[cfg(target_vendor = "apple")]
            let texture_config = Some(TextureConfiguration {
                usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
                format: TextureFormat::Rgba8Unorm,
                alpha_conversion: (composite_alpha_mode == CompositeAlphaMode::PostMultiplied
                    || composite_alpha_mode == CompositeAlphaMode::PreMultiplied)
                    .then_some(AlphaConversion::Premultiply),
            });

            let render_surface = SurfaceRenderer::new(
                surface,
                SurfaceRendererConfiguration {
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    formats: vec![TextureFormat::Rgba8Unorm, TextureFormat::Bgra8Unorm],
                    width,
                    height,
                    present_mode: PresentMode::AutoVsync,
                    desired_maximum_frame_latency,
                    alpha_mode: composite_alpha_mode,
                    view_formats: vec![],
                },
                texture_config,
                device_handle,
            )
            .expect("Error creating SurfaceRenderer");

            let renderer = match warm_renderer {
                Some(renderer) => renderer,
                None => VelloRenderer::new(render_surface.device(), options).unwrap(),
            };

            let _ = sender.send(InitOutput {
                active: ActiveRenderState {
                    renderer,
                    render_surface,
                },
            });
            on_ready();
        });
    }

    fn complete_resume(&mut self) -> bool {
        match &mut self.render_state {
            RenderState::Active { .. } => true,
            RenderState::Suspended => false,
            RenderState::Pending { receiver } => match receiver.try_recv() {
                Ok(Some(InitOutput { active })) => {
                    let device_handle = active.render_surface.device_handle.clone();
                    self.wgpu_context.device_pool.push(device_handle);
                    self.render_state = RenderState::Active(active);
                    self.watch.reset();
                    true
                }
                _ => false,
            },
        }
    }

    fn suspend(&mut self) {
        if let RenderState::Active(active) = &mut self.render_state {
            // Unregister all textures on suspend
            for (_id, handle) in self.texture_handles.drain() {
                active.renderer.unregister_texture(handle);
            }
        }
        self.render_state = RenderState::Suspended;
        self.watch.reset();
    }

    fn set_size(&mut self, width: u32, height: u32) {
        if let RenderState::Active(active) = &mut self.render_state {
            active.render_surface.resize(width, height);
        };
        self.watch.reset();
    }

    fn render<F: FnOnce(&mut Self::ScenePainter<'_>)>(&mut self, draw_fn: F) {
        if self.present_result.is_err() {
            return;
        }
        let RenderState::Active(state) = &mut self.render_state else {
            return;
        };

        let render_surface = &mut state.render_surface;

        debug_timer!(timer, feature = "log_frame_times");

        // Regenerate the vello scene
        draw_fn(&mut VelloScenePainter {
            inner: &mut self.scene,
            renderer: Some(&mut state.renderer),
            device_handle: Some(&render_surface.device_handle),
            texture_handles: Some(&mut self.texture_handles),
            pattern_scenes: Default::default(),
            cull_rect: Some(kurbo::Rect::new(
                0.0,
                0.0,
                render_surface.config.width as f64,
                render_surface.config.height as f64,
            )),
        });
        timer.record_time("cmd");

        let acquire_start = Instant::now();
        let texture_view = render_surface.target_texture_view();
        let acquire_took = acquire_start.elapsed();
        let Ok(texture_view) = texture_view else {
            record_outcome(
                &mut self.present_result,
                &mut self.watch,
                FrameStep::SurfaceUnavailable,
                acquire_took,
            );
            render_surface.clear_surface_texture();
            self.scene.reset();
            return;
        };

        for handle in self.texture_handles.values() {
            state.renderer.mark_override_image_dirty(handle);
        }

        if state
            .renderer
            .render_to_texture(
                render_surface.device(),
                render_surface.queue(),
                &self.scene,
                &texture_view,
                &RenderParams {
                    base_color: self.config.base_color,
                    width: render_surface.config.width,
                    height: render_surface.config.height,
                    antialiasing_method: self.config.antialiasing_method,
                },
            )
            .is_err()
        {
            record_outcome(
                &mut self.present_result,
                &mut self.watch,
                FrameStep::RenderFailed,
                Duration::ZERO,
            );
            self.scene.reset();
            return;
        }
        timer.record_time("render");

        drop(texture_view);

        // With an intermediate texture `target_texture_view` returns that view without acquiring, so
        // the acquire of the surface happens here: time it too, or a hidden window's timeout would
        // count as a fast failure.
        let present_start = Instant::now();
        let presented = render_surface.maybe_blit_and_present();
        let present_took = present_start.elapsed();
        if presented.is_err() {
            record_outcome(
                &mut self.present_result,
                &mut self.watch,
                FrameStep::SurfaceUnavailable,
                present_took,
            );
            self.scene.reset();
            return;
        }
        self.watch.presented();
        timer.record_time("present");

        if render_surface
            .device()
            .poll(wgpu::PollType::wait_indefinitely())
            .is_err()
        {
            record_outcome(
                &mut self.present_result,
                &mut self.watch,
                FrameStep::PollFailed,
                Duration::ZERO,
            );
        }

        timer.record_time("wait");
        timer.print_times("vello: ");

        // Empty the Vello scene (memory optimisation)
        self.scene.reset();
    }
}
