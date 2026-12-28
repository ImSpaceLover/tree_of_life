//! The terrain's signed distance field: a smooth union of the solids' tapered
//! capsules, with bark relief, and the player's edits baked into grid values on top
//! (see `bake`).
//!
//! Each cell gets a cached `CellField` holding every capsule that can affect it,
//! already transformed into the cell's chart, and its baked edits, so evaluation is
//! cheap and can run on worker threads.

use crate::bake::{Baker, CellEdits};
use crate::bark;
use crate::edits::EditOp;
use crate::features::{self, smin, Feature, Shaped, Stuff};
use crate::fruits::{is_ripe, Body};
use crate::lorentz::*;
use crate::materials::{self, Makeup, Tally};
use crate::params::SLOT;
use crate::shine::Shine;
use crate::solid::{Capsule, CapsuleKind, Grain, Solid};
use crate::tiling::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

/// Largest smooth-union radius (R).
pub const BLEND: f64 = 0.04;
/// The tube shader's bark pattern darkens by 0.8..1.0; voxel bark takes its average.
pub const TUBE_BARK_SHADE: f32 = 0.9;
/// Voxels up to this size (m) show pockets of resin; on larger ones they would flicker.
const FINE_VOXEL_M: f64 = 2.0;
/// Value returned far from everything.
pub const FAR: f64 = 4.0;

/// How far from each other two chains of radius `r` start to melt together.
#[inline]
fn blend_width(r: f64) -> f64 {
    (0.35 * r).clamp(0.002, BLEND)
}

#[derive(Clone, Debug, Default)]
pub struct CellField {
    pub cell: Cell,
    pub caps: Vec<Capsule>,
    pub features: Vec<Feature>,
    /// The player's edits, baked (None where there are none).
    pub edits: Option<Arc<CellEdits>>,
    pub makeup: Makeup,
    /// What shines on each tree in here.
    pub shine: Vec<(Cell, Arc<Shine>)>,
    /// What hangs here. It is not ground: only who moves about asks for it.
    pub fruits: Vec<Body>,
}

/// So much ground under a mushroom has to be left, and so much room above it (R).
const STEM: f64 = 0.0008;

/// See [`CellField::look`].
#[derive(Default)]
pub struct Looks {
    /// None where there is no branch.
    pub color: Option<[f32; 3]>,
    pub what: materials::Id,
    /// How deep it lies in the generated terrain (R).
    pub depth: f64,
    /// Whose slot's tree it is on.
    pub tree: Option<Cell>,
    /// Whether it is ridged bark, on which moss and lichen grow. The shader draws all that.
    pub ridges: bool,
    /// Where it is on the nearest branch, if that has such bark anywhere.
    pub on_bark: Option<OnBark>,
}

/// A place on a branch, in the coordinates that its bark is drawn in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnBark {
    pub chain: u64,
    /// How far along it, in radii of its thickest part.
    pub along: f64,
    /// The same, but in the radius that it has at each place on the way.
    pub run: f64,
    /// How far around it, in whole turns.
    pub turn: f64,
    /// Its radius there (R).
    pub r: f64,
}

/// What is known of a point of the generated terrain.
pub struct Spot<'a> {
    /// How deep it lies (R) in what grew, holes and resin aside; negative outside.
    pub depth: f64,
    /// The nearest capsule, and the radius of its branch there.
    near: Option<(&'a Capsule, f64)>,
    /// Whether it is in the heart of some branch.
    heart: bool,
    burl: bool,
    /// See `Shaped::resin`.
    resin: f64,
}

