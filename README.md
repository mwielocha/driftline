# Driftline

Space trading in a procedural galaxy, with Newtonian flight. Written in
Rust with [Bevy](https://bevyengine.org).

## Running

    cargo run

The project pins Rust 1.97.1 in `rust-toolchain.toml` (Bevy 0.20 needs it);
rustup installs it on first build. Dependencies are optimised even in dev
builds, so the first build takes a few minutes.

A dev build (`cargo run`) is optimised too and runs as a release one does
(no overflow or debug checks), but builds incrementally: after an edit to
the game, about 10 seconds against about 45 for `cargo run --release`.
Run the binary directly (`target/*/driftline`) with
`BEVY_ASSET_ROOT=game` set, so it finds its assets.

The code is a workspace of three crates, so what changes rarely is built
once and left alone:

- `core/` (`game_core`): the data and what is worked out from it alone:
  the galaxy and its systems, goods and prices, factions, ship classes
  and modules, torpedoes' specs, objects' kinds, the procedural textures
  and drawings (`rng`, `ships`, `galaxy`, `market`, `factions`,
  `modules`, `weapons`, `objects`, `textures`, `wire`).
- `models/`: the 3D models, built from the data: ships (hull, racks,
  containers, crates, external slots), modules, torpedoes, drones and their
  cradles, stations, objects in space, faction decals.
- `game/`: the game (the `driftline` binary, and its `assets/`): flight,
  the simulation, the traffic, weapons, the HUD and screens. A game module
  whose data or models moved keeps its name and re-exports them (for
  example `crate::ships`, `crate::ship_model`), so its users read as
  before.

## Playing

The game opens on the start screen: one of the galaxy's stars, picked
at random, glowing in the dark with a few of its own worlds going round
it as they look in the game, the camera drifting slowly round; over it
the title and a choice of how to start (click one, or 1 to 5):

- **Default**: the cheapest ship there is (a Skiff), a navigation computer and a
  jump drive Mk1, and 100 credits; everything else is to be earned.
- **Mining**: a Sokol courier with two drones (to mine asteroids and
  salvage containers), navigation computer, targeting computer, jump drive Mk1
  and a point defence turret; starting at the nearest mining station
  with a shipyard (a mining world's or a mining company's, rocks about it).
- **Trading**: a Drayman freighter (a 36 t hold) with navigation computer,
  targeting computer, jump drive Mk2 for longer routes and two point
  defence turrets.
- **Combat**: a Lancer gunboat (armoured, six slots) with a Mk1
  railgun, a torpedo bay of Mk3 torpedoes, two point defence turrets, a
  drone (to salvage wrecks), Navigation computer Mk2 (to intercept ships),
  targeting computer, jump drive Mk1 and Mk2 engines and thrusters;
  starting at the nearest navy's station (Aegis, Vanguard) with a
  shipyard.
- **Pirating**: a Kestrel patrol boat out of the nearest pirates' haven
  with a shipyard,
  with a scanner (what ships carry), a signal jammer (against customs),
  a six-tube torpedo bay of Mk2s, a point defence turret, a drone (to
  fetch the cargo), Navigation computer Mk2 (to intercept), targeting computer,
  jump drive Mk1, and 3 t of narcotics in the hold to sell where they
  are outlawed.

The title screen also has Gallery (G) and Quit buttons. Game time stands still until you pick. Between it and the game a loading screen says what is being made ready (the galaxy, the system, the traffic, the markets, your ship) while the game is built, a second or so. (A dev script skips the screen,
starting as before, unless DRIFTLINE_START is set.)

**The gallery** (Gallery, or G, on the title screen or the game menu)
shows every model in the game, six to a page, three to a row, each
turning slowly in a picture of its own with its name and a line on what
it is (drag one to turn it, the wheel to zoom in and out; handled, it
stops turning by itself): the ships (fully loaded, nothing fitted), the modules and the
torpedoes, the objects in space (three of each kind, each built its own
way) and stations of three sizes. The arrows (or Previous / Next) turn
the pages; Esc closes it.

You start docked at the start system's station with 100,000 credits
(for now, enough to buy any ship in the shipyard). Buy goods cheap, fly
them to a system whose economy pays more, sell, repeat.

The HUD is a set of windows, each with a title bar and an x to close
it: Flight (where you are, time, speed, what the ship is doing),
Maneuvering Thrusters (a flight stick drawn from above, a thrust lever and a roll
knob: press on one and move the mouse, the pointer held still and
hidden meanwhile (the view doesn't turn). The stick pushes the ship any
way across, as hard as it is pushed, the thrusters on the far side
firing; the lever pushes it ahead or astern on the thrusters fore and
aft (the main engine left to W and S); the roll knob (ridged all round,
a bar across its face, under a scale to 60 degrees either way), dragged
left or right, rolls it that way. Let go, they spring back to the middle. All show
what the ship is doing whoever flies it: the grip where the thrusters
are pushing it across, an amber ring on the stick's gate where it is
turning (the arrows, right-drag steering, the navigation computer), the lever's
handle its push ahead or astern, the main engine's too, and the knob
turning as it rolls, up to 60 degrees at full rate; under them a line
on the main engine),
Systems (the ship's profile, its hull and each system's durability,
credits and cargo; under the profile the main engine's switch, Main
engine off / on (0, amber while off), and the headlights', Headlights
(9, lit while on); a click on the ship opens the ship screen), Messages (the last fifty, scrolling with the wheel, the latest at the foot, the ones about missions bright blue; every ship of the traffic coming into sensor range, 300 km, gets a line, "In range: its name (class, kind, faction), how far", those docked only once they leave port; on the station and ship screens, which hide the
HUD, the latest shows at the foot), Navigation (docking, the station
screen, navigation computer, jump destination, jump, star map), Target (the
targeting computer: the target drawn, and what it is, in a short box
that scrolls with the wheel, a bar down its side when there is more), Navigation computer (its
orders, with a navigation computer fitted: fly to the target, face it, match and
hold, reverse; what it is doing), Drone control and
Weapon control (with a drone, a torpedo bay) and Help; the left column
wraps into a second when its windows don't fit. The taskbar along the
bottom, under SYSTEMS, lists them all, lit when open; click one to open
a closed window, unroll a rolled-up one, or close an open one. In a
window too narrow for them all the taskbar scrolls, left and right: by
the triangles at its ends (dimmed at the end it can't go past), or the
wheel over it; its buttons never break their lines, and it stops short
of the time bar. The -
box left of a window's x rolls it up to its title bar (+ unrolls it).
A click on the ship in the Systems window opens the ship screen.
Flying (thrust, turning, roll, the views, time) is on the keys and the
mouse; the face-target and match-velocity buttons act while held down,
like their keys. Clicks on the windows don't reach the view
behind (no target picked, no camera turned).

| Keys | |
|---|---|
| W / S | main engine / retro thrusters (a tenth of the main engine); with the main engine off, forward / back on the attitude thrusters |
| A / D | fire the left / right thruster: the ship goes right / left (as the forward view has it); or drag the stick in the Maneuvering Thrusters window |
| Z / X | fire the bottom / top thruster: the ship goes up / down (held, each thruster on the keys builds up to full thrust in 1.2 s, and stops when let go) |
| 0 | main engine off / on (or Main engine off / on under the Systems window's profile, amber while off): off, W and S push on the thrusters alone, for fine control of the speed, the aft nozzles on the thruster quads puffing; it comes on again on undocking |
| arrows | pitch and yaw |
| Q / E | roll |
| right mouse drag | steer with the mouse |
| B | rear view: look back past the engine, to line up a braking burn |
| P | navigation computer: fly to the target (P again, or any flying by hand, to stop); with a Navigation computer Mk2, a ship or a container targeted: intercept it |
| shift+P | (Navigation computer Mk2, a ship targeted; or Pursue in the Navigation computer window) pursue it: keep the distance it is at (400 m at the least; further off than a lock reaches, it closes in to 270 km, within it) for good, on the line to it, its speed matched, turning and burning for big changes and pushing any way for small ones, backing off if it comes closer; the Navigation computer window shows how far off it is. If it is the faster (it out-accelerates the ship, or the gap keeps opening for 10 s however the navigation computer burns), a message says so ("PURSUIT: ... is faster than you") and the window warns. Again, or flying by hand, to stop |
| T | navigation computer: turn the nose onto the target, then let go (again: call it off; turning by hand stops it) |
| F | navigation computer: turn the tail onto the target, the nose away from it, then let go (again: call it off) |
| V | navigation computer: match the target's speed (turning its tail into the ship's motion relative to it and burning it off, the engine's flame showing), then hold station on it where the ship is then, wherever it goes (again, or the engine by hand: stop) |
| R | navigation computer: turn round (the nose to where the tail pointed) |
| left click | select the body or ship under the pointer (its disc, marker or label) as target |
| C | cockpit (from the capsule's tip; docked, the port's camera instead: by a floodlight on the port's rim, looking back along the ship held in the clamps through a wide lens) / outside view (arriving from a jump in it, the camera goes behind the ship and a little above, so the star is seen rushing in past it) |
| left mouse drag, scroll | outside view: look around the ship, zoom |
| H | target the nearest hostile ship in sensor range (also a button in the Target window) |
| (taskbar) Clear | close every window, for a clear view (each opens again from its own taskbar button) |
| Esc, (taskbar) Main menu | the game menu, the game paused (Esc closes the screens first, if any are up, back to the HUD: the station screen, the ship screen, the map, Missions, Factions): Resume (Esc or R), Save game (S), Load game (L), Exit to title screen (T, the run ends), Quit game (Q); on the slots, 1 to 5 picks one, B or Esc backs out. While it is up the game hears no keys |
| Tab / shift+Tab | next / previous target, nearest first, of the sort the Target window's filter takes (All, Ships, Hostile, Neutral, Stations, Bodies, Cargo, Objects); ships and cargo adrift within 300 km, objects in space at any distance (charted, as the bodies are) |
| ctrl+Tab / ctrl+shift+Tab | the next / previous filter (or click its chip in the Target window) |
| [ / ] | time acceleration down / up (x0, paused, then x1 to x10000: [ at x1 pauses, ] un-pauses; limited near planets and stations; any rate docked); the TIME buttons at the taskbar's right end do the same, and pause |
| Pause | hold game time still (or the taskbar's Pause button) |
| L | dock (within 5 km of the station, under 150 m/s): the docking computer takes the ship to a port; L again cancels, or undocks |
| O | station screen open / close (docked; opening it sets time to x1): station, market, repairs, shipyard, missions |
| I | the ship screen |
| G | the cargo screen: jettison cargo (not docked) |
| Y | the missions on |
| K | lock on the targeted ship (with torpedo bays or point defence); torpedoes fire, and turrets' modes are set, with a click in the Weapon control window |
| shift+K | target the locked ship again |
| 8 | arm all weapons (railguns on, torpedo bays armed, point defence on Auto), as ARM ALL in the Weapon control window; again: disarm them all |
| 9 | the headlights on / off (or Headlights under the Systems window's profile; off to begin with): every ship has them, lighting what is ahead (the night side of a rock, an object in space) out to a few km, their power set so that nothing anywhere in the beam is burnt white (the nearest of each thing in it: a station's parts found along the beam, a ship, an object in space, a rock), a narrow beam, a searchlight's, from a small searchlight under the cabin (a drum in a yoke on a turntable, cooling rings round its back) that glows while they are on (a soft halo round it, its light on the hull near) |
| / | scan the targeted ship (with a scanner; again to call it off), or Scan in the Target window |
| Space | fire the next railgun: one gun a press (or a click on Fire in the Weapon control window), round they go, each the next one on and charged after the last fired (the one up next pulses; switch them on by clicking a gun's tile, or ARM ALL) |
| Enter | fire a torpedo at the locked ship, from each armed bay in turn (bays start disarmed: click a bay's name in the Weapon control window to arm it, or ARM ALL at its top): the orders queue by bay, each torpedo waiting behind those ordered from its own bay and then released after its bay's delay (bays release side by side) (a click on a torpedo in an armed bay orders it the same way; a click on one waiting or releasing calls it off, those behind it moving up; disarming a bay calls off its own) |
| N / J | next hyperspace destination / jump (not too close to planets; needs a jump drive). There is no destination until you pick one (N, or a click on the star map), and none again once you have jumped |
| M | star map open / close; open, the left and right arrows step through its views (galaxy, system, profile, round again; they don't steer the ship while it is up); F2 galaxy, F3 system, F4 profile. Every view shows the TIME buttons, bottom right, and the Messages, bottom left, as in flight |
| F1 | help window open / close |

Time runs at x1 to x10,000: the TIME buttons at the right end of the
taskbar, one for each rate, light the rate asked for (click it again for
x1); a rate faster than allowed where the ship is (near planets and
stations, or with torpedoes flying) is dimmed, and time runs as fast as it
may; Pause holds game time still. Docked, any rate goes (the station
holds the ship). Time drops back to x1 when the navigation computer arrives (in
orbit, at a station to dock, or by a ship it intercepts).

Turning works through attitude thrusters: the ship takes a moment to
start and stop turning, and the thrusters stop the spin when you let go.

Ships fly by their mass. Each class has engines and thrusters sized to
its empty mass (bigger ships' stronger, but not in proportion: to the 0.8
power; warships' stronger still), and what you feel is force over the
mass as it is now: the hull, what is fitted outside, the cargo and the
fuel. The main engine's thrust and the side push go over the mass; the
thrusters' torque over the moment of inertia, the mass spread along the
ship's length (a rod's, m L^2 / 12), so a longer, heavier ship turns far
more slowly. Empty with a full tank, a Skiff pulls 2.3 g and turns at the
70-degree-a-second limit; a Colossus pulls 1.6 g and turns 33 degrees a
second, and fully laden 0.3 g and 15. Everything follows: accelerating,
braking, starting a turn and stopping it, and the docking computer's
moves. The Ship window shows the ship's mass, its acceleration and its
turn rate. The navigation computer plans for its ship's
engines and turning time, and the NPC ships fly by the same rules.

Ships are modular (original designs in the manner of real spacecraft),
slim all the way (a hull of 1.25 to 1.8 m radius, even on the biggest),
and each class is a spec in code (`ShipSpec` in ships.rs) mixing its
modules, nose to stern; its model and its figures are built from it, to
be tinkered with. There are six designs of each module:

Every section is closed, and joined to the next by a narrower collar.

1. **The cabin**, the ship's brains: short, antennas of all lengths
   sticking out to its sides: Soyuz-like (a round orbital module on a
   short neck, then a bell-shaped descent module), a squat dome, a pointed
   ogive, a small ball sunk into a half ball, a long bullet nose, or a
   slender ogive with a ball at its tip.
2. **The retro ring**: a short section, a collar of retro thrusters (four
   to eight blocks) firing forward, as the fitted thrusters' mark.
3. **The body**: a section to each row of ports, every other one a little
   thicker with its ports turned 45 degrees up (starboard and port high,
   and the back), so a gun behind another sits clear of it; the ports of
   a row spread along its section, one ahead of another (front, middle,
   back; the other way round on the next row); a small round marker on
   each port. A longer body has more sections, and more
   external slots (three or six). Plain, ribbed, with stringers, banded,
   eight-sided or armour-belted. A ship with no containers has a hold in
   it, by its length and girth: 4 t in a Skiff (its body stubby, one row of ports: the entry-level craft), 7 t in a Sokol, 16 t in an Albatross, 21 t in a Dominion
   (warships' less, their armour taking room).
4. **The side thrusters' ring**: a short section, the attitude thruster
   blocks (firing across and out), as the fitted thrusters' mark.
5. **The container rod**, a freighter's only: segments a container
   long (barrels, a square truss, a smooth tube, hexagonal, banded
   barrels, an open lattice), each carrying two containers (on the
   sides), four (sides, top and bottom), eight (a ring), a wider ring of
   twelve, or on the biggest a ring of eight inside a ring of fourteen
   (the wide rings' containers facing out from the rod), round and slim
   seen down the rod, so even the biggest freighters stay fairly short
   (a Colossus some 38 m). Every container
   (1.25 x 1.25 x 3 m) carries 6 t, and a freighter carries all its load
   in them: its most load sets how many, a whole number of full
   segments, no gaps (a Mule's one segment of two, a Mayak's three of
   two, a Colossus's three of twenty-two). The containers aboard follow
   the load, one for every 6 t:
   front segment first, each balanced by one on the opposite side.
6. **The reactor**: a short section of the hull (for now for the look):
   coolant panels round it, a coolant band, ribs, trim bands, seams on
   six sides, or two coolant rings (painted, not lit).
7. **The fuel section**: a slim core with its tanks round it, banded
   drums, 2.5 t each, in full rings, evenly spaced (two, four or six a
   ring): as many as the tank holds (5 t in a Skiff or a Sokol, 30 t in
   the long-range ships).
8. **The engine section**: a short section of the hull, and out of its
   back the one engine, as fitted: a plain bell (Mk1), banded on struts
   (Mk2), ribbed with cooling bands and a turbopump (Mk3), Meridian's
   Tradewind long and slim in a gimbal ring, Lantern's Sprint short and
   wide round a plug.

Hulls come in colours that look right in space: whites, ivory, greys,
olive and sage greens, sand, a pale blue-grey, a warship's navy grey or
field green.

**Mass.** Each module has its mass: the short ones a fixed mass (by the
hull's size), the body, the rod and the tanks by their size; each
external upgrade adds its own (a drone 1.4 t at Mk1, a torpedo bay
1.8 t, a turret 1 t, a railgun 3.8 t, heavier with the mark). The ship
screen shows the total, the hull, what is fitted, cargo and fuel; it
sets how the ship flies, and the fuel it burns, for a jump and under
way alike (in proportion to the mass to the power 3/4, against a 30 t
courier).

There are twenty classes. Couriers with a hold in the body: the Skiff
(a runner), the Wren (a scout), the Sokol (a courier, where a new game
starts) and the Albatross (a long-range courier, a 30 t tank).
Freighters, from 12 t to 396 t: the Mule and the Dart (a fast courier),
12 t; the Tanker (long range), 24 t; the Mayak (a rod of pairs), 36 t;
the Drayman and the Ox, 48 t; the Odyssey, 72 t; the Carrack, 96 t; the
Barge, 144 t; the Hauler, 216 t; the Leviathan, 264 t; and the Colossus,
396 t. And warships, armoured (1.6 to 3 times a freighter's
hull for their size), with stronger engines and thrusters for their
size and six ports for weapons, but little hold: the Kestrel (a patrol
boat), the Lancer (a gunboat), the Vanguard (a frigate) and the
Dominion (a cruiser). The
traffic is mostly freighters, by the size of the station; about one in
eight is a warship (named CNS ...), always armed, half its ports
torpedo bays of better torpedoes and the rest better turrets. The
traffic's ships fly the engines their class's spec gives them.
In the
outside view you can watch the main engine burn and the attitude
thrusters puff as the ship turns (bright jets, even for a small
correction). The camera orbit stays fixed to the
stars, so the ship turns in front of it; a left click without dragging
still selects a target.

A Navigation computer Mk2 also intercepts ships and containers (P with one
targeted), however they move: it works out afresh all the time, from
where the target is and how it moves relative to the ship, how fast it
may close on it and still stop by it on its engine (with a margin), and
burns for the difference, the nose turned to it (the main engine once
lined up, the thrusters for the last few m/s); when it has to brake it
turns round and burns, and it comes alongside 400 m off, matches speed
and holds station there (time back to x1). It never flies into a world:
when a planet, moon, rock, station or the star lies on the straight way
to the target, or the ship's course would take it in too close within
the next quarter of an hour, it steers for a point off the body's edge
on its side of the way (keeping its speed, not braking there), going
round it point by point until the way is clear ("steering round");
from a low orbit it goes round at the height it is at. The Navigation computer window says
what it is doing, how far there is to go and about how long, and warns
in amber when it can't catch the target (it accelerates harder than the
ship can) or is about to lose it from sensor range. Its orders that stay
on (Fly to target, Pursue, Reverse, Face and Face away while turning, Match &
hold) are toggles: each button is lit while its order is on, and a second
press turns it off. Picking another target (a click, Tab, H, shift+K) calls off the orders
that go by the target (Fly to target, intercepting, Pursue, Face, Face
away, Match & hold); docking and Reverse go on. Holding station, and pursuing or closing in on the
thrusters, the thrusters are seen puffing as they push.

The Flight window is an
instrument panel that keeps its size: the system
and the clock, speed and altitude read-outs against the nearest world,
bars for the thrust (green for the main engine, amber for the retros;
with the engine idle, how hard the thrusters are pushing the ship) and
the fuel, the time rate, and one status line (docking, the
navigation computer, matching speed or holding station, facing, the engine, or
coasting). The velocity markers, the target's and the locked ship's
squares show in the outside view
too, seen from the camera (the crosshair, and lining the nose up, are
the cockpit's).

On screen, the crosshair in the middle is where the nose points. The green
ring with a dot shows where the ship is travelling, relative to the target
(or the nearest body without one), with the speed next to it; the amber
ring with an x is the opposite direction, where to point the nose to brake.
When the direction of travel is off screen, a green arrow at the edge
points the way to turn. The target has a yellow square round it, sized to how
big it looks (but never smaller than a marker or bigger than a good part of
the screen), with its distance under it. When a body lies across the
straight line from the ship to the target (a planet come round into the
path, a moon, the star, a station), the square and the distance turn
grey and name it ("Dragor II in the way"): flying straight there, the
ship would hit it. When the target is off screen,
or behind, a yellow arrow at the edge points the way to turn to it, with
the distance beside it. When the nose lines up with the direction of travel,
the crosshair and the ring turn yellow.

B switches the cockpit view to look back past the engine; the Flight
window says so. The middle of the screen is then where the tail points,
and the controls move the view the same way as looking forward. Turn until
the green ring sits in the middle: everything turns yellow and the
Flight window says the ship is lined up to brake, so a burn on W slows it down.

The navigation computer (P) flies to the target: it burns towards it, turns round
mid-way and brakes, allowing for gravity and for the time a turn takes.
As it turns round to brake, time drops to x1 so you see it ("turning
round to brake for ..."); speed it up again whenever you like.
At a station it stops within docking range and docks; at a planet or
moon it stops at a quarter of the radius above the surface and goes
into a circular orbit (an asteroid: a little further out, as it is
lumpy; a star: a few radii out) without turning: the nose stays facing
away from the body as it came in braking, the main engine holding the
ship up against the body's pull and the thrusters pushing it sideways
up to orbital speed. In orbit it keeps facing away from the body as it
goes round. It leaves the time rate as you set
it (X speeds it up): flying itself, the ship turns and thrusts in the
physics steps, so any rate is safe, and only being near a planet or
station holds it down. The game never speeds time up by itself; it only
slows it, near bodies and on arriving, docking or jumping. Leaving a station, it first
slides clear on the thrusters if the station is in the way; arriving at
one, it hands over to the docking computer. The HUD shows what it is
doing.

A typical approach by hand: Tab to the station, T to turn to it, ] to speed time up,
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
a shell round the planet (game/assets/shaders/atmosphere.wesl) that traces each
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
cargo containers, docking ports, cupolas, windows lit from inside,
antennas and flashing lights. The modules are dark, plated hulls (panels,
seams and rivets), with bands of small windows down their length, a row
or two each, lit cool white in runs (decks with people in them) and
dark between. Each docking port has a round airlock hatch
in its middle in a black rubber seal (its face painted: a dark red band
and a light rim round it, red and white stripes slanting across a band
broken by grey panels and latches, a light centre plate with a boss in
its middle), and
four dark grey clamps hinged round its rim between four floodlights,
each clamp jointed in the middle, a hydraulic ram along its upper arm,
stiffeners down its sides, a hose, bolted caps on its joints, a yellow
and black hazard band, and at its end an attachment on a wrist: a shoe
plate with a thick rubber pad, the wrist turning it as the clamp closes
to lie flat on the capsule's curve: they
swing in and close on the nose of a ship docked there (yours or the
traffic's) and out again as it leaves. The floodlights come on only
with your ship's nose right up at the port (within some 3 m), or docked
there, their lenses
glowing in a soft halo as the headlamp's does, lighting it in as its
headlights would. A station's size follows the
population of the planet below (generated per system, from ten thousand
to tens of billions): an outpost has a few modules and three docking
ports (the fewest any station has: where its modules leave no room, on
its truss, at the ends or underneath), a big one dozens of modules, long
trusses, many racks and up to six ports or more. The main docking port, the biggest, faces away from
the planet.

Docking (L) hands the ship to the docking computer, which flies it on the
attitude thrusters: round the station if the port faces away (outside
the station's reach), onto the port's axis, in along it more and more
slowly, until the probe touches and the latches close (each port keeps a
clear corridor in front of it). Docked, the cockpit view is the port's
camera: still, by a floodlight on the docking ring's rim to the ship's
side, looking back along it held in the clamps through a wide lens (C
for the outside view),
and across the top of the Systems window a banner reads DOCKED AT the
station's name: a click on it (or L) undocks, and springs push the ship gently off. Stations are solid:
touching one gently (under 1 m/s) stops the ship; harder, it bounces off
and the hull takes the blow (see Collisions). At the mouth of a free
docking port (within 10 m of it) coming in at up to 4 m/s, the latches
catch and the ship docks there by hand. Flying into a planet, a moon or
a rock destroys the ship.

**Collisions.** Ships, stations and the objects in space are solid to
each other: each ship's hull is the chain of spheres along it that the
station collisions use, and an object in space the spheres its parts
fill (its body, truss, dishes, tube and wings, each a row or a sheet of
them), so a ship hits a relay's truss end or a wing, not a ball round
it; the traffic's ships hit them too. Two ships that touch while closing bounce apart
(at 30% of the speed they closed at), the momentum shared by their
masses, so a heavy freighter shoves a light ship aside; a ship docked is
held fast by its station, and a station or an object in space does not
move at all. Each hull takes the blow by the change of speed it gets:
nothing under 2 m/s, then the square of it, all of it at 40 m/s (a
Sokol meeting a station at 10 m/s loses about a tenth of its hull, at
30 m/s it is gone; a docked ship rammed takes what it would have taken
free). The traffic's ships collide with the player's, each other and
the stations (not at the ports, which keep those apart); collisions
anger no one. Planets, moons and rocks are still a crash.

The traffic keeps clear: a ship flying (not docked, nor docking or
backing out) looks 40 seconds ahead at every ship within 4 km, the
player's too, and pushes away from any that would pass within 40 m of
its hull, the harder the closer and sooner. A port is taken for a ship
of the traffic when its way in is not clear: from where it is out to a
point 150 m in front of the port and in from there, another ship
(not docked) near that path shuts it; one coming in drops the port and
holds off when another moves into its way.

The station screen opens with O while docked (O again or Esc closes
it, L or its Undock button undocks). It has three tabs:

- Station: a 3D model of the station (left drag turns it, the wheel
  zooms; left alone it turns slowly), what kind of station it is, its
  economy, planet, population and docking ports, the system's star and
  worlds, and the ships docked there, updated as they come and go, with
  what each is doing and where it is bound.
- Market: each good's buying and selling price, the tonnes the station
  has and the tonnes in your hold, with Buy and Sell buttons (a tonne a
  click, ten with shift), Buy all (as much as the station has, the hold
  takes and your credits run to) and Sell all.
- Shipyard: every ship class with its hold, empty mass, acceleration
  empty and full, and price; click one to see it in 3D (racks full) with
  its turn rates, and buy it, your present ship going in part exchange
  at 80% of its price (the cargo moves across, so it must fit); and
  three tabs more (below): Systems, Weapons & modules, Ordnance.

Ships are fitted with modules, bought in the shipyard. Each tab shows
the item picked in 3D (drag to turn it, scroll to zoom) over a details
panel: its name, what it is, its figures as names and values side by
side, and what is fitted. Buttons keep their width as their labels
change.

- **Systems**: the modules inside (engines, thrusters, the targeting
  computer, the navigation computer, the jump drive, the fuel pump), one of each kind; for
  engines and thrusters, how your ship would fly with it. The
  computers are clamshells of the early 1980s in black magnesium: a flat
  base raised at its rear into the hinge block, the lid hinged there and
  tilted up, its amber display in a thick bezel, latches at its sides, a
  strip of printed key legends in orange and cream over a black
  keyboard. The targeting computer's display shows a sight, the
  navigation computer's a course plot (its Mk2 a handset in a cradle
  beside it on a coiled cord). The signal jammer is a ring of emitter discs, deep banded
  drums on arms round a finned core on a round base, in dark weathered
  metal, rod antennas past them (three discs at Mk1, four at Mk2, five
  and a whip at Mk3). The scanner is a radar turret: a flat light grey face with rings and a
  cluster of six emitters round a seventh, a vented housing behind, on a
  turntable and a pedestal, a whip
  antenna; at Mk2 a smaller face overlapping its edge, set back; at Mk3
  a third, a little bigger, below that. The models carry no colours of their mark: their
  trim is plain dark grey. The fuel pump: a slate plinth of segments with yellow markers round
  its edge, a riveted orange dome on a finned steel skirt, two red
  canisters at its side and a black
  ribbed hose. The jump drive is a compact field reactor on an angular dark base with
  a red edge: a ribbed steel drum on cradles, blue lit segments in its
  rear ribs, its front a red cone with a fan of glowing blue slats round
  a dark boss, a ring of bolts and red studs; capacitor towers round it
  with vent grilles and lit strips, a control box with lamps (longer, with
  more ribs, by mark; six towers at Mk3).
- **Weapons & modules**: what sits in the external slots, slot by slot.
  The slots are listed (each its place: starboard, port or keel, by
  row, and what is in it), and your ship turns in 3D with each slot
  marked on it: click a marker or a line of the list to pick a slot, the
  one picked in a yellow square. Under the ship, what is for sale (the
  drones, torpedo bays, point defence turrets and railguns, and the
  factions' makes). Fit in slot puts the item picked in the slot picked,
  what was there going in part exchange; Remove sells what is there back.
  Nothing else moves (a rack must be emptied of its torpedoes first).
- **Ordnance**: the torpedo racks and the point defence turrets, picked
  the same way (the list, or their markers on the ship). With a rack
  picked and a torpedo type: Buy one into that rack, Fill rack (its empty
  tubes, as far as your credits go), or Sell one back for half. With a
  turret picked: Refill turret (its magazine), or Refill all turrets.

The lists in columns (the market's goods, the ships, the shipyard's
items, the docked ships) sort by any column: a click on its title sorts
by it, a second click turns the order round (the title lit, a triangle
by it pointing up for A to Z or smallest first, down for the other way;
the docked ships keep yours first). Each starts sorted by its first
column, and the arrow keys go down the list as it is shown.

The lists go with the arrow keys too: up and down the list on each tab
(the ships, what is for sale), left and right through the slots (or the
racks and then the turrets), the row picked scrolling into view. So do
the game's other lists: the market (up and down the goods, right buys a
tonne and left sells one, 10 with shift), the mission board, and the
missions screen (Y; while it is up the arrows move in it, not the ship). A double
click on a slot, a rack or a turret (its line, or its marker) centres the
ship's view on it, close and facing it; a click on the view goes back to
the whole ship. Markers on the far side of the hull hide.

The yard buys a module back for half its price, and modules move across
to any ship you change to (moved up into its slots, if it has fewer).

| module | price, cr | what it does |
|---|---|---|
| Engines Mk1 / Mk2 / Mk3 | 4,000 / 14,000 / 32,000 | main engine and retro thrust x1 / x1.3 / x1.65 (one, two or three chambers on a thrust frame) |
| Thrusters Mk1 / Mk2 / Mk3 | 2,000 / 6,000 / 14,000 | attitude torque and side push x1 / x1.5 / x2.1, and a higher turn-rate limit (thruster quads and propellant spheres) |
| Targeting computer | 3,000 | the picture in the Target window (a terminal fed by the hull's tracking telescope) |
| Navigation computer Mk1 / Mk2 | 8,000 / 22,000 | P, from the HUD or the system map (a terminal on the inertial platform, a course plotted on its screen); the Mk2 also intercepts ships and containers |
| Jump drive Mk1 / Mk2 / Mk3 | 15,000 / 32,000 / 60,000 | J: hyperspace jumps of up to 8 / 12 / 16 ly, the drive warming up 20 / 12 / 7 s first (a Mk1: a violet field core in three coils, with capacitor banks; a Mk2: longer, five coils and a finned cooling jacket, its field cyan; a Mk3: twin amber cores in seven coils each, with radiators and a ring of capacitors) |
| Drone Mk1 / Mk2 / Mk3 | 6,000 / 12,000 / 21,000 | mining asteroids (from orbit round one, any model) and fetching containers (below): mines a load in 120 / 80 / 50 s, fetches containers within 5 / 10 / 20 km |
| Torpedo bay (4) Mk1 / Mk2 / Mk3 | 5,000 / 8,500 / 14,000 | a short rack of four torpedoes: releases in 0.6 / 0.35 / 0.15 s, its warheads x1 / x1.1 / x1.2 |
| Torpedo bay (6) Mk1 / Mk2 / Mk3 | 7,000 / 12,000 / 19,000 | a broad rack of six, three abreast: the same by mark |
| Torpedo bay (8) Mk1 / Mk2 / Mk3 | 9,000 / 15,000 / 24,000 | a long rack of eight, four at either end: the same by mark |
| Point defence Mk1 / Mk2 / Mk3 | 5,000 / 9,000 / 16,000 | a gatling turret: 10 / 15 / 22 rounds a second, each 0.0575 / 0.075 / 0.092 warhead points on a ship |
| Railgun Mk1 / Mk2 / Mk3 | 30,000 / 55,000 / 90,000 | a slug straight ahead: 95 / 115 / 135 warhead points, charging in 24 / 15 / 9 s |
| Scanner Mk1 / Mk2 / Mk3 | 7,000 / 15,000 / 30,000 | scans a ship (its cargo and where it is bound) within 5 / 10 / 20 km in 12 / 7 / 4 s (a dish on an arm out from the cabin's side, looking ahead, bigger with the mark) |
| Signal jammer Mk1 / Mk2 / Mk3 | 9,000 / 20,000 / 42,000 | a scan of the ship (customs', another's) fails 30 / 50 / 70% of the time (inside: a finned box with whip antennas) |

Each model looks a little different: stripes and bands in its mark's
colour (green Mk1, amber Mk2, red Mk3); turrets with four, six or eight
barrels; railguns bigger with each mark; racks open at Mk1, covered on
top at Mk2 and top and bottom at Mk3; drones with a dish on the hub
from Mk2 on and longer antennas.

The corporations sell their own makes, better than any mark and dearer,
each only at that faction's stations and only to a pilot standing +30
or better with it (they show in the list in its colour; the mining
corporations' stations have no shipyard, but sell drones, their own
among them). They are trimmed in the faction's colour:

| make | faction | price, cr | what it does |
|---|---|---|---|
| Tradewind engines | Meridian | 46,000 | thrust x1.5 at little over half the fuel (two long bells) |
| Sprint engines | Lantern | 58,000 | thrust x1.95 at a third more fuel (four bells) |
| Steadfast thrusters | Meridian | 22,000 | turning x2.2, side push x3.4, for docking (quads on long arms) |
| Kestrel thrusters | Lantern | 26,000 | turning x3.2, side push x2.2 (eight quads, paired and canted) |
| Excavator drone | Deepcore | 34,000 | mines a load in 30 s, fetches containers within 10 km (orange, a ring of cutting teeth) |
| Longreach drone | Halvorsen | 32,000 | mines a load in 60 s, fetches containers within 40 km (yellow, a survey mast with a dish) |
| Bulwark turret | Aegis | 30,000 | 26 rounds a second of heavier rounds (0.11), the best tracking, cools fast (ten barrels, armoured cheeks) |
| Warden bay | Aegis | 38,000 | releases in 0.1 s, warheads x1.3 (white plating, nose fairings) |
| Hammer bay | Vanguard | 42,000 | warheads x1.5, releases in 0.3 s (armoured skirts) |
| Lance railgun | Vanguard | 150,000 | 190 warhead points, charging in 12 s (bigger, ringed with field coils) |
| Quickstart drive | Meridian | 70,000 | warms up in 3 s, jumps up to 12 ly (a Mk2's build, its field blue) |
| Flashpoint drive | Lantern | 64,000 | warms up in 1.5 s, jumps up to 10 ly (its field teal) |

The traffic's miners fly their corporation's drones.

Every ship has engines and thrusters, so they can only be exchanged for
another mark (the old one goes in part exchange at half price). A new
game starts docked in a Sokol: Mk1 engines and thrusters, a navigation computer, a targeting
computer, a jump drive, a torpedo bay full of Wyvern Mk3s and two point
defence turrets (its three external slots). Buttons for what isn't
fitted are greyed out, and the keys say what is missing.
The figures in the shipyard's ship list are with Mk1s.

Engines and thrusters show on the ship: better engines have longer,
wider nozzle bells with cooling bands and a stripe of the mark's colour
(amber Mk2, red Mk3) at the throat; better thrusters have bigger blocks
with their nozzles in pairs and the mark's stripe, and Mk3 a propellant
sphere on each.

A jump takes the drive time to warm up: from the order (J) to the jump,
20 s for a Mk1 drive, 12 for a Mk2, 7 for a Mk3, and a few seconds for
the merchants' own drives. It can only start warming up when the ship
could jump: out of port, its drones aboard, clear of everything (a
ship can't warm up in safety and slip away); when it is warm, the jump
goes if the ship still can, and is called off if not. The Navigation
window's DRIVE line (one line) shows it ready and how long it takes to
warm, or warming up (a bar filling, the seconds left); J again calls it
off.

The mouse pointer is drawn in the UI's style: an arrow, its body the
panels' dark green, a bright green outline. It hides while the right
button steers the ship, and comes back as soon as the button is let go,
whatever happened meanwhile (the ship lost, the title screen).

The HUD's buttons dim when they can do nothing now: Station unless
docked, Undock unless docked, Next destination with no system in range,
Jump unless a jump could start (or the drive is warming, to call it
off), the navigation computer's orders without a navigation computer, docked, or with
nothing targeted (unless the order is on, to turn it off), Locked ship
with no lock.

The traffic's drives warm up too, and a jump is any ship's way out: a
ship leaving burns clear of everything, its drive warming up, and jumps
when warm; a freighter or miner you fire on runs for it the same way,
burning clear to jump out to the nearest system; one caught by raiders
by the star jumps on to its station's planet as soon as its drive is
warm (it is clear there). Some of the merchant houses' freighters fly their quick drives,
and get away from raiders more often (off-screen too: the quicker the
drive, the less likely a ship jumping in is caught).

The screens off the HUD (the station screen, the ship screen, the
Factions screen, the star map's details, the saved-game lists) keep
their boxes a fixed size whatever is in them: a list or text longer than
its box scrolls with the mouse wheel over it, a thin bar down the box's
right side showing how much of it is seen and where.

In the market and the shipyard a Buy, Sell, Exchange or Repair button is
dimmed, and takes no clicks, while it can't be done: too few credits,
none in stock, a full hold, nothing to sell, no external slot or tube
free, a module fitted already or one the ship can't do without, a bay
not yet emptied, a faction's make you don't stand well enough with
them for, a ship your cargo or modules won't fit.

The ship screen (I, or a click on the ship in the Systems window, or Your ship on the
station screen) shows your ship in 3D in the middle, as fitted and
loaded, drone and all (drag to turn it, scroll to zoom); its figures down
the left (length, masses empty, now and full, the hold and what is in
it, fuel and the jump range it gives, the main engine's and retros'
acceleration and the turn rates now, empty and full, the side push, and
what the yard would give for it); and down the right its external
slots, then every kind of module, what is fitted and what it does, or
what it would. Pick a slot (a click on its line or on its marker over
the ship, or Up / Down): its line is lit, the view turns to look at it,
its marker there big and yellow, and what sits in it is told under the
list; a double click closes in on it, as on the shipyard's Weapons &
modules tab (a click on the ship lets go).

The hold keeps what its goods cost you: each good's tonnes and what was
paid for them all told (what your drones mined or salvaged cost
nothing). The market's paid column shows what a tonne of each good aboard
cost you on average, and in brackets what a tonne sold here would make
or lose on it; selling says what it made: "Sold 1 t of Grain for 10 cr,
you paid 11: a loss of 1 cr." (or a profit, or all profit for what cost
nothing). Fuel pumped from the hold into the tank takes its share of
the cost with it.

The markets trade 23 goods, each made cheap where one kind of economy
makes it (about half its base price, plenty in stock) and wanted dear
where another needs it (half as much again or more, little in stock),
so each has its runs; a station buys back at 95% of what it asks.
Point at a good in the market for a line on it:

| good | base, cr/t | made at | wanted at |
|---|---|---|---|
| Grain | 20 | farms | mines, industry, high tech |
| Meat | 90 | farms | mines, industry |
| Luxury foods | 240 | farms | mines, high tech, industry |
| Spirits | 160 | farms | mines, high tech |
| Ice | 55 | mines | farms |
| Carbonaceous | 60 | mines | farms (soil) |
| Volatiles | 85 | mines | farms (fertiliser) |
| Nickel-iron | 95 | mines | industry |
| Silicates | 30 | mines | high tech, industry |
| Platinum | 700 | mines (scarce) | high tech, industry |
| Fuel | 40 | mines, industry | farms, high tech |
| Fertiliser | 50 | industry | farms |
| Machinery | 120 | industry | farms, mines |
| Tools | 80 | industry | mines, farms |
| Mining equipment | 260 | industry | mines |
| Plastics | 70 | industry | high tech, farms |
| Textiles | 60 | industry, farms | mines, high tech |
| Consumer goods | 130 | industry | mines, farms |
| Alloys | 70 | industry | high tech, farms, mines |
| Computers | 450 | industry | high tech, mines, farms |
| Medicine | 200 | high tech | mines, farms, industry |
| Semiconductors | 320 | high tech | industry, mines |
| Robots | 950 | high tech (scarce) | mines, industry, farms |

Stations keep stock: plenty of what their economy makes, little of what
it needs, more at bigger stations. Buying and selling moves it, as do
the freighters unloading and loading there, and over some hours it
drifts back to the usual level.

Other freighters ply the trade routes. Each system has its own fleet, six
ships for an outpost and up to forty-two for a big world (bigger worlds see
bigger ships), in the same ten designs. A ship docks at a free port
(one nobody holds and with no other ship close in front of it, within
400 m out and 80 m off its line: a ship backing out, waiting, or the
player's hanging about there keeps it reserved, and your navigation computer's
docking passes it over the same way), unloads, loads for its next run (a neighbouring system in jump range, with
the good that pays best there, its hold mostly full, so its containers
show), and leaves 40 to 100 minutes after docking: it backs out of the
port, burns clear of the planet and jumps.

**The jump point.** Every jump into a system ends at its jump point: on
the station's planet's own orbit round the star, 60 degrees ahead of the
planet (its leading Lagrange point), going round the star with it. You
come out of your jump somewhere within 20 to 140 km of it, and so does
every ship of the traffic, so any two ships there are within sensor range
of each other. A ship there coasts along with the point (no fuel spent),
so you can wait at it: for a bounty you know is coming, say.
In a populated system (one with stations) the point is marked by a
navigation beacon: a small spacecraft standing on it, a few metres
across (a gold-foiled hexagonal bus, two solar wings, a dish, whip
antennas, a mast on top), a red light flashing at the mast's tip every
1.5 s and glowing as a headlamp does, lighting the craft red. It is named
on screen at any distance ("Dragor navigation beacon  61 km"), and solid:
ships bump off it. The empty systems have none. It is in the gallery too.
A ship of
the traffic out of its jump takes a navigation fix first, coasting where
it came out for 15 to 30 minutes ("just jumped in: taking a navigation
fix" on the Target window), then turns and flies in to the station with
the same navigation computer and docking computer as yours: the planet's distance
from the star, a day or more. A ship coming out of its jump within your
sensors' reach is announced ("JUMP-IN: ... has come out of a jump, 61 km
off"; "JUMP-IN YOUR BOUNTY" if it is the pirate you are after) and time
drops to x1, every time, a ship seen here before and back again too. Raiders come through the jump point the same way: out of
their jump there, a fix taken, then to their wait, by the jump point or
in off the station (flying in to it as the traffic does). And whenever
the pirate you have a bounty on jumps into the system you are in, wherever
you are in it, a message says so ("BOUNTY: ... has jumped into the
system"). As the trip in is long, there are three times
the ships there were, each staying docked longer, and what each one
unloads or loads counts that much more in the station's stock, so stations
are about as busy and markets keep their pace.
The timetable that runs them in systems you are not in allows each the
time that really takes, measured by flying ships of every size in for
real. When every port is taken they
hold near the station until one frees up, and so must you: the docking
computer says so, and the navigation computer stops short and switches off. Ships
in other systems run on a timetable, so the traffic carries on while you
are away; jumping in brings them to life where the timetable has them.
Their names show next to them within 300 km (docked ones only up close).

Ships can be targeted: click one (or its label), or Tab through everything
in range. The Target window (top right, its text always the same height; the
scroll wheel over it scrolls it, when there is more; buttons below for
the previous and next target, facing it, matching its speed and the
navigation computer) shows any target: for a ship
its class, its mass (empty plus cargo), what it is doing (docked and
unloading, waiting for cargo, undocking, leaving, inbound, holding for a
free port, docking), where it is bound, its cargo, and its distance, speed
relative to you and closing speed; for the station its economy and free
docking ports; for a planet or star its size. T turns to face a targeted
ship and V matches its velocity; the navigation computer only flies to planets and
stations. When a targeted ship jumps out of the system, the target is
cleared.

The Target window's picture (with a targeting computer fitted;
without one, or with it wrecked, the screen reads NO SIGNAL; damaged,
static creeps over the picture, the more the worse it is, with now and
then a burst of it all, until at a quarter whole or less it is all
static), shows whatever is targeted: a planet,
moon, asteroid, the star, the station, a ship or the drone, drawn
by a camera of its own. Close by, the camera orbits the target, starting
on its sunlit side toward the ship (a ship from behind and to one side):
drag in the window to turn round it, scroll to zoom, so you can watch a
freighter dock or the drone land. Further off than some 100,000 km it is
a telescope from the ship, zoomed to fit the target (so a far moon shows
the phase you see it in). Everything is drawn relative to the ship, to
about one part in ten million, so a small rock an AU away can't be drawn
honestly; the window says it is too far to make out. A ship or a
man-made object more than a thousand times its own size off (12 km for
a 12 m satellite) is drawn by a stand-in, a copy of its model turned as
it is and lit as the star lights it, the camera orbiting that (out there
its own model's points would be placed only to a few metres, and it
would fall apart into a few triangles). Atmospheres aren't
drawn in it, and your own ship shows in it as in the outside view.

A jump takes a few seconds to wind up: space round the ship falls in on
itself as the drive bends it, like the view near a black hole. Stars swirl
in towards the middle of the view (space is wound round it, more the
closer in, as round a spinning black hole), stretched round a ring of
light, a black
horizon opens, and everything is drawn into that point until it whites
out; the ship jumps at the flash, and the view cuts to the new system.
Every jump ends at the system's jump point (see below), the ship facing
the star. The star comes rushing in from far off to the middle of the
screen, a point growing to its full size in a second and a half,
braking into place (it is drawn further off than it is, closing in;
nothing else moves). It is a
full-screen shader
(game/assets/shaders/jump_lens.wgsl): a point-mass gravitational lens at the
middle of the screen, with spiral streaks towards it; the picture is
mirrored at its edges as it is drawn in, so the screen stays full.

Systems have their own number of stations, none in a few. The main one
orbits the most habitable world (an ocean world always has one; a system
without one, two times in three), its size and its market by the
people below; only the biggest (orbital cities) have a shipyard, built
on: a construction dock on the side its docking ports face least (off
the end of the main truss, on its line), an open cage of a few slim
eight-sided white frames lying across that line, its top to the
station and its bottom open, tied by longerons along the top and the
bottom's edges; a short lattice truss like the station's own comes
straight down from the station onto a mount on the middle of its top,
braced out to the frames. A header with a red light strip tops its
mouth, point defence turrets either side of the mouth and floodlights
inside; in it, a ship under construction, nose to the mouth, one of
the ship classes (by the station's seed), built as the ship models are
(solid, as the rest is). A station without
one has no Shipyard tab. Many systems also have a small mining station
or two round a moon of ice or bare rock, or an ore-bearing rock of the
belt: a mining economy, a crew of a few thousand, and plenty of what its
rock is (one of the goods below), cheaper still than at other mining
stations.
Each station has its own docking ports, market and stock: dock at the
one targeted (or else the nearest, L), and its screen shows it. The
traffic comes to each system's main station; systems without a station
see no ships of their own, freighters don't run to them and warships'
rounds pass them by. The Target window says what a station is
(station or mining station, its economy, a shipyard), and the star map
lists each system's stations.

Prices depend on a station's economy (agricultural, industrial, mining,
high-tech). There are eleven goods: grain, machinery, medicine and
alloys; what the asteroids are mined for (below), which mining stations
sell cheaply: ice (farms pay well for water), nickel-iron (industry),
silicates (industry for glass and ceramics, high tech for
semiconductors), carbonaceous material (farms, for soil), volatiles
(ammonia for farms' fertiliser) and platinum (industry's catalysts,
high tech's electronics: dear, some 700 cr a tonne, and scarce in every
market); and fuel, cheapest where it is refined (mining and industrial
stations). Burning costs fuel too, a little: the engine and the thrusters use it
for all they push (and turn), a tonne for some 4,000 km/s of change of
speed for a 30 t ship (more for a heavier one), so manoeuvring round a station costs next to nothing and a
crossing of an AU at full thrust about a tonne; with the tank dry, the
engine and thrusters are dead (pump fuel in from the hold), and time drops
to x1 as the tank runs dry. Jumps cost fuel by
distance (0.45 t a light year for a 30 t ship, more for a heavier one),
as far as the jump drive reaches (8, 12 or 16 ly by its mark), and the
tank holds what the class's fuel tanks do (2.5 t each), and what any
extra fuel tanks hold: an external module each, strapped along the hull
over its port, of 2, 4 or 6 t (4,000, 7,000 and 11,000 cr). A tank
taken off takes what it held past what the rest hold. Docked, the market's Refuel tank button
(lit while the tank isn't full) fills the tank straight from the
station's fuel, as much as it has and your credits run to, at its price
("Refuel tank: 2.7 t, 125 cr"). Fuel bought (Buy) goes into the hold
and is carried like any cargo; with a fuel pump fitted (a system, 3,500
cr; the mining and trading starts have one) the ship screen (I) has a
Refuel from hold button whenever there is fuel in the hold, docked or not, pumping in
what the tank takes (with the tank full, it says so).

Drones take external slots, as many as a ship has free, each its own
mark:
a dark sphere with one dark red eye, caged in a steel wire twelve-sided
die (its edges doubled, a node at each corner), the eye looking down
and out through the middle of one of the die's faces. On top of the
sphere a hub, and from it four dark tapering lattice arms, each out
through one of the die's upper corners (clamped there) to a white
thruster block that fires every way: out, both sides, up and down;
under the die, on a mast off the sphere, a flat docking plate with
latches; an antenna up off the hub. The trim is the model's colour
(Deepcore's Excavator has a ring of cutting teeth round the mast,
Halvorsen's Longreach a long mast with a dish). It flies plate first,
its blocks' upward thrusters pushing it and their downward ones
slowing it, the side ones steering, the puffs showing. Each comes with
its cradle, fitted in its slot on the hull: a low eight-sided plinth
trimmed in the drone's colour with status lights round it (green with
the drone aboard, amber while it is out), a receiving collar its plate
drops into, four jointed arms with pistons whose jaws close over the
cage's lower corners, and an umbilical hose to a coupling on its leg.
Going out, the hose lets go and the jaws swing open; they close on it
when it is home. Going out it backs straight
out of its slot and turns round once clear, and it never flies through
the ship: out and back it keeps clear of the hull, going round it if
its way lies on the far side (coming in, the other way round).

The Drone control window draws each one, says what it is doing and
gives it orders, each a button, lit while it is in force and dimmed
when it can't be given now (clicking one then says why):

- **Mine**, while the ship is in orbit round an asteroid (anywhere out
  to where the navigation computer parks, slow; the targeted one, or else the
  nearest so): any model mines from there, as below,
  trip after trip, until the hold is full (allowing for what the drones
  out will bring) or the asteroid is mined out; then it stays aboard.
- **Collect**, with a cargo container (or a small ship's crate) targeted within the drone's
  reach (one tumbled from a
  wreck, or jettisoned: they can be targeted like anything else, and show what they
  hold): it flies out and round it, bowing out to the side, to its
  broad face away from the ship (it stops tumbling as the drone nears),
  turns its flat top on it, lined up along it, latches on, and pushes it
  home ahead of it, its engine burning behind, with what the container holds (up to 6 t; a crate, 1 t). If the hold
can't take all of a container, the drone brings in what fits and leaves
the rest in it, adrift by the ship. One container to
  an order, and one drone to a container: once out, a drone keeps to the
  container it set off for (targeting another doesn't change it; Collect
  again is refused until it is back or recalled), so several drones fetch
  several containers. Just before it comes aboard it looks at the hold:
  with no room left for the load, it lets the container go adrift beside
  the ship and comes in empty. Coming in, the container shrinks away the
  last few metres before the hull (stowed, not pushed through it).
- **Recall**: it comes straight back from wherever it is (and switches
  Auto off).

**Objects in space**: with one targeted, a row of three orders shows
under Auto, each sending a drone that is free (aboard, with no order or
between mining trips) and reaches it: **Repair** (only a damaged one:
its hull made good), **Hack** (it goes over to the faction a mission of
yours is for) and **Download** (its data copied, for a mission). The
drone flies out to its docking port, comes round to face it, settles
plate first into the cradle there as it does at home (as far off the
hull, turned to the cradle's arms), stays docked for a minute or so (repair 60 s, download 75, hack
90, game time) and comes home.

**Auto** (the switch over the drones' cards): the drones aboard go for
the containers in their reach on their own, the nearest first, each
drone to its own container, while the hold has room for the loads; the
rest, with the ship in orbit round an asteroid with ore left, mine it,
trip after trip, until they can't (the hold full, the rock mined out, the
ship gone from orbit).

Click a drone's picture while it is out and it is targeted. They set
off a few seconds apart; no more go to an asteroid than it has tonnes
left. Wreckage and containers fall as everything else does, so they
keep their orbit beside the ship.

Asteroids can be mined, and they come in the kinds the astronomers
sort them into, each with its own look and its own yield:

| kind | what it is | looks | yields |
|---|---|---|---|
| S-type (stony) | silicate rock, the commonest in an inner belt | grey-brown stone | silicates (some 30 cr/t) |
| C-type (carbonaceous) | primitive, carbon-rich, water-bearing clays; common everywhere | near black (it reflects some 5% of the light), pale clay streaks | carbonaceous material (60) |
| M-type (metallic) | the iron cores of shattered bodies; rare | grey metal, with a metal's sheen | nickel-iron (95); the richest, platinum-group metals (700) |
| icy | water ice and frozen gases, past the frost line | cracked ice | ice (55); the coldest, volatiles: ammonia and methane ices (85) |

Where they are matters: a belt between the rocky worlds and the giants
holds mostly S- and C-types, a few M-types and icy ones; the small
moons out round the giants and beyond are mostly icy, or C-types. The
denser kinds weigh more for their size (metal some 5.3 t a cubic metre,
stone 2.7, ice 1.8, the porous C-types 1.7). The Target window says
which kind a rock is and what it holds. Get into orbit round one (the navigation computer parks
there) and order drones to Mine: each flies down to a spot on the
surface below the ship, plate (and eye) down, and hovers over the
ground as drawn (the rock's facets, not the smooth shape they
approximate), its plate four metres up, locked to the rock and
riding round with it as the asteroid tumbles, turning slowly about its
own axis, a thick cloud of dust blasted up from the rock under it
(the rock's own: brown stone, black carbonaceous dust, grey metal,
bright ice) billowing out and up round
it, churning, with grit thrown out fast and low; the Target window shows it from the side, the
ground at the foot of the view. It never flies through the rock: it
keeps some 1.45 radii from its middle (the lumps reach about 1.3) as it
goes round to its spot, which the turning asteroid carries along, comes
straight down from there, and going back rises straight up and goes
round to the ship, wherever the ship has got to. It
mines for its model's time (two minutes for a Mk1, half a minute for the
Excavator) and flies back with two tonnes of what the
rock yields. Each asteroid holds a deposit by its size (some 14 t in a
2 km rock, several hundred in the biggest), which the target window
shows and each trip runs down, until it is mined out. It all runs in
game time, so time acceleration hurries it. A label marks each drone on
screen while it is out, and it can be targeted then like a ship (click
it or its label, or Tab): the target window says what it is doing, and
the Target window's picture follows it, framed in its own frame. The
ship can't jump or dock while drones are out (Recall them). Drones move
across to any ship you change to.

Stars come in five ordinary kinds, from red dwarfs to blue-white stars,
and their light takes their colour: a red dwarf's worlds and stations lie
in a dim red light, a blue-white star's in a bright cold one (the shadows
are tinted a little too). A star glows as on the title screen: a soft
halo in its colour fading out round it (many faint shells), close in a
few times its size, far off still some ten degrees across, so even from
the outer worlds it shines. About one system in ten is a pulsar: a neutron
star 12 km across, too small to see from afar but for a bright point, its
light faint and blue, in a tight hot blue-white glow, sweeping two
beams of light round the sky (glowing shafts, a hot core and a soft
sheath, blazing white close to the star and fading out along their length,
pulses of light running out along them)
as it spins (once a second or two). Its worlds are barren, their oceans
long since stripped away. Its gravity is crushing close in, so jumps
end, the navigation computer stops and jumps are allowed as if it were a small
sun. About one system in three is a binary, with a smaller second star:
the two go round each other in the middle of the system, about their
centre of mass (which stays still at the system's centre), each on its
real two-body orbit, a few hundredths to a few tenths of an AU apart;
the planets go round both, their orbits widened where the pair would
crowd them. Both pull on the ship and light it from where they are,
each in its colour, the light shared by how much of each reaches you;
the stars and their orbit show in the star map's details.

Combat is with homing torpedoes. Every ship has external slots, its
body's ports: three on a short body (the Skiff, the Sokol, the small
freighters), six on a long one (the big freighters and the warships).
Each drone takes one, and so does each torpedo bay. Bays come in three
sizes, four, six or eight tubes, each in Mk1 to Mk3 (eight: Mk1 9,000,
Mk2 15,000, Mk3 24,000 cr; six: 7,000, 12,000, 19,000; four: 5,000,
8,500, 14,000; a torpedo leaves 0.6, 0.35 or 0.15 s after the order to
fire, its warhead x1, x1.1 or x1.2 for the bay's mark, its tube flashing
amber while it is released; bought as many times as there are slots;
one sells back for half once its tubes are empty): an open launch rack
in a port on the cabin's side, a mounting beam along the hull, frames
across it like the rungs of a ladder, rails along its corners, and its
torpedoes hung each on a launch rail of its own, noses forward, two
layers out from the hull: a four's two side by side, a six's three
abreast (both short), an eight's two side by side at either end; each
shown while it is aboard. A ship with more drone and bays than a new one has slots can't
be part-exchanged for it. Torpedoes are bought in the Ordnance tab, into
the rack picked (and sold back for half). They are all Wyverns, in
three marks:

| torpedo | cr | engine | fuel | speed it gives | accuracy (first pass hits a steady ship) | warhead |
|---|---|---|---|---|---|---|
| Wyvern Mk1 | 600 | 5 g | 60 s | 3 km/s | 50% (about 35%) | 30 |
| Wyvern Mk2 | 1,800 | 10 g | 90 s | 9 km/s | 70% (about 55%) | 45 |
| Wyvern Mk3 | 4,500 | 18 g | 120 s | 22 km/s | 85% (about 90%) | 65 |

Firing is with the mouse. With a targeting computer too, target a ship
(Tab, ctrl for ships only, or a click) and lock on (K or the Lock
button: two seconds, within 300 km; the lock then holds on that ship,
whatever else you target, until it goes out of range; K on it again lets
go). The locked ship has a red square round it on the view, whatever is
targeted (flashing while the
lock is coming). The Weapon control window, shown with a bay, draws the
bays two to a line, each a row of its tubes, a wireframe picture of the
torpedo in each loaded one (a finless torpedo, longer and fatter by
mark, its band in its type's colour) and a dotted
outline in an empty one. A bay fires only when armed, and every bay
starts disarmed: click its name (B1 and its mark) to arm it, lit red,
or disarm it, its torpedoes dimmed; and the window's ARM ALL (DISARM ALL once all are) does every bay, and
every railgun and the point defence (on Auto, if it was off) with them. Click a torpedo in an armed
bay to fire it at the locked ship, and its tube shows empty. The
torpedoes are slim, long and dark, a rounded nose painted in its type's
colour (a Mk1's silver, a Mk2's amber, a Mk3's red) with the seeker's
window at its tip, a thin dark band, no fins (nothing to
bite on in space), a tapered tail and an engine bell. A torpedo is thrown out of its place in the rack sideways,
then lights its engine and flies itself, its plume (as the main
engine's: the glowing disc in its bell and the glow behind it) and its
attitude jets showing: each moment it works out when it would meet the target burning
flat out (the soonest such time) and pushes that way, so it hits at full
speed, aiming a little off the target's middle, more the less accurate
it is. One that misses comes round for another try, aiming afresh, and
another, until its fuel runs out; then it blows itself up (the Mk1 has
too little fuel to come back from a pass at full speed; a Mk2 hits some
three times in four in the end, a Mk3 all but always). When torpedoes
start flying anywhere in the system, time drops to x1, once, so the fight isn't missed; any rate may be picked again after.

Point defence turrets (an external slot each, like the bays) are
gatlings: a ball turret raised about 1 m off the hull on a squat mount
(a square base plate bolted to the hull, an eight-sided housing
tapering up from it, braced by ribs, an access panel in one face, the
bearing ring the ball turns in on top), the ball turning every way, its sensor's window in it and its
spinning barrels out of a shroud in its front (four on a Mk1, six on a
Mk2, eight on a Mk3, the cluster wider with more), turning to aim, firing rounds at 1.4 km/s on top of the ship's own speed, gone after
2.5 s (some 3.5 km), drawn as streaks of tracer. They come in three
marks:

| turret | cr | barrels | rounds a second | spread | tracking | overheats after (firing on) | then shuts down for |
|---|---|---|---|---|---|---|---|
| Point defence Mk1 | 5,000 | 4 | 10 | 0.008 rad | loose | some 3 s | 4 s |
| Point defence Mk2 | 9,000 | 6 | 15 | 0.005 rad | better | some 3.5 s | 3 s |
| Point defence Mk3 | 16,000 | 8 | 22 | 0.003 rad | best | some 4 s | 2 s |

A turret's fire control locks on before it fires: a moment for every new
target (1 / 0.8 / 0.6 s for a Mk1 / Mk2 / Mk3, 0.5 s for Aegis's
Bulwark), so torpedoes coming close behind one another get through while
it turns from one to the next. It keeps to what it tracks while it can,
and loses the track of anything crossing its sights faster than it
follows (0.25 / 0.4 / 0.6 rad/s, the Bulwark 0.75): a torpedo sprinting
in close, jinking, breaks it, and it has to lock on afresh.

The turrets can't fire through the ship's own hull. With point defence
on, when something in reach is hidden from them all, the ship rolls
about its long axis to bring the turret nearest it round ("rolling to
bring a turret round" in the Weapon control window), easing off as it
lines up; a roll of your own (Q / E, the yoke) comes first, and
whatever else is steering the nose (the navigation computer, facing, holding
station) keeps it. Something dead ahead or astern no roll can clear:
turn the ship.

Torpedoes cruise most of the way at three quarters of their thrust, the
fuel saved; within 6 km of their target (just short of the turrets'
reach) they sprint, at 1.6 / 2 / 2.4 times their thrust (Mk1 / Mk2 /
Mk3), jinking across the turrets' sights at 100 / 200 / 300 m/s, so they
are through the guns' reach the faster. Each bay releases its own
torpedoes, side by side with the others (a torpedo waits only behind
those ordered from its own bay), so several bays make a dense salvo;
the traffic fires a salvo too, a torpedo from each bay at once (up to
three), every 15 s.

A turret leads what it shoots at, but not perfectly: each round goes a
little off by its spread, and further off the faster the target crosses
its sights (a torpedo coming head on is easy, a ship crossing fast
hard), the more so the looser its tracking; and a torpedo weaves, the
better ones more, so a Mk3 torpedo is the hardest to bring down. Each
round heats the turret, and it cools all the time: hot (over some
220 C) it fires slower, down to half its rate; at about 380 C it
overheats and shuts down, cooling, for a few seconds by its mark (the
window counts them down), then fires again. Held on a target, every
turret fires in bursts: a Mk1 short ones with long pauses, a Mk3
longer ones with short pauses. Each turret carries 6,000 rounds in its
magazine (ten minutes of a Mk1 firing flat out: a few fights) and falls
silent when it is empty; the Ordnance tab refills it, 0.4 cr a round (a
turret new to a slot comes full). The traffic's never run out. The
Weapon control window (a full-width ARM ALL at its top: every railgun
on, every bay armed, point defence on Auto if it was off; DISARM ALL,
red, once they are) gives each turret a tile, the tiles sharing the
card's width: its picture from above, in a box like a torpedo's tube,
by its mark, flashing yellow while it fires and red while it pauses
(the tile's border amber then); beside it its magazine as a bar, green,
then amber under half, red under a fifth. With one or two turrets the
tiles are wide and give beside the picture its model and rate of fire,
what it is doing (FIRING and the rate it fires at as it heats, COOLING
and the seconds until it is back, or idle) and its heat, the share of
its rounds left and its health, and a heat bar (green, amber as it
slows, red counting down the shutdown); with more they are compact,
the rate and the rounds left under the picture. The window also
sets their mode,
with the mouse: Off; Defence, shooting only at torpedoes coming for the
ship (the nearest first, within 3 km); Offence, shooting only at the
locked ship, if it is that near; and Auto, both, torpedoes first. A new
game starts with them off. A round passing within 2.5 m of a torpedo
hits it, and brings it down as often as the turret tracks well (the
rest glance off its casing): a Mk1's rounds one time in four, a Mk2's
45%, a Mk3's 60%, Aegis's Bulwark's 65%; so a torpedo often gets through
a short burst from a poor turret;
one that hits a ship takes 0.0575 to 0.1265 warhead points off it, by the
turret's model. Gunfire breaking out drops time to x1 the same way.

Some of the traffic is armed: about two ships in five carry torpedo
bays (full: mostly Mk1s, some Mk2s, the odd Mk3), about half carry a
turret or two, as many as their external slots hold; their models show
them. Their turrets always shoot at torpedoes coming for them (and, once they
have been fired on, at you when you come within 3 km), and once a
torpedo is within some 4 km a ship with turrets stops dodging and
turns its nose on it, so they all bear (a docked ship can't). Locked on by
the player (it feels the lock coming on, and takes it as an attack: "...
has seen your lock coming on"), or fired on, a ship fights back for
ten minutes (and the warships of its own faction near take up the
hunt: a pirate's pack rallies to it; the police, the station's defence
force and the other factions' warships leave you to it). A pirate you have
a bounty on doesn't fall on you unprovoked (no ambush, no grudge): it
keeps its head down till you lock on it or fire. Provoked, a ship fights back: it dodges each torpedo coming for it, burning hard across
its path and jinking every few seconds (giving up docking to do it),
and if it has torpedoes it fires one at you every 12 s or so, two at a
time at most, while you are within 100 km. You see them come ("TORPEDO:
... fires a Wyvern Mk2 at you!"); they show in the Target window as
HOSTILE, and turrets in defence or auto go for them first.

Every ship of the traffic has its own loadout: its engines' mark (most
its class's, some better, some worse), its jump drive's (mostly Mk1s,
some Mk2s, the odd Mk3: a freighter plans its runs within its drive's
reach), and now and then a railgun. Its model shows its engines,
racks, turrets and railgun, and the Target window lists its arms.

Warships (about one in eight of the traffic, named CNS ...) carry no
cargo and patrol instead: each has a round of three to five systems
within its drive's reach (Mk2 or Mk3) and back. In each it jumps in,
flies in to the station, docks only if it hasn't the fuel for its next
jump with a margin (its class's tank; it refuels docked), else turns and burns
away, and jumps on to the next system of its round; and round again.
They are always armed: half their ports torpedo bays of Mk2s and Mk3s,
the rest Mk2 or Mk3 turrets, and two in three a railgun. Fire on any
ship (a torpedo, gunfire, a slug) and every warship flying within
100 km of it takes up the hunt for ten minutes ("WARNING: CNS ... is
coming for you!"); one docked undocks to join it. A hunter closes in on
you the way the Navigation computer Mk2 intercepts, burning and turning round to
brake, to some 2 km, then keeps its distance with its nose on you,
led for its railgun's slug, and fires everything: torpedoes every 12 s
or so, its turrets within 3 km, and its railgun (charging a little
slower than yours) whenever its nose is on you within 30 km ("RAILGUN:
... fires at you!"). Its activity in the Target window reads HUNTING
YOU. When the ten minutes are up it goes on its way.

Railguns (an external slot each, as many as there are slots) are heavy
turrets over their ports: on the hull an angular base plate with bolt
lugs at its corners, a round pedestal on it, and a yoke holding the gun
at big round trunnion caps; the gun an armoured housing of layered
blue-grey plates, chamfered, a stepped block on top with a sensor at its
front, a red mark on its side and a ringed power cell out of its back;
and out of its front a true rail barrel (it fires one slug): two rails
side by side, slotted down their outer faces, tied by a shroud over
their root and braces along them, flared at the muzzle. Firing, the
rails slam back into the housing and run out again (the warships' too).
Better marks are bigger and have more to them: one brace on a Mk1's
rails, two on a Mk2's, three on a Mk3's; a Mk2's and a Mk3's capacitor
fins on the housing, a Mk3's augmenter rails beside the barrel;
Vanguard's Lance with copper field coils round its rails. The mark shows
as bands painted on the
housing's sides (marks are paint everywhere: nothing glows but a firing
engine's exhaust; screens and status lamps only faintly).
It drives a slug out at 8 km/s on top of the ship's own
speed, straight where the nose points, for 8 s (some 64 km): no
guidance, no turret, so you aim it with the ship (the navigation computer's Face
target helps, but leads nothing). A hit takes 110 warhead points (a
Leviathan's hull more than half; a passing torpedo is simply gone), but
the capacitors then take a while to charge:

| railgun | cr | charges again in |
|---|---|---|
| Railgun Mk1 | 30,000 | 24 s |
| Railgun Mk2 | 55,000 | 15 s |
| Railgun Mk3 | 90,000 | 9 s |

Each gun charges and switches on of its own; Space fires every one that
is on and charged at once. The Weapon control window's railguns card
says under its name what the shot at the target would be: its range,
the slug's flight time and how far the nose is off the lead (ON THE
LEAD in cyan when it is on it), or that nothing is in reach. Under that
each gun has a tile, the tiles sharing the card's width, left to right
(front first): a gun's picture from above, filling from the bottom like
a loading bar as it charges, red through amber to green (its border dim
when off, amber while it charges, green and pulsing when it is ready).
With one or two guns the tiles are wide and give beside the picture its
model and warhead points, READY or the seconds until it is, its health,
and a charge bar; with more they are compact, the mark and charge under
the picture. Click a tile to switch that gun on or off, or the window's
ARM ALL for every weapon at once. With one
on, a crosshair shows in the middle of the view, a ring with
four ticks, red while the gun charges, turning through amber to green
when it is ready, RAIL and the charge under it. With a working
targeting computer and a ship targeted, it also shows where to aim: a
diamond on the point to put the nose on so that a slug fired now meets
the target there, worked out afresh every frame from the slug's speed
(8 km/s off the ship's own) and how the target moves against the ship,
from the gun's muzzle; with the slug's flight time beside it, amber;
when the nose is on it closely enough to hit, it and the crosshair both
turn bright cyan (ON, and ON TARGET under the crosshair: FIRE once the
gun is charged). Out of
the slug's reach, or running from it faster, there is none. Space (or the Fire
button) fires: a gun's blast at the muzzle (a white-hot flash, a tongue
of flame out ahead, jets out of the muzzle brake's sides, and a puff of
gas swelling and fading), held on the muzzle as the ship moves and
turns and gone in half a second (smaller seen from the cockpit, a few
metres off), the ship kicked back 0.4 m/s; and the slug, a projectile
on its own: a white-hot round with a short orange tracer behind it (a
fine streak of light, too, so it shows far off), flying out from the
muzzle; a hit flashes. A slug
fired drops time to x1 the same way.

The Systems window has a warning bar across the top of the ship's
profile, under a warning sign (a triangle with a "!"), blinking: UNDER FIRE when anyone shoots at you (a
warship's railgun, a torpedo launched at you, a ship's point defence
guns turned on you), HIT with the hull left once something strikes
home, how many torpedoes are coming for you, and LOCKED ON (amber) while
a hostile ship has you within its weapons' reach. The first shot after
a quiet spell drops time to x1.

### Systems and damage

Every module fitted is a system with its own durability, 0 to 100%:
inside the hull the targeting computer, the navigation computer and the jump
drive; out on the ship the main engines (at the stern), the thrusters
(their quads at the bow and the stern), each drone, each torpedo bay,
each point defence turret and the railgun. A hit lands somewhere: on a
part out on the ship, which takes most of it (the rest goes to the
hull), or on the hull, which takes it all, with a chance (the bigger
the hit, the likelier) of hurting a system inside. A direct hit by a
Wyvern Mk2 wrecks a rack or a turret; point defence rounds barely
scratch a hull but chew up whatever part they strike.

A damaged system may fail when used, the likelier the worse it is
(about one time in four at 50%), and at 0% it can't be used at all: a
drone doesn't launch, a torpedo hangs on its rail, a turret jams, the
railgun misfires, the jump drive won't wind up, the targeting computer
fails to lock; the navigation computer fails to engage or drops out while flying
(in any of its modes); the main engine and thrusters push less and cut
out for a few seconds now and then. The same holds for the traffic:
their racks, turrets and railguns fail, and damaged engines leave them
limping.

The Systems window (in place of the old Ship window) shows the ship's
profile, a wireframe drawn from its own 3D model (each part's outline
and sharp edges from the side), green turning through amber to red as
the hull is damaged, with a marker on each part out on the
hull, coloured by its durability from green through amber to red; the
hull, and every system with a bar and its percentage (in a list of
fixed height, scrolling when there are more than fit: the window keeps
its size); credits and cargo. The Target window lists a ship's damaged systems. The
station screen's Repairs tab, at every station, shows the ship's profile
(as in the Systems window, bigger, its systems marked by how whole they
are) beside a list of all that needs mending, the hull first and then
each damaged system, each with its price, and Repair all; a click, or the
arrow keys and Enter, mends one. What is inside the hull (the targeting
computer, navigation computer, jump drive), and the engines and thrusters, are
mended at any station, so a ship is never stranded; the hull, and what
sits in the external slots, only at a station with a shipyard: elsewhere they are listed with their price and
"shipyard", and Repair all mends what can be. A system costs the damaged
share of a new one's price; a new mark or a new ship comes whole.

Point defence can be aimed at the locked ship's hull (its middle), its
weapons (racks, turrets, the railgun still working, the nearest first)
or its engines (the main engines first, then the thrusters): the "aim
at" buttons in the Weapon control window.

Damage shows. The worse a hull (yours, the traffic's, an object's in
space), the more marks it carries, laid flat on its plating, hi-res, each
ship or object its own, always in the same places: scorches (soot blown
out from a blast), scratches (gouges of bright bare metal) and, as it gets
worse, torn breaches (black holes, the plating peeled back round them).
They come in order as the hull falls (up to twelve at nothing left) and go
again when it is mended. On ships they lie on the body's plating, clear of
the external slots; on objects, on their body's faces. Sparks spit from
the breaches now and then, the more often the worse the hull; below about
a third, smoke vents from them.

Your hull can be hit now: a torpedo takes its warhead, a point defence
round 0.06 to 0.13 by mark (the guns are for torpedoes; against ships they only
scratch, so a fight is won with torpedoes),
a railgun slug 110, over your hull's strength off it. A station with a
shipyard mends it (the station screen's Repairs tab), by the damage and the hull's size (a
Skiff's from nothing is some 2,000 cr). At nothing left the ship is
destroyed and the run is over: it blows up and breaks apart as any
ship does, its pieces tumbling off (whoever was after you breaks off
and goes about its business), while the camera (the HUD gone)
circles where it was, time at x1; over it, low on the screen, a small
see-through red window says what destroyed the ship and
where, and sums the run up: ships shot down, money made (credits
now against those you started with), light years jumped and the time
out. Continue (or Enter) goes back to the start screen, and the next
run begins from scratch: the start system, a new ship, the markets as
they were, and nobody after you.
Torpedoes coming for you while you are docked give up.

The Target window is the targeting computer: the target drawn (with a
targeting computer fitted) over a card as the Drone and Weapon
control's: its name (red when hostile or locked, the card's frame too)
and distance, what it is in a line under it, a ship's hull (a
torpedo's fuel) as a bar going green to red with its figure, then the
rest: and its arms (its torpedo bays and what is left in them,
by mark, and its turrets; HOSTILE while it is fighting back), and your torpedoes in flight, which can be targeted like
anything else (Tab, or a click), with their fuel as a bar, the ship they
are after and how fast they are closing on it.

Every ship has a hull: its integrity (100% new) and its strength, 13.8 x
the square root of its empty mass in tonnes (some 58 for the smallest,
290 for the biggest). A hit is a small, quick white round blast and takes the warhead
over the strength off the integrity: a Wyvern Mk1 takes 54% off a Skiff, 10%
off a Colossus. At nothing the ship is destroyed, in a bigger blast: it
breaks into its capsule, the two halves of its spine and its engines,
each drifting off and tumbling, and if it had cargo racks some of the
containers it carried tumble out too (ships with no racks never lose
any). Destroyed ships are gone from the traffic for good. The Target
window shows a ship's hull, the Ship window and the ship screen yours.

The star map (M) has three views. The galaxy view is 3D: systems lie up
to 4 ly above or below the galactic plane, each on a stalk down to a grid
on the plane numbered in light years, and a sphere shows how far the ship
can jump (the drive's range, or less if fuel is short); systems inside it
are named. Left drag turns the view; right drag, middle drag or shift
and a left drag moves it across the galaxy; the wheel zooms. The pointer
over a star brings up a box: how far it is (and whether in reach), the
factions with stations there, and every station, its kind and whose it
is (NO DOCKING where your standing shuts you out).

The maps show whose each station is: in the system view a station's
marker and name in its owner's colour, its tag after its name; in the
profile its tag; in its details (and the galaxy view's) who runs it.
One that would turn you away (your standing with its owner at -40 or
below) is marked NO DOCKING in red, its marker crossed out.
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
Navigation computer button to fly there. The system view pans with a left drag and
zooms with the scroll wheel. Its map time can run ahead of the game, to
see where the bodies will be: the buttons at the top (or , . / and
backspace) set the rate from an hour to a year a second, play or pause,
and go back to now; each body trails a tenth of its orbit behind it.

## Factions

Six corporations run the galaxy, two each mining, trading and policing
it, and a pirate syndicate preys on them all:

| faction | tag | does |
|---|---|---|
| Deepcore Extraction | DCX | mining: rigs and ore haulers in every belt worth working |
| Halvorsen Minerals | HMC | mining: ice and metal from far moons |
| Meridian Trade Combine | MTC | trading: most of the orbital cities and the freighters between them |
| Lantern Freight Lines | LFL | trading: haulers of everything to everywhere |
| Aegis Security Directorate | ASD | policing: patrols keeping the lanes open |
| Vanguard Compact | VGC | policing: a navy for hire, quick on the trigger |
| Black Comet Syndicate | BCS | piracy |

Each has its own logo (drawn in its colour). Every station belongs to
one (a mining station to a mining corporation, a world's station mostly
to a trading house, sometimes a navy, now and then a raiding faction's
haven) or to none; every ship of the traffic flies for one (warships on
patrol for a navy; freighters mostly for a trading house) or for
itself, and belongs to its home system's station. Each faction does its
own work: the miners mine, the navies patrol, the trading houses
trade, and a faction that raids (the Black Comet Syndicate; any faction
can be made one) keeps a few havens, each with three to five raiders
("Raider ..."): fast attack ships (patrol boats and gunboats) with the
best engines, torpedo bays full of good torpedoes, a turret and a drone
to fetch the cargo of what they bring down. A raider flies scavenger runs: it
leaves its haven, jumps to a system near with a station, and lies in
wait at its jump point, where jumps end, for an hour to three; a ship jumping
in there (a freighter or a miner, not a patrol, nor one of its own) may
be caught, plundered of what the raider's hold takes and its hull
holed (mended when it next docks), and the raider takes the loot home.
In your own system you see it happen. Jump into a system where raiders
lie in wait and you drop out among them, by the star: they see you
within 60 km and the pack weighs up your standing with its faction:
even odds it comes for you at 0, always at -20 or worse, never at +20 or
better ("RAIDERS: ... coming for you!", or "... lets you pass"; a pack
that lets you pass leaves you be for half an hour), and coming, it hunts
and fires as warships do. The same off a station. A freighter or miner jumping
in there may drop out by the star too ("DISTRESS: ... ambushed by
raiders by the star!"): the pack falls on it with torpedoes while it runs
for it, dodging; if it lasts four minutes it jumps on to its station's
planet. When a ship goes down near them (theirs, or one you shot down),
each raider sends out its drone, with a blinking light: out to the
nearest container, latched on, back with it in tow, into the raider's
hold, one after another until none is left within 20 km; then, laden,
the raiders head home.

The Messages window keeps to what is near: others' fights (hits, systems
damaged, ships destroyed, torpedoes shot down) are reported only within
100 km of you, distress calls only within ten million km;
anything to do with you (your hits and kills, torpedoes at you, ships
coming for you) always.

Shoot a raider down while it is after another ship, before that ship
goes down, and its owners pay you 15% of what it carries (at the local
station's prices: "MV ... is grateful: ... cr for driving off ...") and
think the better of you (+6 with its faction); your standing with the
raider's faction drops, as for any kill, and the police like you the
better for it. About two raiders in five are wanted: the Target window
shows the BOUNTY on them (2,000 to 15,000 cr), paid when you bring one
down.

Raiders run a second kind of raid at the big stations (three docking
ports or more): arriving, a raider may instead go to the station and
wait off it (60 to 90 km, in sensor range of it, to watch its traffic), moving with it. A ship leaving
the station (a freighter or a miner, or you), once it is 150 km out and
within 3,000 km of them, has the pack on it ("DISTRESS: ... attacked by
raiders off ..."); its drive can't start warming up until it is clear
of the planet, so it has to live through the run.
Off-screen these raiders catch ships leaving, as those by the star catch
ships jumping in. After a run, good or bad, a raider goes home, refuels,
and sets off again, for a system and a kind of raid picked anew. The Target window says whose
a ship or a station is, and their logos are sprayed on them as graffiti (shaky strokes in
the faction's colour, a black outline, overspray, drips and spatter): a
ship's on the bare plating of its body down one flank, in the gap no
external slot ever fills; a station's small, on
the bare hull of one of its modules, facing out. The station screen's Station page
has an Owner panel beside the station's facts: the faction's logo, name
and kind, a line about it, and your standing with it (and a warning if
it is low enough for them to refuse you docking); an independent
station says so.

Miners (named MX ...) work the asteroids of their home system: a few
small haulers per system with a station and rocks, flying for Deepcore
Extraction, Halvorsen Minerals or for themselves. A miner undocks,
flies out to one of the rocks nearest its station, settles to hover some
way over a spot on its surface (turning with the rock), and sends its two
or three drones down to work it, as yours do: round and down to the
ground, a spell hovering there throwing up dust, back up, and again,
each with a blinking marker light so they can be followed from afar.
Its hold fills as its drones bring the ore aboard (its racks filling
with containers); after twenty to forty minutes it comes home with a
hold full of what the rock is made of, unloaded into the station's market. Off-screen, the
round trip takes about an hour and a half.

Asteroids turn steadily with the game's clock, and a crash into one is
judged against its real, lumpy surface (not a sphere round it). You stand with each from -100 (hated) to 100
(trusted), starting neutral (a little in favour with Meridian and
Aegis; neutral with the pirates too). The Factions screen (U, or the taskbar)
lists them all, with a line about each, its logo and your standing as
a bar.

Your standing moves with what you do. Selling at a faction's station
raises it a little (a point for every 2,000 cr sold); firing on one of
its ships lowers it (5), and destroying one drops it hard (25), the
police frowning on it too (10 each), unless it was a pirate (the police
thank you for that, 6 each). Every half minute or so each armed ship of
the traffic within 40 km may take against you, the likelier the lower
your standing with its faction: a warship below -20 (surely at -100), a
freighter only when hated (below -60); one that does comes for you as
if fired on ("... is coming for you!"). At -40 or below, a faction's
stations turn you away: no docking, by hand, with L or the navigation computer.

## Scanning, smuggling and the stations' defence

**Scanning.** What another ship carries and where it is bound aren't
known until it is scanned: the Target window gives its class, arms and
what it is doing, and "cargo and destination unknown" until then. With
a scanner fitted, target it and Scan (the Target window, or /): the
scan takes 12, 7 or 4 s by the scanner's mark (a bar beside the Scan
button fills as it goes, saying how far along; then "scanned"), the ship kept within its reach (5, 10 or
20 km) meanwhile; done, its cargo shows, and where it is bound, until
it next docks (or loads or unloads: what it carries is news again).
Some ships carry signal jammers (warships the more often, and better
ones): a scan of one may fail ("its signals are jammed": try again).

**Contraband.** Four goods are outlawed by some factions: narcotics
(by every faction but the pirates, and at independent stations too),
small arms (Deepcore,
Meridian, Aegis), combat stims (Lantern, Aegis) and unlicensed AI
cores (Halvorsen, Meridian, Aegis, Vanguard); Aegis outlaws them all,
the pirates none. A station sells only what is legal where it is (its
market lists the rest in red, ILLEGAL in place of a price, none in stock), but buys anything: what
is outlawed there for two and a half times its price. Some of the
traffic smuggles too (the raiding factions' ships, and one independent
in twelve), from where a good is legal to where it is dear: a scan
finds them out.

**Defence forces.** A station of any size but the smallest, held by a
faction, keeps a defence force: two to five of its faction's gunships
(the lighter classes at the smaller stations) on guard a few km off it
for good, "on guard by the station". Coming within 10 km of the
system's station, your ship may be scanned by its customs ("...
customs are scanning your ship..."): the chance is some 35% at a
standing of 0 with the station's faction, less the better liked (8% at
the least), more the worse (60% at the most), once an approach (again
once you have been 25 km off, or docked). The scan takes a few seconds;
a jammer may foil it. Contraband found (outlawed by the station's
faction), its faction thinks the worse of you (as for firing on one of
its ships) and the defence force comes for you, warships hunting as a
patrol does; and the station shuts its ports to you while they are
after you. Firing on anything within 15 km of the station (a pirate
aside, unless it is the station's own) brings them the same way (far enough in that a ship leaving can still be caught
well before it jumps). Once the hunt is over they fly back to their
places by the station.

## The navigation computer and what is in the way

Flying to a body, the navigation computer looks ahead along the trip: where the
ship will be (speeding up, then braking; the speed it has across the way
cancelled meanwhile) and where each planet, moon, asteroid, star and
station will be then, as they move on their orbits. A body that will be
in the way it goes round: by a point past its edge, on the tangent from
the ship on the target's side, keeping the trip's speed, then on to the
target ("going round Dragor II" in the Navigation computer window). Close in by a
planet (leaving a station on its far side, say), the point slides round
as the ship goes, so it curves round the planet.

If the ship's course runs into a body all the same, the navigation computer gives
up while there is still room to steer round it by hand (by how fast it
is closing, and how far sideways the main engine can push it in time,
with a quarter of a minute to see it coming): "COURSE BLOCKED: Dragor
II dead ahead, 5,900 km. Cannot plot a way round. Navigation computer
disengaging, you have the helm", and time drops to x1. The target's square
turns grey while a body lies across the straight line to it.

On the system map (F3), while the navigation computer flies, the way it means to
go is drawn: from the ship, round anything in the way (its point marked
in amber), to where the target will be by the time it gets there.

## Jettisoning cargo

The cargo screen (G, or Cargo on the ship screen) lists what the hold
carries, a line a good: Jettison 1 t (-) or Jettison all of it
(Backspace) on the line picked (Up / Down), and Jettison all cargo at the
foot (shift+Backspace). The Systems window has a Jettison all cargo
button too. Jettison all asks to be sure: a second click (or press)
within four seconds lets it all go. Not while docked (sell it there).

- **A freighter** (container racks) lets its containers go off the
  racks, the last loaded first, drifting clear of the rod at a few m/s;
  the racks redrawn without them. A container holds up to 6 t of one
  good: a good's tonnes go in as few containers as take them, shared out
  (14 t: 5, 5 and 4), and what stays aboard fills as few as it needs.
- **A small ship** (no racks) puts its cargo out of the hull in 1 t
  crates, small banded boxes, tumbling.
- Both drift, to be targeted (the Cargo filter) and fetched by a drone
  (Collect), whole: a container's tonnes, or the crate's. A small ship
  destroyed spills some of its hold (30-60%, at most 16 crates); a
  freighter destroyed, some of its containers, with what they held.
- Whatever is adrift goes when you leave the system.
- Contraband let go before a customs scan is not aboard when it ends.

**The traffic does it too.** Every ship has a threat score, its
firepower: its turrets by mark, its torpedo bays (2 each) and torpedoes
(0.3 each), its railgun (3 by mark). A ship of the traffic carrying cargo,
attacked unprovoked (raiders falling on it, or the player, a lock on it
counting), weighs up its attacker's score against its own: the chance it
lets **all** its cargo go is 0.5 + (attacker - own) / (attacker + own +
1), at most 95%. It weighs it up when the attack starts, and again as its
hull falls under half and under a quarter. One running from raiders that
have caught up with it lets it go half the time, to run the lighter. The
message log says so within sensor range ("JETTISON: ... dumps its cargo").

**Letting it all go ends a raid.** The raiders after a ship that has let
all its cargo go break off and go for the cargo (their drones fetching
it), and so do raiders that came for you unprovoked when you let all
yours go (not those you provoked, by a lock or a shot; nor warships or
stations' defence). Firing on a ship that has let its cargo go costs
standing with its owners.

## Objects in space

Most systems have a few man-made objects in orbit round their moons and
asteroids, low over them (a moon's some hundreds of km up, an
asteroid's a few km), each built and held by a faction (mostly those
with stations there; never the pirates). They are charted, as the bodies
are: each is named on screen and can be targeted (a click, or Tab) from
anywhere in the system, not only within sensor range:

- **surveillance satellites**: one or two cameras looking down at what
  it orbits (baffle tubes, bezels, dark glass), now and then a radar
  panel under it, a dish on a boom to talk home, one solar wing or a
  pair;
- **long-distance communication arrays**: a big dish on a mast turned
  out to the other systems, a long braced truss across with a dish at
  either end and broad wings hanging off it, smaller dishes round the
  body;
- **spy telescopes**: a long tube looking down, ringed with baffles,
  the glass at its mouth, its sunshade cut aslant, star trackers on it,
  a dish and a pair of wings on its body.

Each is built of parts, its own way (by its id): a body (a box, a
six- or eight-sided prism, or a drum, in gold foil, white or grey, with
its seams), and on it a ribbed radiator at the back, star trackers on
its top corners, thruster blocks at its lower corners (a nozzle each
way out), whip antennas, and the drone cradle on a docking plate at
the front (a relay's underneath, clear of the dish on its front); then
what its kind carries. Wings are framed panels of cells
on a yoke, hinged one to the next, two to four of them.

Each blinks a red light, carries a drone docking port (a drone cradle
on its hull, the same as a ship's), and can be
targeted (Tab, the Objects filter, or a click on it or its label,
lilac, its name and its faction's tag): the Target window gives its
kind, its owner, its hull and what it orbits. They can be locked on (K)
and fired on like ships: torpedoes, the railgun, point defence on
Offence. A surveillance satellite takes about one torpedo, a telescope
two, a communication array three (by their warhead points: 40, 75, 110).
Firing on one costs standing with the faction holding it; destroying
it costs more (as a ship of theirs would); it breaks up in a blast and
is gone for good. Every system's objects are
the same each game; what becomes of them (their hulls, who holds them,
which are gone) is saved.

## Missions

The factions give out work at their stations: the station screen's
Missions tab is the board, drawn up afresh every week (game time); a
mission taken on leaves it (and once done, failed or abandoned doesn't
come back that week). Every
ship of the traffic has a registration after its name (its faction's tag
and a number, like LFL-4821, IND for an independent), so the one meant is
plain.

- **Bounty hunts**, at the police's stations (Aegis, Vanguard): hunt down
  a pirate, a real raider of the traffic, wherever it flies, and destroy
  it.
- **Cargo runs**, at the trading houses' (Meridian, Lantern): take a load
  to a station one to five jumps off before the time is up. It is loaded
  on accepting (the hold must have the room), against a deposit of its
  value, paid back on delivery; it isn't yours to sell. Docked at the
  destination station with it aboard, it is delivered.
- **Raids**, at the pirates' havens: bring down a freighter of the
  traffic, a real one, wherever it flies (if the pirates will have you
  dock).
- **Mining contracts**, at the mining corporations' stations: mine so
  many tonnes of ore off a named asteroid of that system with your drones
  (what they bring back off it counts) and bring it back to the station
  that gave the work. Well paid: 3,000 cr and, a tonne, three times what
  the ore sells for there and 150 more. Not without a drone, nor without
  the room in the hold. The time it gives is the flight's: out to the
  rock and back as the navigation computer flies it, laden, as many round trips as
  your hold needs, two hours a tonne for the mining and two a trip for
  docking, half as much again, and two days to set out (timed for the
  ship you have when you take it on, if it is slower than the one the
  board was drawn up for).

Every faction but the pirates also gives out work with the objects in
space within three jumps, one to three offers a week:

- **Repair** (REPAIR): one of its own objects, damaged as you take the
  work on (its hull down to 65%); send a drone to repair it (Drone
  control, Repair) and you are paid the moment it is done.
- **Hack** (HACK): another faction's object, to go over to the giver;
  a drone docks and hacks it (Drone control, Hack, with the object
  targeted). Paid at once; the old owners think the less of you (-6).
- **Data theft** (DATA THEFT): a drone downloads another faction's
  object's data (Drone control, Download); bring it back to the station
  that gave the work to be paid (the old owners -4).
- **Sabotage** (SABOTAGE): destroy another faction's object, by any
  weapon; paid at once.

The last three may be guarded by a defence force of up to five warships
of the object's owners (posted round it as you take the work on: they
got wind of it), each armed its own way, holding a few km off it and
moving with it until the work's time is up; come within 12 km and they
come for you (a defence force only flies in a system with a station);
the more guards, the more they pay (some 3,000 cr a warship), and the
further, the more too: a repair 2,000 cr and 700 a jump, a hack 6,500 and
900 a jump, data theft 4,500 and 1,300 a jump (the trip back as well),
sabotage 4,000, 800 a jump and the object's strength. The object gone
before it is done voids the work; destroying it yourself (other than for
sabotage) fails it. Repairs, hacks and downloads take a drone. Their
places are marked on the maps by the body the object orbits.

Each offer says who gives it, (coloured by how hard it is: green easy,
amber harder, red hard) what it is, where (a target's system as
last seen, its ship, its arms), what it pays and the time allowed. The
harder (more cargo, further, a better armed target), the more it pays,
in credits and in standing with the faction (+2 to +8). The time allowed
grows with how far the job is from where it is offered (where you are):
two days to set out, thirty hours a jump, and a day's stop every
second jump to refuel and see to repairs on the way, all half as much
again for what goes wrong (a job a jump away some six and a half days,
five jumps seventeen); a cargo run a day more and twice that, to buy the cargo and
make room for it; a hunt or a raid two days more, the target moving;
the objects in space a day more (a data theft twice the trip, there
and back); a mining contract three days and three hours a tonne. Done, it
pays; the time up, it fails, and the standing it would have given is
lost; abandoned, it costs a little standing (1 or 2); a target lost to
someone else voids it, no harm done. Up to eight at once.

The missions are on a screen of their own (Y, or Missions on the
ship screen), a card each: the kind and an ON badge, what it asks, who
gives it, the particulars (where, the cargo, the target and its arms),
on the right what it pays and the time left (amber in the last quarter)
and an Abandon button. Below the missions on come the last twelve ended,
greyed out, the latest first: badged COMPLETED, FAILED, ABANDONED or
VOID, with when and how it ended. Hide ended (Show ended) takes them off
the list and puts them back; they show to begin with. The maps mark where each is to be done (a magenta
diamond, M1 and what it is): on the galaxy map the destination's system,
or the target's as it flies; on the system map the destination station,
or the target ship itself.

## Sound and music

The music in flight is made by the game's own synthesiser (`synth.rs`) as
it starts, in the background (it plays once it is ready, a few seconds
in). Ten royalty-free recordings are baked into the game
(`game/assets/audio`): the fight's techno track, the engine's roar, the
point defence's fire, the thrusters, the warning's alarm, a torpedo
launch, the railgun, a hit, the jump and a gong.

- **Music.** *Drift*, in flight, docked and on the title screen: a cloud
  of voices, each moving a semitone at a time within a cluster that
  rises out of the dark and sinks back, over a deep organ pedal, with a
  slow brass call (fifth, then octave) and a chord swelling up like a
  sunrise in its middle.
- **Fight music.** The techno track (eight minutes, looping), the louder
  the harder the fight: quieter while a hostile ship has you locked,
  louder once shots are fired at you, your own torpedoes are out or your
  turrets fire, full with torpedoes coming at you or the hull hit.
  *Drift* fades out under it, and comes back a little while after the
  fight eases. Each picks up where it left off.
- **Effects.** Only your own ship's: nothing carries sound in space, so
  you hear only what rings through your hull into the cabin's air. From
  the recordings, their steady parts looped: the engine's roar whenever it fires,
  yours or the navigation computer's (louder and a little higher with the throttle), the thrusters' hiss (puffing as
  hard as they push or turn the ship), your point defence's fire, the
  alarm while the warning bar shows (locked on, torpedoes coming, under
  fire, hit); and,
  each from its own recording, once: each of your torpedoes leaving the
  ship, each railgun shot, an impact for damage taken (one of seven hits,
  a different one each time: a torpedo, a slug, gunfire, a
  collision), the jump winding up as space falls in (its roar peaking
  and dying away as the screen whites out; called off, it stops), and a
  gong as it arrives (the flash, the new star rushing in).
- **Volumes.** Music and effects, 0 to 10 each, in the game menu (Esc):
  Up / Down picks one, Left / Right turns it down or up, or click its bar
  or its - and +. Kept in `~/.driftline/sound.txt`.

## Saved games and versions

The game menu (the taskbar's Main menu) saves the game, docked at a
station (so nothing is in flight), and loads one: each shows the five
slots, what is in each (the ship, the system, the credits, the day, and
how long ago it was saved; empty; or why it can't be loaded), and a
click saves into one (over what was there) or loads it. The title
screen has Continue (C: the game saved last) and Load game (L: the
slots, 1 to 5 loads one, B or Esc backs out), 1 to 5 to start, G the gallery, and Quit
(Q).
Each slot is a file, `~/.driftline/save1.bin` to `save5.bin` (an older
single `save.bin` becomes slot 1): binary, a header (the magic
`DRIFTSAV` and the version of the game that wrote it, three
little-endian u16s), then the game: the ship (class, fit, each system's
durability, cargo, fuel, credits, torpedoes, the run's figures) and
where it is docked, the game time, the traffic (every ship's timetable,
cargo, hull, arms and grudges), the markets' stocks and the asteroids
mined.

The game's version (in `Cargo.toml`, shown on the title screen and the
game menu) is x.y.z:

- z goes up for a small change that keeps saved games working;
- y goes up for a change that breaks them;
- x goes up for a major feature (breaking them too).

A saved game loads only if its x and y are this game's; otherwise the
title screen says which version wrote it.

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
- `hud.rs`: what the HUD windows show, and the markers and labels in the
  view.
- `gallery.rs`: the gallery of every model, each drawn by a camera of its
  own into a picture, a page at a time.
- `scan.rs`: scanning ships (the scanner, jammers), the stations' customs
  scans and their defence forces called out.
- `collide.rs`: collisions between ships, stations and the objects in
  space: the bounce, momentum shared by mass, and the hulls' damage by
  their change of speed.
- `objects.rs`: the objects in space (satellites, communication arrays,
  telescopes): generated per system, tracked, drawn, labelled.
- `hud_window.rs`: the windows, the taskbar, and the buttons that press
  the game's keys.
- `target_view.rs`: the Target window's picture: its camera: an orbit round the
  target close by, a telescope from the ship further off.
- `modules.rs`: the modules a ship is fitted with, their prices, and
  what engines and thrusters do to how it flies.
- `module_model.rs`: the modules' 3D models, for the shipyard's tabs.
- `missions.rs`: the mission boards (bounty hunts, cargo runs, raids),
  the missions on, their screen and their marks on the maps.
- `yard.rs`: the shipyard's Systems, Weapons & modules and Ordnance tabs:
  slots and racks picked on the ship, fitting slot by slot, torpedoes
  rack by rack, turrets' rounds.
- `ship_screen.rs`: the ship screen.
- `weapons.rs`: torpedoes (their types, guidance and flight), the lock and
  launch, hits, blasts and wreckage.
- `pds.rs`: point defence turrets and their rounds, and the traffic
  fighting back.
- `drone.rs`: the drones: their pod model, their slots on the capsule,
  what they set off to do, their flights to and from asteroids and
  containers, and what they bring back.
- `wire.rs`: the wireframe pictures in the HUD's windows (turrets, drones).
- `station_ui.rs`: the station screen; its 3D views are cameras
  rendering their own models (on their own render layers) into images.
- `market.rs`: goods, prices and each station's stock.
- `factions.rs`: the factions, their logos, who owns what, the player's standing, the Factions screen.
- `savegame.rs`: the saved games: the slots, the header and version, what is in a save, saving and loading, the slot lists.
- `gamemenu.rs`: the game menu (Resume, Exit to title screen, Quit game).
- `alarm.rs`: the warning bar on the Systems window's profile.
- `systems.rs`: each system's durability, where hits land, malfunctions, repair costs.
- `status.rs`: the Systems window (the profile drawn from the model) and the repairs list.
- `textures.rs`: planet, moon and asteroid surfaces (colour, relief as a
  normal map, lava glow), rings and the starfield, generated in code.
- `game/assets/shaders/surface_detail.wesl`: fine detail on worlds beyond what
  their textures hold, so they stay sharp up close.
- `devscript.rs`: for testing without a keyboard, e.g.
  `DRIFTLINE_SCRIPT="60:tap L,90:hold W,200:rel W,201:shot out.png,202:quit" cargo run`
  (`npcgo` sends the docked NPC ships off, `npcin` brings the arriving
  ones to the station).
- `gallery.rs`: a quick look at a model, `DRIFTLINE_PREVIEW="jump drive mk2"
  cargo run`: the gallery opens on the page of the first model whose
  name holds those words.
