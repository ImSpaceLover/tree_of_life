//! Lights: the sun, so far away that it only has a direction, the lamps you place, and
//! the one you carry. Everything that shines goes through `World::sources`.

use super::*;
use crate::tiling::half_in;
use h3_space::local::LocalFrame;

/// Lamps glow warm and reach this far (metres).
pub const LAMP_RANGE_M: f64 = 45.0;
pub const LAMP_COLOR: [f32; 3] = [1.0, 0.72, 0.42];
/// Mesh ids at and above this belong to lamps and the beacon (made on the main thread).
const LAMP_ID_BASE: u64 = 1 << 62;
/// A lamp's radius (m), standing and in your hand.
const LAMP_M: f64 = 0.3;
const HELD_M: f64 = 0.1;
/// Where you hold it: metres right of, above and behind your eyes.
const HAND_M: [f64; 3] = [0.5, -0.4, -1.1];
/// Where it hangs when you let go of it with no surface to put it on.
const HANG_M: [f64; 3] = [0.0, 0.0, -2.0];
/// How far (m) you can look at a lamp to take it.
const LAMP_REACH_M: f64 = 40.0;
/// Looking this close (cosine) to the sun is looking at it.
const AT_THE_SUN: f64 = 0.985;

/// A light for the shader, in camera coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub pos: V4,
    pub color: [f32; 3],
    /// Range in R.
    pub range: f64,
}

/// Something that shines from a place.
pub(super) struct Source {
    pub(super) at: Position,
    pub(super) color: [f32; 3],
    /// How far it reaches (m).
    pub(super) range: f64,
}

/// Something that glows and moves, for the front end to draw.
#[derive(Clone, Copy, Debug)]
pub struct Glow {
    /// The same thing keeps its id.
    pub id: u64,
    pub frame: LocalFrame,
    /// Metres.
    pub radius: f64,
    pub color: [f32; 3],
}

/// A point at infinity: (u, v) on the plane w = 0 of a cell's half-space chart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ideal {
    pub cell: Cell,
    pub at: [f64; 2],
}

impl Ideal {
    /// Where the geodesic from `p` in the direction `d` (unit) ends. None: at the one
    /// point that has no (u, v), straight up in every chart.
    pub fn ahead_of(cell: Cell, p: &V4, d: &V4) -> Option<Ideal> {
        let n = add(p, d);
        let z = n[3] - n[2];
        let at = [n[0] / z, n[1] / z];
        // further out than this it can't be told from straight up
        (z > 0.0 && at.iter().all(|x| x.abs() < 1e9)).then_some(Ideal { cell, at })
    }

    /// The null vector toward it in the chart of `c`, exact however far that is.
    pub fn in_chart(&self, c: Cell) -> V4 {
        let [u, v, _] = half_in([self.at[0], self.at[1], 0.0], self.cell, c);
        let s = u * u + v * v;
        [
            2.0 * u / (s + 1.0),
            2.0 * v / (s + 1.0),
            (s - 1.0) / (s + 1.0),
            1.0,
        ]
    }
}

/// Every light but the headlamp.
pub(super) struct Lights {
    /// Where the sun has been put. None is its own place: the light trees grow toward.
    pub(super) sun: Option<Ideal>,
    lamps: Vec<(Lamp, u64)>,
    next_lamp_id: u64,
    /// You have a lamp in your hand.
    pub(super) held: bool,
}

impl Default for Lights {
    fn default() -> Lights {
        Lights {
            sun: None,
            lamps: vec![],
            next_lamp_id: LAMP_ID_BASE,
            held: false,
        }
    }
}

impl Lights {
    /// An id for a mesh made on the main thread.
    pub(super) fn new_mesh_id(&mut self) -> u64 {
        self.next_lamp_id += 1;
        self.next_lamp_id - 1
    }

    /// What to draw of the standing lamps.
    pub(super) fn draws(&self) -> impl Iterator<Item = Draw> + '_ {
        self.lamps.iter().map(|(l, id)| Draw {
            id: *id,
            cell: l.cell,
        })
    }
}

