//! The shell ends the run on any error the Vello renderer reports through `present_result`, so the
//! renderer's own decision about a failed frame decides whether switching workspace or resizing a
//! window closes the browser (review of cfea099).

use anyrender_vello::{FrameStep, frame_outcome};

#[test]
fn a_missing_surface_texture_skips_the_frame_instead_of_ending_the_run() {
    assert_eq!(frame_outcome(FrameStep::SurfaceUnavailable), None);
    assert!(frame_outcome(FrameStep::RenderFailed).is_some());
    assert!(frame_outcome(FrameStep::PollFailed).is_some());
}
