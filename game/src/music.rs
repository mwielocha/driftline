//! The music, all of it made by the synthesiser:
//!
//! - In flight, "Drift": a cloud of voices, each moving by semitones
//!   within a slowly shifting cluster, rising out of the dark and sinking
//!   back, over a deep organ pedal; in its middle a slow rising call in
//!   the brass, fifth then octave, and a chord swelling up like a sunrise.
//! - Docked, "Station Waltz": a gentle waltz, a plucked bass and strings
//!   on the off beats under a flute, the second time round the strings
//!   taking the tune with a bell over it.
//! - In a fight, "Contact": techno at 135 beats a minute in five parts
//!   played together, brought in as the fight grows: a dark pad and
//!   percussion when a ship has you locked, the kick, the claps and a
//!   rolling bass once shots fly, and an acid lead over it all with
//!   missiles coming or the hull hit.
//!
//! Each a loop: what rings on past its end is folded back onto its
//! start, so it plays round without a seam.

use crate::synth::*;

/// the pieces, each one part (the fight, five)
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Track {
    Drift,
    Waltz,
    /// the fight's parts: 0 pad, 1 percussion, 2 bass, 3 drums, 4 lead
    Contact(u8),
}

pub const CONTACT_PARTS: u8 = 5;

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

// ---------------------------------------------------------------------
// Station Waltz

const BEAT: f32 = 0.4;
const BAR: f32 = BEAT * 3.0;

/// the chords, by bar: bass root, and the three notes over it
fn chord(name: &str) -> (&'static str, [&'static str; 3]) {
    match name {
        "D" => ("D2", ["F#3", "A3", "D4"]),
        "A7" => ("A1", ["G3", "C#4", "E4"]),
        "G" => ("G1", ["G3", "B3", "D4"]),
        "D/A" => ("A1", ["F#3", "A3", "D4"]),
        "Em" => ("E2", ["G3", "B3", "E4"]),
        "Bm" => ("B1", ["F#3", "B3", "D4"]),
        "E7" => ("E2", ["G#3", "B3", "D4"]),
        _ => panic!("chord {name}"),
    }
}

/// the fifth above a bass note, an octave down (the waltz's other bass
/// note)
fn fifth_below(root: &str) -> f32 {
    let r = note(root);
    if r - 5.0 >= note("E1") { r - 5.0 } else { r + 7.0 }
}

const WALTZ: [(&str, &str); 32] = [
    ("D", "F#5:2 G5:1"),
    ("D", "A5:3"),
    ("A7", "G5:2 E5:1"),
    ("A7", "C#5:3"),
    ("A7", "E5:2 F#5:1"),
    ("A7", "G5:2 B5:1"),
    ("D", "A5:2 F#5:1"),
    ("D", "D5:3"),
    ("D", "F#5:1 A5:1 D6:1"),
    ("D", "C#6:2 B5:1"),
    ("G", "B5:2 A5:1"),
    ("G", "G5:3"),
    ("D/A", "F#5:2 A5:1"),
    ("A7", "G5:1 E5:1 C#5:1"),
    ("D", "D5:3"),
    ("D", "-:2 A4:1"),
    ("G", "B4:2 D5:1"),
    ("G", "G5:3"),
    ("D", "F#5:2 E5:1"),
    ("D", "D5:3"),
    ("Em", "E5:2 G5:1"),
    ("A7", "B5:2 A5:1"),
    ("D", "F#5:3"),
    ("D", "-:2 A4:1"),
    ("Bm", "B4:1 D5:1 F#5:1"),
    ("Bm", "B5:3"),
    ("E7", "G#5:2 E5:1"),
    ("A7", "A5:2 G5:1"),
    ("D", "F#5:2 D5:1"),
    ("A7", "E5:2 C#5:1"),
    ("D", "D5:3"),
    ("D", "-:3"),
];

/// the tune: (note, start s, length s)
fn waltz_tune(from: f32) -> Vec<(f32, f32, f32)> {
    let mut v = Vec::new();
    for (bar, (_, line)) in WALTZ.iter().enumerate() {
        let mut beat = 0.0;
        for tok in line.split_whitespace() {
            let (n, l) = tok.split_once(':').unwrap();
            let l: f32 = l.parse().unwrap();
            if n != "-" {
                v.push((note(n), from + bar as f32 * BAR + beat * BEAT, l * BEAT));
            }
            beat += l;
        }
    }
    v
}

