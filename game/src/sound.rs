//! Sound in the game: the music (music.rs) and the effects (sfx.rs), made
//! in the background as the game starts (each plays once it is ready),
//! and played from what happens:
//!
//! - the music: "Drift" in flight and on the title screen, the waltz
//!   docked, crossfading; in a fight "Contact", its parts brought in as
//!   the fight grows (a ship locked on you; shots flying, your own
//!   missiles out or your turrets firing; missiles coming at you or the
//!   hull hit), the calm music fading out under it, and back after a
//!   quiet spell;
//! - the engine's rumble (rising with the throttle) and the thrusters'
//!   hiss, the point defence's rattle (yours, others' by how near),
//!   missiles away, blasts (by size and how near), hits on the hull, the
//!   railgun, docking and leaving, the jump, the warning's tones (and the
//!   autopilot's COURSE BLOCKED), and a click on anything clickable.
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

/// Make every sound, in the background: the effects first (small), each
/// piece of music in its own thread.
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
    let t = tx.clone();
    std::thread::spawn(move || {
        let _ = t.send((Key::Music(Track::Waltz), crate::synth::wav(&music::waltz(), false)));
    });
    std::thread::spawn(move || {
        for (i, p) in music::contact_parts().iter().enumerate() {
            let tr = Track::Contact(i as u8);
            if tx.send((Key::Music(tr), crate::synth::wav(p, music::mono(tr)))).is_err() {
                return;
            }
        }
    });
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

/// what each of the fight's parts plays at, by how hard it is
fn contact_gain(part: u8, level: u8) -> f32 {
    const MIX: [[f32; 5]; 4] = [
        // pad, percussion, bass, drums, lead
        [0.0, 0.0, 0.0, 0.0, 0.0],
        [1.0, 0.7, 0.0, 0.0, 0.0],
        [0.7, 1.0, 1.0, 1.0, 0.0],
        [0.7, 1.0, 1.0, 1.0, 1.0],
    ];
    MIX[level.min(3) as usize][part as usize]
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

/// Bring each piece in or out: the waltz docked, "Drift" otherwise, both
/// down under a fight, the fight's parts by how hard it is.
#[allow(clippy::too_many_arguments)]
pub fn music(
    mut commands: Commands,
    time: Res<Time>,
    lib: Res<Library>,
    vols: Res<Volumes>,
    fight: Res<Fight>,
    ship: Option<Res<crate::player::Ship>>,
    state: Res<State<crate::start::AppState>>,
    mut parts: Query<(Entity, &mut MusicPart, Option<&mut AudioSink>)>,
) {
    let dt = time.delta_secs().min(0.1);
    let docked = *state.get() == crate::start::AppState::Game && ship.is_some_and(|s| s.docked);
    let calm = if fight.level > 0 { 0.0 } else { 1.0 };
    let want = |t: Track| match t {
        Track::Drift => calm * if docked { 0.0 } else { 1.0 },
        Track::Waltz => calm * if docked { 1.0 } else { 0.0 },
        Track::Contact(p) => contact_gain(p, fight.level),
    };
    let master = Volumes::gain(vols.music);
    let mut playing: Vec<Track> = Vec::new();
    let mut fight_silent = true;
    let mut fight_parts = 0;
    for (e, mut part, sink) in parts.iter_mut() {
        let target = want(part.track);
        // (in over a second or two; out slower, the fight's quicker in)
        let rate = match (part.track, target > part.gain) {
            (Track::Contact(_), true) => 1.0 / 1.5,
            (_, true) => 1.0 / 3.0,
            (_, false) => 1.0 / 4.0,
        };
        part.gain = if target > part.gain { (part.gain + rate * dt).min(target) } else { (part.gain - rate * dt).max(target) };
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(part.gain * master));
        }
        match part.track {
            Track::Contact(_) => {
                fight_parts += 1;
                if part.gain > 0.0 || target > 0.0 {
                    fight_silent = false;
                }
            }
            t => {
                // (a calm piece gone quiet stops: it starts again from the
                // top next time)
                if part.gain <= 0.0 && target <= 0.0 {
                    commands.entity(e).despawn();
                    continue;
                }
                playing.push(t);
            }
        }
    }
    // the fight's parts, all quiet: stopped together
    if fight_parts > 0 && fight_silent {
        for (e, part, _) in parts.iter() {
            if matches!(part.track, Track::Contact(_)) {
                commands.entity(e).despawn();
            }
        }
    }
    let spawn = |commands: &mut Commands, track: Track, h: Handle<AudioSource>| {
        commands.spawn((AudioPlayer(h), PlaybackSettings { mode: PlaybackMode::Loop, volume: Volume::Linear(0.0), ..default() }, MusicPart { track, gain: 0.0 }));
    };
    for t in [Track::Drift, Track::Waltz] {
        if want(t) > 0.0
            && !playing.contains(&t)
            && let Some(h) = lib.get(Key::Music(t))
        {
            spawn(&mut commands, t, h);
        }
    }
    // the fight's: all at once (in step), once they are all made
    if fight.level > 0 && fight_parts == 0 {
        let hs: Vec<_> = (0..music::CONTACT_PARTS).filter_map(|p| lib.get(Key::Music(Track::Contact(p)))).collect();
        if hs.len() == music::CONTACT_PARTS as usize {
            for (p, h) in hs.into_iter().enumerate() {
                spawn(&mut commands, Track::Contact(p as u8), h);
            }
        }
    }
}

