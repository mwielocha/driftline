//! The music:
//!
//! - "Drift", made by the synthesiser, in flight, docked and on the title
//!   screen: a cloud of voices, each moving by semitones within a slowly
//!   shifting cluster, rising out of the dark and sinking back, over a
//!   deep organ pedal; in its middle a slow rising call in the brass,
//!   fifth then octave, and a chord swelling up like a sunrise. A loop:
//!   what rings on past its end is folded back onto its start, so it
//!   plays round without a seam.
//! - In a fight, a techno track (royalty free, eight minutes, baked into
//!   the game: assets/audio/techno.mp3).

use crate::synth::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Track {
    Drift,
    Combat,
}

/// the fight's track, as it came (an MP3)
pub const COMBAT_MP3: &[u8] = include_bytes!("../assets/audio/techno.mp3");
// ---------------------------------------------------------------------
// Drift

/// a vowel's formants: (Hz, loudness) for the first three
type Vowel = [(f32, f32); 3];
const OO: Vowel = [(300.0, 1.0), (870.0, 0.45), (2240.0, 0.12)];
const AH: Vowel = [(730.0, 1.0), (1090.0, 0.6), (2440.0, 0.22)];
const EE: Vowel = [(320.0, 1.0), (2300.0, 0.35), (3000.0, 0.25)];

fn mix_vowel(a: &Vowel, b: &Vowel, k: f32) -> Vowel {
    let mut v = *a;
    for i in 0..3 {
        v[i].0 = a[i].0 + (b[i].0 - a[i].0) * k;
        v[i].1 = a[i].1 + (b[i].1 - a[i].1) * k;
    }
    v
}

/// One voice of the cloud: where it sits in its cluster (-0.5..0.5),
/// how often it moves, its pan and its breathing.
struct Voice {
    place: f32,
    every: f32,
    offset: f32,
    pan: f32,
    breath_k: f32,
    breath_phase: f32,
    vib_rate: f32,
    high: bool,
}

