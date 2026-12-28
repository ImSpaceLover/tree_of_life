//! The ground as physics and queries feel it: the streamer's snapshot, plus the edits
//! it has not seen yet, sampled on the grid the drawn surface is made from.

use super::*;
use crate::field::FAR;
use crate::gravity::{apply_mod, gravity_of};
use crate::solid::Capsule;
use crate::stream::FIELD_MARGIN;
use h3_engine::query::TerrainQuery;
use std::collections::HashMap;

/// Field samples at the corners of the finest terrain grid, shared by all physics
/// queries until the field changes (new snapshot or edit).
#[derive(Default)]
pub struct GridCache {
    pub(super) key: (usize, usize, u64),
    pub(super) values: HashMap<(Cell, u32, u32, u32), f64>,
}

/// What pulls you instead of the branches.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Bent {
    Nothing,
    /// A place, so hard (R/s²).
    Toward(Position, f64),
}

/// Physics' view of the world: the streamer's snapshot plus edits it has not seen yet.
///
/// Like games that collide against the mesh they draw, physics feels the terrain as
/// it is drawn: the field is sampled at the corners of the finest chunk grid and
/// blended between them (trilinear), which is what marching cubes builds the visible
/// surface from. The exact field would have sharp dug edges the mesh rounds off, and
/// you would stand in visible wood (or float over a visible hole).
pub(crate) struct SnapField<'a> {
    pub(super) snap: &'a Snapshot,
    /// What you have grown: it pulls like a branch (see `bridges.rs`).
    pub(super) bridges: &'a [Capsule],
    pub(super) bent: Option<Bent>,
    pub(super) overlay: &'a [EditOp],
    /// Global scale on terrain gravity (spells, console).
    pub(super) grav: GravityModifier,
    /// Main limb's girth (R) and surface gravity (R/s²), read live: thinner
    /// chains pull harder (`gravity::surface_scale`).
    pub(super) girth: f64,
    pub(super) g_main: f64,
    /// Grid spacing in chart coordinates (u, v and τ = log2 z), and the sample cache.
    pub(super) grid: Option<(f64, &'a RefCell<GridCache>)>,
    /// Largest step (R) sphere traces may trust inside edited cells (see
    /// `bake::BAKE_SAFE_STEP_M`).
    pub(super) safe: f64,
}

impl SnapField<'_> {
    /// The field at `q` in the chart of `c`, with the edits physics has not seen yet.
    fn exact(&self, c: Cell, q: &V4) -> f64 {
        let f = self.snap.fields.get(&c).map(|f| f.eval(q)).unwrap_or(FAR);
        self.with_overlay(c, q, f)
    }
    fn with_overlay(&self, c: Cell, q: &V4, mut f: f64) -> f64 {
        for op in self.overlay {
            f = edits::apply_edit(f, op.sdf_in(c, q), op.mode);
        }
        f
    }
    /// The field at grid point (i, j, k) of cell `c` (`n` intervals per axis): its
    /// baked value, or else the generated field from the point's owner cell.
    fn corner(&self, cache: &mut GridCache, c: Cell, n: u32, i: u32, j: u32, k: u32) -> f64 {
        let key = (c, i, j, k);
        if let Some(x) = cache.values.get(&key) {
            return *x;
        }
        let nf = n as f64;
        let (u, v, t) = (i as f64 / nf, j as f64 / nf, k as f64 / nf);
        let own = self.snap.fields.get(&c);
        let baked = own
            .and_then(|f| f.edits.as_ref())
            .map(|e| (e.n, e.get(i, j, k)));
        let x = match baked {
            Some((en, Some(x))) if en == n => x,
            // edits on another grid (settings just changed): blend them
            Some((en, _)) if en != n => own
                .map(|f| f.eval(&to_h(u, v, 2f64.powf(t))))
                .unwrap_or(FAR),
            _ => {
                let (o, u, v, t) = crate::voxel::canonical(c, u, v, t);
                self.snap
                    .fields
                    .get(&o)
                    .map(|f| f.eval_base(&to_h(u, v, 2f64.powf(t))))
                    .unwrap_or(FAR)
            }
        };
        let x = self.with_overlay(c, &to_h(u, v, 2f64.powf(t)), x);
        cache.values.insert(key, x);
        x
    }
    /// Baked values ignore edits farther than their band, so positive values in
    /// and near edited cells can overstate the distance to a filled solid: cap
    /// them by the safe step, or by the distance to the nearest edited cell.
    fn capped(&self, c: Cell, q: &V4, f: f64) -> f64 {
        if f <= self.safe || self.snap.edited.is_empty() {
            return f;
        }
        let ph = to_half(q);
        let near = self
            .snap
            .edited
            .iter()
            .map(|e| cell_dist(ph, c, *e))
            .fold(f64::INFINITY, f64::min);
        f.min(near.max(self.safe))
    }
}

/// The physics field with everything owned, for the debug mesher's thread and
/// for [`TerrainQuery`] probes.
pub struct OwnedField {
    pub(super) snap: Arc<Snapshot>,
    pub(super) bridges: Vec<Capsule>,
    pub(super) overlay: Vec<EditOp>,
    /// Global scale on terrain gravity (spells, console).
    pub(super) grav: GravityModifier,
    /// Main limb's girth (R) and surface gravity (R/s²), read live: thinner
    /// chains pull harder (`gravity::surface_scale`).
    pub(super) girth: f64,
    pub(super) g_main: f64,
    pub(super) h: f64,
    pub(super) safe: f64,
    pub(super) cache: RefCell<GridCache>,
}

