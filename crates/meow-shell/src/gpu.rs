//! Which graphics driver a launch loads (A launch loads the driver it draws with). Vulkan's loader opens every driver
//! installed, and a desktop has them all: seven here, one of them a software renderer that brings a whole compiler along,
//! about half of what a small page's process held. The kernel already says which GPUs there are.

use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// The Vulkan loader's own setting: glob patterns over the names of the drivers' manifests.
pub const SELECT: &str = "VK_LOADER_DRIVERS_SELECT";

/// wgpu's setting for the graphics interfaces it starts: Vulkan alone when the choice is made here, since starting
/// OpenGL beside it takes a fifth of a launch and draws nothing.
pub const BACKEND: &str = "WGPU_BACKEND";

/// Whether this process made the choice itself, so it is this process's to take back.
pub static NARROWED: AtomicBool = AtomicBool::new(false);

/// What a user or a test sets to choose for themselves; any of them leaves the choice alone.
const CHOSEN: [&str; 6] = [
    SELECT,
    "VK_LOADER_DRIVERS_DISABLE",
    "VK_DRIVER_FILES",
    "VK_ICD_FILENAMES",
    BACKEND,
    "WGPU_ADAPTER_NAME",
];

/// Whether winit opens a Wayland window, by its own rule. On X11 a GPU may be unable to present (no DRI3: Xvfb, VNC), and
/// only the software renderer can draw there, so every driver stays available.
pub fn on_wayland(display: Option<&OsStr>, socket: Option<&OsStr>) -> bool {
    [display, socket]
        .into_iter()
        .flatten()
        .any(|value| !value.is_empty())
}

/// The value for [`SELECT`] on this machine, or `None` to load them all: when something chose already, or the window will
/// be an X11 one, or a GPU's kernel driver is not one this knows, or there is no GPU and the software renderer is what will
/// draw.
pub fn driver_choice() -> Option<String> {
    let set = |name: &str| std::env::var_os(name);
    if CHOSEN.iter().any(|name| set(name).is_some())
        || !on_wayland(
            set("WAYLAND_DISPLAY").as_deref(),
            set("WAYLAND_SOCKET").as_deref(),
        )
    {
        return None;
    }
    driver_choice_in(Path::new("/sys/class/drm"), &manifests())
}

/// The installed drivers' manifest names, from the folders the loader reads.
fn manifests() -> Vec<String> {
    ["/usr/share/vulkan/icd.d", "/etc/vulkan/icd.d"]
        .iter()
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect()
}

/// [`driver_choice`] for the render nodes under `drm` and these manifests: a pattern for each GPU, every one of which must
/// name an installed driver.
pub fn driver_choice_in(drm: &Path, manifests: &[String]) -> Option<String> {
    let mut patterns = Vec::new();
    for entry in fs::read_dir(drm).ok()?.flatten() {
        if !entry.file_name().to_string_lossy().starts_with("renderD") {
            continue;
        }
        let driver = fs::canonicalize(entry.path().join("device/driver")).ok()?;
        let name = match driver.file_name()?.to_str()? {
            "i915" | "xe" => "intel",
            "amdgpu" | "radeon" => "radeon",
            "nouveau" => "nouveau",
            "nvidia" => "nvidia",
            _ => return None,
        };
        if !manifests.iter().any(|manifest| manifest.contains(name)) {
            return None;
        }
        patterns.push(format!("*{name}*"));
    }
    patterns.sort();
    patterns.dedup();
    (!patterns.is_empty()).then(|| patterns.join(","))
}

/// Run this program again, in place of this process, with every driver and interface allowed: the chosen driver gave no
/// adapter. Does nothing when the choice was not this process's, so it happens once at most.
pub fn restart_with_every_driver() {
    if !NARROWED.load(Ordering::Relaxed) {
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        let error = std::process::Command::new("/proc/self/exe")
            .args(std::env::args_os().skip(1))
            .env(SELECT, "*")
            .env_remove(BACKEND)
            .exec();
        eprintln!("meow-shell: could not start again with every graphics driver: {error}");
    }
}
