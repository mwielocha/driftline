//! Sound in the game: the music (music.rs) and the effects (sfx.rs), made
//! in the background as the game starts (each plays once it is ready),
//! and played from what happens:
//!
//! - the music: "Drift" in flight, docked and on the title screen; in a
//!   fight the techno track, the louder the harder the fight (a ship
//!   locked on you; shots flying, your own missiles out or your turrets
//!   firing; missiles coming at you or the hull hit), "Drift" fading out
//!   under it and back after a quiet spell. Each picks up where it left
//!   off.
//! - the effects, only the player's own ship's (nothing carries sound in
//!   space: only what rings through its hull into the cabin's air is
//!   heard): the engine's roar (rising with the throttle), the
//!   thrusters' hiss (as hard as they push or turn the ship), its point
//!   defence's fire, its missiles leaving it, its railgun firing, and
//!   anything hitting it, and the gong as a jump arrives.
//!
//! Two volumes, music and effects (0 to 10), set in the game menu and
//! kept in ~/.driftline/sound.txt.

use crate::music::{self, Track};
use crate::sfx::Sfx;
use crate::weapons::Side;
use bevy::audio::{AudioSinkPlayback, PlaybackMode, Volume};
use bevy::prelude::*;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};

/// a sound, made
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    Sfx(Sfx),
    Music(Track),
}

/// The sounds made so far, and where the rest come in from.
#[derive(Resource)]
pub struct Library {
    pub sounds: HashMap<Key, Handle<AudioSource>>,
    rx: Mutex<Receiver<(Key, Vec<u8>)>>,
}

impl Library {
    fn get(&self, k: Key) -> Option<Handle<AudioSource>> {
        self.sounds.get(&k).cloned()
    }
}

/// The two volumes, 0 to 10.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Volumes {
    pub music: u8,
    pub effects: u8,
}

pub const STEPS: u8 = 10;

impl Default for Volumes {
    fn default() -> Self {
        Volumes { music: 6, effects: 8 }
    }
}

impl Volumes {
    /// a level as a loudness (it sounds even step to step)
    pub fn gain(level: u8) -> f32 {
        let k = level.min(STEPS) as f32 / STEPS as f32;
        k * k
    }

    fn path() -> std::path::PathBuf {
        crate::savegame::dir().join("sound.txt")
    }

    pub fn parse(s: &str) -> Volumes {
        let mut v = Volumes::default();
        for line in s.lines() {
            if let Some((k, n)) = line.split_once('=')
                && let Ok(n) = n.trim().parse::<u8>()
            {
                match k.trim() {
                    "music" => v.music = n.min(STEPS),
                    "effects" => v.effects = n.min(STEPS),
                    _ => {}
                }
            }
        }
        v
    }

    pub fn load() -> Volumes {
        std::fs::read_to_string(Self::path()).map(|s| Volumes::parse(&s)).unwrap_or_default()
    }

    pub fn save(&self) {
        let p = Self::path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, format!("music={}\neffects={}\n", self.music, self.effects));
    }
}

/// Make every sound, in the background: the effects, and "Drift" in a
/// thread of its own; the fight's track as it came.
pub fn setup(mut commands: Commands) {
    let (tx, rx) = channel();
    commands.insert_resource(Library { sounds: HashMap::new(), rx: Mutex::new(rx) });
    commands.insert_resource(Volumes::load());
    // (a dev script: no sound, unless asked for)
    if std::env::var_os("DRIFTLINE_SCRIPT").is_some() && std::env::var_os("DRIFTLINE_SOUND").is_none() {
        return;
    }
    let t = tx.clone();
    std::thread::spawn(move || {
        for s in Sfx::ALL {
            if t.send((Key::Sfx(s), s.wav())).is_err() {
                return;
            }
        }
    });
    let t = tx.clone();
    std::thread::spawn(move || {
        let _ = t.send((Key::Music(Track::Drift), crate::synth::wav(&music::drift(), false)));
    });
    let _ = tx.send((Key::Music(Track::Combat), music::COMBAT_MP3.to_vec()));
}