// ---------------------------------------------------------------------
// the effects

/// An effect playing once.
#[derive(Component)]
pub struct OneShot(Sfx);

/// A looped effect, and how loud it is now.
#[derive(Component)]
pub struct Looped {
    sfx: Sfx,
    gain: f32,
}

/// When each effect last started (real seconds): one doesn't start again
/// straight away (a run of them in one frame, or many with time sped up).
#[derive(Resource, Default)]
pub struct Played(HashMap<Sfx, f32>);

/// how loud a sound `d` m off is, against one right here (fading out by
/// 50 km)
fn by_distance(d: f64) -> f32 {
    if d > 50_000.0 {
        return 0.0;
    }
    let k = d / 3000.0;
    (1.0 / (1.0 + k * k)) as f32
}

/// Effects to start this frame: (which, how loud 0..1).
#[derive(Resource, Default)]
pub struct Queue(pub Vec<(Sfx, f32)>);

impl Queue {
    pub fn play(&mut self, s: Sfx, loud: f32) {
        if loud > 0.01 {
            self.0.push((s, loud.min(1.0)));
        }
    }
}

/// Start what was asked for (a few at most of each at once, none too
/// soon after the last), each a touch higher or lower than the last.
pub fn start_effects(mut commands: Commands, time: Res<Time>, lib: Res<Library>, vols: Res<Volumes>, mut queue: ResMut<Queue>, mut played: ResMut<Played>, playing: Query<&OneShot>, mut rng: Local<u32>) {
    let now = time.elapsed_secs();
    let master = Volumes::gain(vols.effects);
    let mut asked: Vec<(Sfx, f32)> = std::mem::take(&mut queue.0);
    // (the loudest of each kind this frame)
    asked.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut started: Vec<Sfx> = Vec::new();
    for (s, loud) in asked {
        if started.contains(&s) || master <= 0.0 {
            continue;
        }
        let gap = match s {
            Sfx::Click => 0.04,
            Sfx::Alarm => 0.9,
            Sfx::Railgun => 0.15,
            _ => 0.08,
        };
        if played.0.get(&s).is_some_and(|&t| now - t < gap) {
            continue;
        }
        if playing.iter().filter(|o| o.0 == s).count() >= 6 {
            continue;
        }
        let Some(h) = lib.get(Key::Sfx(s)) else { continue };
        *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let speed = if matches!(s, Sfx::Click | Sfx::Alarm | Sfx::Jump) { 1.0 } else { 0.94 + 0.12 * (*rng >> 8) as f32 / (1u32 << 24) as f32 };
        commands.spawn((AudioPlayer(h), PlaybackSettings { mode: PlaybackMode::Despawn, volume: Volume::Linear(loud * s.gain() * master), speed, ..default() }, OneShot(s)));
        played.0.insert(s, now);
        started.push(s);
    }
}

