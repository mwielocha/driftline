//! The sound effects: the engine's roar and the point defence's fire
//! from recordings (royalty free, baked into the game:
//! assets/audio/engines.wav and gun.wav), made into seamless loops; the
//! rest made by the synthesiser: the thrusters' hiss (a loop, as loud as
//! they push), a missile away, blasts
//! big and small, a hit on the hull, the railgun's shot, docking and
//! leaving, a click, the warning's two tones, and the jump.

use crate::synth::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    Engine,
    Thrusters,
    Gatling,
    Missile,
    Blast,
    SmallBlast,
    Hit,
    Railgun,
    Dock,
    Undock,
    Click,
    Alarm,
    Jump,
}

impl Sfx {
    pub const ALL: [Sfx; 13] = [Sfx::Engine, Sfx::Thrusters, Sfx::Gatling, Sfx::Missile, Sfx::Blast, Sfx::SmallBlast, Sfx::Hit, Sfx::Railgun, Sfx::Dock, Sfx::Undock, Sfx::Click, Sfx::Alarm, Sfx::Jump];

    /// how loud it plays, against the others
    pub fn gain(self) -> f32 {
        match self {
            Sfx::Engine => 0.4,
            Sfx::Thrusters => 0.3,
            Sfx::Gatling => 0.25,
            Sfx::Missile => 0.6,
            Sfx::Blast => 0.9,
            Sfx::SmallBlast => 0.5,
            Sfx::Hit => 0.8,
            Sfx::Railgun => 0.6,
            Sfx::Dock => 0.6,
            Sfx::Undock => 0.5,
            Sfx::Click => 0.22,
            Sfx::Alarm => 0.3,
            Sfx::Jump => 0.7,
        }
    }

    /// the sound, as a WAV file
    pub fn wav(self) -> Vec<u8> {
        wav(&self.render(), false)
    }

    pub fn render(self) -> Buf {
        let mut b = match self {
            Sfx::Engine => engine(),
            Sfx::Thrusters => thrusters(),
            Sfx::Gatling => gatling(),
            Sfx::Missile => missile(),
            Sfx::Blast => blast(3.5, 1.0, 11),
            Sfx::SmallBlast => blast(1.2, 0.35, 12),
            Sfx::Hit => hit(),
            Sfx::Railgun => railgun(),
            Sfx::Dock => dock(),
            Sfx::Undock => undock(),
            Sfx::Click => click(),
            Sfx::Alarm => alarm(),
            Sfx::Jump => jump(),
        };
        normalise(&mut b, 0.9);
        b
    }
}

/// `secs` of silence
fn blank(secs: f32) -> Buf {
    vec![[0.0; 2]; samples(secs)]
}

/// A short metallic thud at `t0`: a body (`freq`, falling), a crunch of
/// noise, and rings (inharmonic partials of `ring`).
fn thud(b: &mut Buf, t0: f32, freq: f32, ring: f32, loud: f32, seed: u32) {
    let mut n = Noise::new(seed);
    let mut bp = Svf::new(900.0, 1.2);
    let mut body = Osc::default();
    let partials = [(1.0, 0.35), (2.76, 0.2), (5.4, 0.12), (8.93, 0.07)];
    let mut rings: Vec<Osc> = partials.iter().map(|_| Osc::default()).collect();
    let start = samples(t0);
    for i in 0..samples(1.2) {
        let Some(s) = b.get_mut(start + i) else { break };
        let t = i as f32 / SR;
        let f = freq * (1.0 + 0.8 * decay(t, 0.02));
        let mut v = body.sine(f) * decay(t, 0.12) * 0.9;
        v += bp.band(n.next()) * decay(t, 0.03) * 1.6;
        for (o, &(k, a)) in rings.iter_mut().zip(partials.iter()) {
            v += o.sine(ring * k) * a * decay(t, 0.35 / k.sqrt());
        }
        v *= loud;
        s[0] += v;
        s[1] += v;
    }
}