/// Take in the sounds made.
pub fn receive(mut lib: ResMut<Library>, mut sources: ResMut<Assets<AudioSource>>) {
    let got: Vec<(Key, Vec<u8>)> = match lib.rx.lock() {
        Ok(rx) => rx.try_iter().collect(),
        Err(_) => return,
    };
    for (k, bytes) in got {
        let h = sources.add(AudioSource { bytes: bytes.into() });
        lib.sounds.insert(k, h);
    }
}

// ---------------------------------------------------------------------
// the music

/// A piece playing, and how loud it is now (0..1, before the volume).
#[derive(Component)]
pub struct MusicPart {
    track: Track,
    gain: f32,
}

/// How hard the fight is (0 none .. 3), held a while after it eases.
#[derive(Resource, Default)]
pub struct Fight {
    pub level: u8,
    /// real seconds: when it may ease a step
    until: f32,
}

/// how loud the fight's track plays, by how hard the fight is
fn combat_gain(level: u8) -> f32 {
    [0.0, 0.6, 0.85, 1.0][level.min(3) as usize]
}

/// How hard the fight is now: 3 missiles coming at you or the hull hit
/// lately, 2 shots fired at you lately or your own missiles out or your
/// turrets firing, 1 a hostile ship holding you in its weapons' reach.
#[allow(clippy::too_many_arguments)]
pub fn fight(
    time: Res<Time>,
    clock: Option<Res<crate::player::SimClock>>,
    ship: Option<Res<crate::player::Ship>>,
    fleet: Option<Res<crate::npc::Fleet>>,
    guns: Option<Res<crate::pds::Guns>>,
    state: Res<State<crate::start::AppState>>,
    mut fight: ResMut<Fight>,
) {
    let now = time.elapsed_secs();
    let level = match (clock, ship, fleet, guns) {
        (Some(clock), Some(ship), Some(fleet), Some(guns)) if *state.get() == crate::start::AppState::Game && !ship.docked && ship.wrecked.is_none() => {
            let t = clock.t;
            const LATELY: f64 = 8.0;
            let coming = ship.tracks.iter().any(|m| m.target == Side::Player);
            let own = ship.tracks.iter().any(|m| m.owner == Side::Player);
            let turrets = guns.player().iter().any(|g| g.firing);
            if coming || t - ship.alarm.hit_t < LATELY {
                3
            } else if t - ship.alarm.shot_t < LATELY || own || turrets {
                2
            } else if crate::alarm::locked_on(&fleet, &ship, t) {
                1
            } else {
                0
            }
        }
        _ => {
            // (out of the game: no fight at all)
            fight.level = 0;
            return;
        }
    };
    if level >= fight.level {
        if level > 0 {
            fight.until = now + 12.0;
        }
        fight.level = level;
    } else if now > fight.until {
        fight.level -= 1;
        fight.until = now + 5.0;
    }
}

