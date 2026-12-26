//! Limbs that were dug or built on, where the terrain around you doesn't show it.
//!
//! Outside the voxel range trees are drawn as tubes, which know nothing of holes, and thin
//! limbs keep theirs inside it as well. So the bark around a hole is left out of the tube,
//! and that patch becomes real ground. It lasts as long as ground is fine enough to show
//! the hole, for it gets coarser with the distance. Farther off the tube is whole again.
//!
//! **No gaps.** The tube is only cut once the ground there is on screen, and the ground
//! only goes once the whole tube is back.

use crate::edits::EditOp;
use crate::field::cells_near;
use crate::frame::Position;
use crate::lorentz::*;
use crate::params::SOLID_REACH;
use crate::solid::Solid;
use crate::tiling::*;
use std::collections::{HashMap, HashSet};

/// A stretch of limb: the index of its chain and that of its first point.
pub type Stretch = (usize, usize);

/// Where the tube of a stretch is open: balls (slot chart).
#[derive(Clone, Debug, PartialEq)]
pub struct Gap {
    pub stretch: Stretch,
    pub holes: Vec<(V4, f64)>,
}

impl Gap {
    /// How large (R) the faces of the tube are where it has holes.
    pub fn face(&self) -> f64 {
        self.holes
            .iter()
            .map(|h| face(h.1))
            .fold(f64::MAX, f64::min)
    }
    /// Whether a lump of `r` at `c` on the bark was dug away: it reaches into a hole, and
    /// all of it is where the terrain is drawn instead.
    pub fn swallows(&self, c: &V4, r: f64) -> bool {
        self.holes.iter().any(|(at, hole)| {
            let d = hdist(at, c);
            d < hole + 0.3 * r && d + r < hole + 2.0 * face(*hole)
        })
    }
}

/// The same for a single hole of radius `r`.
fn face(r: f64) -> f64 {
    r.clamp(0.015, 0.04)
}

/// Holes are drawn from as far as this many times their radius: the cubes that ground is
/// made of are a hundredth to a two-hundredth of the distance wide.
const SEEN_FROM: f64 = 150.0;
/// A cut is kept until one is this much farther away (R) than that.
const SLACK: f64 = 0.05;
/// Limbs thinner than this share of their distance keep their tube where there is terrain
/// (`tube_res` in hyper.gdshader).
const KEEPS_TUBE: f64 = 0.0625;
/// The terrain around the viewer counts as there this much (R) short of where it ends.
const SHORT: f64 = 0.03;
/// Edits this close together (R) count as one hole.
const TOGETHER: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// Too far away to be seen, or shown by the terrain around the viewer.
    Whole,
    /// The ground isn't there yet.
    Coming,
    Open,
    /// The tube isn't back yet.
    Closing,
}

/// A hole, or what was built.
#[derive(Debug)]
struct Hole {
    /// Where (slot chart).
    at: V4,
    /// How thick the limb is here (R).
    thick: f64,
    /// The radius (R) of the largest edit here, and all radii cubed.
    largest: f64,
    volume: f64,
    /// All edits here are within this distance (R).
    reach: f64,
}

/// Rounded up, so that it doesn't change with every scoop.
fn in_steps(r: f64) -> f64 {
    const STEP: f64 = 1.25;
    STEP.powf((r.ln() / STEP.ln() - 1e-6).ceil())
}

impl Hole {
    /// As large as this it looks from afar: scoops at one place add up, but not to more
    /// than the place they are in.
    fn size(&self) -> f64 {
        in_steps(self.volume.cbrt().clamp(self.largest, self.reach))
    }
    /// The ball around `at` that all of it is in.
    fn radius(&self) -> f64 {
        in_steps(self.reach)
    }
}

#[derive(Debug)]
struct Cut {
    stretch: Stretch,
    /// The piece of its tree that it is in.
    piece: usize,
    holes: Vec<Hole>,
    /// What the tube leaves out: all holes but those whose ground isn't there yet.
    open: Vec<(V4, f64)>,
    state: State,
}