impl OwnedField {
    /// The snapshot field with the settings and grid it was made with.
    fn snap_field(&self) -> SnapField<'_> {
        SnapField {
            snap: &self.snap,
            bridges: &self.bridges,
            bent: None,
            overlay: &self.overlay,
            grav: self.grav,
            girth: self.girth,
            g_main: self.g_main,
            grid: Some((self.h, &self.cache)),
            safe: self.safe,
        }
    }
}

impl FieldQuery for OwnedField {
    fn at(&mut self, cell: Cell, p: &V4) -> f64 {
        let mut f = self.snap_field();
        f.at(cell, p)
    }
}

impl TerrainQuery for OwnedField {
    fn sample(&self, at: &Position) -> Option<f64> {
        Ground(self.snap_field()).sample(at)
    }
    fn gravity(&self, at: &Position) -> V4 {
        Ground(self.snap_field()).gravity(at)
    }
    fn max_step(&self) -> f64 {
        FIELD_MARGIN
    }
}

/// The physics field as a [`TerrainQuery`], sharing the world's sample cache.
pub(super) struct Ground<'a>(pub(super) SnapField<'a>);

impl Ground<'_> {
    /// How far the nearest ground is, for whoever wants to know their height: `sample`
    /// never tells more than a step you can trust, about 2 m wherever something was dug.
    /// A tall heap somebody filled in may be nearer than this says.
    pub(super) fn height(&self, at: &Position) -> Option<f64> {
        self.sample(at)?;
        let (c, m) = locate(at.cell, &at.p);
        Some(self.0.uncapped(c, &m.apply(&at.p)))
    }
}

impl TerrainQuery for Ground<'_> {
    fn sample(&self, at: &Position) -> Option<f64> {
        // The cell that really contains the point (a Position can be stale).
        let (c, m) = locate(at.cell, &at.p);
        let q = if c == at.cell { at.p } else { m.apply(&at.p) };
        // Unknown is never empty: a cell the streamer has not sent is the
        // "no terrain" case `SnapField` answers with FAR — here `None`, so
        // probes answer NotLoaded instead of guessing.
        if !self.0.snap.fields.contains_key(&c) {
            return None;
        }
        let f = self.0.blended(c, &q);
        // far from everything known, while some solids are still on their way
        if !self.0.snap.complete && f >= FIELD_MARGIN {
            return None;
        }
        Some(f)
    }
    fn gravity(&self, at: &Position) -> V4 {
        self.0.pull(at.cell, &at.p)
    }
    fn max_step(&self) -> f64 {
        FIELD_MARGIN
    }
}

pub(super) fn refresh_grid(grid: &RefCell<GridCache>, key: (usize, usize, u64)) {
    let mut c = grid.borrow_mut();
    if c.key != key {
        c.key = key;
        c.values.clear();
    }
}

impl SnapField<'_> {
    /// The field at `p` in the chart of `cell`, blended between the grid's corners, with
    /// what hangs there, and no greater than a step you can trust.
    fn blended(&self, cell: Cell, p: &V4) -> f64 {
        let (c, m) = locate(cell, p);
        let q = if c == cell { *p } else { m.apply(p) };
        let ground = self.capped(c, &q, self.uncapped(c, &q));
        // what hangs in a tree is as solid, but nobody digs it
        let fruits = self.snap.fields.get(&c).map_or(FAR, |f| f.to_fruit(&q));
        ground.min(fruits)
    }
    /// The same at `q` in its own cell `c`, however far the ground is.
    fn uncapped(&self, c: Cell, q: &V4) -> f64 {
        let Some((h, cache)) = self.grid else {
            return self.exact(c, q);
        };
        let n = (1.0 / h).round() as u32;
        let ph = to_half(q);
        let nf = n as f64;
        let g = [ph[0] * nf, ph[1] * nf, ph[2].log2() * nf];
        let i = g.map(|x| (x.floor().max(0.0) as u32).min(n - 1));
        let w = [0, 1, 2].map(|a| (g[a] - i[a] as f64).clamp(0.0, 1.0));
        let mut cache = cache.borrow_mut();
        if cache.values.len() > 400_000 {
            cache.values.clear();
        }
        let mut f = 0.0;
        for c8 in 0..8u32 {
            let (a, b, d) = (c8 & 1, (c8 >> 1) & 1, (c8 >> 2) & 1);
            let wt = (if a > 0 { w[0] } else { 1.0 - w[0] })
                * (if b > 0 { w[1] } else { 1.0 - w[1] })
                * (if d > 0 { w[2] } else { 1.0 - w[2] });
            if wt > 0.0 {
                f += wt * self.corner(&mut cache, c, n, i[0] + a, i[1] + b, i[2] + d);
            }
        }
        f
    }
    /// Gravity at `p` in the chart of `cell` (R/s²).
    fn pull(&self, cell: Cell, p: &V4) -> V4 {
        match self.bent {
            Some(Bent::Nothing) => return [0.0; 4],
            Some(Bent::Toward(at, g)) => return scale(&toward(p, &at.in_chart(cell)), g),
            None => {}
        }
        if self.snap.gravity.is_empty() {
            return [0.0; 4];
        }
        let to = chart_map(cell, self.snap.center);
        let g = gravity_of(
            &[&self.snap.gravity, self.bridges],
            &to.apply(p),
            self.girth,
            self.g_main,
        );
        apply_mod(&to.linv().apply(&g), self.grav)
    }
}

impl FieldQuery for SnapField<'_> {
    fn at(&mut self, cell: Cell, p: &V4) -> f64 {
        self.blended(cell, p)
    }
    fn gravity(&mut self, cell: Cell, p: &V4) -> V4 {
        self.pull(cell, p)
    }
    fn max_step(&self) -> f64 {
        FIELD_MARGIN
    }
}