impl CellField {
    /// Signed distance at `p`, given in this cell's chart: exact where nothing was
    /// edited, blended from the baked grid values near edits.
    pub fn eval(&self, p: &V4) -> f64 {
        if let Some(e) = &self.edits {
            if let Some(f) = e.blend(p, |q| self.eval_base(q)) {
                return f;
            }
        }
        self.eval_base(p)
    }
    /// A field with `ops` baked on a grid of `level` (for tests and tools).
    pub fn baked(
        cell: Cell,
        caps: Vec<Capsule>,
        ops: &[EditOp],
        level: u8,
        band: f64,
    ) -> CellField {
        let mut f = CellField {
            cell,
            caps,
            ..Default::default()
        };
        let mut e = CellEdits::new(level);
        for op in ops {
            e.bake_op(&f, cell, op, band, None);
        }
        f.edits = (e.bricks() > 0).then(|| Arc::new(e));
        f
    }
    /// The value at grid point (i, j, k) of the baked grid, if an edit set it.
    #[inline]
    pub fn edited_at(&self, i: u32, j: u32, k: u32) -> Option<f64> {
        self.edits.as_ref()?.get(i, j, k)
    }
    /// How far (R) the nearest fruit or flower is.
    pub fn to_fruit(&self, p: &V4) -> f64 {
        let far = self.fruits.iter().map(|f| f.sdf(p));
        far.fold(FAR, f64::min)
    }
    /// How far the nearest ripe fruit is.
    pub fn to_ripe(&self, p: &V4) -> f64 {
        let ripe = self.fruits.iter().filter(|f| is_ripe(f.kind));
        ripe.map(|f| f.sdf(p)).fold(FAR, f64::min)
    }
    /// The generated terrain at `p`, before any edits.
    pub fn eval_base(&self, p: &V4) -> f64 {
        self.eval_each(p, |_, _, _| ()).f
    }
    /// The same, showing `see` each capsule, the distance to its axis and its radius.
    #[inline]
    fn eval_each<'a>(&'a self, p: &V4, mut see: impl FnMut(&'a Capsule, f64, f64)) -> Shaped {
        let mut f = FAR;
        // the branch at hand, if it is one shape: its distance, and how far it melts
        let mut whole: Option<(u64, f64, f64)> = None;
        for c in &self.caps {
            let Some((d, t)) = c.reach(p) else {
                continue;
            };
            let r = c.radius_at(t);
            see(c, d, r);
            let mut g = d - r;
            if g > f + BLEND {
                continue;
            }
            if g < 0.05 + 0.1 * r && c.kind == CapsuleKind::Tube {
                let (a, th) = c.on_bark(p, t);
                g -= r * bark::relief(&c.grain, a, th, r, g / r);
            }
            if !c.joined() {
                f = smin(f, g, blend_width(r));
                continue;
            }
            match whole {
                Some((chain, least, _)) if chain == c.chain && least <= g => continue,
                Some((chain, least, wide)) if chain != c.chain => f = smin(f, least, wide),
                _ => (),
            }
            whole = Some((c.chain, g, blend_width(r)));
        }
        let f = whole.map_or(f, |(_, least, wide)| smin(f, least, wide));
        if self.features.is_empty() {
            return Shaped::plain(f);
        }
        features::shape(&self.features, p, f)
    }
    /// What the generated terrain is like at `p`.
    pub fn spot(&self, p: &V4) -> Spot<'_> {
        let mut near: Option<(f64, &Capsule, f64)> = None;
        let mut heart = false;
        let f = self.eval_each(p, |c, d, r| {
            if near.is_none_or(|n| d - r < n.0) {
                near = Some((d - r, c, r));
            }
            // a plane has no axis
            heart |= c.kind != CapsuleKind::Plane && d < c.grain.heart * self.makeup.heart(r);
        });
        Spot {
            depth: -f.whole,
            near: near.map(|(_, c, r)| (c, r)),
            heart,
            burl: f.burl,
            resin: f.resin,
        }
    }
    /// What the generated terrain is made of at `p`, a point of this cell.
    pub fn grown(&self, p: &V4) -> materials::Id {
        self.grown_at(p, &self.spot(p), 0.0)
    }
    /// The same for a surface known to `blur` (R): that much deeper still counts as
    /// bark, and pockets too small for it are left out.
    fn grown_at(&self, p: &V4, s: &Spot, blur: f64) -> materials::Id {
        if s.resin < 0.0 {
            return materials::RESIN;
        }
        let small = blur == 0.0;
        if small && self.pocket(p, s) < 0.0 {
            return materials::RESIN;
        }
        self.wood_at(s, blur)
    }
    /// How far (R) it is to the pocket of resin around `p`, below 0 inside.
    fn pocket(&self, p: &V4, s: &Spot) -> f64 {
        let deep = self.makeup.too_deep_for_resin(s.depth);
        if deep >= 0.0 {
            return FAR;
        }
        let resin = s.near.map_or(0.0, |(c, _)| c.grain.resin);
        self.makeup.pocket(self.cell, p, resin).max(deep)
    }
    /// How far (R) it is from `p` to what you can see through: below 0 it is in there,
    /// just where [`CellField::material`] is clear.
    pub fn clear(&self, p: &V4) -> f64 {
        if !materials::ALL[materials::RESIN].clear || self.packed(p) {
            return FAR;
        }
        let s = self.spot(p);
        s.resin.min(self.pocket(p, &s))
    }
    /// How much resin there is where its wood has the most: see `Grain::resin`.
    pub fn most_resin(&self) -> f64 {
        (self.caps.iter()).fold(0.0, |most: f64, c| most.max(c.grain.resin))
    }
    /// Whether resin that ran down reaches into the ball of radius `r` around `mid`.
    pub fn resin_ran(&self, mid: &V4, r: f64) -> bool {
        let ran = |f: &Feature| f.stuff == Stuff::Resin && f.sdf(mid) < r;
        self.features.iter().any(ran)
    }
    /// Whether something clear may have a wall within the part `lo` to `hi` of this cell,
    /// all of it ground that is at least `deep` (R) down. `around` is a ball around it.
    pub fn clear_across(&self, lo: [f64; 3], hi: [f64; 3], deep: f64, around: (&V4, f64)) -> bool {
        if !materials::ALL[materials::RESIN].clear {
            return false;
        }
        let (mid, r) = around;
        // this deep, resin that ran down is only where it is that thick itself
        self.resin_ran(mid, r - deep + features::RUN)
            || self.makeup.too_deep_for_resin(deep) < 0.0
                && self
                    .makeup
                    .pocket_across(self.cell, lo, hi, self.most_resin())
    }
    /// The material at a place like `s`, resin aside.
    fn wood_at(&self, s: &Spot, blur: f64) -> materials::Id {
        let bark = match s.near {
            Some((c, _)) if c.kind == CapsuleKind::Plane => self.makeup.bark_depth(1.0),
            Some((_, r)) => self.makeup.bark_depth(r),
            None => 0.0,
        };
        if s.depth < bark + blur {
            materials::BARK
        } else if s.burl {
            materials::BURL
        } else if s.heart {
            materials::HEARTWOOD
        } else {
            materials::WOOD
        }
    }
    /// What the terrain is made of at `p`, a point of this cell, edits included.
    pub fn material(&self, p: &V4) -> materials::Id {
        if self.packed(p) {
            materials::PACKED
        } else {
            self.grown(p)
        }
    }
    /// Whether voxels of this size (R) are small enough to show pockets of resin.
    pub fn shows_resin(&self, voxel: f64) -> bool {
        voxel * self.makeup.r_meters <= FINE_VOXEL_M
    }
    /// Whether what is at `p` was filled in.
    fn packed(&self, p: &V4) -> bool {
        let edits = self.edits.as_ref();
        edits.is_some_and(|e| e.packed(p, |q| self.eval_base(q)))
    }
    /// What the surface looks like at `p`, a point of this cell, on voxels of the size
    /// `voxel` (R).
    pub fn look(&self, p: &V4, voxel: f64) -> Looks {
        self.look_past(p, voxel, false)
    }
    /// The same. If `past` what is clear, it is what lies behind that.
    pub fn look_past(&self, p: &V4, voxel: f64, past: bool) -> Looks {
        let s = self.spot(p);
        // a coarse surface lies off the true one: bark nobody dug must stay bark
        let fine = self.shows_resin(voxel);
        let mut what = if self.packed(p) {
            materials::PACKED
        } else if past {
            self.wood_at(&s, if fine { 0.0 } else { voxel })
        } else {
            self.grown_at(p, &s, if fine { 0.0 } else { voxel })
        };
        // nor is bark ever thinner than a voxel, which on a thin branch it may be
        if s.depth < voxel
            && matches!(
                what,
                materials::WOOD | materials::HEARTWOOD | materials::BURL
            )
        {
            what = materials::BARK;
        }
        let color = match (what, s.near) {
            (materials::BARK, near) => near.map(|(c, r)| self.bark_color(p, c, r)),
            _ => Some(materials::ALL[what].color),
        };
        let tree = s.near.map_or(0, |(c, _)| c.shine as usize);
        // nothing grows on the wall behind a pocket
        let bare = past && s.depth > voxel;
        let ridged = s.near.filter(|n| n.0.grain.ridges);
        Looks {
            color,
            what,
            depth: s.depth,
            tree: self.shine.get(tree).map(|t| t.0),
            ridges: ridged.is_some() && what == materials::BARK && !bare,
            on_bark: ridged.map(|(c, _)| Self::place(c, p)),
        }
    }
    fn place(c: &Capsule, p: &V4) -> OnBark {
        let t = c.reach(p).map_or(0.0, |r| r.1);
        let (along, th) = c.on_bark(p, t);
        OnBark {
            chain: c.chain,
            along,
            run: c.run_at(along),
            turn: th / std::f64::consts::TAU,
            r: c.radius_at(t),
        }
    }
    /// Where `p` is on the branch `chain`, although another may be nearer.
    pub fn on_chain(&self, p: &V4, chain: u64) -> Option<OnBark> {
        let caps = self.caps.iter().filter(|c| c.chain == chain);
        let off = |c: &Capsule| c.reach(p).map(|(d, t)| d - c.radius_at(t));
        caps.filter_map(|c| Some((off(c)?, c)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, c)| Self::place(c, p))
    }
    /// Whether a mushroom that grew at `at`, with `up` away from the ground, is still
    /// there: nobody dug the ground from under it, buried it or filled in ground there.
    pub fn stands(&self, at: &V4, up: &V4) -> bool {
        self.edits.is_none()
            || self.eval(&exp_map(at, up, -STEM)) < 0.0
                && self.eval(&exp_map(at, up, STEM)) > 0.0
                && !self.packed(at)
    }
    /// Bark color at `p`, on a branch of radius `r`: that of its tube mesh (its radius
    /// and the solid's tint). Ridges are left to the shader, which draws them on both;
    /// plates it draws on tubes only, so voxels get their average.
    fn bark_color(&self, p: &V4, c: &Capsule, r: f64) -> [f32; 3] {
        if c.kind != CapsuleKind::Tube {
            return self.patch_color(p, &c.grain);
        }
        let shade = if c.grain.ridges { 1.0 } else { TUBE_BARK_SHADE };
        crate::mesh::bark_color(r, &c.grain).map(|x| x * shade)
    }
    /// Large smooth shapes are checkered, about a tenth of R to a patch, or nothing on
    /// them would show how far you go.
    fn patch_color(&self, p: &V4, grain: &Grain) -> [f32; 3] {
        let [u, v, w] = to_half(p);
        let odd = [u, v, w.log2()]
            .iter()
            .fold(0, |n, x| n + (x * 8.0).floor() as i64)
            .rem_euclid(2);
        let k = if odd == 1 { 1.25 } else { 0.8 };
        let tint = grain.tint * k;
        crate::mesh::bark_color(1.0, &Grain { tint, ..*grain })
    }
    /// The least and the most `eval_base` can be within `radius` of `p`.
    ///
    /// Moving by `radius` changes a capsule's distance by at most `radius` (times
    /// the slope of its taper), bark by its amplitude; blending only ever lowers
    /// the field, more when its parts are lower or its width is larger, so blending
    /// the lowest values with the largest widths gives the least.
    pub fn bounds(&self, p: &V4, radius: f64) -> (f64, f64) {
        let (mut lo, mut hi) = (FAR, FAR);
        let mut whole: Option<(u64, f64, f64)> = None;
        for c in &self.caps {
            let r = c.r0.max(c.r1);
            let taper = (c.r1 - c.r0) / c.len.max(1e-9);
            let slack = radius * (1.0 + taper * taper).sqrt();
            let (out, deep) = bark::most(&c.grain);
            let (d, t, _) = c.closest(p);
            let play = c.play(d + radius, r);
            let g = d - c.radius_at(t);
            let least = g - slack - r * out - play;
            hi = hi.min(g + slack + r * deep + play);
            if !c.joined() {
                lo = smin(lo, least, blend_width(r));
                continue;
            }
            let wide = blend_width(r);
            whole = Some(match whole {
                Some((chain, l, w)) if chain == c.chain => (chain, l.min(least), w.max(wide)),
                before => {
                    if let Some((_, l, w)) = before {
                        lo = smin(lo, l, w);
                    }
                    (c.chain, least, wide)
                }
            });
        }
        let most = (whole.map_or(lo, |(_, l, w)| smin(lo, l, w)), hi);
        features::bounds(&self.features, p, radius, most)
    }
}

