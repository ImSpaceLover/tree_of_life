# Tree of Life

A gravity-free survival world in hyperbolic 3-space (H³). Giant floating trees, with trunks half a kilometer wide, grow through a sparse sky. Every branch pulls you toward its own axis, so you can walk all the way around a limb; far from the branches gravity fades and you drift along a geodesic until you hit something, or until you use the jetpack or the grappling hook. The terrain is voxel-based, so you can dig into it and build it up.

A new world is a **living tree**: you wake up on a limb as a small wizard with a wand that shines and cuts, and everything else comes from what grows and lives there. [The plan of the slice](docs/SLICE-PLAN.md) says what is in it, and [the plan after it](docs/ESSENCE-PLAN.md) what comes next. Worlds you already have stay as they are, without it: they are a sandbox where you dig, fly and grapple.

The game runs in **Godot 4.6+** (tested with 4.7.2), with the hyperbolic engine written in **Rust** as a GDExtension.

## Download a Windows build

Every push builds a Windows version with GitHub Actions (`.github/workflows/windows-build.yml`). Every push to `main` also publishes it to the **Latest Windows build** pre-release:

**[Download TreeOfLife-windows.zip](https://github.com/ImSpaceLover/tree_of_life/releases/download/latest-windows/TreeOfLife-windows.zip)** (no GitHub account needed)

Unzip it and keep `TreeOfLife.exe` and `tree_of_life_gd.dll` in the same folder. Windows may warn that the app is unrecognized because it isn't signed; choose "More info", then "Run anyway".

Pushing a tag that starts with `v` (for example `v0.1`) also publishes a versioned release. Each Actions run also keeps the build as an artifact, which only signed-in GitHub users can download.

## Build and run

You need [Rust](https://rustup.rs) (stable) and [Godot 4.6 or newer](https://godotengine.org/download).

```bash
cargo build
```

Then open `godot/project.godot` in Godot and press **Play**. The editor loads the debug library from `target/debug` (the maths is compiled optimized even there). For a release export, build with `cargo build --release` first.

Run the workspace tests (no Godot needed):

```bash
cargo test --release --workspace
```

Run the headless probes (frame times, loading and dig latencies); `--workers 3` is the
profile of a slower machine:

```bash
cargo run --release -p h3-cli -- probe all --workers 3
```

Run the scripted smoke test in Godot (Linux; it downloads the pinned Godot if needed). It lands, digs, grapples, saves, reloads, dies and respawns. `smoke.sh` draws nothing and takes about a minute; `screenshots.sh` also saves pictures.

```bash
tools/smoke.sh
```

```bash
tools/screenshots.sh screenshots
```

## Controls

These are the defaults. **Controls** in the settings panel (Tab) binds the keys and mouse buttons anew (not Esc or the wheel; settings, console, save and load need a key); your choice is kept in `user://controls.cfg`.

**In the living tree:**

| Input | Action |
|---|---|
| W A S D, Shift, Space | Walk, sprint, a short jump. Space also lets go of a current. |
| Left / right mouse | Cast what the held wand has on that button, again and again while you hold it. With wood in your hand, the left button strikes. Either button uses one piece of food or one sip of sap per press. |
| E | Use a nearby station or pick up a fallen twig, stuck seed or glowing mushroom |
| I | Pouch: what you carry, what it does for you, building a station and making a twig wand from 3 wood |
| 1–4 | Select a hotbar place. Press it again to free your hand. In the pouch, move the selected stack to that place. |
| Left drag | Move a stack between pockets or hotbar places. Drag an empty pocket or the rim to slide the web. |
| Right drag | Slide the web from any pocket. |
| Shift + drag | Take half a stack, rounded up. |
| Mouse wheel | Adjust the carried amount by one piece per step. At the loom, turn the knot under the cursor or the one you carry. |
| Release over the world | Throw the carried amount when the hint says **Drop**. |
| Esc while carrying | Put the stack back and keep the pouch open. |

The keys for settings, saving, pausing and the console below work there too.

**In the sandbox:**

| Input | Action |
|---|---|
| Click | Capture the mouse (Esc releases it) |
| Mouse | Look |
| W A S D | Walk on a surface, or jetpack thrust in the air |
| Space / Shift | Jump, or thrust up / down. Shift also sprints. |
| X | Jetpack brake |
| E | Fire or release the grapple. It reels you in and lets go near the surface. |
| Q (hold) | Reel faster |
| Left / right mouse (hold) | Dig / build up where you aim, a smooth scoop at a time (walking or flying) |
| 1 / 2 / 3 / 4 | Take one of the digging spells you know in your hand |
| Mouse wheel | The next larger or smaller digging spell when walking, flight speed when flying |
| Ctrl + mouse wheel | Digging spell (any mode) |
| F | Toggle free flight |
| V | Spectator camera: fly around freely; press again to land back on your body |
| P | Pause: freeze the world; the camera keeps working |
| Middle mouse / B (hold) | Cast bolts where you look |
| T | Headlamp off/on (it is on when you start) |
| L | Place a lamp on the surface you're aiming at, or remove the one there |
| G | Take the lamp you're aiming at along, or put it down |
| K | Move the paler side of the night sky to where you look; look at it and press again to put it back |
| H / R | Set home here, a tall green light you come back to when you die / go back to spawn (dead: home at once) |
| Tab | World, comfort and control settings |
| F3 | Collision view: the surface physics feels, as a green wireframe (and your collision sphere in third person) |
| Esc | Menu: your worlds, saving, settings, quitting. The world stands still while it is open |
| F5 / F10 | Save / go back to that save |
| F9 | Console (Esc closes it): type a command, such as `teleport`, `param`, `time`, `preset`, `spawn spider` (or `centipede`, `beetle`), `order`, `gait`, `model`, `cull`, `sun` or `bench` |

## Worlds and saves

The game opens on a start screen over the world you played last. Under **Worlds** (also in the Esc menu) you begin new ones, each with a name and a seed, and play, rename, copy or delete those you have. Deleted worlds go into the trash of your computer.

- **The game saves by itself**: every five minutes of play, when you change worlds and when you quit.
- **Earlier saves** of a world lists its newest save, your own (F5), up to three from before that, at least 20 minutes apart, and how it was before you last went back. Going back to one never loses how the world is now.
- A save that a new version of the game changes, or that is partly damaged, is first kept as it was.
- Each world is a folder in `user://worlds/`. Saves from before there were worlds become worlds of their own at the first start.

## Test worlds

**World** in the settings panel swaps the trees for one plain shape, checkered so you can see how far you go. On the console it is `world <name> [radius in metres]`.

- **Cylinder**: straight branches of one radius (1 to 400 m).
- **Sphere**: a sphere you start on top of (3 m to 10 km).
- **Hyperplane**: a flat plane, solid below. Lines that start out parallel on it drift apart: that is the curvature.

Your trees are saved when you leave them and come back as they were when you pick **Trees** or press F10. Test worlds themselves are not saved.

## Slower machines

Preferred specs: a 4-core CPU like Zen 2 and a GPU of about 1.6 TFLOPS, for 30 to 60 fps at 1280×800.

Pick **Made for: Slower PC** in the settings panel (Tab), or type `preset low` in the console. It shortens the view (8 km instead of 11) and the voxel range, draws far trees more coarsely, leaves out the glow around fruits and lamps, makes resin opaque and the finest voxels 2 m and leaves threads free for the game. `preset pc` goes back. It never changes the world itself.

`bench` in the console looks around, flies a fixed path and prints frame times, to compare machines or versions. It takes about a minute and ends back at the start.

## Comfort

The settings panel (Tab) has a **Comfort** section, saved in `user://comfort.cfg`:

- **Third-person camera** (in this panel). The camera follows a few meters behind you and stays out of the terrain. When gravity turns "up" as you walk around a limb, the camera follows that turn slowly instead of turning with you.
- **Field of view**, as a horizontal angle (100° by default).
- **Movement speed**: how fast you walk (1.2 m/s), sprint (2.4 m/s), fly and reel yourself in, from half to four times as fast.
- **Darken edges when moving**: the edges of the screen darken while you move in ways your body doesn't feel: at speed, while speeding up or slowing down (including the grapple), and while the view turns without your mouse. 0 turns it off.
- **Digging cursor**: the glowing ring and tint that show what the next scoop takes. Turn it off for a clear view.
- **See through resin**: pockets and drips of resin are clear, with the wood behind them in sight. Turn it off to save a slow graphics card some work; **Made for** sets it too.
- **Horizon ring**: a ring around the crosshair with a pointer toward where gravity pulls and a horizon line across it, so there is always something still to look at.

Free flight and the grapple change speed gently: flight eases up to its set speed (7.5 m/s by default; the mouse wheel changes it) over about 1.5 s and eases back down when you let go, and the grapple accelerates you at most 20 m/s² and slows you down before the anchor.

## Layout

```
crates/h3-space/    H³/H² maths: Lorentz matrices, binary tiling, RNG, Position/Frame
crates/h3-engine/   minimal game kernel: fixed tick, entities, commands, events, saves, replay
crates/h3-script/   creatures' minds: sandboxed Luau scripts, senses in, an order out
crates/h3-sim/      how creatures move: a body on legs whose feet stay where they are put
crates/h3-game/     items and what holds them: slots on a piece of the hyperbolic plane
crates/h3-terrain/  generation, distance field, edits and baking, streaming, meshing, gravity
crates/h3-cli/      headless runner: probes, scenarios, console
core/               h3core: player, world facade and debug views (plain Rust, unit-tested)
gd/                 tree_of_life_gd: the Godot extension (HyperWorld node)
godot/              the Godot project: scene, shaders, HUD, smoke test
web/                the original WebGL prototype, kept for reference
```

## How it works

**Geometry** (`crates/h3-space/src/lorentz.rs`). The curvature radius R is 2 km by default (a slider in the settings panel; saves keep their own). Points live on the hyperboloid model and isometries are 4×4 Lorentz matrices. The Klein model is the perspective divide by W, so geodesic triangles rasterize with an ordinary GPU pipeline. The shader (`godot/shaders/hyper.gdshader`) projects `(xyz·S, w)` with the camera's projection, so Godot's reversed-Z depth buffer keeps precision out to the edge of the Klein ball.

**Grid** (`crates/h3-space/src/tiling.rs`). The world uses the 3D binary tiling of the upper half-space. Cell `(i, j, k)` spans `x, y ∈ [i·2^k, (i+1)·2^k]`, `z ∈ [2^k, 2^(k+1)]`. All cells are congruent, addresses are canonical by construction, and moving between cell charts is a half-space similarity computed with exact integer shifts. Positions are always a cell plus local coordinates, never global coordinates. The world ends 32 R from where it starts, because cell numbers run out of 64 bits at about 41 R: there you glide along the edge, and the panel says so. A *block* of order *m* is a cell at level `K ≡ m−1 (mod m)` plus its descendants `m−1` levels down. Trees grow one per order-7 block (a *slot*, about 7R across).

**Trees** (`crates/h3-terrain/src/tree.rs`, version 1 in `tree/v1.rs`, version 2 in `tree/v2.rs`, version 3 in `tree/v3.rs`). The generator grows each branch as a turtle stepping along geodesics, turning by smooth noise and bending toward the sky's light point. Forks split the radius by the pipe model `r^2.5 = Σ rᵢ^2.5`. Near the edge of the allowed region (4R from the root, and the slot), limbs turn back and taper out, so no branch ends blunt. The numbers a world can change are in `Rules`. That was version 1, which old worlds keep where you have been. Version 2 grows few, giant trees of four kinds, with long trunks, bark that runs along the limb, and fruits on twigs. On their limbs are knots and knotholes, burls, runs of resin, and halls inside hollow limbs (`tree/v2/finds.rs`). Those are rods, balls and rings that are added to the ground or cut out of it (`features.rs`). New ground grows by version 3: trees by the same rules, half as large and 8 to 9 km apart. They sit like beads on straight lines that lead away from the pale side of the sky and never cross (`tree/v3/lines.rs`), each with its trunk across the line. In them hang bunches of fruits shaped like mangoes, a quarter of them unripe, and one branch in six blooms (`tree/v3/hang.rs`, `fruits.rs`, `fruit_mesh.rs`). Fruits and flowers are solid but not ground: you can't dig them. Ripe ones burn you and creatures from 15 m away (`core/src/world/heat.rs`).

**Generator versions** (`crates/h3-terrain/src/places.rs`). A new version of the generator never changes ground you know. The world writes down a place for each R you go, with the newest version of that time, and saves keep the list. A tree rooted within 8 R of a place grows by the oldest version seen there; everywhere else the newest one holds. Versions 1 and 2 root a slot's tree at the same point. Version 3 has slots of its own, and none of its trees grows within 8 R of an old place. Every version stays in the game as a module of its own that never changes. Saves from before this list get their places from what they hold: the start, home, you, creatures, lamps and everything you dug.

**Visibility** (`crates/h3-terrain/src/visibility.rs`). Roots lie in a small box of their slot, so in every layer of slots the trees in range form a disc, and only those are looked at: 28,000 trees take 18 ms. A larger view distance can only add trees.

**Distance field** (`crates/h3-terrain/src/field.rs`). The terrain is a signed distance field: a smooth union of the branches' tapered capsules, with bark relief in each branch's own coordinates, followed by the edit layer. Each cell caches the capsules and edits that can affect it, already transformed into its chart.

**Voxels** (`crates/h3-terrain/src/voxel.rs`). Each cell holds an octree of chunks of 32³ cubes, sampled uniformly in `(u, v, log₂ w)` of the cell chart and meshed with marching cubes. The case table is generated at startup with a face-consistent rule for ambiguous faces, so neighboring cubes always agree. Every sample is evaluated in the chart of its owner cell (faces belong to the low side), so nodes that share a point get bit-identical values and same-resolution neighbors share their boundary vertices exactly. Where resolutions differ (level-of-detail changes, and every vertical cell boundary, where the binary tiling always meets 2:1), skirts hide the cracks.

**Level of detail and loading order** (`crates/h3-terrain/src/terrain.rs`). Within the voxel range (1 km by default, but between 0.25R and 1R), chunks split while closer than about twice their size, down to roughly the finest voxel size (1 m by default), with hysteresis. A chunk is only built if bounds on the field inside it allow a surface there. Like [Voxel Tools](https://voxel-tools.readthedocs.io/en/latest/overview/) does, terrain loads nearest first: the terrain has its own meshing threads, fed from a short queue that is re-sorted by distance every round, so the chunks closest to you (including ones you just edited) are always built next, and the front end uploads finished meshes nearest first too. Trees are indexed into the field as soon as they are generated, so nothing waits for far-off trees. A chunk's old mesh stays on screen until its replacement has been uploaded to the GPU (the front end confirms each upload), so terrain never blinks out while uploads lag behind meshing. Detail drops when moving fast, and comes back only after a few seconds of slower movement, so it does not flip back and forth. Meshing runs on worker threads. Voxel terrain is shaded flat, a facet per triangle (the face normal comes from screen-space derivatives in the shader), and each vertex takes the color of its material, and bark that of the nearest branch's tube mesh, lit the same way, so tubes and voxels match. Branches are also drawn as tapered tube meshes, slightly thinner than the terrain. Out to the distance where every voxel node is already built (shrunk by how far you have moved since), tube bark is hidden wherever the voxels there are fine enough to draw the branch; beyond that, wherever voxels are still loading, and on branches too thin for the local voxel size, the tubes show, so there are never holes. Built voxel meshes are kept in a cache, so coming back to an area does not rebuild it. Where the terrain around you doesn't show a hole you dug, the patch of tube around it is left out and that patch is meshed as terrain instead (`crates/h3-terrain/src/cuts.rs`), for as long as the hole is large enough to be seen from there. A tube is only cut once the ground behind it is on screen, and the ground only goes once the tube is whole again.

**Edits and saves** (`crates/h3-terrain/src/edits.rs`, `crates/h3-terrain/src/bake.rs`). Digging and filling work like Astroneer's terrain tool: while you hold the button, the surface where you aim gives way (or builds up) gradually, about 12 times a second. Each step is a ball as large as the digging spell says, set on the surface normal where you aim so that it usually reaches 35 cm into the surface (or bulges 35 cm out of it), so it takes a smooth, shallow dish centered on the crosshair from any angle and holding on carves deeper at about 4 m/s. A glowing ring on the terrain marks the edge of the next scoop (cyan, green while filling), with a faint tint over what it takes. Each step joins an ordered list of operations, which is what a save stores. As in Astroneer and Deep Rock Galactic, the terrain never re-reads that list: each edit is baked into stored field values at the finest terrain grid points near it (`crates/h3-terrain/src/bake.rs`), per cell, in sparse 8×8×8 bricks. An edit updates only the points within 4 m of its shape, and meshing, collision and the floating-piece search read one stored value per point, so the thousandth scoop in one spot costs the same as the first. Loading a save, or trees streaming in under old edits, bakes the affected cells again from the list. An edit is also local: only the chunks its shape reaches are rebuilt (typically four or five, not whole cells), they jump the meshing and upload queues, and they swap in together once all are ready (or after at most a second), so a dug hole never shows half old and half new terrain and neighbouring chunks never disagree at a seam. While edits keep coming, the ones made during a swap wait for the next one, so a held button shows a new step every tenth of a second or so. A save holds the seed, scale, rules, generator version, the places you have been to (since save format 5) and the operation list. Saves of every earlier format still load.

**Materials** (`crates/h3-terrain/src/materials.rs`). The ground is bark outside, wood under it and heartwood in the middle of branches over 40 m in radius, with pockets of resin down to 30 m; burls are a wood of their own; what you fill in is packed wood. What generated ground is made of is worked out from the place and the branch and never stored. Heartwood takes 2.4 times as long to dig as wood, resin 1.4 times. What you dig out is counted to the cm³: each stored point remembers how empty it ever was, so filling a hole and digging it again gives nothing, and neither does packed wood. The HUD names what you aim at and shows what you carry; so does `gathered` in the console. Terrain vertices take the colour of their material; on trees since version 2 they also know their place on the branch, and the shader draws the bark, its moss and its lichen there in square pixels of about 15 cm. Clumps of leaves have pixels of about 1.6 m. Like the voxels, pixels double in size with distance, bark from 14 m on (`texel_m`, `leaf_texel_m` and `coarse_m` in `godot/shaders`). Where something was cut open the shader draws what it is made of: growth rings, which follow how deep the place lies in the branch, curls in burls, chips in packed wood and clouds in resin (`grain`). Resin shows only on voxels up to 2 m, about 150 m away. You see through it: where there is some, the mesher makes two surfaces, that of the wood, for which resin is air, and that of the resin where it meets the air. The second is drawn over the finished picture and tints what is behind it by how much resin lies between (`godot/shaders/hyper_clear.gdshader`). To everything else, collision and digging included, it is solid ground.

**Items** (`core/src/world/items.rs`, `crates/h3-game/`, `gd/src/items.rs`). What you dig out drops where you dig: a lump for every 50 m³ of a material, and one for the rest when you stop. Lumps fall, lie still until the ground under them changes, and join their like when they rest within 2 m; there are at most 200 around you. Within 3 m they fly into your satchel. What doesn't fit stays on the ground, and the HUD says so. What you throw away doesn't come back until you have walked away from it (`throw <slot> [m³]` in the console, until the satchel can be opened). The satchel's slots, everything on the ground and what creatures have in mind are saved; in older saves, what you had gathered is in the satchel. `h3-cli probe items` times 200 items falling and lying.

**Digging spells** (`content/spells`, `core/src/world/spells.rs`). How large a scoop is, how deep, how often, how far away and how much of it is left as items is up to the spell in your hand. You start with Nibble (0.9 m) and Gnaw (3 m); Hollow (12 m, half as fast) has yet to be found, or `learn hollow` in the console. Each spell is a file; put another one next to them and build, and the game has it. With **Free building** in the settings you know all of them, and the wheel sets the size of the scoop instead. It belongs to the world: saves from before there were spells have it on, new worlds off.

**Loose pieces fall away** (`crates/h3-terrain/src/islands.rs`). After each dig, the terrain around it is sampled on a grid (0.5 m spacing, 8 m beyond the dig) and flood-filled from the grid's border. A solid piece that is no longer connected to the border, that the dig is what cut loose, that is small (up to 400 m³) and that is generated wood rather than something you filled in is dug away too, with balls that cover it without touching anything else. The search runs on its own thread, so the dig itself shows at once. These extra digs are part of the edit list, so saves keep them.

**Gravity** (`crates/h3-terrain/src/gravity.rs`). The branch whose surface is closest pulls you toward its axis, however thick the others are. A farther one only shares in the pull while it is nearly as close (within about 15% of the distance), so "down" turns over smoothly halfway between two. How hard you are pulled comes from size: it is what all branches together pull, and never less than the strongest of them alone. By Gauss's law, inside a branch of radius r the pull is `g_s · tanh d / tanh r` (zero on the axis, strongest at the surface), and outside it is `g_s · sinh 2r / sinh 2d`, fading over a distance that grows with the branch's width. Surface gravity comes from size, the other way round than in physics: thin branches hold you tighter. Main limbs have the configured value (9.8 m/s² by default), and the pull rises with the fourth root as a branch gets thinner: 1.7 times that on one a tenth as thick, at most three times on twigs. To circle a branch you would need far more speed than you have on foot, and your jets push you to 4 m/s only. Digging does not change gravity, so "down" stays steady in tunnels.

**Light and caves** (`godot/shaders/hyper.gdshader`). It is night, and the trees' fruits are the main light. They don't move, so their light is worked out once for each vertex when a mesh is made (`crates/h3-terrain/src/shine.rs`): the sum of direction times strength over the fruits of its own tree, and the sum of the strengths. A frame costs the same however many fruits there are, and every chunk and far tree agrees. What moves adds up the fruits around it once a frame. Trees of version 1 have few fruits, so a dim light from the ideal point of the sky is worked in the same way. Lamps are lights of the moment, done in the shader: a headlamp spotlight and up to 15 nearby lamps. Lights fall off as `1 / sinh² d` (a sphere's area in H³ grows like sinh², the hyperbolic inverse-square law), which at cave scale is the familiar falloff. Each vertex of a voxel mesh also records how deep it lies below the bark as it grew: the light of fruits and sky fades from 2 m to 14 m deep, and deep tunnels are dark until you bring a light. In its place comes that of glowing mushrooms (`crates/h3-terrain/src/mushrooms.rs`), which grow in hollow limbs and knotholes and are gone for good when you dig or bury the ground they stand on. The light also decides where moss and lichen grow on the bark of trees since version 2: moss where it is dark, lichen beside fruits. Lights don't cast shadows yet. Lamps are saved with the world (save format 2; older saves still load).

**Engine** (`crates/h3-engine/`). The minimal game kernel under the world facade: no terrain, no Godot, no content. Entities live at hyperbolic positions and terrain is whatever a `TerrainQuery` says it is, so the same kernel can drive the game, the headless runner and, later, a server. It runs on a fixed tick: intents arrive as commands, are flushed at tick boundaries in a fixed order, and the results come back out as events. Entity handles carry generations, so a freed slot's stale references read dead instead of aliasing a new entity; a spatial hash answers "what is nearby" with exact hyperbolic bounds. Entity saves keep every handle valid, dead ones included, and replays record the commands of each tick.

**Models** (`gd/src/models.rs`, `godot/shaders/hyper_model.gdshader`). Creatures and props are ordinary Godot scenes in metres: skeletons, animations and inverse kinematics run in a flat space of their own, which is exact enough for anything smaller than a few metres. A `LocalFrame` (`crates/h3-space/src/local.rs`) says where that flat space touches H³, and the shader bends each vertex, already skinned, into place. The rule is that Godot nodes never see a hyperbolic coordinate: what comes from the terrain, such as where a foot lands, is turned into the model's metres first. `model res://models/creatures/spider.glb` in the console places one in front of you.

**Creatures** (`crates/h3-sim/src/walker.rs`, `core/src/world/creatures.rs`). There are spiders, centipedes and rhinoceros beetles; a kind is an entry in `core/src/world/kinds.rs`, a gait, a script and a model. A creature's feet are points of the world: the body moves, and a leg that falls behind steps to a new foothold while the other groups stand. If the legs can't keep up, the body waits for them. "Up" is square to the ground around it, not against gravity, so it climbs in and out of what you dig and over what you build. The parts of a centipede follow the way its head went. A beetle can take off: in the air its "up" turns to the nearest ground, so it lands on whatever side of a branch it is over, and it keeps clear of the wood by itself. The walk is worked out on the tick, without Godot; the bridge only gives each creature a model, and Godot's inverse kinematics pulls the legs to the feet. `spawn spider` puts one ahead of you, `order <m/s> <rad/s>` sends them on, a third number (m/s up) makes those with wings fly, and `gait on` shows body axes and feet. `h3-cli probe gait` walks each kind round branches of 1, 3 and 220 m and the default trunk. Creatures, you and your place are part of the save.

**Living tree** (`core/src/world/survival/`, `gd/src/slice.rs`, `godot/ui/living.gd`). A world has a `Survival` or is a sandbox. Growths and homes need no memory: every patch of bark, about 4 m wide, works out its own from its branch and the seed, and only what you cut or killed is saved until it is back, 20 minutes later. A patch or two grow per tick, and each kind is drawn as one batch, so what stands around you is about 35 draw calls. The start is searched for, so every seed has bare bark, moss, a fruit and another limb a bridge away. `play.rs` plays it with the inputs you have, from the first splinter on, as a test. Currents are straight lines from tree to tree (`survival/currents.rs`, `h3-terrain` `tree/v3/lines.rs`): nothing moves in one but you, while the Glide spell lasts. Growths and homes ask how near and strong one is, and which way it flows. The console command `current` takes you beside one, and again to where it leaves the bark (`current in`: where it enters).

**Fights** (`core/src/world/fights.rs`). A spider close enough bites, once a second at most and not through wood, for 12 of your 100 health; left alone for 5 s you heal. A centipede runs at you, takes 9 in passing and comes round again. A beetle flies up, aims and charges: its horn takes 25 and throws you, but it can hardly turn, so run aside; then it lands and rests. Three, four and five bolts kill them. A bolt takes 40, flies 90 m at 60 m/s and stops at the ground. A creature that was hurt comes for you from as far as it sees. Among the trees one appears (every other one a spider) 30–45 m away about every 20 s while fewer than two are within 150 m; **Wild creatures** in the settings turns that off and takes away those that are there. Test worlds have none.

**Minds** (`crates/h3-script/`, `core/src/world/minds.rs`, `content/creatures/`). What a creature wants is a Luau file. `spider.luau` wanders, comes for you within 25 m, round the branch if it has to, and gives up past 40 m. Save the file while the game runs and its creatures use the new one. A script sees metres in the creature's own frame, reaches no files and no clock, and is stopped when it runs too long. If it fails, the error with its line is shown once and the creature stands still. `order` overrides all minds, `order off` gives them back.

**Far trees** (`crates/h3-terrain/src/lod.rs`, `crates/h3-terrain/src/tubes.rs`). You see 5R (10 km) by default. A thing of size x at distance d covers the angle `x / sinh d`, and one angle, `detail` (0.001, just under a pixel), decides everything: thinner branches and leaves are left out, and the sides and bends of the rest are as few as keep their shape within about that. Only near the edge of the view may a few limbs a little wider be missing: those of trees rooted more than 3R beyond it. Trees with a part within 1R, and those with open holes, are drawn piece by piece, each at its own level. All others share meshes, 8 × 8 slots each, made for where you stand, on threads of their own, and remade after 0.3R. Trees you have never been near are grown just for that and forgotten again, but for their fruits, without collision or gravity data. An old mesh stays until its replacement is on the graphics card. `param view` and `param detail` change both numbers. Spheres and planes, which are terrain all the way, end at 4R.

**Culling** (`crates/h3-space/src/cull.rs`, `gd/src/culling.rs`). Every mesh carries hyperbolic balls around its vertices, one for each tree in it. The sides of the view are planes of H³ through the camera, so one product per side tells whether a ball is outside. On average about one triangle in four or five is drawn. `cull freeze` in the console keeps the current verdict while you look around, with the balls drawn green (kept) and red (culled).

**Physics** (`core/src/player.rs`). The player's frame is moved by boosts, so drifting is geodesic motion. "Up" turns smoothly against gravity, at a rate that drops when gravity is weak. Collision, walking, digging and the grapple use the edited terrain field, so tunnels you dig are solid to walk in. Edits reach physics the frame you make them. Like games that collide against the mesh they draw, physics feels the terrain as drawn: the field is sampled at the corners of the finest chunk grid and blended between them, the same surface marching cubes builds, so you never stand in visible wood at the rounded edges of a dug hole. The player moves in pieces of at most a fifth of the body's size, each followed by several push-out passes, and physics runs in fixed 1/120 s substeps, so fast moves and slow frames can't tunnel into walls. F3 shows the collision surface as a wireframe, meshed on a background thread from the same queries. The grapple sphere-traces the field, then reels you toward the anchor and lets go near the surface so gravity lands you.

**Camera** (`core/src/camera.rs`). The camera is its own entity, not a child of the body: it follows the body by rules — your eyes in first person, behind and above you in third person, kept out of the terrain — the world is drawn from its view, and it always runs on real frame time, so freezing the world (`time 0`, `P`) never freezes your eyes.

**Death and respawn** (`core/src/world.rs`). A body that takes fatal damage dies where it stands: the camera spectates the death point while the HUD counts down, and the respawn key or the three-second timer brings a fresh body back at your beacon and snaps the camera to it. It waits in place until the ground there is loaded, and nothing bites it for 3 s. Rebuilding the world with another seed or girth moves home to its start and takes the creatures away. The streamer and entity activation follow the camera while it spectates, or while you fly the spectator camera (V), so the world around your eyes stays loaded.

**Threads** (`crates/h3-terrain/src/stream.rs`, `core/src/world.rs`). Tree generation, the field index, tube meshing, voxel level of detail and mesh jobs run on a streamer thread (and the worker pool), never in the frame. The game's main thread runs physics against a snapshot of the field and gravity sources around the player, with new edits applied on top at once, and uploads finished meshes within a few milliseconds per frame. When flying fast, the finest voxel levels and the voxel range shrink, since detail you pass at hundreds of meters per second is not worth building.

## Rendering notes

- All meshes of a cell share a material that holds the cell's chart → camera-chart matrix, re-sent only when the camera changes cell. The camera-chart → camera matrix is one global uniform per frame.
- Godot's culling and transforms are not used: positions are hyperboloid vectors and every instance has a huge custom AABB. The visibility search decides what is loaded, and the culling above what is drawn.
- The project uses the Forward+ renderer.