impl Cut {
    /// Whether one of its holes can be seen from `at`, and the terrain that there is up to
    /// `range` doesn't show it.
    fn needed(&self, at: &V4, range: f64, sight: f64) -> bool {
        let kept = matches!(self.state, State::Coming | State::Open);
        let slack = if kept { SLACK } else { 0.0 };
        self.holes.iter().any(|h| {
            let d = hdist(at, &h.at);
            let shown = d + SHORT < range && h.thick > (d + SHORT) * KEEPS_TUBE;
            d < (SEEN_FROM * h.size()).min(sight) + slack && !shown
        })
    }
    fn wanted(&self) -> impl Iterator<Item = (V4, f64)> + '_ {
        self.holes.iter().map(|h| (h.at, h.radius()))
    }
    /// Whether it needs ground that may not be there yet.
    fn waits(&self) -> bool {
        match self.state {
            State::Coming => true,
            State::Open => !self.wanted().eq(self.open.iter().copied()),
            State::Whole | State::Closing => false,
        }
    }
    /// The balls that the ground has to fill: more than all faces that are left out.
    fn ground(&self) -> impl Iterator<Item = (V4, f64)> + '_ {
        self.holes
            .iter()
            .map(|h| (h.at, h.radius() + 2.0 * face(h.radius())))
    }
}

/// All cuts in the trees that are loaded, by slot and capsule.
#[derive(Default)]
pub struct Cuts {
    trees: HashMap<Cell, HashMap<u32, Cut>>,
    /// Where they were looked at from, and how far the terrain went.
    from: Option<(Position, f64)>,
    dirty: bool,
}

impl Cuts {
    pub fn clear(&mut self) {
        *self = Cuts::default();
    }

    /// Note what `ops` do to a tree. Returns whether that is anything.
    pub fn add(&mut self, t: &Solid, ops: &[EditOp]) -> bool {
        if t.pieces.is_empty() {
            return false;
        }
        let mut any = false;
        for op in ops {
            let at = Position::new(op.cell, op.center);
            if at.dist(&Position::new(t.slot, t.root)) > SOLID_REACH + 0.6 + op.radius {
                continue;
            }
            let c = at.in_chart(t.slot);
            let mut hit: Vec<u32> = vec![];
            for cell in cells_near(op.cell, &op.center, op.radius) {
                let caps = t.by_cell().get(&cell).into_iter().flat_map(|h| &h.caps);
                // what is all inside the wood opens nothing
                let opens = |&&i: &&u32| {
                    let cap = &t.caps[i as usize];
                    let relief = 0.03 * cap.r0.max(cap.r1);
                    cap.sdf(&c).abs() < op.radius + relief
                };
                hit.extend(caps.filter(opens));
            }
            hit.sort_unstable();
            hit.dedup();
            for i in hit {
                let cap = &t.caps[i as usize];
                let cuts = self.trees.entry(t.slot).or_default();
                let cut = cuts.entry(i).or_insert_with(|| Cut {
                    stretch: t.stretch(i as usize),
                    piece: t.piece_of[i as usize] as usize,
                    holes: vec![],
                    open: vec![],
                    state: State::Whole,
                });
                let near = |h: &&mut Hole| hdist(&h.at, &c) < TOGETHER;
                let hole = match cut.holes.iter_mut().find(near) {
                    Some(h) => h,
                    None => {
                        cut.holes.push(Hole {
                            at: c,
                            thick: f64::MAX,
                            largest: 0.0,
                            volume: 0.0,
                            reach: 0.0,
                        });
                        cut.holes.last_mut().unwrap()
                    }
                };
                hole.largest = hole.largest.max(op.radius);
                hole.volume += op.radius.powi(3);
                hole.reach = hole.reach.max(hdist(&hole.at, &c) + op.radius);
                hole.thick = hole.thick.min(cap.thinnest(&c, op.radius));
                any = true;
            }
        }
        self.dirty |= any;
        any
    }

    pub fn forget(&mut self, slot: Cell) {
        self.trees.remove(&slot);
    }

    fn all(&self) -> impl Iterator<Item = &Cut> {
        self.trees.values().flat_map(|t| t.values())
    }