/// What happened since the last frame, for the effects.
#[derive(Default)]
pub struct Seen {
    docked: Option<bool>,
    hit_t: f64,
    missiles: Vec<u32>,
    warned: bool,
    coming: usize,
    alarm_at: f32,
    jumping: bool,
    last_msg: Option<String>,
    system: usize,
}

/// The game's happenings heard: blasts, missiles away, hits, the
/// railgun, docking, the jump, warnings.
#[allow(clippy::too_many_arguments)]
pub fn happenings(
    time: Res<Time>,
    clock: Res<crate::player::SimClock>,
    ship: Res<crate::player::Ship>,
    msg: Res<crate::player::Message>,
    model: Res<crate::world::SystemModel>,
    jump: Res<crate::jump_fx::JumpSeq>,
    blasts: Query<&crate::weapons::Blast, Added<crate::weapons::Blast>>,
    muzzles: Query<(), Added<crate::railgun::MuzzleFx>>,
    warn: Query<&Text, With<crate::alarm::WarnText>>,
    mut queue: ResMut<Queue>,
    mut seen: Local<Seen>,
) {
    let t = clock.t;
    let now = time.elapsed_secs();
    // (a new game, or a jump: nothing carried over)
    if seen.system != model.index || seen.docked.is_none() {
        *seen = Seen { docked: Some(ship.docked), hit_t: ship.alarm.hit_t, missiles: ship.tracks.iter().map(|m| m.id).collect(), system: model.index, ..Seen::default() };
        seen.last_msg = msg.log.back().map(|m| m.0.clone());
    }
    for b in blasts.iter() {
        let (at, size) = b.heard(t);
        let near = by_distance((at - ship.pos).length());
        if size >= 8.0 {
            queue.play(Sfx::Blast, near);
        } else {
            queue.play(Sfx::SmallBlast, near * (size / 6.0).clamp(0.25, 1.0));
        }
    }
    // missiles away: yours, or others' by how near
    let ids: Vec<u32> = ship.tracks.iter().map(|m| m.id).collect();
    for m in ship.tracks.iter().filter(|m| !seen.missiles.contains(&m.id)) {
        let loud = if m.owner == Side::Player { 1.0 } else { by_distance((m.pos - ship.pos).length()) };
        queue.play(Sfx::Missile, loud);
    }
    seen.missiles = ids;
    if ship.alarm.hit_t > seen.hit_t {
        queue.play(Sfx::Hit, 1.0);
    }
    seen.hit_t = ship.alarm.hit_t;
    if !muzzles.is_empty() {
        queue.play(Sfx::Railgun, 1.0);
    }
    if seen.docked != Some(ship.docked) {
        queue.play(if ship.docked { Sfx::Dock } else { Sfx::Undock }, 1.0);
        seen.docked = Some(ship.docked);
    }
    if jump.busy() && !seen.jumping && matches!(jump.stage, crate::jump_fx::Stage::Collapse(_)) {
        queue.play(Sfx::Jump, 1.0);
    }
    seen.jumping = jump.busy();
    // the warning: as it comes up, with each more missile coming, and
    // every few seconds while they are
    let warned = warn.iter().any(|w| !w.0.is_empty());
    let coming = ship.tracks.iter().filter(|m| m.target == Side::Player).count();
    if (warned && !seen.warned) || coming > seen.coming || (coming > 0 && now - seen.alarm_at > 3.0) {
        queue.play(Sfx::Alarm, 1.0);
        seen.alarm_at = now;
    }
    seen.warned = warned;
    seen.coming = coming;
    // the autopilot giving up
    let last = msg.log.back().map(|m| &m.0);
    if last != seen.last_msg.as_ref() {
        if last.is_some_and(|m| m.starts_with("COURSE BLOCKED")) {
            queue.play(Sfx::Alarm, 1.0);
        }
        seen.last_msg = last.cloned();
    }
}

