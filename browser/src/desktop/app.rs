/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Application entry point, runs the event loop.

use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::{env, thread};

use crossbeam_channel::Receiver;
use servo::protocol_handler::ProtocolRegistry;
use servo::{EventLoopWaker, Opts, Preferences, ServoBuilder, UserContentManager, UserScript};
use url::Url;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::window::WindowId;

use super::event_loop::AppEvent;
use crate::desktop::event_loop::ServoShellEventLoop;
use crate::desktop::headed_window::HeadedWindow;
use crate::desktop::headless_window::HeadlessWindow;
use crate::desktop::profile::{Profile, hand_over};
use crate::desktop::protocols;
use crate::desktop::tracing::trace_winit_event;
use crate::downloads;
use crate::parser::start_url;
use crate::prefs::ServoShellPreferences;
use crate::running_app_state::RunningAppState;
#[cfg(feature = "gamepad")]
use crate::running_app_state::ServoshellGamepadDelegate;
use crate::session::SavedTabs;
use crate::visits::Visits;
use crate::window::{PlatformWindow, ServoShellWindowId, TopLevelWebViewCreationRequest};

pub(crate) enum AppState {
    Initializing,
    Running(Rc<RunningAppState>),
    /// A state were we are in the process of shutting down but still need the reference to the [`RunningAppState`].
    Teardown(Rc<RunningAppState>),
    ShuttingDown,
}

pub struct App {
    opts: Opts,
    preferences: Preferences,
    servoshell_preferences: ServoShellPreferences,
    waker: Box<dyn EventLoopWaker>,
    event_loop_proxy: Option<EventLoopProxy<AppEvent>>,
    initial_url: Url,
    t_start: Instant,
    t: Instant,
    state: AppState,
    later_starts: Option<Receiver<Option<Url>>>,
    /// Goes last: the browser writes its files until then.
    profile: Option<Profile>,
}

impl App {
    pub fn new(
        opts: Opts,
        preferences: Preferences,
        servo_shell_preferences: ServoShellPreferences,
        event_loop: &ServoShellEventLoop,
    ) -> Self {
        let homepage = &servo_shell_preferences.homepage;
        let target = servo_shell_preferences.url.as_ref().unwrap_or(homepage);
        let initial_url = start_url(target, &env::current_dir().unwrap_or_default())
            .unwrap_or_else(|error| {
                log::warn!("{target:?} is not an address: {error:?}");
                Url::parse(homepage).expect("the home page is an address")
            });

        let t = Instant::now();
        App {
            opts,
            preferences,
            servoshell_preferences: servo_shell_preferences,
            waker: event_loop.create_event_loop_waker(),
            event_loop_proxy: event_loop.event_loop_proxy(),
            initial_url,
            t_start: t,
            t,
            state: AppState::Initializing,
            profile: None,
            later_starts: None,
        }
    }

