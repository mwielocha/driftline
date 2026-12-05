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
| C | cockpit / outside view |
| left mouse drag, scroll | outside view: look around the ship, zoom |
| Tab | next navigation target |
| Z / X | time acceleration down / up (x1 to x10000, limited near planets and stations) |
| L | dock (within 5 km of the station, under 150 m/s) at the nearest port, or undock |
| 1-4, shift+1-4 | buy / sell a tonne of a good (docked) |
| R | refuel (docked) |
| N / J | next hyperspace destination / jump (not too close to planets) |
| F1 | hide / show help |

Turning works through attitude thrusters: the ship takes a moment to
start and stop turning, and the thrusters stop the spin when you let go.

The ship is modelled on the Apollo command and service module. In the
outside view you can watch the main engine burn and the attitude
thrusters puff as the ship turns. The camera orbit stays fixed to the
stars, so the ship turns in front of it; a left click without dragging
still selects a target.

On screen, the crosshair in the middle is where the nose points. The green
ring with a dot shows where the ship is travelling, relative to the target
(or the nearest body without one), with the speed next to it; the amber
ring with an x is the opposite direction, where to point the nose to brake.
When the direction of travel is off screen, a green arrow at the edge
points the way to turn. When the nose lines up with the direction of travel,
the crosshair and the ring turn yellow.

A typical approach: Tab to the station, T to face it, X to speed time up,
W to burn towards it, then turn round onto the amber x (or use S) and
burn to slow down; close in, hold V until the relative speed is zero,
and press L.

Stations are assembled from parts in the style of the ISS, differently
for each system: modules and nodes branching from a core, a lattice truss
with solar arrays that turn to face the star, radiators, storage racks of
cargo containers, docking ports with latches, cupolas, windows lit from
inside, antennas and flashing lights. A station's size follows the
population of the planet below (generated per system, from ten thousand
to tens of billions): an outpost has a few modules and one docking port,
a big one dozens of modules, long trusses, many racks and up to six
ports. The main docking port, ringed with blue lights, faces away from
the planet.

Docking (L) attaches the ship to the nearest port, nose in the latches,
and switches to the outside view; L again undocks, and springs push the
ship gently off. The market panel shows the population and the number of
ports.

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
- `ship_model.rs`: the ship's mesh, built from lathe profiles, with the
  engine plume and thruster puffs.
- `camera.rs`: the cockpit and outside views.
- `station.rs`: stations, assembled from a seed; every part claims a box
  of space so nothing overlaps.
- `hud.rs`: flight data, labels, market and jump panel.
- `textures.rs`: planet surfaces and the starfield, generated in code.
- `devscript.rs`: for testing without a keyboard, e.g.
  `DRIFTLINE_SCRIPT="60:tap L,90:hold W,200:rel W,201:shot out.png,202:quit" cargo run`.