/// a hiss at `t0` for `secs`, `centre` Hz, its envelope up in `a` s
fn hiss(b: &mut Buf, t0: f32, secs: f32, centre: f32, a: f32, loud: f32, seed: u32) {
    let mut n = [Noise::new(seed), Noise::new(seed ^ 0x55)];
    let mut f = [Svf::new(centre, 0.8), Svf::new(centre * 1.07, 0.8)];
    let start = samples(t0);
    for i in 0..samples(secs) {
        let Some(s) = b.get_mut(start + i) else { break };
        let t = i as f32 / SR;
        let env = adsr(t, secs * 0.6, a, secs * 0.2, 0.7, secs * 0.4) * loud;
        for c in 0..2 {
            s[c] += f[c].band(n[c].next()) * env;
        }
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

fn thrusters() -> Buf {
    let secs = 2.5;
    let mut b = blank(secs);
    let mut n = [Noise::new(3), Noise::new(4)];
    let mut f = [Svf::new(2600.0, 0.6), Svf::new(2900.0, 0.6)];
    let mut lo = [Svf::new(500.0, 0.7), Svf::new(520.0, 0.7)];
    let mut flutter = Noise::new(5);
    let mut sm = OnePole::default();
    for s in b.iter_mut() {
        let fl = 0.85 + 0.15 * sm.low(flutter.next(), 18.0) * 4.0;
        for c in 0..2 {
            let x = n[c].next();
            s[c] = (f[c].band(x) + lo[c].band(x) * 0.5) * fl;
        }
    }
    crossfade_loop(&mut b, samples(0.4));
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

fn missile() -> Buf {
    let secs = 2.2;
    let mut b = blank(secs);
    // the clamps letting go
    thud(&mut b, 0.0, 85.0, 520.0, 0.9, 7);
    // the motor lighting and roaring away
    let mut n = [Noise::new(8), Noise::new(9)];
    let mut sweep = [Svf::new(400.0, 1.4), Svf::new(400.0, 1.4)];
    let mut roar = [Svf::new(700.0, 0.7), Svf::new(700.0, 0.7)];
    let start = samples(0.08);
    for i in 0..b.len() - start {
        let t = i as f32 / SR;
        let up = (t / 0.25).min(1.0);
        // up to a scream, then falling away as it goes
        let f = 300.0 + 2400.0 * up * up - 900.0 * ((t - 0.5).max(0.0) / 1.6);
        if i % 32 == 0 {
            for c in 0..2 {
                sweep[c].set(f * (1.0 + 0.04 * c as f32), 1.6);
            }
        }
        let env = up * decay((t - 0.3).max(0.0), 0.7);
        for c in 0..2 {
            let x = n[c].next();
            b[start + i][c] += (sweep[c].band(x) * 1.1 + roar[c].low(x) * 1.4) * env;
        }
    }
    let mut rv = Reverb::new(0.4, 0.4);
    rv.apply(&mut b, 0.25, 1.0);
    ends(&mut b, 0.002);
    b
}

/// a blast `secs` long, `size` 0..1 (big: deeper, longer)
fn blast(secs: f32, size: f32, seed: u32) -> Buf {
    let mut b = blank(secs);
    let mut n = [Noise::new(seed), Noise::new(seed * 7 + 1)];
    let mut body = [Svf::new(2000.0, 0.8), Svf::new(2000.0, 0.8)];
    let mut crack = [Svf::new(3000.0, 0.7), Svf::new(3200.0, 0.7)];
    let mut sub = Osc::default();
    let mut spark = Noise::new(seed + 3);
    let mut spark_f = [Svf::new(2500.0, 2.0), Svf::new(3100.0, 2.0)];
    let tau = 0.25 + 0.55 * size;
    for (i, s) in b.iter_mut().enumerate() {
        let t = i as f32 / SR;
        // the body: noise, its cutoff falling as the fireball spreads
        let cut = 80.0 + (2500.0 - 1000.0 * size) * decay(t, 0.08 + 0.25 * size);
        if i % 32 == 0 {
            for f in body.iter_mut() {
                f.set(cut, 0.9);
            }
        }
        let env = (t / 0.004).min(1.0) * decay(t, tau);
        let sub_f = (55.0 - 25.0 * size) + 60.0 * decay(t, 0.05);
        let thump = sub.sine(sub_f) * decay(t, 0.15 + 0.35 * size) * (1.0 + size);
        // bits flying, crackling as they go
        let crackle = if spark.unit() > 0.9985 - 0.001 * size { spark.next() * 3.0 } else { 0.0 } * decay(t, 0.4 + 0.5 * size);
        for c in 0..2 {
            let x = n[c].next();
            let v = body[c].low(x) * 3.0 * env + crack[c].high(x) * decay(t, 0.015) * 0.8 + thump + spark_f[c].band(crackle) * 1.5;
            s[c] = soft(v * 0.8);
        }
    }
    let mut rv = Reverb::new(0.5 + 0.3 * size, 0.5);
    rv.apply(&mut b, 0.3, 1.0);
    ends(&mut b, 0.001);
    b
}

fn hit() -> Buf {
    let mut b = blank(1.6);
    thud(&mut b, 0.0, 62.0, 210.0, 1.0, 13);
    thud(&mut b, 0.035, 90.0, 330.0, 0.4, 14);
    // the hull groaning and rattling after
    let mut n = Noise::new(15);
    let mut f = Svf::new(400.0, 3.0);
    for (i, s) in b.iter_mut().enumerate() {
        let t = i as f32 / SR;
        let rattle = if n.unit() > 0.997 { n.next() } else { 0.0 };
        let v = f.band(rattle * 6.0) * decay(t, 0.35);
        s[0] += v;
        s[1] += v * 0.8;
    }
    let mut rv = Reverb::new(0.35, 0.6);
    rv.apply(&mut b, 0.25, 1.0);
    b
}

fn railgun() -> Buf {
    let mut b = blank(1.4);
    let mut zap = Osc::default();
    let mut zap2 = Osc::default();
    let mut buzz = Osc::default();
    let mut n = [Noise::new(16), Noise::new(17)];
    let mut hp = [Svf::new(4000.0, 0.7), Svf::new(4200.0, 0.7)];
    let mut lp = Svf::new(3000.0, 1.2);
    let mut sub = Osc::default();
    for (i, s) in b.iter_mut().enumerate() {
        let t = i as f32 / SR;
        // the slug away: a crack, and a bolt falling from a shriek to a hum
        let f = 150.0 + 5000.0 * decay(t, 0.04);
        let bolt = lp.low(zap.saw(f) * 0.6 + zap2.sine(f * 1.5) * 0.4) * decay(t, 0.25);
        // the capacitors humming down
        let hum = buzz.pulse(100.0, 0.3) * 0.15 * decay(t, 0.3);
        let thump = sub.sine(50.0 + 100.0 * decay(t, 0.03)) * decay(t, 0.12) * 1.2;
        for c in 0..2 {
            let cr = hp[c].high(n[c].next()) * decay(t, 0.008) * 2.0;
            s[c] = soft((bolt + hum + thump + cr) * 0.9);
        }
    }
    let mut rv = Reverb::new(0.5, 0.3);
    rv.apply(&mut b, 0.3, 1.0);
    ends(&mut b, 0.001);
    b
}

fn dock() -> Buf {
    let mut b = blank(1.9);
    thud(&mut b, 0.0, 95.0, 410.0, 1.0, 18);
    hiss(&mut b, 0.12, 0.8, 3200.0, 0.02, 0.35, 19);
    thud(&mut b, 1.0, 160.0, 1300.0, 0.55, 20);
    thud(&mut b, 1.07, 170.0, 1450.0, 0.4, 21);
    let mut rv = Reverb::new(0.3, 0.6);
    rv.apply(&mut b, 0.2, 1.0);
    b
}

fn undock() -> Buf {
    let mut b = blank(1.5);
    thud(&mut b, 0.0, 150.0, 1200.0, 0.6, 22);
    hiss(&mut b, 0.03, 1.1, 2600.0, 0.01, 0.45, 23);
    thud(&mut b, 0.25, 80.0, 380.0, 0.5, 24);
    let mut rv = Reverb::new(0.3, 0.6);
    rv.apply(&mut b, 0.2, 1.0);
    b
}

fn click() -> Buf {
    let mut b = blank(0.06);
    let mut o = Osc::default();
    let mut n = Noise::new(25);
    let mut f = Svf::new(5000.0, 1.0);
    for (i, s) in b.iter_mut().enumerate() {
        let t = i as f32 / SR;
        let v = o.sine(1700.0) * decay(t, 0.006) + f.band(n.next()) * decay(t, 0.002) * 0.5;
        *s = [v, v];
    }
    b
}

fn alarm() -> Buf {
    let mut b = blank(0.95);
    for (t0, freq) in [(0.0, 880.0), (0.42, 660.0)] {
        let mut o = Osc::default();
        let mut o2 = Osc::default();
        let mut lp = Svf::new(2500.0, 0.7);
        let start = samples(t0);
        for i in 0..samples(0.5) {
            let t = i as f32 / SR;
            let env = adsr(t, 0.32, 0.01, 0.05, 0.8, 0.06);
            let v = (lp.low(o.pulse(freq, 0.5)) * 0.5 + o2.sine(freq) * 0.6) * env;
            if let Some(s) = b.get_mut(start + i) {
                s[0] += v;
                s[1] += v;
            }
        }
    }
    let mut rv = Reverb::new(0.2, 0.5);
    rv.apply(&mut b, 0.15, 1.0);
    b
}

fn jump() -> Buf {
    // (the jump: 4 s falling in, the arrival at the drop)
    const RISE: f32 = crate::jump_fx::COLLAPSE_SECS;
    let secs = RISE + 3.0;
    let mut b = blank(secs);
    let mut n = [Noise::new(26), Noise::new(27)];
    let mut f = [Svf::new(200.0, 2.0), Svf::new(200.0, 2.0)];
    let mut tone = [Osc::default(), Osc::at(0.3)];
    let mut sub = Osc::default();
    for (i, s) in b.iter_mut().enumerate() {
        let t = i as f32 / SR;
        // a rising surge while it falls in, then the drop into the jump
        let rise = (t / RISE).min(1.0);
        let cut = 150.0 + 4000.0 * rise * rise;
        if i % 32 == 0 {
            f[0].set(cut, 2.5);
            f[1].set(cut * 1.05, 2.5);
        }
        let env = if t < RISE { rise * rise } else { decay(t - RISE, 0.7) };
        let boom = if t >= RISE { sub.sine(40.0 + 80.0 * decay(t - RISE, 0.1)) * decay(t - RISE, 0.6) * 1.5 } else { 0.0 };
        for c in 0..2 {
            let shimmer = tone[c].saw(110.0 * (1.0 + 3.0 * rise) * (1.0 + 0.004 * c as f32)) * 0.12 * env;
            s[c] = soft(f[c].band(n[c].next()) * env * 1.5 + shimmer + boom);
        }
    }
    let mut rv = Reverb::new(0.8, 0.4);
    rv.apply(&mut b, 0.35, 1.0);
    ends(&mut b, 0.005);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_sounds() {
        for s in Sfx::ALL {
            let b = s.render();
            assert!(!b.is_empty(), "{s:?}");
            let p = peak(&b);
            assert!(p > 0.5 && p <= 0.91, "{s:?} peak {p}");
            assert!(b.iter().all(|x| x[0].is_finite() && x[1].is_finite()), "{s:?}");
        }
    }
}