fn add(b: &mut Buf, start: usize, i: usize, v: [f32; 2]) {
    if let Some(s) = b.get_mut(start + i) {
        s[0] += v[0];
        s[1] += v[1];
    }
}

fn flute(b: &mut Buf, m: f32, t0: f32, secs: f32, loud: f32, p: f32, seed: u32) {
    let f = midi(m);
    let mut o = [Osc::default(), Osc::default(), Osc::default()];
    let mut vib = Osc::default();
    let mut n = Noise::new(seed);
    let mut bf = Svf::new(f * 2.0, 3.0);
    let start = samples(t0);
    for i in 0..samples(secs + 0.4) {
        let t = i as f32 / SR;
        let env = adsr(t, secs * 0.95, 0.06, 0.1, 0.85, 0.18);
        let depth = ((t - 0.25) / 0.4).clamp(0.0, 1.0) * 0.12;
        let ff = f * 2f32.powf(depth * vib.sine(5.0) / 12.0);
        let x = o[0].sine(ff) + 0.18 * o[1].sine(ff * 2.0) + 0.06 * o[2].sine(ff * 3.0) + bf.band(n.next()) * 0.15;
        add(b, start, i, pan(x * env * loud, p));
    }
}

fn strings(b: &mut Buf, m: f32, t0: f32, secs: f32, loud: f32, p: f32, a: f32, r: f32, cut: f32, seed: u32) {
    let f = midi(m);
    let mut rn = Noise::new(seed);
    let mut o = [Osc::at(rn.unit()), Osc::at(rn.unit()), Osc::at(rn.unit())];
    let mut vib = Osc::at(rn.unit());
    let mut lp = [Svf::new(cut, 0.7), Svf::new(cut, 0.7)];
    let start = samples(t0);
    for i in 0..samples(secs + r + 0.05) {
        let t = i as f32 / SR;
        let env = adsr(t, secs, a, 0.2, 0.8, r);
        let ff = f * 2f32.powf(0.08 * vib.sine(5.5) / 12.0);
        let l = o[0].saw(ff * 1.004) + o[1].saw(ff) * 0.6;
        let rr = o[2].saw(ff * 0.996) + o[1].saw(ff * 1.0) * 0.0 + l * 0.4;
        let w = [lp[0].low(l), lp[1].low(rr)];
        let [pl, pr] = pan(1.0, p);
        add(b, start, i, [w[0] * env * loud * pl, w[1] * env * loud * pr]);
    }
}

fn bell(b: &mut Buf, m: f32, t0: f32, loud: f32, p: f32) {
    let f = midi(m);
    let mut o = [Osc::default(), Osc::default(), Osc::default(), Osc::default()];
    let parts = [(1.0, 1.0, 1.2), (2.0, 0.4, 0.8), (2.76, 0.3, 0.5), (5.4, 0.15, 0.25)];
    let start = samples(t0);
    for i in 0..samples(2.0) {
        let t = i as f32 / SR;
        let mut x = 0.0;
        for (os, &(k, a, tau)) in o.iter_mut().zip(parts.iter()) {
            x += os.sine(f * k) * a * decay(t, tau);
        }
        let x = x * (t / 0.002).min(1.0);
        add(b, start, i, pan(x * loud, p));
    }
}