pub fn drift() -> Buf {
    const LEN: f32 = 120.0;
    const TAIL: f32 = 14.0;
    let len = samples(LEN);
    let mut b: Buf = vec![[0.0; 2]; samples(LEN + TAIL)];
    // (0 at the loop's seam, 1 in its middle)
    let swell = |t: f32| 0.5 - 0.5 * (std::f32::consts::TAU * t / LEN).cos();
    let mut rng = Noise::new(42);

    // the cloud
    let n = 16;
    let voices: Vec<Voice> = (0..n)
        .map(|i| {
            let high = i >= n / 2;
            let j = i % (n / 2);
            Voice {
                place: (j as f32 + 0.5) / (n / 2) as f32 - 0.5 + rng.range(-0.04, 0.04),
                every: rng.range(3.0, 7.5),
                offset: rng.range(0.0, 7.0),
                pan: rng.range(-0.8, 0.8),
                // (whole cycles in the loop: it breathes round the seam)
                breath_k: (rng.range(4.0, 11.0)).round(),
                breath_phase: rng.range(0.0, std::f32::consts::TAU),
                vib_rate: rng.range(4.2, 5.4),
                high,
            }
        })
        .collect();
    for v in &voices {
        let mut saws = [Osc::at(rng.unit()), Osc::at(rng.unit())];
        let mut vib = Osc::at(rng.unit());
        let mut formants = [Svf::default(); 3];
        let mut breath = Noise::new(rng.next().to_bits());
        let mut pitch = OnePole::default();
        let mut gains = [0.0; 3];
        const QS: [f32; 3] = [4.0, 6.0, 8.0];
        // where it is gliding to: moved at its own times, a semitone at a
        // time (the cluster's notes, chromatic)
        let target = |t: f32| {
            let s = swell(t);
            let (c, w) = if v.high { (60.0 + 16.0 * s, 3.0 + 7.0 * s) } else { (43.0 + 12.0 * s, 2.0 + 8.0 * s) };
            (c + v.place * w).round()
        };
        let mut held = target(0.0);
        let mut next_move = v.offset;
        // (settled before it starts)
        for _ in 0..2000 {
            pitch.low(held, 0.6);
        }
        for (i, s) in b.iter_mut().enumerate() {
            let t = (i as f32 / SR) % LEN;
            if i as f32 / SR >= next_move {
                held = target(t);
                next_move += v.every;
            }
            if i % 64 == 0 {
                let sw = swell(t);
                let vow = if v.high { mix_vowel(&AH, &EE, sw) } else { mix_vowel(&OO, &AH, sw) };
                let lift = if v.high { 1.15 } else { 1.0 };
                for k in 0..3 {
                    formants[k].set(vow[k].0 * lift, QS[k]);
                    gains[k] = vow[k].1 / QS[k];
                }
            }
            let p = pitch.low(held, 0.6);
            let f = midi(p + 0.1 * vib.sine(v.vib_rate));
            let src = saws[0].saw(f * 1.003) + saws[1].saw(f * 0.997) + breath.next() * 0.08;
            let mut out = 0.0;
            for k in 0..3 {
                out += formants[k].band(src) * gains[k];
            }
            let sw = swell(t);
            let breathe = (0.5 + 0.5 * (std::f32::consts::TAU * v.breath_k * t / LEN + v.breath_phase).sin()).powf(1.5);
            let group = if v.high { sw.powf(1.5) } else { 0.35 + 0.65 * sw };
            let amp = breathe * group * 0.35;
            let [l, r] = pan(out * amp, v.pan);
            s[0] += l;
            s[1] += r;
        }
    }

    // the organ's pedal: C an octave and two below, and the fifth
    let pedal = [(note("C1"), 0.6), (note("C2"), 0.5), (note("G2"), 0.22), (note("C3"), 0.18)];
    let mut oscs: Vec<[Osc; 3]> = pedal.iter().map(|_| [Osc::default(); 3]).collect();
    for (i, s) in b.iter_mut().enumerate() {
        let t = (i as f32 / SR) % LEN;
        let sw = swell(t);
        let amp = 0.12 + 0.3 * sw * sw;
        let mut v = 0.0;
        for (o, &(m, a)) in oscs.iter_mut().zip(pedal.iter()) {
            let f = midi(m);
            v += (o[0].sine(f) + 0.35 * o[1].sine(f * 2.0) + 0.15 * o[2].sine(f * 3.0)) * a;
        }
        s[0] += v * amp;
        s[1] += v * amp;
    }

    // the call: fifth, then octave, then the chord swelling up and away
    let brass = |b: &mut Buf, m: f32, t0: f32, secs: f32, loud: f32, p: f32, seed: u32| {
        let mut r = Noise::new(seed);
        let mut o: [Osc; 3] = [Osc::at(r.unit()), Osc::at(r.unit()), Osc::at(r.unit())];
        let mut lp = Svf::default();
        let f = midi(m);
        let start = samples(t0);
        for i in 0..samples(secs + 5.0) {
            let t = i as f32 / SR;
            let env = adsr(t, secs, 2.2, 1.0, 0.85, 4.5);
            if i % 64 == 0 {
                lp.set(250.0 + 2200.0 * env * env, 0.9);
            }
            let x = o[0].saw(f) + o[1].saw(f * 1.004) + o[2].saw(f * 0.996);
            let v = lp.low(x) * env * loud;
            if let Some(s) = b.get_mut(start + i) {
                let [l, rr] = pan(v, p);
                s[0] += l;
                s[1] += rr;
            }
        }
    };
    brass(&mut b, note("C3"), 36.0, 16.0, 0.16, -0.2, 1);
    brass(&mut b, note("G3"), 39.5, 12.5, 0.13, 0.2, 2);
    brass(&mut b, note("C4"), 43.0, 9.0, 0.12, 0.0, 3);
    for (k, m) in ["C3", "G3", "C4", "E4", "G4"].iter().enumerate() {
        brass(&mut b, note(m), 47.0 + 0.3 * k as f32, 11.0, 0.09, -0.6 + 0.3 * k as f32, 10 + k as u32);
    }

    // the dark between: a wind of noise, its colour drifting
    let mut wn = [Noise::new(77), Noise::new(78)];
    let mut wf = [Svf::default(), Svf::default()];
    for (i, s) in b.iter_mut().enumerate() {
        let t = (i as f32 / SR) % LEN;
        if i % 64 == 0 {
            let c = 300.0 + 500.0 * (0.5 + 0.5 * (std::f32::consts::TAU * 3.0 * t / LEN).sin());
            wf[0].set(c, 1.5);
            wf[1].set(c * 1.3, 1.5);
        }
        for c in 0..2 {
            s[c] += wf[c].band(wn[c].next()) * 0.05;
        }
    }

    let mut rv = Reverb::new(0.95, 0.35);
    rv.apply(&mut b, 0.65, 0.7);
    fold_loop(&mut b, len);
    normalise(&mut b, 0.8);
    b
}

#[cfg(test)]
mod render {
    /// (by hand: the music and effects made written out as WAV into
    /// $DRIFTLINE_WAV_DIR, with how long the music took)
    #[test]
    #[ignore]
    fn write_out() {
        let dir = std::env::var("DRIFTLINE_WAV_DIR").unwrap_or_else(|_| ".".into());
        let t = std::time::Instant::now();
        std::fs::write(format!("{dir}/drift.wav"), crate::synth::wav(&super::drift(), false)).unwrap();
        eprintln!("drift {:?}", t.elapsed());
        for s in crate::sfx::Sfx::ALL {
            std::fs::write(format!("{dir}/sfx_{s:?}.wav"), s.wav()).unwrap();
        }
    }
}