/// Whether a mesh is a lamp's or the beacon's and not the terrain's.
pub(super) fn is_lamp(id: u64) -> bool {
    id >= LAMP_ID_BASE
}

impl World {
    /// Put the sun where you look, or back in its place when you look at it.
    pub fn move_sun(&mut self) {
        let f = self.camera.frame;
        let ahead = scale(&f.m.col(2), -1.0);
        self.lights.sun = if -self.sky_dir()[2] > AT_THE_SUN {
            None
        } else {
            Ideal::ahead_of(f.cell, &f.m.col(3), &ahead)
        };
    }

    /// The sun goes back to its own place.
    pub fn sun_back(&mut self) {
        self.lights.sun = None;
    }

    pub fn sun_moved(&self) -> bool {
        self.lights.sun.is_some()
    }

    /// Direction of the sun in camera coordinates (unit 3-vector).
    pub fn sky_dir(&self) -> [f64; 3] {
        let cell = self.render_cell();
        let sun = self.lights.sun.map_or(LIGHT, |s| s.in_chart(cell));
        let s = self.view().apply(&sun);
        let l = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
        [s[0] / l, s[1] / l, s[2] / l]
    }

    /// The light of the fruits on something that moves, as a whole: the sum of the
    /// directions to them times their strength, in camera coordinates and without its last
    /// number (it is tangent to where the thing is), and the sum of the strengths.
    pub fn shine_on(&self, at: &Position) -> [f32; 4] {
        let (mut v, mut all, mut moon) = ([0.0; 4], 0.0, false);
        let open = self.openness(at);
        let stands = |c: &Position, up: &V4| {
            let (cell, m) = locate(c.cell, &c.p);
            let field = self.snap.fields.get(&cell);
            field.is_none_or(|f| f.stands(&m.apply(&c.p), &m.apply(up)))
        };
        for (slot, s) in &self.snap.shine {
            let p = at.in_chart(*slot);
            if !s.reaches(&p) {
                continue;
            }
            // each tree has its own light from infinity, but it is one light
            let (from, sum) = if moon { s.fruits_at(&p) } else { s.at(&p) };
            moon |= s.has_moon();
            let (mut from, mut sum) = (scale(&from, open), open * sum);
            if open < 1.0 {
                // what glows in caves, as in `Shine::in_the_open`
                let near = s.glow_near(&p, 0.0).copied();
                let near = near.filter(|c| stands(&Position::new(*slot, c.at), &c.up));
                let glow = crate::shine::Shine::default().and_glow(near.collect());
                let (u, more) = glow.glow_at(&p);
                from = lin(&from, 1.0, &u, 1.0 - open);
                sum += (1.0 - open) * more;
            }
            let map = chart_map(*slot, self.render_cell());
            v = add(&v, &map.apply(&from));
            all += sum;
        }
        crate::shine::packed(&(self.view().apply(&v), all))
    }

    pub fn lamps(&self) -> impl Iterator<Item = &Lamp> {
        self.lights.lamps.iter().map(|l| &l.0)
    }

    /// The lamps as a save keeps them: the one in your hand hangs where you hold it.
    pub(super) fn lamps_to_save(&self) -> Vec<Lamp> {
        self.lamps().copied().chain(self.held_lamp()).collect()
    }

    pub fn holds_lamp(&self) -> bool {
        self.lights.held
    }

    /// Your eyes, in metres: x right, y up, −z ahead.
    pub(super) fn eyes(&self) -> LocalFrame {
        let you = self.seen();
        let anchor = Frame {
            cell: you.cell,
            m: you.camera(),
        };
        LocalFrame::new(anchor, self.params.r_meters)
    }

    /// Where the lamp in your hand is.
    fn held_lamp(&self) -> Option<Lamp> {
        self.lights.held.then(|| self.lamp_before_you(HAND_M))
    }

