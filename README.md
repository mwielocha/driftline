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
| W / S | main engine / retro thrusters (a tenth of the main engine) |
| arrows, A / D | pitch and yaw |
| Q / E | roll |
| right mouse drag | steer with the mouse |
| T (hold) | turn to face the target |
| B | rear view: look back past the engine, to line up a braking burn |
| V (hold) | match velocity with the target |
| P | autopilot to the target (P again, or any flying by hand, to stop) |
| left click | select the body or ship under the pointer (its disc, marker or label) as target |
| C | cockpit / outside view |
| F | target view: the outside view round the targeted ship or station |
| K (or the ship button) | next ship (until ships can be bought) |
| left mouse drag, scroll | outside view: look around the ship, zoom |
| Tab / shift+Tab | next / previous target, nearest first: bodies, and ships within 100 km; with ctrl, ships only |
| Z / X | time acceleration down / up (x1 to x10000, limited near planets and stations) |
| L | dock (within 5 km of the station, under 150 m/s): the docking computer takes the ship to a port; L again cancels, or undocks |
| 1-4, shift+1-4 | buy / sell a tonne of a good (docked) |
| R | refuel (docked) |
| N / J | next hyperspace destination / jump (not too close to planets) |
| M | star map open / close; F2 galaxy, F3 system, F4 profile |
| F1 | hide / show help |

Turning works through attitude thrusters: the ship takes a moment to
start and stop turning, and the thrusters stop the spin when you let go.

Ships fly by their mass. Each class has an empty mass (from about 19 t for
the smallest to some 430 t for the biggest) and engines and thrusters of
fixed strength, so what you feel is force over mass: empty, the smallest
pulls about 3 g and turns 70 degrees a second, the biggest under 1.5 g and
a few times slower. Cargo adds its tonnes, and everything goes slower in
proportion: accelerating, braking, starting a turn and stopping it, and
the docking computer's moves. The flight panel shows the ship's mass, its
acceleration and its turn rate. The autopilot plans for its ship's
engines and turning time, and the NPC ships fly by the same rules.

There are thirteen ships, cargo ships in the manner of real spacecraft and
of a well-loved screen one (original designs), from an 11 m runner
carrying 4 t to a 51 m super freighter carrying 324 t. Ships run on fusion
reactors, so none carries solar panels. Besides the capsule freighters
there are Soyuz-like ships (a round orbital module, a bell-shaped descent
module, a service module) and a deep-space freighter with a big spherical
command module and a row of windows on a long ringed spine. Each is a
crew capsule (in one of four styles: a blunt cone under a nose cap, a tall
cone with a docking tunnel, a cylindrical module with a domed nose and a
ring of windows, or a faceted frustum) with windows and thruster pods, a
trunk, and for the
bigger ones an open truss spine carrying shipping containers (2 x 2 or a
ring of eight per layer), then propellant tanks round the spine and a
cluster of one to six engines. The hold takes 8 t a container and 4 t more in the trunk, and the
containers aboard follow the load: any cargo shows a container, and one
more for every 8 t, on the racks front layer first and balanced side to
side; sell it and the racks empty. Each is
built in code from a few numbers (ships.rs), which also give its cargo
capacity, docking probe and collision shape. In the
outside view you can watch the main engine burn and the attitude
thrusters puff as the ship turns. The camera orbit stays fixed to the
stars, so the ship turns in front of it; a left click without dragging
still selects a target.

On screen, the crosshair in the middle is where the nose points. The green
ring with a dot shows where the ship is travelling, relative to the target
(or the nearest body without one), with the speed next to it; the amber
ring with an x is the opposite direction, where to point the nose to brake.
When the direction of travel is off screen, a green arrow at the edge
points the way to turn. The target has a yellow square round it, sized to how
big it looks (but never smaller than a marker or bigger than a good part of
the screen), with its distance under it; when the target is off screen,
or behind, a yellow arrow at the edge points the way to turn to it, with
the distance beside it. When the nose lines up with the direction of travel,
the crosshair and the ring turn yellow.

