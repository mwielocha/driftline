//! The sound effects, from two royalty-free recordings baked into the
//! game (assets/audio/engines.wav and gun.wav): the engine's roar and the
//! point defence's fire, each its steady part made into a seamless loop
//! (played as loud as the ship is pushed, or while the turrets fire).

use crate::synth::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    Engine,
    Gatling,
}

impl Sfx {
    pub const ALL: [Sfx; 2] = [Sfx::Engine, Sfx::Gatling];

    /// how loud it plays, against the other
    pub fn gain(self) -> f32 {
        match self {
            Sfx::Engine => 0.4,
            Sfx::Gatling => 0.25,
        }
    }

    /// the sound, as a WAV file
    pub fn wav(self) -> Vec<u8> {
        wav(&self.render(), false)
    }

    pub fn render(self) -> Buf {
        let mut b = match self {
            Sfx::Engine => engine(),
            Sfx::Gatling => gatling(),
        };
        normalise(&mut b, 0.9);
        b
    }
}

/// the engine's recording, its steady roar looped (the ends cut, the
/// last half second blended into the first)
fn engine() -> Buf {
    let mut b = read_wav(include_bytes!("../assets/audio/engines.wav"));
    b.truncate(b.len().saturating_sub(samples(0.15)));
    b.drain(..samples(0.05).min(b.len()));
    crossfade_loop(&mut b, samples(0.6));
    b
}

/// the turret's recording, its steady fire looped (from after it opens
/// up to before it stops, blended round)
fn gatling() -> Buf {
    let b = read_wav(include_bytes!("../assets/audio/gun.wav"));
    let mut b = b[samples(0.15).min(b.len())..samples(3.5).min(b.len())].to_vec();
    crossfade_loop(&mut b, samples(0.25));
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_sounds() {
        for s in Sfx::ALL {
            let b = s.render();
            let p = peak(&b);
            assert!(p > 0.5 && p <= 0.91, "{s:?} peak {p}");
            assert!(b.iter().all(|x| x[0].is_finite() && x[1].is_finite()), "{s:?}");
        }
    }
}