/// The cells whose boxes come within `radius` of `p` (given in the chart of `c0`).
pub fn cells_near(c0: Cell, p: &V4, radius: f64) -> Vec<Cell> {
    let (start, m) = locate(c0, p);
    let ph = to_half(&m.apply(p));
    cells_from(c0, p, |n| cell_dist(ph, start, n) < radius)
}

/// The cell `p` is in (given in the chart of `c0`) and all that `wanted` ones lead to
/// from there, nearest neighbours first.
pub fn cells_from(c0: Cell, p: &V4, wanted: impl Fn(Cell) -> bool) -> Vec<Cell> {
    let (start, _) = locate(c0, p);
    let mut seen: HashSet<Cell> = HashSet::new();
    let mut out = vec![];
    let mut queue = VecDeque::new();
    seen.insert(start);
    queue.push_back(start);
    while let Some(c) = queue.pop_front() {
        out.push(c);
        let mut nb: Vec<Cell> = vec![c.parent()];
        for a in -1..=1 {
            for b in -1..=1 {
                if a != 0 || b != 0 {
                    nb.push(c.offset(a, b));
                }
            }
        }
        for a in 0..2 {
            for b in 0..2 {
                nb.push(Cell::new(2 * c.i + a, 2 * c.j + b, c.k - 1));
            }
        }
        for n in nb {
            if seen.insert(n) && wanted(n) {
                queue.push_back(n);
            }
        }
        if out.len() > 4000 {
            break;
        }
    }
    out
}

