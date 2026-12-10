//! A small synthesiser, all the game's sound made with it (no recordings):
//! oscillators, noise, filters, envelopes, a hall reverb and a delay,
//! rendered into buffers of samples and written out as WAV for the
//! audio engine to play.

use std::f32::consts::{PI, TAU};

pub const RATE: u32 = 44_100;
pub const SR: f32 = RATE as f32;

/// a stereo buffer
pub type Buf = Vec<[f32; 2]>;

/// the frequency of MIDI note `n` (69: A 440 Hz)
pub fn midi(n: f32) -> f32 {
    440.0 * 2f32.powf((n - 69.0) / 12.0)
}

/// samples in `secs`
pub fn samples(secs: f32) -> usize {
    (secs * SR).round() as usize
}

/// White noise, -1..1 (xorshift, seeded: the same sound every time).
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Noise {
        Noise(seed.max(1))
    }

    pub fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// 0..1
    pub fn unit(&mut self) -> f32 {
        self.next() * 0.5 + 0.5
    }

    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
}

/// (the correction that takes the alias out of a step in a wave)
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

/// An oscillator: its phase, 0..1.
#[derive(Clone, Copy, Default)]
pub struct Osc {
    pub phase: f32,
}

impl Osc {
    pub fn at(phase: f32) -> Osc {
        Osc { phase }
    }

    fn step(&mut self, freq: f32) -> f32 {
        let dt = (freq / SR).min(0.5);
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        dt
    }

    pub fn sine(&mut self, freq: f32) -> f32 {
        let p = self.phase;
        self.step(freq);
        (p * TAU).sin()
    }

    /// a sawtooth, band-limited
    pub fn saw(&mut self, freq: f32) -> f32 {
        let p = self.phase;
        let dt = self.step(freq);
        2.0 * p - 1.0 - blep(p, dt)
    }

    /// a square (pulse `width` 0..1), band-limited
    pub fn pulse(&mut self, freq: f32, width: f32) -> f32 {
        let p = self.phase;
        let dt = self.step(freq);
        let mut v = if p < width { 1.0 } else { -1.0 };
        v += blep(p, dt);
        let q = (p - width + 1.0).fract();
        v - blep(q, dt)
    }
}

/// A state-variable filter (topology preserving): low, band and high
/// pass at once.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

pub struct Bands {
    pub low: f32,
    pub band: f32,
    pub high: f32,
}

impl Svf {
    pub fn new(cutoff: f32, q: f32) -> Svf {
        let mut f = Svf::default();
        f.set(cutoff, q);
        f
    }

    /// cutoff Hz, resonance `q` (0.5 none, 0.707 flat, higher rings)
    pub fn set(&mut self, cutoff: f32, q: f32) {
        let g = (PI * cutoff.clamp(10.0, SR * 0.45) / SR).tan();
        self.k = 1.0 / q.max(0.05);
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }

    pub fn run(&mut self, x: f32) -> Bands {
        let v3 = x - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        Bands { low: v2, band: v1, high: x - self.k * v1 - v2 }
    }

    pub fn low(&mut self, x: f32) -> f32 {
        self.run(x).low
    }

    pub fn band(&mut self, x: f32) -> f32 {
        self.run(x).band
    }

    pub fn high(&mut self, x: f32) -> f32 {
        self.run(x).high
    }
}

/// A one-pole low pass (a smoother).
#[derive(Clone, Copy, Default)]
pub struct OnePole {
    z: f32,
}

impl OnePole {
    pub fn low(&mut self, x: f32, cutoff: f32) -> f32 {
        let a = 1.0 - (-TAU * cutoff / SR).exp();
        self.z += a * (x - self.z);
        self.z
    }
}

/// An envelope: up in `a` s, down to `s` in `d`, held while the note
/// lasts (`len`), and gone in `r` after; `t` s since the note began.
pub fn adsr(t: f32, len: f32, a: f32, d: f32, s: f32, r: f32) -> f32 {
    if t < 0.0 {
        return 0.0;
    }
    let held = if t < a {
        t / a.max(1e-5)
    } else if t < a + d {
        1.0 - (1.0 - s) * (t - a) / d.max(1e-5)
    } else {
        s
    };
    if t < len {
        held
    } else {
        let at_off = adsr(len.min(t), len + 1.0, a, d, s, r);
        let k = 1.0 - (t - len) / r.max(1e-5);
        if k <= 0.0 { 0.0 } else { at_off * k * k }
    }
}

/// a decay: 1 at 0, falling by e every `tau` s
pub fn decay(t: f32, tau: f32) -> f32 {
    if t < 0.0 { 0.0 } else { (-t / tau).exp() }
}