    /// A lamp at a place in your eyes' metres.
    fn lamp_before_you(&self, at: [f64; 3]) -> Lamp {
        let at = self.eyes().to_h(at);
        Lamp {
            cell: at.cell,
            pos: at.p,
        }
    }

    pub(super) fn add_lamp(&mut self, lamp: Lamp) {
        let id = self.lights.new_mesh_id();
        let mut m = MeshData::default();
        m.ball(
            &lamp.pos,
            LAMP_M / self.params.r_meters,
            LAMP_COLOR,
            crate::mesh::MAT_GLOW,
            false,
            0.0,
            12,
        );
        self.events.push(MeshEvent::Add {
            id,
            kind: MeshKind::Tube,
            data: m,
            order: Order::Now(0.0),
        });
        self.lights.lamps.push((lamp, id));
    }

    fn remove_lamp(&mut self, i: usize) {
        let (_, id) = self.lights.lamps.remove(i);
        self.events.push(MeshEvent::Remove { id });
    }

    /// All of them, the one in your hand too.
    pub(super) fn clear_lamps(&mut self) {
        for (_, id) in self.lights.lamps.drain(..) {
            self.events.push(MeshEvent::Remove { id });
        }
        self.lights.held = false;
    }

    /// Where a lamp would stand: just off the surface you look at.
    fn lamp_spot(&self) -> Option<Lamp> {
        let q = self.aim()?;
        let off = 0.6 / self.params.r_meters;
        Some(Lamp {
            cell: self.player.cell,
            pos: exp_map(&q, &toward(&q, &self.player.pos()), off),
        })
    }

    /// The lamp you look at, on the ground or in the air, or else the one next to the
    /// surface you look at.
    fn aimed_lamp(&self) -> Option<usize> {
        let r_m = self.params.r_meters;
        let eyes = self.eyes();
        let you = eyes.anchor.pos();
        let hit = self.aim().map(|q| Position::new(self.player.cell, q));
        // not through walls
        let far = hit.map_or(LAMP_REACH_M, |h| h.dist(&you) * r_m + 1.5);
        let all = self.lamps().enumerate();
        let near: Vec<(usize, Position)> = all
            .map(|(i, l)| (i, Position::new(l.cell, l.pos)))
            .filter(|(_, l)| l.dist(&you) * r_m < LAMP_REACH_M + 3.0)
            .collect();
        let looked_at = near.iter().filter_map(|(i, l)| {
            let [x, y, z] = eyes.to_m(l);
            let off = x.hypot(y);
            (z < 0.0 && -z < far && off < 0.5 - 0.05 * z).then_some((off / -z, *i))
        });
        let best = looked_at.min_by(|a, b| a.0.total_cmp(&b.0));
        best.or_else(|| {
            let hit = hit?;
            let beside = near.iter().map(|(i, l)| (l.dist(&hit) * r_m, *i));
            let beside = beside.filter(|(d, _)| *d < 3.0);
            beside.min_by(|a, b| a.0.total_cmp(&b.0))
        })
        .map(|x| x.1)
    }

    /// Place a lamp just off the surface you look at, or remove the one there.
    pub(super) fn toggle_lamp(&mut self) {
        if let Some(i) = self.aimed_lamp() {
            self.remove_lamp(i);
        } else if let Some(lamp) = self.lamp_spot() {
            self.add_lamp(lamp);
        }
    }

    /// Take the lamp you look at into your hand; or put the one you hold on the surface
    /// you look at, or in the air before you if there is none.
    pub(super) fn carry_lamp(&mut self) {
        if !self.lights.held {
            if let Some(i) = self.aimed_lamp() {
                self.remove_lamp(i);
                self.lights.held = true;
            }
        } else {
            let lamp = self.lamp_spot();
            self.add_lamp(lamp.unwrap_or_else(|| self.lamp_before_you(HANG_M)));
            self.lights.held = false;
        }
    }

    /// Let go of the lamp where you are.
    pub(super) fn drop_lamp(&mut self) {
        if let Some(lamp) = self.held_lamp() {
            self.add_lamp(lamp);
            self.lights.held = false;
        }
    }

