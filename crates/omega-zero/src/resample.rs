pub struct Resampler {
    step: f64,
    scaled: f64,
    pos: f64,
    prev: [i16; 2],
    runaways: u32,
}

/// The most frames made of one of the core's: 8 kHz to 48 is 6. Past it the step has gone
/// wrong, and the loop would fill the memory until the program fell over.
const MOST_PER_FRAME: usize = 16;

impl Resampler {
    pub fn new(src_hz: f64, dst_hz: f64) -> Self {
        let usable = |hz: f64| hz.is_finite() && hz > 0.0;
        let step = if usable(src_hz) && usable(dst_hz) {
            src_hz / dst_hz
        } else {
            1.0
        };
        Resampler {
            step,
            scaled: step,
            pos: 0.0,
            prev: [0, 0],
            runaways: 0,
        }
    }

    pub fn set_ratio(&mut self, ratio: f64) {
        if ratio > 0.0 && ratio.is_finite() {
            self.scaled = self.step / ratio;
        }
    }

    pub fn process(&mut self, src: &[i16], out: &mut Vec<i16>) {
        out.clear();
        let frames = src.len() / 2;
        if frames == 0 {
            return;
        }
        let most = (frames + 1) * MOST_PER_FRAME * 2;
        while self.pos < frames as f64 {
            if out.len() >= most {
                self.ran_away(frames);
                break;
            }
            let i = self.pos as usize;
            let frac = self.pos - i as f64;
            for c in 0..2 {
                let a = tap(&self.prev, src, i, c);
                let b = tap(&self.prev, src, i + 1, c);
                out.push((a + (b - a) * frac).round() as i16);
            }
            self.pos += self.scaled;
        }
        self.pos = (self.pos - frames as f64).max(0.0);
        self.prev = [src[(frames - 1) * 2], src[(frames - 1) * 2 + 1]];
    }

    /// Says what the step had become, and starts over from the rates it was made with.
    fn ran_away(&mut self, frames: usize) {
        self.runaways += 1;
        if self.runaways <= 5 {
            eprintln!(
                "omega-zero: audio: the resampler ran away over {frames} frames: step {:e}, scaled {:e}, at {:e}",
                self.step, self.scaled, self.pos
            );
        }
        self.scaled = self.step;
        self.pos = frames as f64;
    }
}

fn tap(prev: &[i16; 2], src: &[i16], frame: usize, channel: usize) -> f64 {
    if frame == 0 {
        prev[channel] as f64
    } else {
        src[(frame - 1) * 2 + channel] as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_gone_wrong_ends_and_the_sound_goes_on() {
        let src = [1000i16; 735 * 2];
        let (mut good, mut bad) = (Vec::new(), Vec::new());
        let mut r = Resampler::new(44_100.0, 32_768.0);
        r.process(&src, &mut good);
        for wrong in [0.0, 1e-300, -1.0] {
            r.scaled = wrong;
            r.process(&src, &mut bad);
            assert!(bad.len() <= 736 * MOST_PER_FRAME * 2, "{wrong}");
            r.process(&src, &mut bad);
            assert!(
                bad.len().abs_diff(good.len()) <= 2,
                "{wrong}: {}",
                bad.len()
            );
        }
        assert_eq!(r.runaways, 3);
    }

    #[test]
    fn an_endless_ratio_is_not_taken() {
        let mut r = Resampler::new(44_100.0, 48_000.0);
        let was = r.scaled;
        for wrong in [f64::INFINITY, f64::NAN, 0.0, -1.0] {
            r.set_ratio(wrong);
            assert_eq!(r.scaled, was);
        }
    }
}
