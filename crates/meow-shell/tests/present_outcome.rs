//! The shell ends the run on any error the Vello renderer reports through `present_result`, so the
//! renderer's own decision about a failed frame decides whether switching workspace or resizing a
//! window closes the browser (review of cfea099).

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
        assert_eq!(watch.step(FrameStep::SurfaceUnavailable), None);
    }
    assert_eq!(
        watch.step(FrameStep::SurfaceUnavailable),
        Some(SURFACE_UNAVAILABLE_REASON)
    );
    assert!(SURFACE_UNAVAILABLE_REASON.contains(&SURFACE_UNAVAILABLE_LIMIT.to_string()));
}

#[test]
fn a_presented_frame_clears_the_frames_that_presented_nothing() {
    let mut watch = PresentWatch::default();
    for _ in 1..SURFACE_UNAVAILABLE_LIMIT {
        assert_eq!(watch.step(FrameStep::SurfaceUnavailable), None);
    }
    watch.presented();
    for _ in 1..SURFACE_UNAVAILABLE_LIMIT {
        assert_eq!(watch.step(FrameStep::SurfaceUnavailable), None);
    }
}

#[test]
fn a_render_or_device_failure_keeps_its_own_reason() {
    let mut watch = PresentWatch::default();
    assert_eq!(
        watch.step(FrameStep::RenderFailed),
        Some("failed to render to texture")
    );
    assert_eq!(
        watch.step(FrameStep::PollFailed),
        Some("device poll failed")
    );
}
