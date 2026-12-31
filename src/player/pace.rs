use std::time::{Duration, Instant};

use crate::{
    Result,
    decoder::{Frame, Moving},
};

pub(super) fn next_due(due: Instant, delay: Duration, now: Instant) -> Instant {
    (due + delay).max(now)
}

pub(super) struct Paced {
    pub(super) source: Moving,
    pub(super) interval: Duration,
}

impl Paced {
    pub(super) fn next(&mut self) -> Result<Option<Frame>> {
        let Some(mut frame) = self.source.next()? else {
            return Ok(None);
        };
        while frame.delay < self.interval {
            match self.source.next()? {
                Some(skipped) => frame.delay += skipped.delay,
                None => frame.delay = self.interval,
            }
        }
        Ok(Some(frame))
    }
}

#[cfg(test)]
mod tests {
    use std::{iter, vec::IntoIter};

    use image::RgbaImage;

    use super::*;
    use crate::{Error, decoder::Round};

    fn frame(red: u8, milliseconds: u64) -> Result<Frame> {
        Ok(Frame {
            image: RgbaImage::from_pixel(1, 1, image::Rgba([red, 0, 0, 255])),
            delay: Duration::from_millis(milliseconds),
        })
    }

    #[test]
    fn drawing_time_does_not_slow_the_animation_and_late_frames_are_not_chased() {
        let start = Instant::now();
        let after = |milliseconds| start + Duration::from_millis(milliseconds);
        let delay = Duration::from_millis(50);
        assert_eq!(next_due(start, delay, after(20)), after(50));
        assert_eq!(next_due(start, delay, after(3_600_000)), after(3_600_000));
    }

    struct Script(IntoIter<Result<Frame>>);

    impl Round for Script {
        fn next(&mut self) -> Result<Option<Frame>> {
            self.0.next().transpose()
        }

        fn restart(&mut self) -> Result<()> {
            Ok(())
        }
    }

    fn paced(frames: Vec<Result<Frame>>) -> Paced {
        Paced {
            source: Box::new(Script(frames.into_iter())),
            interval: Duration::from_millis(66),
        }
    }

    fn shown(frames: Vec<Result<Frame>>) -> Vec<(u8, u128)> {
        let mut frames = paced(frames);
        iter::from_fn(|| frames.next().unwrap())
            .map(|frame| (frame.image.get_pixel(0, 0)[0], frame.delay.as_millis()))
            .collect()
    }

    #[test]
    fn frames_too_fast_to_show_are_skipped_without_changing_the_speed() {
        let fast = (0..8).map(|index| frame(index, 20)).collect();
        assert_eq!(shown(fast), [(0, 80), (4, 80)]);
        let slow = vec![frame(1, 100), frame(2, 700)];
        assert_eq!(shown(slow), [(1, 100), (2, 700)]);
    }

    #[test]
    fn the_last_frame_of_a_round_is_not_shown_shorter_than_the_others() {
        let frames = (0..5).map(|index| frame(index, 20)).collect();
        assert_eq!(shown(frames), [(0, 80), (4, 66)]);
    }

    #[test]
    fn damage_in_a_skipped_frame_is_not_hidden() {
        let frames = vec![frame(1, 20), Err(Error::NoKittySocket), frame(2, 100)];
        assert!(matches!(paced(frames).next(), Err(Error::NoKittySocket)));
    }
}