/// Bring each piece in or out: "Drift" but in a fight, the fight's track
/// by how hard it is. Each started the first time it is wanted, and
/// paused while it is silent (it picks up where it left off).
pub fn music(
    mut commands: Commands,
    time: Res<Time>,
    lib: Res<Library>,
    vols: Res<Volumes>,
    fight: Res<Fight>,
    mut parts: Query<(&mut MusicPart, Option<&mut AudioSink>)>,
) {
    let dt = time.delta_secs().min(0.1);
    let want = |t: Track| match t {
        Track::Drift => if fight.level > 0 { 0.0 } else { 1.0 },
        Track::Combat => combat_gain(fight.level),
    };
    let master = Volumes::gain(vols.music);
    let mut have: Vec<Track> = Vec::new();
    for (mut part, sink) in parts.iter_mut() {
        have.push(part.track);
        let target = want(part.track);
        // (in over a second or two, the fight's quicker; out slower)
        let rate = match (part.track, target > part.gain) {
            (Track::Combat, true) => 1.0 / 1.5,
            (_, true) => 1.0 / 3.0,
            (_, false) => 1.0 / 4.0,
        };
        part.gain = if target > part.gain { (part.gain + rate * dt).min(target) } else { (part.gain - rate * dt).max(target) };
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(part.gain * master));
            let silent = part.gain <= 0.0 && target <= 0.0;
            if silent && !sink.is_paused() {
                sink.pause();
            } else if !silent && sink.is_paused() {
                sink.play();
            }
        }
    }
    for t in [Track::Drift, Track::Combat] {
        if want(t) > 0.0
            && !have.contains(&t)
            && let Some(h) = lib.get(Key::Music(t))
        {
            commands.spawn((AudioPlayer(h), PlaybackSettings { mode: PlaybackMode::Loop, volume: Volume::Linear(0.0), ..default() }, MusicPart { track: t, gain: 0.0 }));
        }
    }
}

// ---------------------------------------------------------------------
// the effects

/// A looped effect, and how loud it is now.
#[derive(Component)]
pub struct Looped {
    sfx: Sfx,
    gain: f32,
}