pub fn waltz() -> Buf {
    let pass = WALTZ.len() as f32 * BAR;
    let len = samples(pass * 2.0);
    let mut b: Buf = vec![[0.0; 2]; samples(pass * 2.0 + 6.0)];
    let mut rng = Noise::new(9);
    for round in 0..2 {
        let from = round as f32 * pass;
        for (bar, (ch, _)) in WALTZ.iter().enumerate() {
            let t0 = from + bar as f32 * BAR;
            let (root, notes) = chord(ch);
            // oom: the bass plucked (the fifth below every other bar of a
            // chord held)
            let same_as_last = bar > 0 && WALTZ[bar - 1].0 == *ch;
            let bass = if same_as_last && bar % 2 == 1 { fifth_below(root) } else { note(root) };
            let mut pl = Pluck::new(midi(bass), 0.35, &mut rng);
            let mut sub = Osc::default();
            let start = samples(t0);
            for i in 0..samples(BAR) {
                let t = i as f32 / SR;
                let v = pl.next() * 0.9 + sub.sine(midi(bass)) * 0.25 * decay(t, 0.5);
                add(&mut b, start, i, [v, v]);
            }
            // pah, pah: the strings on the off beats
            for beat in 1..3 {
                for (k, n) in notes.iter().enumerate() {
                    strings(&mut b, note(n), t0 + beat as f32 * BEAT, 0.16, 0.06, -0.4 + 0.4 * k as f32, 0.012, 0.18, 1800.0, rng.next().to_bits());
                }
            }
            // the second time round, the strings holding the chord under
            if round == 1 {
                for (k, n) in notes.iter().enumerate() {
                    strings(&mut b, note(n) + 12.0, t0, BAR, 0.025, -0.5 + 0.5 * k as f32, 0.4, 0.5, 2200.0, rng.next().to_bits());
                }
            }
        }
        // the tune: the flute, then the strings with the flute an octave
        // up, a bell on every other bar's first note
        for (k, &(m, t, l)) in waltz_tune(from).iter().enumerate() {
            if round == 0 {
                flute(&mut b, m, t, l, 0.32, 0.1, k as u32 + 100);
            } else {
                strings(&mut b, m, t, l, 0.12, -0.15, 0.08, 0.3, 2600.0, k as u32 + 200);
                flute(&mut b, m + 12.0, t, l, 0.1, 0.25, k as u32 + 300);
                let bar = ((t - from) / BAR).floor() as usize;
                if bar % 2 == 0 && ((t - from) - bar as f32 * BAR) < 0.01 {
                    bell(&mut b, m + 12.0, t, 0.08, 0.4);
                }
            }
        }
    }
    let mut rv = Reverb::new(0.82, 0.45);
    rv.apply(&mut b, 0.4, 0.85);
    fold_loop(&mut b, len);
    normalise(&mut b, 0.8);
    b
}

// ---------------------------------------------------------------------
// Contact

/// samples in a sixteenth at 135 a minute (a whole number: the parts
/// keep in step to the sample)
const SIXTEENTH: usize = 4900;
const BARS: usize = 32;
const STEPS: usize = BARS * 16;

/// the harmony, by bar: semitones from A
fn root(bar: usize) -> f32 {
    match bar {
        12 | 13 | 24 | 25 => -4.0,
        14 | 15 | 26 | 27 => -2.0,
        20..=23 => 5.0,
        _ => 0.0,
    }
}

fn at(step: usize) -> usize {
    step * SIXTEENTH
}

fn add_mono(b: &mut Buf, start: usize, i: usize, v: f32) {
    add(b, start, i, [v, v]);
}

fn kick(b: &mut Buf, start: usize, loud: f32) {
    let mut o = Osc::default();
    let mut n = Noise::new(start as u32 + 1);
    let mut hp = Svf::new(3000.0, 0.7);
    for i in 0..samples(0.4) {
        let t = i as f32 / SR;
        let f = 47.0 + 120.0 * decay(t, 0.035);
        let env = decay(t, 0.22) * (t / 0.001).min(1.0);
        let v = soft((o.sine(f) * env * 1.6 + hp.high(n.next()) * decay(t, 0.002) * 0.4) * 1.3);
        add_mono(b, start, i, v * loud);
    }
}

fn clap(b: &mut Buf, start: usize, loud: f32, seed: u32) {
    let mut n = Noise::new(seed);
    let mut bp = Svf::new(1150.0, 1.3);
    for i in 0..samples(0.3) {
        let t = i as f32 / SR;
        let bursts = [0.0, 0.011, 0.022].iter().map(|&o| decay(t - o, 0.004) * if t >= o { 1.0 } else { 0.0 }).sum::<f32>();
        let env = bursts + decay(t - 0.022, 0.11) * if t >= 0.022 { 0.6 } else { 0.0 };
        let v = bp.band(n.next()) * env * 2.2;
        add_mono(b, start, i, v * loud);
    }
}