    /// False when the browser that has this profile took over what this one was to open. Comes before anything reads or
    /// writes the profile.
    pub(crate) fn claim_profile(&mut self) -> Result<bool, String> {
        let Some(dir) = self.opts.config_dir.clone() else {
            return Ok(true);
        };
        let given = self.servoshell_preferences.url.is_some();
        let start = Instant::now();
        loop {
            self.profile = Profile::claim(&dir);
            if self.profile.is_some() {
                return Ok(true);
            }
            if !self.by_a_person() {
                // It has to run itself, so it gets an empty profile that is gone afterwards.
                self.opts.config_dir = None;
                return Ok(true);
            }
            if hand_over(&dir, given.then_some(&self.initial_url)).is_ok() {
                return Ok(false);
            }
            if start.elapsed() > Duration::from_secs(5) {
                let dir = dir.display();
                return Err(format!(
                    "meowrust runs already on {dir}, but does not answer."
                ));
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    /// Initialize Application once event loop start running.
    pub fn init(&mut self, active_event_loop: Option<&ActiveEventLoop>) {
        let mut protocol_registry = ProtocolRegistry::default();
        let _ = protocol_registry.register(
            "urlinfo",
            protocols::urlinfo::UrlInfoProtocolHander::default(),
        );
        let _ =
            protocol_registry.register("servo", protocols::servo::ServoProtocolHandler::default());
        let _ = protocol_registry.register("meow", protocols::meow::MeowProtocolHandler);
        let _ = protocol_registry.register(
            "resource",
            protocols::resource::ResourceProtocolHandler::default(),
        );

        let servo_builder = ServoBuilder::default()
            .opts(self.opts.clone())
            .preferences(self.preferences.clone())
            .protocol_registry(protocol_registry)
            .event_loop_waker(self.waker.clone());

        let by_a_person = self.by_a_person();
        let saved_tabs = by_a_person.then(SavedTabs::open).flatten();
        let (mut before, front) = saved_tabs
            .as_ref()
            .map(SavedTabs::last_run)
            .unwrap_or_default();
        // An address given on the command line opens beside the last run's tabs, in front.
        let front = front.filter(|_| self.servoshell_preferences.url.is_none());
        let after = front.map_or_else(Vec::new, |front| before.split_off(front + 1));
        let url = front
            .and_then(|_| before.pop())
            .unwrap_or_else(|| self.initial_url.clone());

        let servo = servo_builder.build();
        // Without a window nobody could stop a file, or say yes to one.
        if active_event_loop.is_some() {
            let folder = dirs::download_dir().or_else(meow_nav::download::downloads_dir);
            downloads::init(folder, self.waker.clone());
        }
        if self.servoshell_preferences.url.is_some() {
            downloads::clicked();
        }
        let platform_window = self.create_platform_window(url.clone(), active_event_loop);

        #[cfg(feature = "webxr")]
        servo.register_webxr_registry(super::webxr::XrDiscoveryWebXrRegistry::new_boxed(
            platform_window.clone(),
            active_event_loop,
            &self.preferences,
        ));

        servo.setup_logging();

        let user_content_manager = Rc::new(UserContentManager::new(&servo));
        for script in load_userscripts(self.servoshell_preferences.userscripts_directory.as_deref())
            .expect("Loading userscripts failed")
        {
            user_content_manager.add_script(Rc::new(script));
        }

        for user_stylesheet in &self.servoshell_preferences.user_stylesheets {
            user_content_manager.add_stylesheet(user_stylesheet.clone());
        }

        let running_state = Rc::new(RunningAppState::new(
            servo,
            self.servoshell_preferences.clone(),
            saved_tabs,
            by_a_person.then(Visits::new),
            self.waker.clone(),
            user_content_manager,
            self.preferences.clone(),
            #[cfg(feature = "gamepad")]
            self.event_loop_proxy
                .clone()
                .map(ServoshellGamepadDelegate::new)
                .map(Rc::new),
        ));
        running_state
            .open_window(
                platform_window,
                TopLevelWebViewCreationRequest::WithUrl(url),
            )
            .add_saved_tabs(before, after);

        self.state = AppState::Running(running_state);
        if by_a_person && let Some(profile) = &mut self.profile {
            self.later_starts = profile.later_starts(self.waker.clone());
        }
    }

    /// Whether this run's tabs and visits are kept: not when a program drives it, when it only takes a picture, or when it
    /// is to leave nothing behind.
    fn by_a_person(&self) -> bool {
        let preferences = &self.servoshell_preferences;
        preferences.webdriver_port.get().is_none()
            && !preferences.exit_after_stable_image
            && preferences.output_image_path.is_none()
            && !self.opts.temporary_storage
    }

    #[servo::servo_tracing::instrument(level = "debug", skip_all)]
    fn create_platform_window(
        &self,
        url: Url,
        active_event_loop: Option<&ActiveEventLoop>,
    ) -> Rc<dyn PlatformWindow> {
        assert_eq!(
            self.servoshell_preferences.headless,
            active_event_loop.is_none()
        );

        let Some(active_event_loop) = active_event_loop else {
            return HeadlessWindow::new(&self.servoshell_preferences);
        };

        HeadedWindow::new(
            &self.servoshell_preferences,
            active_event_loop,
            self.event_loop_proxy
                .clone()
                .expect("Should always have event loop proxy in headed mode."),
            url,
        )
    }

    pub fn pump_servo_event_loop(&mut self, active_event_loop: Option<&ActiveEventLoop>) -> bool {
        let AppState::Running(state) = &self.state else {
            return false;
        };

        let create_platform_window = |url: Url| self.create_platform_window(url, active_event_loop);
        for address in self.later_starts.iter().flat_map(Receiver::try_iter) {
            state.open_for_later_start(address, &create_platform_window);
        }
        if !state.spin_event_loop(Some(&create_platform_window)) {
            self.state = AppState::Teardown(state.clone());
            return false;
        }
        true
    }
}

impl ApplicationHandler<AppEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.init(Some(event_loop));
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        window_event: WindowEvent,
    ) {
        let now = Instant::now();
        trace_winit_event!(
            window_event,
            "@{:?} (+{:?}) {window_event:?}",
            now - self.t_start,
            now - self.t
        );
        self.t = now;

        let AppState::Running(state) = &self.state else {
            return;
        };

        if let Some(window) = state.window(ServoShellWindowId::from(u64::from(window_id)))
            && let Some(headed_window) = window.platform_window().as_headed_window()
        {
            headed_window.handle_winit_window_event(state.clone(), window, window_event);
        }

        if !self.pump_servo_event_loop(event_loop.into()) {
            event_loop.exit();
        }
        // Block until the window gets an event
        event_loop.set_control_flow(ControlFlow::Wait);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, app_event: AppEvent) {
        let AppState::Running(state) = &self.state else {
            return;
        };

        match app_event {
            AppEvent::Waker => (),
            AppEvent::Accessibility(ref event) => {
                if let Some(window) =
                    state.window(ServoShellWindowId::from(u64::from(event.window_id)))
                    && let Some(headed_window) = window.platform_window().as_headed_window()
                {
                    headed_window.handle_winit_app_event(state.clone(), app_event);
                }
            },
            AppEvent::RequestRepaint(window_id) => {
                if let Some(window) = state.window(window_id) {
                    window.set_needs_repaint();
                }
            },
            #[cfg(feature = "gamepad")]
            AppEvent::Gamepad(event, gamepad_name, gamepad_index) => {
                state.handle_gamepad_events(event, gamepad_name, gamepad_index);
            },
        }

        if !self.pump_servo_event_loop(event_loop.into()) {
            event_loop.exit();
        }

        // Block until the window gets an event
        event_loop.set_control_flow(ControlFlow::Wait);
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if !self.preferences.network_http_disk_cache.is_empty()
            && let AppState::Teardown(state) = &self.state
        {
            state.servo.network_manager().store_http_cache_to_disk();
        }
        self.state = AppState::ShuttingDown;
    }
}

fn load_userscripts(userscripts_directory: Option<&Path>) -> std::io::Result<Vec<UserScript>> {
    let mut userscripts = Vec::new();
    if let Some(userscripts_directory) = &userscripts_directory {
        let mut files = std::fs::read_dir(userscripts_directory)?
            .map(|e| e.map(|entry| entry.path()))
            .collect::<Result<Vec<_>, _>>()?;
        files.sort_unstable();
        for file in files {
            let script = std::fs::read_to_string(&file)?;
            userscripts.push(UserScript::new(script, Some(file)));
        }
    }
    Ok(userscripts)
}