/// a soft clip
pub fn soft(x: f32) -> f32 {
    x.tanh()
}

/// equal-power pan, -1 left .. 1 right
pub fn pan(x: f32, p: f32) -> [f32; 2] {
    let a = (p.clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
    [x * a.cos() * std::f32::consts::SQRT_2, x * a.sin() * std::f32::consts::SQRT_2]
}

struct Comb {
    buf: Vec<f32>,
    i: usize,
    store: f32,
}

impl Comb {
    fn new(n: usize) -> Comb {
        Comb { buf: vec![0.0; n], i: 0, store: 0.0 }
    }

    fn run(&mut self, x: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.i];
        self.store = out * (1.0 - damp) + self.store * damp;
        self.buf[self.i] = x + self.store * feedback;
        self.i = (self.i + 1) % self.buf.len();
        out
    }
}

struct AllPass {
    buf: Vec<f32>,
    i: usize,
}

impl AllPass {
    fn new(n: usize) -> AllPass {
        AllPass { buf: vec![0.0; n], i: 0 }
    }

    fn run(&mut self, x: f32) -> f32 {
        let b = self.buf[self.i];
        self.buf[self.i] = x + b * 0.5;
        self.i = (self.i + 1) % self.buf.len();
        b - x
    }
}

/// A hall: eight combs and four all-passes a side (the Freeverb plan).
pub struct Reverb {
    combs: [Vec<Comb>; 2],
    alls: [Vec<AllPass>; 2],
    pub feedback: f32,
    pub damp: f32,
}

impl Reverb {
    /// `size` 0..1 (the tail's length), `damp` 0..1 (how dark it gets)
    pub fn new(size: f32, damp: f32) -> Reverb {
        const COMBS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
        const ALLS: [usize; 4] = [556, 441, 341, 225];
        let side = |spread: usize| (COMBS.iter().map(|&n| Comb::new(n + spread)).collect(), ALLS.iter().map(|&n| AllPass::new(n + spread)).collect());
        let (c0, a0) = side(0);
        let (c1, a1) = side(23);
        Reverb { combs: [c0, c1], alls: [a0, a1], feedback: 0.7 + 0.28 * size, damp }
    }

    /// the wet sound for `x` (stereo in)
    pub fn run(&mut self, x: [f32; 2]) -> [f32; 2] {
        let input = (x[0] + x[1]) * 0.015;
        let mut out = [0.0; 2];
        for (ch, o) in out.iter_mut().enumerate() {
            let mut s = 0.0;
            for c in self.combs[ch].iter_mut() {
                s += c.run(input, self.feedback, self.damp);
            }
            for a in self.alls[ch].iter_mut() {
                s = a.run(s);
            }
            *o = s;
        }
        out
    }

    /// `buf` with the hall added, `wet` of it
    pub fn apply(&mut self, buf: &mut [[f32; 2]], wet: f32, dry: f32) {
        for s in buf.iter_mut() {
            let w = self.run(*s);
            *s = [s[0] * dry + w[0] * wet, s[1] * dry + w[1] * wet];
        }
    }
}

/// An echo: `secs` long, each repeat `feedback` of the last, crossing
/// from side to side.
pub struct PingPong {
    buf: [Vec<f32>; 2],
    i: usize,
    feedback: f32,
    tone: [OnePole; 2],
}

impl PingPong {
    pub fn new(secs: f32, feedback: f32) -> PingPong {
        let n = samples(secs).max(1);
        PingPong { buf: [vec![0.0; n], vec![0.0; n]], i: 0, feedback, tone: [OnePole::default(); 2] }
    }

    /// the echoes for `x`
    pub fn run(&mut self, x: [f32; 2]) -> [f32; 2] {
        let out = [self.buf[0][self.i], self.buf[1][self.i]];
        let l = self.tone[0].low(out[1] * self.feedback, 3500.0);
        let r = self.tone[1].low(out[0] * self.feedback, 3500.0);
        self.buf[0][self.i] = (x[0] + x[1]) * 0.5 + l;
        self.buf[1][self.i] = r;
        self.i = (self.i + 1) % self.buf[0].len();
        out
    }
}

/// A plucked string (Karplus-Strong): `freq`, its brightness 0..1.
pub struct Pluck {
    buf: Vec<f32>,
    i: usize,
    last: f32,
    bright: f32,
}

impl Pluck {
    pub fn new(freq: f32, bright: f32, noise: &mut Noise) -> Pluck {
        let n = (SR / freq).round().max(2.0) as usize;
        let mut lp = OnePole::default();
        let buf = (0..n).map(|_| lp.low(noise.next(), 1500.0 + 9000.0 * bright)).collect();
        Pluck { buf, i: 0, last: 0.0, bright }
    }

