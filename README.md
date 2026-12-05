# Driftline

Space trading in a procedural galaxy, with Newtonian flight. Written in
Rust with [Bevy](https://bevyengine.org).

## Running

    cargo run

The project pins Rust 1.97.1 in `rust-toolchain.toml` (Bevy 0.20 needs it);
rustup installs it on first build. Dependencies are optimised even in dev
builds, so the first build takes a few minutes.

## Playing

You start docked at a station with 1000 credits. Buy goods cheap, fly
them to a system whose economy pays more, sell, repeat.

| Keys | |
|---|---|
| W / S | main engine / retro thrusters |
| arrows, A / D | pitch and yaw |
| Q / E | roll |
| right mouse drag | steer with the mouse |
| T (hold) | turn to face the target |
| V (hold) | match velocity with the target |
| left click | select the body under the pointer (its disc, marker or label) as target |
| Tab | next navigation target |
| Z / X | time acceleration down / up (x1 to x10000, limited near planets and stations) |
| L | dock (within 5 km of the station, under 150 m/s) or launch |
| 1-4, shift+1-4 | buy / sell a tonne of a good (docked) |
| R | refuel (docked) |
| N / J | next hyperspace destination / jump (not too close to planets) |
| F1 | hide / show help |

On screen, the green ring with a dot shows where the ship is travelling,
relative to the target (or the nearest body without one), with the speed
next to it; the amber ring with an x is the opposite direction, where to
point the nose to brake. When the green ring is off screen it waits at the
edge, on the side to turn to.

A typical approach: Tab to the station, T to face it, X to speed time up,
W to burn towards it, then turn round onto the amber x (or use S) and
burn to slow down; close in, hold V until the relative speed is zero,
and press L.

Prices depend on a station's economy (agricultural, industrial, mining,
high-tech). Jumps cost fuel by distance; the right panel lists the
systems in range.

## How it works

- `galaxy.rs`: the galaxy (about 120 systems) and each system's star,
  planets and station, generated from a seed. Names are made up from
  syllables.
- `world.rs`: the current system as an exact orbit model in 64-bit metres,
  and its meshes. Everything is drawn relative to the ship (a floating
  origin), so distances of billions of metres render without jitter.
- `player.rs`: controls, and physics in sub-steps (gravity from the star
  and planets, thrust), so time acceleration stays stable. Docking,
  trading and jumps.
- `hud.rs`: flight data, labels, market and jump panel.
- `textures.rs`: planet surfaces and the starfield, generated in code.
- `devscript.rs`: for testing without a keyboard, e.g.
  `DRIFTLINE_SCRIPT="60:tap L,90:hold W,200:rel W,201:shot out.png,202:quit" cargo run`.