/// A click on anything that answers one (a button, a row, a title):
/// what it landed on, or what holds it, listening for clicks.
pub fn clicks(mut clicks: MessageReader<bevy::picking::events::PointerClick>, parents: Query<&ChildOf>, listening: Query<(), (With<bevy::ecs::observer::ObservedBy>, With<Node>)>, mut queue: ResMut<Queue>) {
    for c in clicks.read() {
        if c.button != bevy::picking::pointer::PointerButton::Primary {
            continue;
        }
        let mut e = c.entity;
        for _ in 0..4 {
            if listening.contains(e) {
                queue.play(Sfx::Click, 1.0);
                break;
            }
            match parents.get(e) {
                Ok(p) => e = p.parent(),
                Err(_) => break,
            }
        }
    }
}

/// The looped effects: the engine as loud as the throttle (its pitch
/// rising with it), the thrusters as they push, the point defence while
/// it fires; quiet off the game, docked, or paused.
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
    fleet: Option<Res<crate::npc::Fleet>>,
    menu: Option<Res<crate::gamemenu::GameMenu>>,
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
        want.insert(Sfx::Engine, ship.thrust.abs().min(1.0) as f32);
        let spin = (ship.spin.length() as f32 * 2.0).min(0.5);
        want.insert(Sfx::Thrusters, (ship.rcs.length() as f32).min(1.0).max(spin));
        let mut g: f32 = 0.0;
        if let Some(guns) = guns {
            for s in guns.firing() {
                g = g.max(match s {
                    Side::Player => 1.0,
                    Side::Npc(id) => fleet.as_ref().and_then(|f| f.state(id)).map_or(0.0, |(p, _, _)| by_distance((p - ship.pos).length()) * 0.8),
                });
            }
        }
        want.insert(Sfx::Gatling, g);
    }
    let master = Volumes::gain(vols.effects);
    let mut have: Vec<Sfx> = Vec::new();
    for (mut l, sink) in looped.iter_mut() {
        have.push(l.sfx);
        let target = want.get(&l.sfx).copied().unwrap_or(0.0);
        // (quick up, a little slower down; the rattle at once)
        let rate = if l.sfx == Sfx::Gatling { 20.0 } else if target > l.gain { 4.0 } else { 2.5 };
        l.gain += (target - l.gain) * (rate * dt).min(1.0);
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(l.gain * l.sfx.gain() * master));
            if l.sfx == Sfx::Engine {
                sink.set_speed(0.85 + 0.3 * l.gain);
            }
        }
    }
    for s in [Sfx::Engine, Sfx::Thrusters, Sfx::Gatling] {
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
    fn volumes_and_distance() {
        assert_eq!(Volumes::parse("music=3\neffects=10\n"), Volumes { music: 3, effects: 10 });
        assert_eq!(Volumes::parse("music=99"), Volumes { music: 10, effects: 8 });
        assert_eq!(Volumes::parse("rubbish"), Volumes::default());
        assert_eq!(Volumes::gain(0), 0.0);
        assert_eq!(Volumes::gain(10), 1.0);
        assert!(by_distance(0.0) == 1.0);
        assert!(by_distance(3000.0) == 0.5);
        assert!(by_distance(60_000.0) == 0.0);
        // the fight's parts come in as it grows
        assert!((0..5).all(|p| contact_gain(p, 0) == 0.0));
        assert!(contact_gain(4, 2) == 0.0 && contact_gain(4, 3) == 1.0);
    }
}