    /// Look at them from `here`, where terrain is shown out to `range`. `missing` tells in
    /// which cells there is ground that isn't on screen yet, if that is known already, and
    /// `whole` whether the tube on screen has this stretch of this piece of a tree. Returns
    /// whether anything changed.
    pub fn update(
        &mut self,
        here: Position,
        range: f64,
        sight: f64,
        missing: impl FnOnce() -> Option<HashSet<Cell>>,
        whole: impl Fn(Cell, usize, Stretch) -> bool,
    ) -> bool {
        if self.trees.is_empty() {
            return false;
        }
        let moved = self
            .from
            .is_none_or(|f| f.0.dist(&here) > 0.01 || f.1 != range);
        if !self.dirty && !moved && self.settled() {
            return false;
        }
        (self.dirty, self.from) = (false, Some((here, range)));
        let coming = self.all().any(|c| c.waits());
        let missing = if coming { missing() } else { None };
        let mut changed = false;
        for (slot, cuts) in &mut self.trees {
            let at = here.in_chart(*slot);
            for cut in cuts.values_mut() {
                let needed = cut.needed(&at, range, sight);
                let there = cut.waits() && {
                    let mut cells = cut.ground().flat_map(|b| cells_near(*slot, &b.0, b.1));
                    missing
                        .as_ref()
                        .is_some_and(|m| cells.all(|c| !m.contains(&c)))
                };
                let state = match cut.state {
                    State::Whole if needed => State::Coming,
                    State::Coming if !needed => State::Whole,
                    State::Coming if there => State::Open,
                    State::Open if !needed => State::Closing,
                    // the ground is still there
                    State::Closing if needed => State::Open,
                    State::Closing if whole(*slot, cut.piece, cut.stretch) => State::Whole,
                    same => same,
                };
                changed |= state != cut.state;
                cut.state = state;
                if state == State::Open && there {
                    cut.open = cut.wanted().collect();
                    changed = true;
                }
            }
        }
        changed
    }

    /// Whether nothing waits for the ground or for a tube.
    pub fn settled(&self) -> bool {
        !self.dirty && self.all().all(|c| c.state != State::Closing && !c.waits())
    }

    /// The balls that have to be real ground, however far away, each in the charts of all
    /// cells it reaches into.
    pub fn ground(&self) -> Vec<(Cell, V4, f64)> {
        let mut out = vec![];
        for (slot, cuts) in &self.trees {
            for cut in cuts.values().filter(|c| c.state != State::Whole) {
                for (at, r) in cut.ground() {
                    let cells = cells_near(*slot, &at, r).into_iter();
                    out.extend(cells.map(|c| (c, chart_map(*slot, c).apply(&at), r)));
                }
            }
        }
        out
    }

    /// Whether a tree has cuts to be seen, so that it has to be drawn piece by piece.
    pub fn on(&self, slot: Cell) -> bool {
        let cuts = self.trees.get(&slot);
        cuts.is_some_and(|t| t.values().any(|c| c.state != State::Whole))
    }

    /// What the tubes of a piece leave out, in order.
    pub fn left_out(&self, slot: Cell, piece: usize) -> Vec<Gap> {
        let cuts = self.trees.get(&slot).into_iter().flat_map(|t| t.values());
        let open = cuts.filter(|c| c.piece == piece && c.state == State::Open);
        let mut out: Vec<Gap> = open
            .map(|c| Gap {
                stretch: c.stretch,
                holes: c.open.clone(),
            })
            .collect();
        out.sort_unstable_by_key(|g| g.stretch);
        out
    }