fn hat(b: &mut Buf, start: usize, tau: f32, loud: f32, p: f32, seed: u32) {
    let mut n = Noise::new(seed);
    let mut hp = Svf::new(8500.0, 0.9);
    let mut bp = Svf::new(11000.0, 1.0);
    for i in 0..samples(tau * 6.0) {
        let t = i as f32 / SR;
        let x = n.next();
        let v = (hp.high(x) + bp.band(x) * 0.5) * decay(t, tau);
        add(b, start, i, pan(v * loud, p));
    }
}

fn rim(b: &mut Buf, start: usize, loud: f32, p: f32, seed: u32) {
    let mut o = Osc::default();
    let mut n = Noise::new(seed);
    let mut bp = Svf::new(1800.0, 4.0);
    for i in 0..samples(0.12) {
        let t = i as f32 / SR;
        let v = o.sine(820.0) * decay(t, 0.02) + bp.band(n.next()) * decay(t, 0.008) * 1.5;
        add(b, start, i, pan(v * loud, p));
    }
}

/// the acid lead's two bars: semitones over A2 (None: a rest), accented,
/// sliding into the next
const ACID: [(Option<i8>, bool, bool); 32] = [
    (Some(0), true, false),
    (Some(0), false, false),
    (Some(12), false, false),
    (None, false, false),
    (Some(0), false, false),
    (Some(3), false, false),
    (Some(0), false, true),
    (Some(10), true, false),
    (None, false, false),
    (Some(0), false, false),
    (Some(7), true, false),
    (Some(0), false, false),
    (Some(3), false, true),
    (Some(5), false, false),
    (Some(0), false, false),
    (Some(12), true, false),
    (Some(0), true, false),
    (None, false, false),
    (Some(0), false, false),
    (Some(12), false, false),
    (Some(0), false, false),
    (Some(3), false, false),
    (None, false, false),
    (Some(7), true, false),
    (Some(0), false, false),
    (Some(10), false, true),
    (Some(12), false, false),
    (None, false, false),
    (Some(0), false, false),
    (Some(5), false, false),
    (Some(3), false, true),
    (Some(0), false, false),
];