    pub fn next(&mut self) -> f32 {
        let n = self.buf.len();
        let a = self.buf[self.i];
        let b = self.buf[(self.i + 1) % n];
        let k = 0.5 * (0.996 + 0.0035 * self.bright);
        let v = (a + b) * k;
        self.buf[self.i] = v;
        self.i = (self.i + 1) % n;
        self.last = v;
        a
    }
}

/// Fold what rings on past `len` back onto the start (a loop that plays
/// on seamlessly, its echoes carried round), and cut it there.
pub fn fold_loop(buf: &mut Buf, len: usize) {
    if buf.len() > len {
        let tail: Vec<[f32; 2]> = buf.drain(len..).collect();
        for (i, s) in tail.into_iter().enumerate() {
            let j = i % len;
            buf[j][0] += s[0];
            buf[j][1] += s[1];
        }
    }
    buf.resize(len, [0.0; 2]);
}

/// Blend the last `fade` samples into the first (a loop of a steady sound
/// with no seam), and cut them off.
pub fn crossfade_loop(buf: &mut Buf, fade: usize) {
    let n = buf.len();
    if fade == 0 || n <= 2 * fade {
        return;
    }
    let tail: Vec<[f32; 2]> = buf[n - fade..].to_vec();
    for (i, t) in tail.iter().enumerate() {
        let k = i as f32 / fade as f32;
        let (a, b) = ((k * PI / 2.0).sin(), (k * PI / 2.0).cos());
        for c in 0..2 {
            buf[i][c] = buf[i][c] * a + t[c] * b;
        }
    }
    buf.truncate(n - fade);
}

/// the loudest sample
pub fn peak(buf: &[[f32; 2]]) -> f32 {
    buf.iter().fold(0.0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()))
}

/// Scale `buf` so its loudest is `to`.
pub fn normalise(buf: &mut [[f32; 2]], to: f32) {
    let p = peak(buf);
    if p > 1e-9 {
        scale(buf, to / p);
    }
}

pub fn scale(buf: &mut [[f32; 2]], k: f32) {
    for s in buf.iter_mut() {
        s[0] *= k;
        s[1] *= k;
    }
}

/// Fade the first and last `secs` in and out (no click).
pub fn ends(buf: &mut [[f32; 2]], secs: f32) {
    let n = samples(secs).min(buf.len() / 2);
    let len = buf.len();
    for i in 0..n {
        let k = i as f32 / n as f32;
        for c in 0..2 {
            buf[i][c] *= k;
            buf[len - 1 - i][c] *= k;
        }
    }
}

/// `buf` as a WAV file: 16 bit, stereo (or mono, if `mono`).
pub fn wav(buf: &[[f32; 2]], mono: bool) -> Vec<u8> {
    let ch: u16 = if mono { 1 } else { 2 };
    let data = buf.len() as u32 * ch as u32 * 2;
    let mut v = Vec::with_capacity(44 + data as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&ch.to_le_bytes());
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * ch as u32 * 2).to_le_bytes());
    v.extend_from_slice(&(ch * 2).to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data.to_le_bytes());
    let q = |x: f32| ((x.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes();
    for s in buf {
        if mono {
            v.extend_from_slice(&q((s[0] + s[1]) * 0.5));
        } else {
            v.extend_from_slice(&q(s[0]));
            v.extend_from_slice(&q(s[1]));
        }
    }
    v
}

/// A note's name ("C4", "F#5", "Bb2") as a MIDI number.
pub fn note(name: &str) -> f32 {
    let b = name.as_bytes();
    let base = match b[0] {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => panic!("note {name}"),
    };
    let (acc, rest) = match b.get(1) {
        Some(b'#') => (1, &name[2..]),
        Some(b'b') => (-1, &name[2..]),
        _ => (0, &name[1..]),
    };
    let oct: i32 = rest.parse().unwrap_or_else(|_| panic!("note {name}"));
    ((oct + 1) * 12 + base + acc) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_and_wav() {
        assert_eq!(note("A4"), 69.0);
        assert_eq!(note("C4"), 60.0);
        assert_eq!(note("F#5"), 78.0);
        assert_eq!(note("Bb2"), 46.0);
        assert!((midi(69.0) - 440.0).abs() < 1e-3);
        let buf = vec![[0.5, -0.5]; 10];
        let w = wav(&buf, false);
        assert_eq!(w.len(), 44 + 40);
        assert_eq!(&w[0..4], b"RIFF");
        let mut b: Buf = (0..100).map(|i| [i as f32, 0.0]).collect();
        fold_loop(&mut b, 60);
        assert_eq!(b.len(), 60);
        assert_eq!(b[0][0], 0.0 + 60.0);
    }
}