    /// Every cut: its slot, piece and stretch, and where its ground is.
    #[cfg(test)]
    pub fn each(&self) -> impl Iterator<Item = (Cell, usize, Stretch, Vec<(V4, f64)>)> + '_ {
        self.trees.iter().flat_map(|(slot, t)| {
            let cuts = t.values();
            cuts.map(|c| (*slot, c.piece, c.stretch, c.ground().collect()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::EditMode;
    use crate::params::WorldParams;
    use crate::solid::spawn_slot;
    use crate::tree::generate;

    const RANGE: f64 = 0.2;

    /// The limb nearest to being this thick, with a hole of this radius in it: whether it
    /// is to be cut, looked at from `d` away.
    fn cut_from(thick: f64, radius: f64, d: f64) -> bool {
        let t = generate(&WorldParams::default(), spawn_slot());
        let off = |c: &&crate::solid::Capsule| (c.r0 - thick).abs();
        let cap = *t
            .caps
            .iter()
            .min_by(|a, b| off(a).total_cmp(&off(b)))
            .unwrap();
        let at = exp_map(&cap.a, &cap.n0, cap.r0);
        let (cell, m) = locate(t.slot, &at);
        let mut cuts = Cuts::default();
        let op = EditOp::ball(cell, m.apply(&at), radius, EditMode::Dig);
        assert!(cuts.add(&t, &[op]));
        let from = exp_map(&cap.a, &cap.n0, cap.r0 + d);
        for _ in 0..3 {
            let all_there = || Some(HashSet::new());
            let here = Position::new(t.slot, from);
            cuts.update(here, RANGE, 5.0, all_there, |_, _, _| false);
        }
        assert!(cuts.settled());
        cuts.on(t.slot)
    }

    /// A lump that was dug away goes, and one beside the hole or too large for it stays.
    #[test]
    fn a_dug_lump_is_gone_from_afar_too() {
        let at = to_h(0.2, 0.1, 1.1);
        let gap = Gap {
            stretch: (0, 0),
            holes: vec![(at, 0.01)],
        };
        let along = complete_basis(&at, &[])[0];
        let gone = |d: f64, r: f64| gap.swallows(&exp_map(&at, &along, d), r);
        assert!(gone(0.0, 0.01) && gone(0.009, 0.01) && gone(0.012, 0.012));
        assert!(!gone(0.02, 0.01), "it is beside the hole");
        assert!(!gone(0.0, 0.06), "it is larger than the ground there");
    }

    #[test]
    fn limbs_are_cut_where_a_hole_would_be_missing() {
        // the terrain around you shows holes in a trunk
        assert!(!cut_from(0.3, 0.004, 0.5 * RANGE));
        // farther off it doesn't
        assert!(cut_from(0.3, 0.004, 1.5 * RANGE));
        // and still farther nobody could see this one
        assert!(!cut_from(0.3, 0.004, 4.0 * RANGE));
        assert!(cut_from(0.3, 0.04, 4.0 * RANGE));
        // a thin limb keeps its tube near you too, and would show it in the hole
        assert!(cut_from(0.004, 0.002, 0.5 * RANGE));
        assert!(!cut_from(0.004, 0.0002, 0.5 * RANGE));
    }

    /// Where the shader draws the tube, a hole is cut into it, even if the limb is thicker a
    /// little way on (`tube_res` in hyper.gdshader).
    #[test]
    fn a_limb_that_tapers_is_judged_by_where_the_hole_is() {
        let t = generate(&WorldParams::default(), spawn_slot());
        let mut tapering = 0;
        for cap in t.caps.iter().filter(|c| c.r0.max(c.r1) > 0.008) {
            let (thin, s) = if cap.r0 < cap.r1 {
                (cap.r0, 0.0)
            } else {
                (cap.r1, cap.len)
            };
            // as near as the tube is still seen
            let d = 1.02 * thin / KEEPS_TUBE;
            if d + SHORT >= RANGE || cap.r0.max(cap.r1) < 1.1 * (d + SHORT) * KEEPS_TUBE {
                continue;
            }
            tapering += 1;
            let ax = exp_map(&cap.a, &cap.t0, s);
            let up = snorm(&tangent_at(&ax, &cap.n0));
            let at = exp_map(&ax, &up, thin);
            let (cell, m) = locate(t.slot, &at);
            let mut cuts = Cuts::default();
            cuts.add(
                &t,
                &[EditOp::ball(cell, m.apply(&at), 0.003, EditMode::Dig)],
            );
            let here = Position::new(t.slot, exp_map(&ax, &up, thin + d));
            cuts.update(here, RANGE, 5.0, || Some(HashSet::new()), |_, _, _| false);
            assert!(cuts.on(t.slot), "{} thick there, {} away", thin, d);
        }
        assert!(tapering > 5, "only {tapering} limbs taper so");
    }

    /// All scoops of a hole are left out of the tube, also those beside the first one, and
    /// a pit dug in many small bites is no larger than it is.
    #[test]
    fn a_hole_is_as_large_as_all_its_scoops() {
        let t = generate(&WorldParams::default(), spawn_slot());
        let cap = t.caps.iter().max_by(|a, b| a.r0.total_cmp(&b.r0)).unwrap();
        let holes = |ops: &[(f64, f64, f64)]| {
            let mut cuts = Cuts::default();
            for &(along, up, r) in ops {
                let ax = exp_map(&cap.a, &cap.t0, 0.05 + along);
                let q = exp_map(&ax, &snorm(&tangent_at(&ax, &cap.n0)), cap.r0 + up);
                let (cell, m) = locate(t.slot, &q);
                cuts.add(&t, &[EditOp::ball(cell, m.apply(&q), r, EditMode::Dig)]);
            }
            let all = cuts.all().flat_map(|c| c.wanted().collect::<Vec<_>>());
            (exp_map(&cap.a, &cap.t0, 0.05), all.collect::<Vec<_>>())
        };
        // two small scoops side by side
        let (ax, beside) = holes(&[(0.0, 0.0, 0.0015), (0.009, 0.0, 0.0015)]);
        let far = exp_map(&ax, &tangent_at(&ax, &cap.t0), 0.0104);
        let far = exp_map(&far, &snorm(&tangent_at(&far, &cap.n0)), cap.r0);
        assert!(beside.iter().any(|h| hdist(&h.0, &far) < h.1));
        // a brush of 24 m that takes 0.35 m at a time
        let bites = (0..100).map(|i| (0.0, 0.012 - 0.000175 * i as f64, 0.012));
        let (_, pit) = holes(&bites.collect::<Vec<_>>());
        assert!(pit.iter().all(|h| h.1 < 0.03), "{pit:?}");
    }

    /// A new hole beside one that is open already waits for its own ground.
    #[test]
    fn a_growing_hole_is_cut_when_its_ground_is_there() {
        let t = generate(&WorldParams::default(), spawn_slot());
        let widest = |c: &&crate::solid::Capsule| c.r0;
        let cap = *t
            .caps
            .iter()
            .max_by(|a, b| widest(a).total_cmp(&widest(b)))
            .unwrap();
        let dig = |around: f64| {
            let side = lin(&cap.n0, around.cos(), &cap.m0, around.sin());
            let at = exp_map(&cap.a, &side, cap.r0);
            let (cell, m) = locate(t.slot, &at);
            (at, EditOp::ball(cell, m.apply(&at), 0.01, EditMode::Dig))
        };
        let mut cuts = Cuts::default();
        let here = Position::new(t.slot, exp_map(&cap.a, &cap.n0, cap.r0 + 1.0));
        let look = |cuts: &mut Cuts, ground: bool| {
            let missing = || ground.then(HashSet::new);
            cuts.update(here, RANGE, 5.0, missing, |_, _, _| false);
        };
        let open = |cuts: &Cuts, at: &V4| {
            let mut gaps = (0..t.pieces.len()).flat_map(|p| cuts.left_out(t.slot, p));
            gaps.any(|g| g.holes.iter().any(|h| hdist(&h.0, at) < 1e-6))
        };
        let (first, op) = dig(0.0);
        cuts.add(&t, &[op]);
        (0..3).for_each(|_| look(&mut cuts, true));
        assert!(cuts.settled() && open(&cuts, &first));
        let (second, op) = dig(0.1);
        cuts.add(&t, &[op]);
        (0..3).for_each(|_| look(&mut cuts, false));
        assert!(!cuts.settled());
        assert!(open(&cuts, &first) && !open(&cuts, &second));
        look(&mut cuts, true);
        assert!(cuts.settled() && open(&cuts, &second));
    }

    /// Its ground stays until the whole tube is on screen again.
    #[test]
    fn ground_goes_after_the_tube_is_back() {
        let t = generate(&WorldParams::default(), spawn_slot());
        let cap = t.caps.iter().max_by(|a, b| a.r0.total_cmp(&b.r0)).unwrap();
        let at = exp_map(&cap.a, &cap.n0, cap.r0);
        let (cell, m) = locate(t.slot, &at);
        let mut cuts = Cuts::default();
        cuts.add(
            &t,
            &[EditOp::ball(cell, m.apply(&at), 0.004, EditMode::Dig)],
        );
        let look = |cuts: &mut Cuts, d: f64, tube: bool| {
            let here = Position::new(t.slot, exp_map(&cap.a, &cap.n0, cap.r0 + d));
            for _ in 0..4 {
                let all_there = || Some(HashSet::new());
                cuts.update(here, RANGE, 5.0, all_there, |_, _, _| tube);
            }
        };
        look(&mut cuts, 0.4, false);
        assert!(cuts.settled() && !cuts.ground().is_empty());
        look(&mut cuts, 2.0, false);
        assert!(!cuts.settled() && !cuts.ground().is_empty());
        let gaps = |p| cuts.left_out(t.slot, p).len();
        assert_eq!((0..t.pieces.len()).map(gaps).sum::<usize>(), 0);
        look(&mut cuts, 2.0, true);
        assert!(cuts.settled() && cuts.ground().is_empty() && !cuts.on(t.slot));
    }

    /// Scoops at one place add up; a tunnel is not one large hole.
    #[test]
    fn many_small_holes_are_seen_from_as_far_as_they_are_large() {
        let hole = |volume: f64, reach: f64| Hole {
            at: ORIGIN,
            thick: 0.1,
            largest: 0.001,
            volume,
            reach,
        };
        let is = |h: Hole, r: f64| (1.0..=1.2501).contains(&(h.size() / r));
        assert!(is(hole(1e-9, 0.001), 0.001));
        assert!(is(hole(1000.0 * 1e-9, 0.011), 0.01));
        // the same few steps of wood, scooped away again and again
        assert!(is(hole(1e-3, 0.011), 0.011));
    }
}