pub fn contact(part: u8) -> Buf {
    let len = at(STEPS);
    let mut b: Buf = vec![[0.0; 2]; len + samples(3.0)];
    let mut rng = Noise::new(500 + part as u32);
    match part {
        // the pad: the chord, dark, pumping with the beat
        0 => {
            let mut bar = 0;
            while bar < BARS {
                let r = root(bar);
                let mut until = bar + 1;
                while until < BARS && root(until) == r {
                    until += 1;
                }
                let (t0, secs) = (at(bar * 16) as f32 / SR, at((until - bar) * 16) as f32 / SR);
                for (k, iv) in [0.0, 3.0, 7.0, 14.0].iter().enumerate() {
                    strings(&mut b, 57.0 + r + iv, t0, secs, 0.09, -0.6 + 0.4 * k as f32, 0.6, 0.9, 900.0, rng.next().to_bits());
                }
                // and a low drone on the root
                strings(&mut b, 33.0 + r + 12.0, t0, secs, 0.12, 0.0, 0.5, 0.9, 400.0, rng.next().to_bits());
                bar = until;
            }
            for (i, s) in b.iter_mut().enumerate() {
                let beat = (i % (SIXTEENTH * 4)) as f32 / SR;
                let pump = 1.0 - 0.55 * decay(beat, 0.12);
                s[0] *= pump;
                s[1] *= pump;
            }
            let mut rv = Reverb::new(0.85, 0.5);
            rv.apply(&mut b, 0.45, 0.8);
        }
        // the percussion: hats on every sixteenth, rims in threes
        1 => {
            let accent = [0.35, 0.7, 0.45, 0.85];
            for s in 0..STEPS {
                let bar = s / 16;
                // (out on the last beat of each half, for the fill)
                if (bar == 15 || bar == 31) && s % 16 >= 12 {
                    continue;
                }
                let p = if s % 2 == 0 { -0.25 } else { 0.25 };
                hat(&mut b, at(s), 0.018, accent[s % 4] * 0.5, p, s as u32 + 7);
                if [3, 6, 10, 13].contains(&(s % 16)) {
                    rim(&mut b, at(s), 0.35, if s % 32 < 16 { 0.5 } else { -0.5 }, s as u32 + 9);
                }
                // the second half: a shaker under it
                if bar >= 16 && s % 2 == 1 {
                    hat(&mut b, at(s) + SIXTEENTH / 2, 0.03, 0.18, 0.6, s as u32 + 11);
                }
            }
            let mut rv = Reverb::new(0.4, 0.5);
            rv.apply(&mut b, 0.2, 1.0);
        }
        // the bass, rolling on the sixteenths between the kicks
        2 => {
            let mut o = [Osc::default(), Osc::default()];
            let mut lp = Svf::default();
            for s in 0..STEPS {
                let bar = s / 16;
                if s % 4 == 0 || ((bar == 15 || bar == 31) && s % 16 >= 12) {
                    continue;
                }
                let mut m = 33.0 + root(bar);
                // (octave jumps in the second half)
                if bar >= 16 && s % 4 == 2 && bar % 2 == 0 {
                    m += 12.0;
                }
                let f = midi(m);
                let start = at(s);
                let gate = SIXTEENTH as f32 / SR * 0.8;
                for i in 0..SIXTEENTH {
                    let t = i as f32 / SR;
                    if i % 16 == 0 {
                        lp.set(140.0 + 1100.0 * decay(t, 0.03), 1.3);
                    }
                    let env = adsr(t, gate, 0.002, 0.05, 0.7, 0.01);
                    let v = soft((lp.low(o[0].saw(f)) * 1.4 + o[1].sine(f) * 0.7) * env * 1.2);
                    add_mono(&mut b, start, i, v);
                }
            }
        }
        // the drums: the kick on every beat, claps on two and four, open
        // hats off the beat, a roll of claps into each half
        3 => {
            for beat in 0..BARS * 4 {
                let bar = beat / 4;
                let fill = (bar == 15 && beat % 4 == 3) || (bar == 31 && beat % 4 >= 2);
                if fill {
                    for k in 0..4 {
                        let s = beat * 4 + k;
                        clap(&mut b, at(s), 0.35 + 0.15 * k as f32 + if bar == 31 { 0.1 * (beat % 4 - 2) as f32 } else { 0.0 }, s as u32);
                    }
                    continue;
                }
                kick(&mut b, at(beat * 4), 1.0);
                if beat % 2 == 1 {
                    clap(&mut b, at(beat * 4), 0.6, beat as u32 + 3);
                }
                hat(&mut b, at(beat * 4 + 2), 0.06, 0.4, 0.0, beat as u32 + 5);
            }
            let mut rv = Reverb::new(0.3, 0.5);
            rv.apply(&mut b, 0.08, 1.0);
        }
        // the lead: an acid line, its filter opening and closing over
        // eight bars at a time, echoing across
        _ => {
            let mut o = Osc::default();
            let mut lp = Svf::default();
            let mut glide = OnePole::default();
            let mut echo = PingPong::new(3.0 * SIXTEENTH as f32 / SR, 0.4);
            let mut out = vec![[0.0f32; 2]; b.len()];
            let mut cur = 45.0;
            for s in 0..STEPS {
                let bar = s / 16;
                if (bar == 15 || bar == 31) && s % 16 >= 12 {
                    continue;
                }
                let (n, accent, slide) = ACID[s % 32];
                let Some(n) = n else { continue };
                let target = 45.0 + root(bar) + n as f32;
                let sweep = {
                    let ph = (bar % 8) as f32 / 8.0 + (s % 16) as f32 / 128.0;
                    1.0 - (2.0 * ph - 1.0).abs()
                };
                let start = at(s);
                let gate = if slide { SIXTEENTH as f32 / SR } else { SIXTEENTH as f32 / SR * 0.55 };
                for i in 0..SIXTEENTH {
                    let t = i as f32 / SR;
                    cur = glide.low(target, if slide { 30.0 } else { 400.0 });
                    if i % 16 == 0 {
                        let env = decay(t, if accent { 0.09 } else { 0.05 });
                        lp.set(250.0 + 1600.0 * sweep + (1800.0 + 1500.0 * sweep) * env * if accent { 1.4 } else { 0.8 }, 5.5 + 2.5 * sweep);
                    }
                    let env = adsr(t, gate, 0.002, 0.08, 0.6, 0.01) * if accent { 1.0 } else { 0.7 };
                    let v = soft(lp.low(o.saw(midi(cur))) * 2.5) * env * 0.6;
                    out[start + i][0] += v;
                    out[start + i][1] += v;
                }
            }
            let _ = cur;
            for (i, s) in out.iter().enumerate() {
                let e = echo.run(*s);
                b[i][0] += s[0] + e[0] * 0.45;
                b[i][1] += s[1] + e[1] * 0.45;
            }
            let mut rv = Reverb::new(0.5, 0.5);
            rv.apply(&mut b, 0.15, 1.0);
        }
    }
    fold_loop(&mut b, len);
    b
}

