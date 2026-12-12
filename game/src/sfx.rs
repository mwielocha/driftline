//! The sound effects, from two royalty-free recordings baked into the
//! game (assets/audio/engines.wav and gun.wav): the engine's roar and the
//! point defence's fire, each its steady part made into a seamless loop
//! (played as loud as the ship is pushed, or while the turrets fire),
//! the thrusters' hiss (assets/audio/thrusters.wav), and the warning's
//! alarm (assets/audio/alarm.wav, while the warning bar shows). And,
//! once each time: a missile leaving the
//! ship (assets/audio/missile.wav), the railgun firing
//! (assets/audio/railgun.wav), the ship taking damage
//! (assets/audio/impact.wav: its seven hits, one picked each time), a jump
//! winding up (assets/audio/jump.wav) and its arrival
//! (assets/audio/gong.wav).

use crate::synth::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    Engine,
    Gatling,
    Thrusters,
    Missile,
    Railgun,
    /// a projectile striking the hull: one of the recording's hits
    Hit(u8),
    Gong,
    Alarm,
    Jump,
}

impl Sfx {
    pub const ALL: [Sfx; 15] = [
        Sfx::Engine,
        Sfx::Gatling,
        Sfx::Thrusters,
        Sfx::Missile,
        Sfx::Railgun,
        Sfx::Hit(0),
        Sfx::Hit(1),
        Sfx::Hit(2),
        Sfx::Hit(3),
        Sfx::Hit(4),
        Sfx::Hit(5),
        Sfx::Hit(6),
        Sfx::Gong,
        Sfx::Alarm,
        Sfx::Jump,
    ];

    /// how many hits the impacts' recording holds
    pub const HITS: u8 = 7;

    /// played over and over (its loudness following what the ship does),
    /// not once
    pub fn looped(self) -> bool {
        !matches!(self, Sfx::Missile | Sfx::Railgun | Sfx::Hit(_) | Sfx::Gong | Sfx::Jump)
    }

    /// how loud it plays, against the other
    pub fn gain(self) -> f32 {
        match self {
            Sfx::Engine => 0.9,
            Sfx::Gatling => 0.7,
            Sfx::Thrusters => 0.8,
            Sfx::Missile => 0.9,
            Sfx::Railgun => 0.9,
            Sfx::Hit(_) => 1.0,
            Sfx::Gong => 1.0,
            Sfx::Alarm => 0.6,
            Sfx::Jump => 0.9,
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
            // (one of the recording's run of hits: where each starts and
            // how long it rings)
            Sfx::Hit(k) => {
                let (from, secs) = IMPACTS[(k as usize).min(IMPACTS.len() - 1)];
                once(include_bytes!("../assets/audio/impact.wav"), from, secs, 0.05)
            }
            Sfx::Gong => louder(once(include_bytes!("../assets/audio/gong.wav"), 0.1, 6.0, 1.2), 1.4),
            Sfx::Alarm => alarm(),
            // (its rise, its peak (played slow and speeding up through
            // the fall, to reach it at the flash) and a second after)
            Sfx::Jump => once(include_bytes!("../assets/audio/jump.wav"), 0.0, JUMP_SECS, 0.3),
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

/// the thrusters' recording, its steady hiss looped (the silent end cut,
/// the last 0.3 s blended into the first)
fn thrusters() -> Buf {
    let mut b = read_wav(include_bytes!("../assets/audio/thrusters.wav"));
    b.truncate(samples(2.33).min(b.len()));
    crossfade_loop(&mut b, samples(0.3));
    b
}

/// the warning's recording, a beep every half second: ten of them, from
/// the first (a whole number: it loops in step), the seam blended
fn alarm() -> Buf {
    let b = read_wav(include_bytes!("../assets/audio/alarm.wav"));
    let mut b = b[samples(0.1).min(b.len())..samples(5.12).min(b.len())].to_vec();
    crossfade_loop(&mut b, samples(0.02));
    b
}

/// the hits in the impacts' recording: where each starts, s, and how long
/// it rings (found by its loudness: each a sharp rise, its ring down to
/// near silence before the next)
const IMPACTS: [(f32, f32); 7] = [(0.13, 0.16), (0.43, 0.22), (0.79, 0.24), (1.2, 0.16), (1.51, 0.2), (1.92, 0.12), (2.24, 0.25)];

/// how long the jump's sound runs: started this long before the flash,
/// cut off just past its peak (its roar dying as the screen whites out)
pub const JUMP_SECS: f32 = 2.2;

/// `b` driven `k` times harder into a soft limit: its peaks rounded off,
/// the whole of it the louder for it
fn louder(mut b: Buf, k: f32) -> Buf {
    normalise(&mut b, 1.0);
    for s in b.iter_mut() {
        s[0] = (s[0] * k).tanh();
        s[1] = (s[1] * k).tanh();
    }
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