B switches the cockpit view to look back past the engine; a banner across
the top says so. The middle of the screen is then where the tail points,
and the controls move the view the same way as looking forward. Turn until
the green ring sits in the middle: everything turns yellow and a hint
says the ship is lined up to brake, so a burn on W slows it down.

The autopilot (P) flies to the target: it burns towards it, turns round
mid-way and brakes, allowing for gravity and for the time a turn takes.
At a station it stops within docking range and docks; at a planet or
moon it stops at a quarter of the radius above the surface and burns
sideways into a circular orbit (an asteroid: a little further out, as it
is lumpy; a star: a few radii out). Engaging it
runs time as fast as it may go (Z slows it): flying itself, the ship
turns and thrusts in the physics steps, so any rate is safe, and only
being near a planet or station holds it down. Leaving a station, it first
slides clear on the thrusters if the station is in the way; arriving at
one, it hands over to the docking computer. The HUD shows what it is
doing.

A typical approach by hand: Tab to the station, T to face it, X to speed time up,
W to burn towards it, then turn round until the green ring sits in the
middle of the rear view (B) and burn to slow down (S only trims small speeds); close in, hold V until the relative speed is zero,
and press L.

Worlds come in many kinds: ocean worlds, barren cratered rock, deserts
with dunes and salt pans, lava worlds whose cracked crust glows on the
night side, cloud-wrapped worlds, ice worlds, banded gas giants (tan with
red storms, or pale and soft), and blue-green ice giants. Most gas giants
and some ice worlds have rings, with gaps and ringlets, in their tilted
equator. Planets have moons (ice, rock, lava and cloud moons round the
giants) and captured asteroids, in their equator and within their sphere
of influence; about half the systems have an asteroid belt beyond the
last rocky world, whose larger rocks can be targeted. Asteroids are lumpy,
dark and slowly tumbling.

Worlds with air have an atmosphere: a glow round the limb, brightest
just above the surface and fading outwards, lit by the star, reddening
round the terminator, with a thin haze over the disc, thicker towards its
edge. Ocean worlds glow blue, cloud worlds and gas giants a warm gold,
ice giants cyan, deserts and lava worlds a thin orange. It is a shader on
a shell round the planet (assets/shaders/atmosphere.wesl) that traces each
view ray past the planet and glows by how low it skims through the air.

Surfaces are detailed at every distance. Each world's texture is made in
code at high resolution (8192 texels round the station's planet, 4096 for
other planets and large moons, less for small moons and rocks) with a
normal map from its height field, so craters, mountains, dunes and ice
cracks catch the light; a small texture shows at once and the full one is
made in the background and swapped in a few seconds later. On top of
that, a shader adds finer noise at each pixel than any texture holds,
shading the colour and bumping the light, fading in as you come closer,
so a moon still shows craters within craters from a few tens of km up. Moons and asteroids pull with their own gravity,
are solid (flying into one wrecks the ship), and the target window and
the map describe them: a moon's parent, an asteroid's size, orbits and
surface gravity.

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