    /// Everything that shines from a place.
    fn sources(&self) -> impl Iterator<Item = Source> + '_ {
        let lamps = self.lamps().copied().chain(self.held_lamp());
        let lamps = lamps.map(|l| Source {
            at: Position::new(l.cell, l.pos),
            color: LAMP_COLOR,
            range: LAMP_RANGE_M,
        });
        let wick = self
            .opening
            .as_ref()
            .filter(|_| !self.is_dead())
            .map(|_| Source {
                at: self.traveller_frame().to_h([0.94, 0.13, -0.44]),
                color: [0.72, 0.52, 0.28],
                range: 8.0,
            });
        // The small mushrooms under each bank share a pool of light.
        let caps = self
            .opening
            .iter()
            .flat_map(|o| o.sites.iter())
            .filter(|s| s.id == "caps")
            .map(|s| Source {
                at: LocalFrame::new(s.anchor, self.params.r_meters).to_h([0., 0.89, 0.]),
                color: [0.26, 0.83, 0.76],
                range: 6.5,
            });
        lamps.chain(wick).chain(caps).chain(self.fight_sources())
    }

    /// The nearest lights (up to `max`) in camera coordinates.
    pub fn lights_camera(&self, max: usize) -> Vec<Light> {
        let view = self.view();
        let eye = self.camera.frame.pos();
        let r_m = self.params.r_meters;
        let mut near: Vec<(f64, Source)> = self
            .sources()
            .map(|s| (s.at.dist(&eye), s))
            .filter(|(d, s)| *d < s.range / r_m + 0.1)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter()
            .take(max)
            .map(|(_, s)| Light {
                pos: view.apply(&s.at.in_chart(eye.cell)),
                color: s.color,
                range: s.range / r_m,
            })
            .collect()
    }

    /// What glows and moves.
    pub fn glows(&self) -> Vec<Glow> {
        let mut out: Vec<Glow> = self.fight_glows().collect();
        if self.lights.held {
            let mut frame = self.eyes();
            frame.step(HAND_M);
            out.push(Glow {
                id: 0,
                frame,
                radius: HELD_M,
                color: LAMP_COLOR,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::creatures::tests::{run, small_branch};
    use super::*;
    use h3_engine::query::TerrainQuery;

    fn press(w: &mut World, f: FrameInput) {
        w.update(TICK_S, &f);
    }
    fn carry() -> FrameInput {
        FrameInput {
            carry_lamp: true,
            ..Default::default()
        }
    }

    /// From wherever you put it, you see the sun where the straight line from you to its
    /// point at infinity goes; near and far, and back where you put it from.
    #[test]
    fn the_sun_goes_where_you_look() {
        let mut w = small_branch(3.0);
        let look = |w: &mut World, yaw: f64, pitch: f64| {
            let mut f = FrameInput::default();
            (f.player.yaw, f.player.pitch) = (yaw, pitch);
            press(w, f);
        };
        look(&mut w, 0.7, 0.3);
        assert!(w.sky_dir()[2] > -0.9 && !w.sun_moved());
        w.move_sun();
        let there = w.camera.frame;
        let s = w.sky_dir();
        assert!(s[2] < -1.0 + 1e-9, "you look at it: {s:?}");
        // a step to the side and a turn: it is still the same point of the sky
        let sun = w.lights.sun.unwrap();
        w.camera.frame.m = there.m.mul(&boost([1.0, 0.0, 0.0], 0.01));
        assert!(w.sky_dir()[2] < -0.9999);
        // straight on or straight back, it stays ahead
        for way in [-1.0, 1.0] {
            w.camera.frame = there;
            for d in 0..30 {
                w.camera.frame.m = w.camera.frame.m.mul(&boost([0.0, 0.0, way], 1.0));
                w.camera.frame.rechart();
                let s = w.sky_dir();
                assert!(s.iter().all(|x| x.is_finite()));
                // going toward it is unstable: what is off grows like e^d
                if way > 0.0 || d < 10 {
                    assert!(s[2] < -1.0 + 1e-6, "{d} R {way}: {s:?}");
                }
            }
        }
        // at right angles to it, it falls behind as the old one does
        w.camera.frame = there;
        w.camera.frame.m = there
            .m
            .mul(&rot([0.0, 1.0, 0.0], std::f64::consts::FRAC_PI_2));
        for d in 1..=30 {
            w.camera.frame.m = w.camera.frame.m.mul(&boost([0.0, 0.0, -1.0], 1.0));
            w.camera.frame.rechart();
            let ahead = -w.sky_dir()[2];
            assert!((ahead + (d as f64).tanh()).abs() < 1e-6, "{d} R: {ahead}");
        }
        w.camera.frame = there;
        assert_eq!(w.lights.sun, Some(sun));
        w.move_sun();
        assert!(!w.sun_moved(), "looking at it puts it back");
        assert_eq!(w.lights.sun, None);
    }

    #[test]
    fn a_lamp_can_be_carried() {
        let mut w = small_branch(3.0);
        w.player.pitch = -0.5;
        run(&mut w, 1);
        press(&mut w, carry());
        assert!(!w.holds_lamp(), "there is no lamp to take");
        press(
            &mut w,
            FrameInput {
                toggle_lamp: true,
                ..Default::default()
            },
        );
        let stood = *w.lamps().next().expect("a lamp");
        press(&mut w, carry());
        assert!(w.holds_lamp());
        assert_eq!(w.lamps().count(), 0, "it is in your hand");
        assert_eq!(w.glows().len(), 1);
        // it comes along and shines from where you are
        let mut f = FrameInput::default();
        f.player.forward = 1.0;
        for _ in 0..240 {
            w.update(TICK_S, &f);
            w.sync_streamer();
        }
        let near = |w: &World| {
            // the beacon at home shines too
            let mut l = w.lights_camera(15);
            l.retain(|l| l.color == LAMP_COLOR);
            assert_eq!(l.len(), 1);
            hdist(&l[0].pos, &ORIGIN) * w.params.r_meters
        };
        assert!(near(&w) < 2.0, "it stayed {} m behind", near(&w));
        // a save made now has it where you are
        let saved = w.lamps_to_save();
        assert_eq!(saved.len(), 1);
        assert!(Position::new(saved[0].cell, saved[0].pos).dist(&w.body_pos()) < 0.01);
        // put down: on the bark you look at, not where it was
        press(&mut w, carry());
        assert!(!w.holds_lamp());
        let now = *w.lamps().next().expect("it stands again");
        let went = Position::new(now.cell, now.pos).dist(&Position::new(stood.cell, stood.pos));
        assert!(went * w.params.r_meters > 3.0);
        let off = w.query().sample(&Position::new(now.cell, now.pos)).unwrap();
        assert!(off.abs() * w.params.r_meters < 0.7);
        assert!(w.glows().is_empty());
    }

    /// With nothing to put it on it hangs in the air, and you can take it from there.
    #[test]
    fn a_lamp_hangs_in_the_air() {
        let mut w = small_branch(3.0);
        w.lights.held = true;
        w.player.pitch = 1.2;
        run(&mut w, 1);
        press(&mut w, carry());
        assert!(!w.holds_lamp());
        assert_eq!(w.lamps().count(), 1);
        press(&mut w, carry());
        assert!(w.holds_lamp(), "you looked straight at it");
        // the dead let go of it
        w.enqueue(Command::Damage {
            e: w.engine.body,
            amount: 1e9,
        });
        run(&mut w, 1);
        assert!(w.is_dead() && !w.holds_lamp());
        assert_eq!(w.lamps().count(), 1);
        // and a frozen world takes nothing
        run(&mut w, 200);
        assert!(!w.is_dead());
        w.time_scale = 0.0;
        press(&mut w, carry());
        assert!(!w.holds_lamp());
    }
}