/// What grew in `cell`, in its chart, with no edits.
fn grown_in(
    by_cell: &HashMap<Cell, Vec<Cell>>,
    solids: &HashMap<Cell, Arc<Solid>>,
    cell: Cell,
    makeup: Makeup,
) -> CellField {
    let mut f = CellField {
        cell,
        makeup,
        ..Default::default()
    };
    let slot = block_of(cell, SLOT);
    if let Some((t, whole)) = solids.get(&slot).and_then(|t| Some((t, t.whole()?))) {
        f.caps = vec![whole.transformed(&chart_map(slot, cell))];
        f.shine = vec![(slot, t.shine.clone())];
        return f;
    }
    for slot in by_cell.get(&cell).into_iter().flatten() {
        let Some(t) = solids.get(slot) else {
            continue;
        };
        let m = chart_map(*slot, cell);
        let Some(here) = t.by_cell().get(&cell) else {
            continue;
        };
        let shine = f.shine.len() as u32;
        let cap = |i: &u32| {
            let mut c = t.caps[*i as usize].transformed(&m);
            c.shine = shine;
            c
        };
        f.caps.extend(here.caps.iter().map(cap));
        f.shine.push((*slot, t.shine.clone()));
        let feature = |i: &u32| t.features[*i as usize].transformed(&m);
        f.features.extend(here.features.iter().map(feature));
        let fruit = |i: &u32| Body::of(&t.balls[*i as usize]).transformed(&m);
        f.fruits.extend(here.fruits.iter().map(fruit));
    }
    f
}

