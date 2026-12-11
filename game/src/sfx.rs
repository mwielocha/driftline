//! The sound effects, from two royalty-free recordings baked into the
//! game (assets/audio/engines.wav and gun.wav): the engine's roar and the
//! point defence's fire, each its steady part made into a seamless loop
//! (played as loud as the ship is pushed, or while the turrets fire); and
//! the thrusters, made from the engine's: its low roar taken out, a
//! hiss left, pitched up. And, once each time: a missile leaving the
//! ship (assets/audio/missile.wav), the railgun firing
//! (assets/audio/railgun.wav), and anything hitting the ship
//! (assets/audio/hit.wav).

use crate::synth::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    Engine,
    Gatling,
    Thrusters,
    Missile,
    Railgun,
    Hit,
}

impl Sfx {
    pub const ALL: [Sfx; 6] = [Sfx::Engine, Sfx::Gatling, Sfx::Thrusters, Sfx::Missile, Sfx::Railgun, Sfx::Hit];

    /// played over and over (its loudness following what the ship does),
    /// not once
    pub fn looped(self) -> bool {
        !matches!(self, Sfx::Missile | Sfx::Railgun | Sfx::Hit)
    }

    /// how loud it plays, against the other
    pub fn gain(self) -> f32 {
        match self {
            Sfx::Engine => 0.9,
            Sfx::Gatling => 0.7,
            Sfx::Thrusters => 0.8,
            Sfx::Missile => 0.9,
            Sfx::Railgun => 0.9,
            Sfx::Hit => 1.0,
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
            Sfx::Thrusters => thrusters(),
            Sfx::Missile => once(include_bytes!("../assets/audio/missile.wav"), 0.04, 3.5, 0.5),
            Sfx::Railgun => once(include_bytes!("../assets/audio/railgun.wav"), 0.08, 1.2, 0.12),
            Sfx::Hit => once(include_bytes!("../assets/audio/hit.wav"), 0.4, 1.2, 0.1),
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

/// The thrusters, from the engine's recording: the rumble under 700 Hz
/// taken out, a band round 2.5 kHz brought up (the jets' hiss), and
/// played half as fast again (higher, smaller), looped.
fn thrusters() -> Buf {
    let src = engine();
    let mut low = [Svf::default(), Svf::default()];
    let mut air = [Svf::default(), Svf::default()];
    for c in 0..2 {
        low[c].set(700.0, 0.7);
        air[c].set(2500.0, 0.9);
    }
    let thin: Buf = src
        .iter()
        .map(|s| {
            let mut o = [0.0; 2];
            for c in 0..2 {
                let high = s[c] - low[c].low(s[c]);
                o[c] = high + air[c].band(s[c]) * 1.5;
            }
            o
        })
        .collect();
    // (pitched up: read through at 1.5 times, between the samples)
    const UP: f32 = 1.5;
    let n = ((thin.len() - 1) as f32 / UP) as usize;
    let mut b: Buf = (0..n)
        .map(|i| {
            let x = i as f32 * UP;
            let (j, k) = (x as usize, x.fract());
            let (a, z) = (thin[j], thin[(j + 1).min(thin.len() - 1)]);
            [a[0] + (z[0] - a[0]) * k, a[1] + (z[1] - a[1]) * k]
        })
        .collect();
    // (the filters settling at the start: cut, and the ends blended round)
    b.drain(..samples(0.05).min(b.len()));
    crossfade_loop(&mut b, samples(0.4));
    b
}

/// A sound played once, from its recording: its silent lead-in (`lead`
/// s) cut, cut off `secs` in, its last `fade` s faded out.
fn once(wav: &[u8], lead: f32, secs: f32, fade: f32) -> Buf {
    let mut b = read_wav(wav);
    b.drain(..samples(lead).min(b.len()));
    b.truncate(samples(secs).min(b.len()));
    let (n, fade) = (b.len(), samples(fade).min(b.len()));
    for (i, s) in b[n - fade..].iter_mut().enumerate() {
        let k = 1.0 - i as f32 / fade as f32;
        s[0] *= k;
        s[1] *= k;
    }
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
