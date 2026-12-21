//! The shell ends the run on any error the Vello renderer reports through `present_result`, so the
//! renderer's own decision about a failed frame decides whether switching workspace or resizing a
//! window closes the browser (review of cfea099).

use std::time::Duration;

use anyrender_vello::{
    FrameStep, PresentWatch, SURFACE_UNAVAILABLE_LIMIT, SURFACE_UNAVAILABLE_REASON, frame_outcome,
};

#[test]
fn a_missing_surface_texture_skips_the_frame_instead_of_ending_the_run() {
    assert_eq!(frame_outcome(FrameStep::SurfaceUnavailable), None);
    assert!(frame_outcome(FrameStep::RenderFailed).is_some());
    assert!(frame_outcome(FrameStep::PollFailed).is_some());
}

#[test]
fn a_surface_that_never_recovers_ends_the_run_after_the_limit() {
    let mut watch = PresentWatch::default();
    for _ in 1..SURFACE_UNAVAILABLE_LIMIT {
        assert_eq!(
            watch.step(FrameStep::SurfaceUnavailable, Duration::ZERO),
            None
        );
    }
    assert_eq!(
        watch.step(FrameStep::SurfaceUnavailable, Duration::ZERO),
        Some(SURFACE_UNAVAILABLE_REASON)
    );
    assert!(SURFACE_UNAVAILABLE_REASON.contains(&SURFACE_UNAVAILABLE_LIMIT.to_string()));
}

#[test]
fn a_presented_frame_clears_the_frames_that_presented_nothing() {
    let mut watch = PresentWatch::default();
    for _ in 1..SURFACE_UNAVAILABLE_LIMIT {
        assert_eq!(
            watch.step(FrameStep::SurfaceUnavailable, Duration::ZERO),
            None
        );
    }
    watch.presented();
    for _ in 1..SURFACE_UNAVAILABLE_LIMIT {
        assert_eq!(
            watch.step(FrameStep::SurfaceUnavailable, Duration::ZERO),
            None
        );
    }
}

#[test]
fn a_render_or_device_failure_keeps_its_own_reason() {
    let mut watch = PresentWatch::default();
    assert_eq!(
        watch.step(FrameStep::RenderFailed, Duration::ZERO),
        Some("failed to render to texture")
    );
    assert_eq!(
        watch.step(FrameStep::PollFailed, Duration::ZERO),
        Some("device poll failed")
    );
}

/// Wayland never reports occlusion, so a window on another workspace or minimised still asks for
/// frames, and each acquire of its hidden surface times out (wgpu waits 1 s) without presenting
/// anything. That timeout is not a surface that never recovers: it may last as long as the window is
/// hidden, so it must not end the run no matter how many frames it happens for.
#[test]
fn a_hidden_window_whose_acquire_times_out_never_ends_the_run() {
    let mut watch = PresentWatch::default();
    for _ in 0..SURFACE_UNAVAILABLE_LIMIT * 10 {
        assert_eq!(
            watch.step(FrameStep::SurfaceUnavailable, Duration::from_millis(1000)),
            None
        );
    }
    for _ in 1..SURFACE_UNAVAILABLE_LIMIT {
        assert_eq!(
            watch.step(FrameStep::SurfaceUnavailable, Duration::ZERO),
            None
        );
    }
    assert_eq!(
        watch.step(FrameStep::SurfaceUnavailable, Duration::ZERO),
        Some(SURFACE_UNAVAILABLE_REASON)
    );
}

/// A resize, a suspend or a resume starts the surface over: the fast failures counted before it
/// belong to the old surface, so the count must not carry them into the new one and end the run
/// after a switch that recovers.
#[test]
fn a_resize_or_resume_starts_the_fast_failure_count_over() {
    let mut watch = PresentWatch::default();
    for _ in 1..SURFACE_UNAVAILABLE_LIMIT {
        assert_eq!(
            watch.step(FrameStep::SurfaceUnavailable, Duration::ZERO),
            None
        );
    }
    watch.reset();
    assert_eq!(
        watch.step(FrameStep::SurfaceUnavailable, Duration::ZERO),
        None,
        "a fast failure after the surface changed counted the ones before it"
    );
}

/// A slow acquire leaves the fast-failure count where it was: it neither adds to it nor clears it,
/// so a surface that fails fast between hidden-window timeouts still reaches the limit.
#[test]
fn a_slow_acquire_leaves_the_fast_failure_count_where_it_was() {
    let mut watch = PresentWatch::default();
    for _ in 1..SURFACE_UNAVAILABLE_LIMIT {
        assert_eq!(
            watch.step(FrameStep::SurfaceUnavailable, Duration::ZERO),
            None
        );
    }
    for _ in 0..SURFACE_UNAVAILABLE_LIMIT * 10 {
        assert_eq!(
            watch.step(FrameStep::SurfaceUnavailable, Duration::from_millis(1000)),
            None
        );
    }
    assert_eq!(
        watch.step(FrameStep::SurfaceUnavailable, Duration::ZERO),
        Some(SURFACE_UNAVAILABLE_REASON)
    );
}
