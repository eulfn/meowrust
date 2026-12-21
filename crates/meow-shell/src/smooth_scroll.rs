//! The viewport's scroll animator (Smooth scrolling is the shell's): one glide from where the
//! viewport is to where a key or a script's `behavior: 'smooth'` asked it to go, sampled on the event
//! loop's frame clock. A new request retargets the glide from where it stands (no queue), every
//! sample is clamped to the document's scroll range, and the last sample lands exactly on the target.
//! Nothing here holds a timer: the loop asks [`ScrollAnimator::next_frame`] when to wake, and an
//! animator that has ended is dropped, so an idle page asks for no frames.

use std::time::{Duration, Instant};

/// How long one glide takes, whatever its distance: short enough that a held key still feels
/// immediate, long enough to read as motion.
pub const GLIDE: Duration = Duration::from_millis(150);

/// The gap between two samples while a glide runs: one frame at 60 Hz.
pub const FRAME: Duration = Duration::from_millis(16);

/// One glide of the viewport's y offset, in CSS px.
#[derive(Debug, Clone, PartialEq)]
pub struct ScrollAnimator {
    from: f64,
    to: f64,
    started: Instant,
}

impl ScrollAnimator {
    /// A glide from `from` to `to` that starts one [`FRAME`] before `now`, so the first sample, taken
    /// at the request itself, already moves: a key press shows on the next paint.
    pub fn new(from: f64, to: f64, now: Instant) -> Self {
        Self {
            from,
            to,
            started: now.checked_sub(FRAME).unwrap_or(now),
        }
    }

    /// Send a running glide to `to` from `current`, where the viewport stands now: a new glide, so a
    /// second key press mid-way carries on from the page as it is rather than queueing behind the first.
    pub fn retarget(&mut self, current: f64, to: f64, now: Instant) {
        *self = Self::new(current, to, now);
    }

    /// Where the glide is going.
    pub fn target(&self) -> f64 {
        self.to
    }

    /// The offset at `now`, held to `0..=max`: an ease-out cubic from `from` to `to` over [`GLIDE`],
    /// and exactly `to` (clamped) from the end on, so rounding never leaves the page a pixel short.
    pub fn offset_at(&self, now: Instant, max: f64) -> f64 {
        let to = self.to.clamp(0.0, max.max(0.0));
        if self.done(now) {
            return to;
        }
        let t = now.saturating_duration_since(self.started).as_secs_f64() / GLIDE.as_secs_f64();
        let eased = 1.0 - (1.0 - t).powi(3);
        (self.from + (self.to - self.from) * eased).clamp(0.0, max.max(0.0))
    }

    /// Whether the glide has reached its end at `now`.
    pub fn done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) >= GLIDE
    }

    /// When the loop should take the next sample: one [`FRAME`] after `now`, or the end of the glide
    /// if that is sooner, so the last sample is taken on time.
    pub fn next_frame(&self, now: Instant) -> Instant {
        (now + FRAME).min(self.started + GLIDE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_ends_exactly_on_its_target() {
        let t0 = Instant::now();
        let glide = ScrollAnimator::new(0.0, 517.3, t0);
        let mut last = 0.0;
        let mut now = t0;
        while !glide.done(now) {
            let y = glide.offset_at(now, 10_000.0);
            assert!(y >= last, "the glide went back: {last} -> {y}");
            last = y;
            now = glide.next_frame(now);
        }
        assert_eq!(glide.offset_at(now, 10_000.0), 517.3);
        assert!(
            glide.offset_at(t0, 10_000.0) > 0.0,
            "the first sample did not move"
        );
    }

    #[test]
    fn a_retarget_carries_on_from_where_the_glide_stands() {
        let t0 = Instant::now();
        let mut glide = ScrollAnimator::new(0.0, 600.0, t0);
        let mid = t0 + Duration::from_millis(50);
        let here = glide.offset_at(mid, 10_000.0);
        assert!(here > 0.0 && here < 600.0, "{here}");
        glide.retarget(here, 1200.0, mid);
        assert!(glide.offset_at(mid, 10_000.0) >= here);
        let end = mid + GLIDE;
        assert_eq!(glide.offset_at(end, 10_000.0), 1200.0);
    }

    #[test]
    fn every_sample_is_held_to_the_scroll_range() {
        let t0 = Instant::now();
        let down = ScrollAnimator::new(900.0, 5000.0, t0);
        let up = ScrollAnimator::new(100.0, -800.0, t0);
        let mut now = t0;
        while !down.done(now) {
            assert!(down.offset_at(now, 1000.0) <= 1000.0);
            assert!(up.offset_at(now, 1000.0) >= 0.0);
            now = down.next_frame(now);
        }
        assert_eq!(down.offset_at(now, 1000.0), 1000.0);
        assert_eq!(up.offset_at(now, 1000.0), 0.0);
    }

    #[test]
    fn the_last_frame_is_the_glides_end() {
        let t0 = Instant::now();
        let glide = ScrollAnimator::new(0.0, 100.0, t0);
        let near_end = t0 + GLIDE - FRAME - Duration::from_millis(5);
        assert!(glide.next_frame(near_end) <= t0 - FRAME + GLIDE);
    }
}
