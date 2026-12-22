//! A launch loads the driver it draws with: the choice made from the kernel's list of GPUs, on made-up machines.

use std::fs;
use std::os::unix::fs::symlink;

use meow_shell::gpu::{driver_choice_in, on_wayland};

mod common;

use common::TmpDir;

/// A `/sys/class/drm` with one render node for each kernel driver named.
fn machine(drivers: &[&str]) -> TmpDir {
    let root = TmpDir::new("drm");
    for (i, driver) in drivers.iter().enumerate() {
        let device = root.join(format!("renderD{}", 128 + i)).join("device");
        let target = root.join("bus").join(driver);
        fs::create_dir_all(&device).unwrap();
        fs::create_dir_all(&target).unwrap();
        symlink(&target, device.join("driver")).unwrap();
    }
    fs::create_dir_all(root.join("card0")).unwrap();
    root
}

fn choice(drivers: &[&str], manifests: &[&str]) -> Option<String> {
    let manifests: Vec<String> = manifests.iter().map(|m| (*m).to_owned()).collect();
    driver_choice_in(&machine(drivers), &manifests)
}

const ALL: [&str; 5] = [
    "intel_icd.json",
    "intel_hasvk_icd.json",
    "radeon_icd.json",
    "nvidia_icd.json",
    "lvp_icd.json",
];

#[test]
fn a_known_gpu_loads_its_own_driver_alone() {
    assert_eq!(choice(&["i915"], &ALL).as_deref(), Some("*intel*"));
    assert_eq!(choice(&["amdgpu"], &ALL).as_deref(), Some("*radeon*"));
}

#[test]
fn the_choice_is_for_a_wayland_window_alone() {
    let wayland = |display: Option<&str>, socket: Option<&str>| {
        on_wayland(display.map(AsRef::as_ref), socket.map(AsRef::as_ref))
    };
    assert!(!wayland(None, None));
    assert!(!wayland(Some(""), None));
    assert!(wayland(Some("wayland-0"), None));
    assert!(wayland(None, Some("3")));
    assert!(wayland(Some(""), Some("3")));
}

#[test]
fn a_laptop_with_two_gpus_keeps_both() {
    assert_eq!(
        choice(&["i915", "nvidia"], &ALL).as_deref(),
        Some("*intel*,*nvidia*")
    );
    assert_eq!(choice(&["i915", "xe"], &ALL).as_deref(), Some("*intel*"));
}

#[test]
fn anything_else_loads_them_all() {
    // No GPU: the software renderer may be all there is.
    assert_eq!(choice(&[], &ALL), None);
    // A kernel driver not known here, alone or beside a known one.
    assert_eq!(choice(&["i915", "newgpu"], &ALL), None);
    // The GPU's own driver is not installed.
    assert_eq!(
        choice(&["amdgpu"], &["intel_icd.json", "lvp_icd.json"]),
        None
    );
}