/// how loud each of the fight's parts is in the mix
const CONTACT_MIX: [f32; 5] = [2.75, 2.2, 0.8, 1.0, 0.75];

/// The fight's parts, at their places in the mix (the whole of it, all
/// in, at 0.85 at its loudest).
pub fn contact_parts() -> Vec<Buf> {
    let mut parts: Vec<Buf> = (0..CONTACT_PARTS).map(contact).collect();
    for (p, k) in parts.iter_mut().zip(CONTACT_MIX) {
        scale(p, k);
    }
    let len = parts[0].len();
    let mut loudest = 0.0f32;
    for i in 0..len {
        let (mut l, mut r) = (0.0f32, 0.0f32);
        for p in &parts {
            l += p[i][0];
            r += p[i][1];
        }
        loudest = loudest.max(l.abs()).max(r.abs());
    }
    for p in parts.iter_mut() {
        scale(p, 0.85 / loudest.max(1e-6));
    }
    parts
}

/// whether a part is the same on both sides (written as one channel)
pub fn mono(t: Track) -> bool {
    matches!(t, Track::Contact(2) | Track::Contact(3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fight_keeps_in_step() {
        // every part the same length to the sample, and the harmony's
        // changes on whole bars
        assert_eq!(at(STEPS), 32 * 16 * 4900);
        assert_eq!(SIXTEENTH * 4 * 135, RATE as usize * 60);
        let tune = waltz_tune(0.0);
        assert!(tune.iter().all(|&(_, t, l)| t >= 0.0 && l > 0.0));
    }
}

#[cfg(test)]
mod render {
    /// (by hand: every piece written out as WAV into $DRIFTLINE_WAV_DIR,
    /// with how long each took)
    #[test]
    #[ignore]
    fn write_out() {
        let dir = std::env::var("DRIFTLINE_WAV_DIR").unwrap_or_else(|_| ".".into());
        let t = std::time::Instant::now();
        std::fs::write(format!("{dir}/drift.wav"), crate::synth::wav(&super::drift(), false)).unwrap();
        eprintln!("drift {:?}", t.elapsed());
        let t = std::time::Instant::now();
        std::fs::write(format!("{dir}/waltz.wav"), crate::synth::wav(&super::waltz(), false)).unwrap();
        eprintln!("waltz {:?}", t.elapsed());
        let t = std::time::Instant::now();
        let parts = super::contact_parts();
        eprintln!("contact {:?}", t.elapsed());
        let mut all = vec![[0.0f32; 2]; parts[0].len()];
        for (i, p) in parts.iter().enumerate() {
            std::fs::write(format!("{dir}/contact{i}.wav"), crate::synth::wav(p, false)).unwrap();
            for (a, s) in all.iter_mut().zip(p) {
                a[0] += s[0];
                a[1] += s[1];
            }
        }
        std::fs::write(format!("{dir}/contact_all.wav"), crate::synth::wav(&all, false)).unwrap();
        for s in crate::sfx::Sfx::ALL {
            std::fs::write(format!("{dir}/sfx_{s:?}.wav"), s.wav()).unwrap();
        }
    }
}