Docking (L) hands the ship to the docking computer, which flies it on the
attitude thrusters: round the station if the port faces away (outside
the station's reach), onto the port's axis, in along it more and more
slowly, until the probe touches and the latches close (each port keeps a
clear corridor in front of it). It then switches to the outside view; L
again undocks, and springs push the ship gently off. Stations are solid:
touching one gently stops the ship, hitting it at more than 3 m/s wrecks
it (you are rescued, minus 200 credits and the cargo). The market panel shows the population and the number of
ports.

Other freighters ply the trade routes. Each system has its own fleet, two
ships for an outpost and up to fourteen for a big world (bigger worlds see
bigger ships), in the same ten designs. A ship docks at a free port,
unloads, loads for its next run (a neighbouring system in jump range, with
the good that pays best there, its hold mostly full, so its containers
show), and leaves 3 to 10 minutes after docking: it backs out of the
port, burns clear of the planet and jumps. Ships jump in where you do,
some 30 planet radii out, and fly in to the station with the same
autopilot and docking computer as yours. When every port is taken they
hold near the station until one frees up, and so must you: the docking
computer says so, and the autopilot stops short and switches off. Ships
in other systems run on a timetable, so the traffic carries on while you
are away; jumping in brings them to life where the timetable has them.
Their names show next to them within 100 km (docked ones only up close).

Ships can be targeted: click one (or its label), or Tab through everything
in range. The target window (bottom right, always the same size; the
scroll wheel over it scrolls it, when there is more) shows any target: for a ship
its class, its mass (empty plus cargo), what it is doing (docked and
unloading, waiting for cargo, undocking, leaving, inbound, holding for a
free port, docking), where it is bound, its cargo, and its distance, speed
relative to you and closing speed; for the station its economy and free
docking ports; for a planet or star its size. T turns to face a targeted
ship and V matches its velocity; the autopilot only flies to planets and
stations. F switches to the target view, the outside view orbiting the
target (drag to look round, scroll to zoom), so you can watch a freighter
dock, or follow one out until it jumps. When a targeted ship jumps out of
the system, the target is cleared.

A jump takes a few seconds to wind up: space round the ship falls in on
itself as the drive bends it, like the view near a black hole. Stars swirl
in towards the middle of the view (space is wound round it, more the
closer in, as round a spinning black hole), stretched round a ring of
light, a black
horizon opens, and everything is drawn into that point until it whites
out; the ship jumps behind the flash, and in the new system space unfolds
out of the point again. It is a full-screen shader
(assets/shaders/jump_lens.wgsl): a point-mass gravitational lens at the
middle of the screen, with spiral streaks towards it; the picture is
mirrored at its edges as it is drawn in, so the screen stays full.

Prices depend on a station's economy (agricultural, industrial, mining,
high-tech). Jumps cost fuel by distance (0.45 t a light year, 8 ly at
most).

The star map (M) has three views. The galaxy view is 3D: systems lie up
to 4 ly above or below the galactic plane, each on a stalk down to a grid
on the plane numbered in light years, and a sphere shows how far the ship
can jump (the drive's range, or less if fuel is short); systems inside it
are named. Left drag turns the view, right drag moves it, the wheel zooms.
Click a system for its details; one in reach becomes the jump destination.
The system and profile views show the system picked in the galaxy
view (or the ship's own, until another is picked); for a system the ship
is not in they show details only, as there is nothing to fly to until
you jump there. The system view shows the system from above, every body on its
orbit and the ship; the profile view shows the bodies in a row by distance
from the star, with the station beside its planet and its moons and
captured asteroids listed under it, and the belt's asteroids in their own
columns. In the system view moons show once zoomed in far enough to see
them apart from their planet, and rings as two circles (or a bar, when
small). In either, click a body
to make it the target, see a few lines about it, and press P or the
Autopilot button to fly there. The system view pans with a left drag and
zooms with the scroll wheel. Its map time can run ahead of the game, to
see where the bodies will be: the buttons at the top (or , . / and
backspace) set the rate from an hour to a year a second, play or pause,
and go back to now; each body trails a tenth of its orbit behind it.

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
- `ships.rs`: the ship classes.
- `ship_model.rs`: ship models for their class, the engine glow and
  thruster puffs.
- `npc.rs`: the other freighters: route planning, the timetable for ships
  away from the player, and real flight for those in the player's system.
- `camera.rs`: the cockpit and outside views.
- `jump_fx.rs`: the jump's black-hole lens, and its timing.
- `map.rs`: the star map, drawn with gizmos by a second camera over the
  scene, with UI for names and panels.
- `station.rs`: stations, assembled from a seed; every part claims a box
  of space so nothing overlaps.
- `hud.rs`: flight data, labels, market and jump panel.
- `textures.rs`: planet, moon and asteroid surfaces (colour, relief as a
  normal map, lava glow), rings and the starfield, generated in code.
- `assets/shaders/surface_detail.wesl`: fine detail on worlds beyond what
  their textures hold, so they stay sharp up close.
- `devscript.rs`: for testing without a keyboard, e.g.
  `DRIFTLINE_SCRIPT="60:tap L,90:hold W,200:rel W,201:shot out.png,202:quit" cargo run`
  (`npcgo` sends the docked NPC ships off, `npcin` brings the arriving
  ones to the station).