/// Which solids matter in which cells, cached per-cell fields, and the baked edits.
#[derive(Default)]
pub struct FieldIndex {
    by_cell: HashMap<Cell, Vec<Cell>>,
    indexed: HashSet<Cell>,
    cache: HashMap<Cell, Arc<CellField>>,
    /// How often the generated terrain of each cell has changed, and that of all of them.
    changes: HashMap<Cell, u64>,
    worlds: u64,
    /// The edits, baked per cell.
    bake: Baker,
    makeup: Makeup,
}

impl FieldIndex {
    pub fn new() -> FieldIndex {
        let (level, band) = crate::bake::bake_grid(&crate::params::WorldParams::default());
        FieldIndex {
            bake: Baker::new(level, band),
            ..Default::default()
        }
    }
    /// Take the baking grid (see `bake::bake_grid`) and the makeup of this world.
    pub fn set_world(&mut self, params: &crate::params::WorldParams) {
        self.makeup = Makeup::of(params);
        self.worlds += 1;
        let (level, band) = crate::bake::bake_grid(params);
        if (level, band) != (self.bake.level, self.bake.band) {
            self.bake.set_grid(level, band);
            self.cache.clear();
        }
    }
    /// Goes up whenever the generated terrain of any of `cells` changes, but not when
    /// somebody digs there.
    pub fn changes(&self, cells: impl IntoIterator<Item = Cell>) -> u64 {
        let of = |c| self.changes.get(&c).unwrap_or(&0);
        self.worlds + cells.into_iter().map(of).sum::<u64>()
    }
    fn changed(&mut self, cells: &[Cell]) {
        for c in cells {
            *self.changes.entry(*c).or_default() += 1;
        }
        self.invalidate(cells);
        self.bake.changed(cells);
    }
    pub fn bake_level(&self) -> u8 {
        self.bake.level
    }
    /// Add an edit, baked now. Returns what was dug out.
    pub fn push_edit(&mut self, solids: &HashMap<Cell, Arc<Solid>>, op: EditOp) -> Tally {
        let (by_cell, makeup) = (&self.by_cell, self.makeup);
        let mut base = |cell: Cell| grown_in(by_cell, solids, cell, makeup);
        let mut dug = Tally::default();
        let cells = self.bake.push(op, Some((&mut base, &mut dug)));
        self.invalidate(&cells);
        dug
    }
    /// Add an edit, baked when its cells are next read (loading a save).
    pub fn push_edit_later(&mut self, op: EditOp) {
        let cells = self.bake.push(op, None);
        self.invalidate(&cells);
    }
    pub fn clear_edits(&mut self) {
        self.bake.clear();
        self.cache.clear();
    }
    /// Grid points baked so far (a measure of edit work, for tests).
    pub fn baked_points(&self) -> usize {
        self.bake.points
    }
    pub fn edit_count(&self) -> usize {
        self.bake.len()
    }
    pub fn is_indexed(&self, slot: Cell) -> bool {
        self.indexed.contains(&slot)
    }
    /// Index a solid's capsules. Returns the cells whose field changed.
    pub fn add_solid(&mut self, solid: &Solid) -> Vec<Cell> {
        if !self.indexed.insert(solid.slot) {
            return vec![];
        }
        if solid.whole().is_some() {
            // `grown_in` finds it; only what was read too early is out of date
            let mut touched: Vec<Cell> = self.cache.keys().cloned().collect();
            touched.retain(|c| block_of(*c, SLOT) == solid.slot);
            self.changed(&touched);
            return touched;
        }
        let touched: Vec<Cell> = solid.by_cell().keys().cloned().collect();
        for c in &touched {
            // branches melt into each other one after the other, so their order shows
            // where two trees meet: it must not be the order they were loaded in
            let here = self.by_cell.entry(*c).or_default();
            let at = here.partition_point(|s| *s < solid.slot);
            here.insert(at, solid.slot);
        }
        self.changed(&touched);
        touched
    }
    pub fn remove_solid(&mut self, solid: &Solid) {
        if !self.indexed.remove(&solid.slot) {
            return;
        }
        let touched: Vec<Cell> = solid.by_cell().keys().cloned().collect();
        for c in &touched {
            if let Some(here) = self.by_cell.get_mut(c) {
                here.retain(|s| *s != solid.slot);
                if here.is_empty() {
                    self.by_cell.remove(c);
                }
            }
        }
        self.changed(&touched);
    }
    pub fn invalidate(&mut self, cells: &[Cell]) {
        for c in cells {
            self.cache.remove(c);
        }
    }
    /// The field of one cell, built on first use.
    pub fn cell_field(&mut self, solids: &HashMap<Cell, Arc<Solid>>, cell: Cell) -> Arc<CellField> {
        if let Some(f) = self.cache.get(&cell) {
            return f.clone();
        }
        let mut f = grown_in(&self.by_cell, solids, cell, self.makeup);
        f.edits = self.bake.get(cell, &f).filter(|e| e.bricks() > 0);
        let f = Arc::new(f);
        self.cache.insert(cell, f.clone());
        f
    }
    /// Field value at a point given in the chart of `cell` (any position).
    pub fn eval(&mut self, solids: &HashMap<Cell, Arc<Solid>>, cell: Cell, p: &V4) -> f64 {
        let (c, m) = locate(cell, p);
        let q = if c == cell { *p } else { m.apply(p) };
        self.cell_field(solids, c).eval(&q)
    }
    pub fn cached_cells(&self) -> usize {
        self.cache.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::WorldParams;
    use crate::solid::spawn_slot;
    use crate::tree::{build, generate, v2};
    use std::f64::consts::TAU;

    /// The ground is the same whichever tree was loaded first, or what you dug where two
    /// of them meet would be off after a load.
    #[test]
    fn the_order_of_loading_does_not_show() {
        let params = WorldParams::default();
        // of version 2: later ones rarely touch
        let near = crate::tree::old_slots(params.seed, spawn_slot(), 7.0);
        let tree = |s: Cell| build(s, v2::grow(params.seed, &params.rules, s));
        let trees: Vec<_> = near.into_iter().map(|s| Arc::new(tree(s))).collect();
        let solids: HashMap<Cell, _> = trees.iter().map(|t| (t.slot, t.clone())).collect();
        let index = |order: &mut dyn Iterator<Item = &Arc<Solid>>| {
            let mut index = FieldIndex::new();
            order.for_each(|t| {
                index.add_solid(t);
            });
            index
        };
        let mut a = index(&mut trees.iter());
        let mut b = index(&mut trees.iter().rev());
        // where two trees meet
        let two = a.by_cell.iter().filter(|x| x.1.len() > 1);
        let mut meet: Vec<Cell> = two.map(|x| *x.0).collect();
        meet.sort_by_key(|c| (c.k, c.i, c.j));
        assert!(meet.len() > 10, "trees meet in {} cells", meet.len());
        let mut both = 0;
        for cell in meet.into_iter().step_by(3).take(100) {
            let (a, b) = (a.cell_field(&solids, cell), b.cell_field(&solids, cell));
            for n in 0..1000 {
                let at = [n % 10, n / 10 % 10, n / 100].map(|x| (x as f64 + 0.5) / 10.0);
                let p = to_h(at[0], at[1], 2f64.powf(at[2]));
                assert_eq!(a.eval(&p), b.eval(&p), "in {cell:?} at {at:?}");
                let close = |c: &&Capsule| c.sdf(&p) < 0.1;
                let tint = |c: &Capsule| c.grain.tint;
                let mut close = a.caps.iter().filter(close).map(tint);
                both += close.next().is_some_and(|x| close.any(|y| x != y)) as u32;
            }
        }
        assert!(both > 100, "{both} places near two trees");
    }

    /// Without a tree, the ground is as if it had never been there, and once it is back, as
    /// if it had never gone.
    #[test]
    fn a_forgotten_tree_leaves_nothing_behind() {
        let params = WorldParams::default();
        let root = crate::tree::seed_of(&params, spawn_slot()).0;
        let near = crate::visibility::rooted_within(&params, spawn_slot(), &root, 7.0);
        let trees: Vec<_> = (near.iter())
            .map(|c| Arc::new(generate(&params, c.slot)))
            .collect();
        let solids: HashMap<Cell, _> = trees.iter().map(|t| (t.slot, t.clone())).collect();
        let (gone, rest) = trees.split_first().unwrap();
        let index = |trees: &[Arc<Solid>]| {
            let mut index = FieldIndex::new();
            trees.iter().for_each(|t| {
                index.add_solid(t);
            });
            index
        };
        let (mut all, mut others) = (index(&trees), index(rest));
        let mut cells: Vec<Cell> = gone.by_cell().keys().cloned().collect();
        cells.sort_by_key(|c| (c.k, c.i, c.j));
        let step = cells.len() / 60 + 1;
        let cells: Vec<Cell> = cells.into_iter().step_by(step).collect();
        let look = |index: &mut FieldIndex| -> Vec<f64> {
            let at = cells.iter().flat_map(|c| {
                (0..27).map(|n| {
                    let x = [n % 3, n / 3 % 3, n / 9].map(|x| (x as f64 + 0.5) / 3.0);
                    (*c, to_h(x[0], x[1], 2f64.powf(x[2])))
                })
            });
            at.map(|(c, p)| index.eval(&solids, c, &p)).collect()
        };
        let before = look(&mut all);
        all.remove_solid(gone);
        assert!(!all.is_indexed(gone.slot));
        let without = look(&mut all);
        assert!(without == look(&mut others) && without != before);
        assert_eq!(all.by_cell, others.by_cell);
        all.add_solid(gone);
        assert!(look(&mut all) == before);
    }

    /// Where a branch bends, both straight parts agree on where a point is on the bark. In
    /// version 1 they never did, and that can't be changed any more.
    #[test]
    fn bark_goes_on_from_one_part_of_a_branch_to_the_next() {
        let mut worst = (0.0f64, 0.0f64);
        let mut n = 0;
        let params = WorldParams::default();
        let grown = |i| {
            let slot = spawn_slot().offset(i, 0);
            crate::tree::build(slot, v2::grow(params.seed, &params.rules, slot))
        };
        for t in (0..3).map(grown) {
            for (ch, k) in t
                .chains
                .iter()
                .flat_map(|c| (1..c.pts.len() - 1).map(move |k| (c, k)))
            {
                let p = &ch.pts[k];
                let ends_at = |c: &&&Capsule| hdist(&c.b, p) < 1e-9;
                let starts_at = |c: &&&Capsule| hdist(&c.a, p) < 1e-9 && c.s0 > 0.0;
                let caps: Vec<_> = t.caps.iter().collect();
                let (Some(a), Some(b)) = (caps.iter().find(ends_at), caps.iter().find(starts_at))
                else {
                    continue;
                };
                for turn in 0..12 {
                    let (sin, cos) = (turn as f64 * 0.5).sin_cos();
                    let u = lin(&ch.e1[k], cos, &ch.e2[k], sin);
                    let q = exp_map(p, &u, ch.rs[k]);
                    let [x, y] = [a, b].map(|c| c.on_bark(&q, c.reach(&q).unwrap().1));
                    let around = (x.1 - y.1).rem_euclid(TAU);
                    worst.0 = worst.0.max((x.0 - y.0).abs());
                    worst.1 = worst.1.max(around.min(TAU - around));
                    n += 1;
                }
            }
        }
        assert!(n > 1000, "{n}");
        assert!(worst.0 < 1e-4 && worst.1 < 1e-4, "{worst:?}");
    }

    #[test]
    fn field_is_negative_inside_solids_and_positive_outside() {
        let params = WorldParams::default();
        let t = Arc::new(generate(&params, spawn_slot()));
        let mut solids = HashMap::new();
        solids.insert(t.slot, t.clone());
        let mut idx = FieldIndex::new();
        idx.add_solid(&t);
        let c = t.caps[t.caps.len() / 3];
        let mid = hnorm(&add(&c.a, &c.b));
        let inside = idx.eval(&solids, t.slot, &mid);
        assert!(inside < -0.5 * c.r0.min(c.r1), "inside = {inside}");
        let out_dir = c.n0;
        let outside = idx.eval(&solids, t.slot, &exp_map(&mid, &out_dir, c.r0 + 0.2));
        // another limb may be near
        assert!(outside > 0.0 && outside < 0.3, "outside = {outside}");
    }

    #[test]
    fn same_point_from_neighboring_charts_gives_same_value() {
        let params = WorldParams::default();
        let t = Arc::new(generate(&params, spawn_slot()));
        let mut solids = HashMap::new();
        solids.insert(t.slot, t.clone());
        let mut idx = FieldIndex::new();
        idx.add_solid(&t);
        let c = t.caps[10];
        let p = exp_map(&c.a, &c.n0, c.r0 * 1.1);
        let (cell, m) = locate(t.slot, &p);
        let q = m.apply(&p);
        // the same point expressed from the parent's chart
        let par = cell.parent();
        let qp = chart_map(cell, par).apply(&q);
        let a = idx.eval(&solids, cell, &q);
        let b = idx.eval(&solids, par, &qp);
        assert!((a - b).abs() < 1e-9, "{a} vs {b}");
    }
}