/// The effects, looped: the engine as loud as the throttle (its pitch
/// rising with it), the point defence while it fires; quiet off the
/// game, docked, or paused.
#[allow(clippy::too_many_arguments)]
pub fn loops(
    mut commands: Commands,
    time: Res<Time>,
    lib: Res<Library>,
    vols: Res<Volumes>,
    state: Res<State<crate::start::AppState>>,
    clock: Option<Res<crate::player::SimClock>>,
    ship: Option<Res<crate::player::Ship>>,
    guns: Option<Res<crate::pds::Guns>>,
    menu: Option<Res<crate::gamemenu::GameMenu>>,
    warning: Query<&Text, With<crate::alarm::WarnText>>,
    mut looped: Query<(&mut Looped, Option<&mut AudioSink>)>,
) {
    let dt = time.delta_secs().min(0.1);
    let mut want: HashMap<Sfx, f32> = HashMap::new();
    let live = *state.get() == crate::start::AppState::Game && !menu.is_some_and(|m| m.open);
    if let (true, Some(clock), Some(ship)) = (live, clock, ship)
        && !clock.paused
        && !ship.docked
        && ship.wrecked.is_none()
    {
        // the engine whenever it fires, whoever flies (as its flame: never
        // less than about a third, however gently the autopilot burns)
        let burn = ship.thrust.abs().min(1.0) as f32;
        want.insert(Sfx::Engine, if burn > 0.0 { 0.35 + 0.65 * burn } else { 0.0 });
        // (only the player's own turrets: nothing carries sound in space,
        // only what rings through the ship's own hull is heard)
        let g = if guns.is_some_and(|g| g.player().iter().any(|g| g.firing)) { 1.0 } else { 0.0 };
        want.insert(Sfx::Gatling, g);
        // the alarm, while the warning bar shows (locked on, missiles
        // coming, under fire, hit)
        want.insert(Sfx::Alarm, if warning.iter().any(|t| !t.0.is_empty()) { 1.0 } else { 0.0 });
        // the thrusters: as hard as they push, or turn the ship
        let turning = ship.torque.length() / ship.perf().ang.max(1e-6);
        want.insert(Sfx::Thrusters, ship.rcs.length().max(turning).min(1.0) as f32);
    }
    let master = Volumes::gain(vols.effects);
    let mut have: Vec<Sfx> = Vec::new();
    for (mut l, sink) in looped.iter_mut() {
        have.push(l.sfx);
        let target = want.get(&l.sfx).copied().unwrap_or(0.0);
        // (quick up, a little slower down; the rattle at once)
        let rate = match l.sfx {
            Sfx::Gatling | Sfx::Alarm => 20.0,
            // (a puff: quick in, quick out)
            Sfx::Thrusters => if target > l.gain { 15.0 } else { 6.0 },
            _ => if target > l.gain { 4.0 } else { 2.5 },
        };
        l.gain += (target - l.gain) * (rate * dt).min(1.0);
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(l.gain * l.sfx.gain() * master));
            if l.sfx == Sfx::Engine {
                sink.set_speed(0.92 + 0.12 * l.gain);
            }
        }
    }
    for s in Sfx::ALL.into_iter().filter(|s| s.looped()) {
        if !have.contains(&s)
            && let Some(h) = lib.get(Key::Sfx(s))
        {
            commands.spawn((AudioPlayer(h), PlaybackSettings { mode: PlaybackMode::Loop, volume: Volume::Linear(0.0), ..default() }, Looped { sfx: s, gain: 0.0 }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes() {
        assert_eq!(Volumes::parse("music=3\neffects=10\n"), Volumes { music: 3, effects: 10 });
        assert_eq!(Volumes::parse("music=99"), Volumes { music: 10, effects: 8 });
        assert_eq!(Volumes::parse("rubbish"), Volumes::default());
        assert_eq!(Volumes::gain(0), 0.0);
        assert_eq!(Volumes::gain(10), 1.0);
        // the fight's track the louder the harder it is
        assert!(combat_gain(0) == 0.0 && combat_gain(1) < combat_gain(2) && combat_gain(3) == 1.0);
        // the jump's wind-up: slow at first, full speed at the flash, having
        // played through to its peak (summed over the fall)
        assert!((jump_speed(0.0) - 0.25).abs() < 1e-6 && (jump_speed(4.0) - 1.0).abs() < 1e-6);
        let n = 4000;
        let played: f32 = (0..n).map(|i| jump_speed((i as f32 + 0.5) / n as f32 * crate::jump_fx::COLLAPSE_SECS)).sum::<f32>() * crate::jump_fx::COLLAPSE_SECS / n as f32;
        assert!((played - crate::sfx::JUMP_PEAK).abs() < 0.01, "{played}");
    }
}

#[cfg(test)]
mod baked {
    use bevy::audio::{AudioSource, Decodable};

    #[test]
    fn the_baked_sounds_play() {
        // the fight's track decodes, a second of it heard
        let src = AudioSource { bytes: crate::music::COMBAT_MP3.into() };
        let got: Vec<f32> = src.decoder().take(96_000).collect();
        assert_eq!(got.len(), 96_000);
        assert!(got.iter().any(|x| x.abs() > 0.05));
        // the recordings made into loops
        for (s, secs) in [(crate::sfx::Sfx::Engine, 6.85), (crate::sfx::Sfx::Gatling, 3.1)] {
            let b = s.render();
            let len = b.len() as f32 / crate::synth::SR;
            assert!((len - secs).abs() < 0.05, "{s:?} {len}");
        }
    }
}

/// The player's missiles leaving the ship, its railgun firing, a jump
/// arriving (the gong), and anything hitting it (a missile, a slug, gunfire, a collision): each
/// its sound, once (a few at once at most; the hits no closer than a
/// tenth of a second apart, real time).
#[allow(clippy::too_many_arguments)]
pub fn launches(
    mut commands: Commands,
    lib: Res<Library>,
    vols: Res<Volumes>,
    ship: Res<crate::player::Ship>,
    shots: Query<(), Added<crate::railgun::MuzzleFx>>,
    playing: Query<(), With<OneShot>>,
    time: Res<Time>,
    jump: Res<crate::jump_fx::JumpSeq>,
    mut seen: Local<Vec<u32>>,
    mut hit: Local<(f64, f32)>,
    mut arriving: Local<bool>,
    mut collapsing: Local<bool>,
    mut last_hit: Local<u8>,
) {
    let own: Vec<u32> = ship.tracks.iter().filter(|m| m.owner == Side::Player).map(|m| m.id).collect();
    let missiles = own.iter().filter(|id| !seen.contains(id)).count();
    *seen = own;
    // (the last hit heard: its game time, and when it was heard)
    let now = time.elapsed_secs();
    let hits = usize::from(ship.alarm.hit_t > hit.0 && now - hit.1 > 0.1);
    if ship.alarm.hit_t < hit.0 || hits > 0 {
        *hit = (ship.alarm.hit_t, now);
    }
    // a jump: winding up as space falls in, the gong as the new star
    // rushes in
    let arrive = jump.stage == crate::jump_fx::Stage::Arrive;
    let gong = usize::from(arrive && !*arriving);
    *arriving = arrive;
    // (started so it ends as the screen whites out, at the collapse's end)
    // (from the start of the fall, played slow and speeding up with it:
    // `jump_speed`)
    let falling = matches!(jump.stage, crate::jump_fx::Stage::Collapse(_));
    let wind_up = usize::from(falling && !*collapsing);
    *collapsing = falling;
    let master = Volumes::gain(vols.effects);
    if master <= 0.0 {
        return;
    }
    // (a shot's flash is several pieces: one sound for them all)
    let rail = usize::from(!shots.is_empty());
    let mut room = 6usize.saturating_sub(playing.iter().count());
    for (s, n) in [(Sfx::Jump, wind_up), (Sfx::Gong, gong), (Sfx::Missile, missiles), (Sfx::Railgun, rail), (Sfx::Hit(0), hits)] {
        for _ in 0..n.min(room) {
            // (a hit: one of the recording's, not the one heard last)
            let s = if let Sfx::Hit(_) = s {
                *last_hit = (*last_hit + 1 + (time.elapsed_secs() * 7919.0) as u8 % (Sfx::HITS - 1)) % Sfx::HITS;
                Sfx::Hit(*last_hit)
            } else {
                s
            };
            let Some(h) = lib.get(Key::Sfx(s)) else { continue };
            let speed = if s == Sfx::Jump { jump_speed(0.0) } else { 1.0 };
            let mut e = commands.spawn((AudioPlayer(h.clone()), PlaybackSettings { mode: PlaybackMode::Despawn, volume: Volume::Linear(s.gain() * master), speed, ..default() }, OneShot));
            if s == Sfx::Jump {
                e.insert(JumpVoice);
            }
            room -= 1;
        }
    }
}

/// a sound playing once
#[derive(Component)]
pub struct OneShot;

/// the jump's wind-up, playing
#[derive(Component)]
pub struct JumpVoice;

/// How fast the jump's wind-up plays `t` s into the fall: slow and low
/// at first, speeding up as space falls in (as the lens does, by a power
/// of the time), to full speed at the flash, where it has played through
/// to its peak (`sfx::JUMP_PEAK` s of it).
pub fn jump_speed(t: f32) -> f32 {
    let u = (t / crate::jump_fx::COLLAPSE_SECS).clamp(0.0, 1.0);
    // (played through, the speed's integral over the fall: 4 s x (0.25 +
    // 0.75 / (k + 1)) = the peak)
    let k = 0.75 * crate::jump_fx::COLLAPSE_SECS / (crate::sfx::JUMP_PEAK - 0.25 * crate::jump_fx::COLLAPSE_SECS) - 1.0;
    0.25 + 0.75 * u.powf(k)
}

/// The wind-up kept in step with the fall, and at full speed after it.
pub fn jump_voice(jump: Res<crate::jump_fx::JumpSeq>, mut voices: Query<&mut AudioSink, With<JumpVoice>>) {
    let speed = if matches!(jump.stage, crate::jump_fx::Stage::Collapse(_)) { jump_speed(jump.t) } else { 1.0 };
    for sink in voices.iter_mut() {
        if (sink.speed() - speed).abs() > 1e-3 {
            sink.set_speed(speed);
        }
    }
}
