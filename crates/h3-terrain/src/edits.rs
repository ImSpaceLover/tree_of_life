//! The edit layer: an ordered list of dig/fill solids (balls, and boxes aligned
//! with the view) on top of the generated terrain, indexed by the cells they touch, and its save-file format.
//!
//! The list is the record of what the player did, so a save is small. The field
//! never walks it: each edit is baked into grid values when made (see `bake`).

use crate::field::cells_near;
use crate::frame::Position;
use crate::lorentz::*;
use crate::params::{Rules, WorldParams, GEN_VERSION};
use crate::places::{Place, Places};
use crate::tiling::*;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditMode {
    Dig,
    Fill,
}

/// The solid an edit adds or removes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// A ball of geodesic radius `radius` around the center.
    Ball,
    /// A box around the center: bounded by the geodesic planes perpendicular to each
    /// axis (unit tangent vectors at the center) at distance `half[i]` on either side.
    Box { axes: [V4; 3], half: [f64; 3] },
}

impl Shape {
    /// The same solid in another chart (`m` maps the old chart to the new one).
    pub fn transformed(&self, m: &M4) -> Shape {
        match self {
            Shape::Ball => Shape::Ball,
            Shape::Box { axes, half } => Shape::Box {
                axes: axes.map(|a| m.apply(&a)),
                half: *half,
            },
        }
    }
}

/// A box's bounding radius: in the Klein model centered on the box, its faces are the
/// planes `x = ±tanh a` (and so on), so its corners are at Klein radius
/// `|(tanh a, tanh b, tanh c)|`.
pub fn box_radius(half: [f64; 3]) -> f64 {
    let k2: f64 = half
        .iter()
        .map(|h| h.tanh().powi(2))
        .sum::<f64>()
        .min(0.999);
    (1.0 / (1.0 - k2).sqrt()).acosh()
}

/// Signed distance from `p` to an edit solid (negative inside). For a box this is the
/// largest signed distance to its six face planes: exact inside, and never more than
/// the true distance outside, so sphere tracing stays safe.
#[inline]
pub fn solid_sdf(center: &V4, radius: f64, shape: &Shape, p: &V4) -> f64 {
    match shape {
        Shape::Ball => hdist(p, center) - radius,
        Shape::Box { axes, half } => {
            let pc = mdot(p, center);
            let mut f = f64::NEG_INFINITY;
            for i in 0..3 {
                let (sh, ch) = (half[i].sinh(), half[i].cosh());
                let pe = mdot(p, &axes[i]);
                // the face's unit normal is center·sinh a ± axis·cosh a
                f = f
                    .max((sh * pc + ch * pe).asinh())
                    .max((sh * pc - ch * pe).asinh());
            }
            f
        }
    }
}

/// Apply an edit with signed distance `d` (from `solid_sdf`) to terrain value `f`.
#[inline]
pub fn apply_edit(f: f64, d: f64, mode: EditMode) -> f64 {
    match mode {
        EditMode::Dig => f.max(-d),
        EditMode::Fill => f.min(d),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditOp {
    /// The cell whose chart `center` (and a box's axes) are expressed in.
    pub cell: Cell,
    pub center: V4,
    /// Geodesic radius (R): the ball's radius, or a radius bounding the box.
    pub radius: f64,
    pub mode: EditMode,
    pub shape: Shape,
}

impl EditOp {
    pub fn ball(cell: Cell, center: V4, radius: f64, mode: EditMode) -> EditOp {
        EditOp {
            cell,
            center,
            radius,
            mode,
            shape: Shape::Ball,
        }
    }
    /// A box with half-sizes `half` along `axes` (unit tangents at `center`).
    pub fn cuboid(cell: Cell, center: V4, axes: [V4; 3], half: [f64; 3], mode: EditMode) -> EditOp {
        EditOp {
            cell,
            center,
            radius: box_radius(half),
            mode,
            shape: Shape::Box { axes, half },
        }
    }
    /// Signed distance from `p` (in the chart of `cell`) to this edit's solid.
    pub fn sdf_in(&self, cell: Cell, p: &V4) -> f64 {
        if self.cell == cell {
            solid_sdf(&self.center, self.radius, &self.shape, p)
        } else {
            let m = chart_map(self.cell, cell);
            solid_sdf(
                &hnorm(&m.apply(&self.center)),
                self.radius,
                &self.shape.transformed(&m),
                p,
            )
        }
    }
}

/// A placed light: a point in the chart of `cell`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub cell: Cell,
    pub pos: V4,
}

#[derive(Clone, Debug, Default)]
pub struct EditLayer {
    pub ops: Vec<EditOp>,
    by_cell: HashMap<Cell, Vec<u32>>,
}

impl EditLayer {
    /// Add an op. Returns the cells whose field changes.
    pub fn push(&mut self, op: EditOp) -> Vec<Cell> {
        let id = self.ops.len() as u32;
        self.ops.push(op);
        let cells = cells_near(op.cell, &op.center, op.radius + 0.002);
        for c in &cells {
            self.by_cell.entry(*c).or_default().push(id);
        }
        cells
    }
    pub fn len(&self) -> usize {
        self.ops.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }
    pub fn clear(&mut self) {
        self.ops.clear();
        self.by_cell.clear();
    }
}

const MAGIC: &[u8; 4] = b"TOL1";
/// Save format: 1 = parameters and edits; 2 = also lamps; 3 = edits have shapes; 4 = a
/// tail for whatever else the world wants to keep; 5 = where you have been.
const FORMAT: u32 = 5;

fn put_cell_point(b: &mut Vec<u8>, cell: Cell, p: &V4) {
    for v in [cell.i, cell.j, cell.k] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    for v in p {
        b.extend_from_slice(&v.to_le_bytes());
    }
}

/// Serialize the world's parameters, edits, lamps and the places you have been to, and
/// `tail`, which only the caller understands.
pub fn save(
    params: &WorldParams,
    edits: &EditLayer,
    lamps: &[Lamp],
    places: &Places,
    tail: &[u8],
) -> Vec<u8> {
    let mut b = Vec::with_capacity(64 + edits.len() * 64);
    b.extend_from_slice(MAGIC);
    b.extend_from_slice(&FORMAT.to_le_bytes());
    b.extend_from_slice(&GEN_VERSION.to_le_bytes());
    b.extend_from_slice(&params.seed.to_le_bytes());
    let r = &params.rules;
    for v in [params.r_meters, r.girth, r.branching, r.foliage, r.density] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(&(edits.len() as u32).to_le_bytes());
    for op in &edits.ops {
        for v in [op.cell.i, op.cell.j, op.cell.k] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in op.center.iter().chain(std::iter::once(&op.radius)) {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.push(match op.mode {
            EditMode::Dig => 0,
            EditMode::Fill => 1,
        });
        match &op.shape {
            Shape::Ball => b.push(0),
            Shape::Box { axes, half } => {
                b.push(1);
                for v in axes.iter().flatten().chain(half.iter()) {
                    b.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
    }
    b.extend_from_slice(&(lamps.len() as u32).to_le_bytes());
    for l in lamps {
        put_cell_point(&mut b, l.cell, &l.pos);
    }
    b.push(places.guessed as u8);
    b.extend_from_slice(&(places.all().len() as u32).to_le_bytes());
    for p in places.all() {
        put_cell_point(&mut b, p.at.cell, &p.at.p);
        b.extend_from_slice(&p.version.to_le_bytes());
    }
    b.extend_from_slice(&(tail.len() as u32).to_le_bytes());
    b.extend_from_slice(tail);
    b
}

#[derive(Debug, PartialEq)]
pub enum LoadError {
    NotASave,
    UnsupportedFormat(u32),
    /// Made with a generator version this game doesn't have.
    UnknownRules(i64),
    Truncated,
    /// The bytes parse, but hold values no world can have.
    Corrupt,
}

/// The biggest edit (R) a save may hold: more than the widest brush in the smallest
/// world makes (24 m at R = 20 m).
const MAX_RADIUS: f64 = 10.0;

pub struct Loaded {
    /// The newest generator version when it was saved.
    pub gen_version: i64,
    pub seed: u32,
    pub r_meters: f64,
    pub rules: Rules,
    pub edits: EditLayer,
    pub lamps: Vec<Lamp>,
    /// Where you had been; None before format 5, when nobody wrote it down.
    pub places: Option<Places>,
    /// What the caller of `save` added; empty before format 4.
    pub tail: Vec<u8>,
}

/// Parse a save. One from before format 5 doesn't say where the trees of its
/// `gen_version` have to stay: the caller works that out.
pub fn load(data: &[u8]) -> Result<Loaded, LoadError> {
    let mut at = 0usize;
    let mut take = |n: usize| -> Result<&[u8], LoadError> {
        let s = data
            .get(at..)
            .and_then(|d| d.get(..n))
            .ok_or(LoadError::Truncated)?;
        at += n;
        Ok(s)
    };
    if take(4)? != MAGIC {
        return Err(LoadError::NotASave);
    }
    let fmt = u32::from_le_bytes(take(4)?.try_into().unwrap());
    if fmt == 0 || fmt > FORMAT {
        return Err(LoadError::UnsupportedFormat(fmt));
    }
    let known = |version: i64| match version {
        crate::tree::v1::VERSION..=GEN_VERSION => Ok(version),
        _ => Err(LoadError::UnknownRules(version)),
    };
    let gen_version = known(i64::from_le_bytes(take(8)?.try_into().unwrap()))?;
    let seed = u32::from_le_bytes(take(4)?.try_into().unwrap());
    let mut head = [0f64; 5];
    for v in head.iter_mut() {
        *v = f64::from_le_bytes(take(8)?.try_into().unwrap());
    }
    let [r_meters, girth, branching, foliage, density] = head;
    // wide enough for every world that was ever saved, but not for damaged bytes
    let ok = (1.0..=1e6).contains(&r_meters)
        && (1e-3..=1.0).contains(&girth)
        && [branching, foliage, density]
            .iter()
            .all(|x| (0.0..=10.0).contains(x));
    if !ok {
        return Err(LoadError::Corrupt);
    }
    let rules = Rules {
        girth,
        branching,
        foliage,
        density,
    };
    let n = u32::from_le_bytes(take(4)?.try_into().unwrap());
    let mut edits = EditLayer::default();
    for _ in 0..n {
        let mut i = [0i64; 3];
        for v in i.iter_mut() {
            *v = i64::from_le_bytes(take(8)?.try_into().unwrap());
        }
        let mut c = [0f64; 5];
        for v in c.iter_mut() {
            *v = f64::from_le_bytes(take(8)?.try_into().unwrap());
        }
        let mode = if take(1)?[0] == 0 {
            EditMode::Dig
        } else {
            EditMode::Fill
        };
        let shape = if fmt >= 3 && take(1)?[0] == 1 {
            let mut v = [0f64; 15];
            for x in v.iter_mut() {
                *x = f64::from_le_bytes(take(8)?.try_into().unwrap());
            }
            Shape::Box {
                axes: [
                    [v[0], v[1], v[2], v[3]],
                    [v[4], v[5], v[6], v[7]],
                    [v[8], v[9], v[10], v[11]],
                ],
                half: [v[12], v[13], v[14]],
            }
        } else {
            Shape::Ball
        };
        let center = [c[0], c[1], c[2], c[3]];
        let whole = match &shape {
            Shape::Ball => true,
            Shape::Box { axes, half } => axes.iter().flatten().chain(half).all(|x| x.is_finite()),
        };
        if !valid_point(&center) || !(0.0..=MAX_RADIUS).contains(&c[4]) || !whole {
            return Err(LoadError::Corrupt);
        }
        edits.push(EditOp {
            cell: Cell::new(i[0], i[1], i[2]),
            center,
            radius: c[4],
            mode,
            shape,
        });
    }
    let mut lamps = vec![];
    if fmt >= 2 {
        let n = u32::from_le_bytes(take(4)?.try_into().unwrap());
        for _ in 0..n {
            let mut i = [0i64; 3];
            for v in i.iter_mut() {
                *v = i64::from_le_bytes(take(8)?.try_into().unwrap());
            }
            let mut p = [0f64; 4];
            for v in p.iter_mut() {
                *v = f64::from_le_bytes(take(8)?.try_into().unwrap());
            }
            if !valid_point(&p) {
                return Err(LoadError::Corrupt);
            }
            lamps.push(Lamp {
                cell: Cell::new(i[0], i[1], i[2]),
                pos: p,
            });
        }
    }
    let mut places = None;
    if fmt >= 5 {
        let guessed = take(1)?[0] != 0;
        let n = u32::from_le_bytes(take(4)?.try_into().unwrap());
        let mut all = vec![];
        for _ in 0..n {
            let mut i = [0i64; 3];
            for v in i.iter_mut() {
                *v = i64::from_le_bytes(take(8)?.try_into().unwrap());
            }
            let mut p = [0f64; 4];
            for v in p.iter_mut() {
                *v = f64::from_le_bytes(take(8)?.try_into().unwrap());
            }
            let place = Place {
                at: Position::new(Cell::new(i[0], i[1], i[2]), p),
                version: known(i64::from_le_bytes(take(8)?.try_into().unwrap()))?,
            };
            if !place.is_valid() {
                return Err(LoadError::Corrupt);
            }
            all.push(place);
        }
        let mut listed = Places::new(all);
        listed.guessed = guessed;
        places = Some(listed);
    }
    let mut tail = vec![];
    if fmt >= 4 {
        let n = u32::from_le_bytes(take(4)?.try_into().unwrap());
        tail = take(n as usize)?.to_vec();
    }
    Ok(Loaded {
        gen_version,
        seed,
        r_meters,
        rules,
        edits,
        lamps,
        places,
        tail,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box at `c` with axes along cell (0,0,0)'s local frame there.
    fn test_box(mode: EditMode) -> EditOp {
        let c = to_h(0.3, 0.4, 1.5);
        let axes = complete_basis(&c, &[]);
        EditOp::cuboid(Cell::new(0, 0, 0), c, axes, [0.004, 0.002, 0.006], mode)
    }

    #[test]
    fn save_roundtrip() {
        let params = WorldParams::default();
        let mut e = EditLayer::default();
        e.push(EditOp::ball(
            Cell::new(3, -4, 2),
            to_h(0.3, 0.4, 1.5),
            0.004,
            EditMode::Dig,
        ));
        e.push(EditOp::ball(
            Cell::new(1 << 40, 7, -9),
            to_h(0.9, 0.1, 1.1),
            0.01,
            EditMode::Fill,
        ));
        e.push(test_box(EditMode::Dig));
        let lamps = vec![Lamp {
            cell: Cell::new(2, 3, -1),
            pos: to_h(0.5, 0.5, 1.5),
        }];
        let mut places = Places::new(vec![Place {
            at: Position::new(Cell::new(-7, 5, 2), to_h(0.2, 0.7, 1.9)),
            version: GEN_VERSION,
        }]);
        places.guessed = true;
        let bytes = save(&params, &e, &lamps, &places, b"tail");
        let l = load(&bytes).unwrap();
        assert_eq!(l.seed, params.seed);
        assert_eq!(l.gen_version, GEN_VERSION);
        assert_eq!(l.edits.ops, e.ops);
        assert_eq!(l.lamps, lamps);
        assert_eq!(l.places, Some(places));
        assert_eq!(l.tail, b"tail");
        assert_eq!(
            load(&bytes[..bytes.len() - 3]).err(),
            Some(LoadError::Truncated)
        );
        assert_eq!(load(b"nope").err(), Some(LoadError::NotASave));
    }

    #[test]
    fn older_saves_still_load_as_balls() {
        let params = WorldParams::default();
        let op = EditOp::ball(
            Cell::new(3, -4, 2),
            to_h(0.3, 0.4, 1.5),
            0.004,
            EditMode::Dig,
        );
        let mut e = EditLayer::default();
        e.push(op);
        // format 4 has no places, not even a number of them
        let v5 = save(&params, &e, &[], &Places::default(), &[]);
        let mut v4 = v5[..v5.len() - 5].to_vec();
        v4[4..8].copy_from_slice(&4u32.to_le_bytes());
        let l4 = load(&v4).unwrap();
        assert_eq!((l4.edits.ops, l4.places), (vec![op], None));
        // format 3 has no tail
        let mut v3 = v4[..v4.len() - 4].to_vec();
        v3[4..8].copy_from_slice(&3u32.to_le_bytes());
        let l3 = load(&v3).unwrap();
        assert_eq!((l3.edits.ops, l3.tail), (vec![op], vec![]));
        // format 3 writes one shape byte after each op (0 = ball); drop it for format 2
        let op_end = 4 + 4 + 8 + 4 + 5 * 8 + 4 + 3 * 8 + 5 * 8 + 1;
        let mut v2 = [&v3[..op_end], &v3[op_end + 1..]].concat();
        v2[4..8].copy_from_slice(&2u32.to_le_bytes());
        let l2 = load(&v2).unwrap();
        assert_eq!(l2.edits.ops, vec![op]);
        // format 1 has no lamp count either
        let mut v1 = v2[..v2.len() - 4].to_vec();
        v1[4..8].copy_from_slice(&1u32.to_le_bytes());
        let l1 = load(&v1).unwrap();
        assert_eq!(l1.edits.ops, vec![op]);
        assert!(l1.lamps.is_empty());
    }

    #[test]
    fn damaged_saves_are_refused() {
        let params = WorldParams::default();
        let mut e = EditLayer::default();
        e.push(EditOp::ball(
            Cell::new(3, -4, 2),
            to_h(0.3, 0.4, 1.5),
            0.004,
            EditMode::Dig,
        ));
        let here = Position::new(Cell::new(0, 0, 0), to_h(0.5, 0.5, 1.5));
        let place = |at, version| Place { at, version };
        let with = |p: Place| save(&params, &e, &[], &Places::new(vec![p]), &[]);
        let good = with(place(here, GEN_VERSION));
        assert!(load(&good).is_ok());
        let r_meters = 4 + 4 + 8 + 4;
        let center = r_meters + 5 * 8 + 4 + 3 * 8;
        let radius = center + 4 * 8;
        for (at, v) in [
            (r_meters, 0.0),
            (r_meters, f64::NAN),
            (r_meters + 8, -0.2),
            (center, f64::INFINITY),
            (center, 40.0),
            (radius, f64::NAN),
            (radius, 1e9),
        ] {
            let mut bad = good.clone();
            bad[at..at + 8].copy_from_slice(&f64::to_le_bytes(v));
            assert_eq!(load(&bad).err(), Some(LoadError::Corrupt), "{v} at {at}");
        }
        // a place that is nowhere, or not on the hyperboloid
        let nowhere = Position::new(Cell::new(1 << 60, 3, -40), here.p);
        let off = Position::new(here.cell, [0.0, 0.0, 0.0, 2.0]);
        for at in [nowhere, off] {
            let bad = with(place(at, GEN_VERSION));
            assert_eq!(load(&bad).err(), Some(LoadError::Corrupt), "{at:?}");
        }
        // trees this game can't grow, nearby or anywhere
        let newer = GEN_VERSION + 1;
        let unknown = Some(LoadError::UnknownRules(newer));
        assert_eq!(load(&with(place(here, newer))).err(), unknown);
        let mut bad = good.clone();
        bad[8..16].copy_from_slice(&newer.to_le_bytes());
        assert_eq!(load(&bad).err(), unknown);
    }

    #[test]
    fn box_sdf_is_negative_inside_and_matches_face_distances() {
        let op = test_box(EditMode::Dig);
        let Shape::Box { axes, half } = op.shape else {
            unreachable!()
        };
        let c = op.center;
        assert!(
            (op.sdf_in(op.cell, &c) + half[1]).abs() < 1e-9,
            "center is half[1] from the nearest face"
        );
        for i in 0..3 {
            for s in [-1.0, 1.0] {
                // just inside and just outside each face, and farther out along the axis
                let inside = exp_map(&c, &scale(&axes[i], s), half[i] * 0.9);
                let outside = exp_map(&c, &scale(&axes[i], s), half[i] * 1.1);
                let far = exp_map(&c, &scale(&axes[i], s), half[i] + 0.01);
                assert!(op.sdf_in(op.cell, &inside) < 0.0);
                assert!(op.sdf_in(op.cell, &outside) > 0.0);
                assert!(
                    (op.sdf_in(op.cell, &far) - 0.01).abs() < 1e-6,
                    "distance beyond face {i}"
                );
            }
        }
        // a corner is inside the bounding radius, and a point past it is outside the box
        let k = [half[0].tanh(), half[1].tanh(), half[2].tanh()];
        let corner = hnorm(&lin(
            &lin(&c, 1.0, &axes[0], k[0]),
            1.0,
            &lin(&axes[1], k[1], &axes[2], k[2]),
            1.0,
        ));
        assert!(hdist(&corner, &c) <= op.radius + 1e-9);
        assert!(
            op.sdf_in(op.cell, &corner).abs() < 1e-9,
            "a corner lies on the surface"
        );
        // the same box seen from a neighboring cell's chart
        let n = Cell::new(1, 0, 0);
        let p = exp_map(&c, &axes[0], half[0] * 0.5);
        let m = chart_map(op.cell, n);
        assert!((op.sdf_in(op.cell, &p) - op.sdf_in(n, &m.apply(&p))).abs() < 1e-9);
    }

    #[test]
    fn ops_reach_every_cell_they_touch() {
        let mut e = EditLayer::default();
        // a ball straddling the corner of four cells and the face to the parent
        let cells = e.push(EditOp::ball(
            Cell::new(5, 5, 0),
            to_h(1.0, 1.0, 1.98),
            0.05,
            EditMode::Dig,
        ));
        assert!(cells.contains(&Cell::new(5, 5, 0)) && cells.contains(&Cell::new(6, 6, 0)));
        assert!(cells.contains(&Cell::new(5, 5, 0).parent()));
        assert!(cells.contains(&Cell::new(6, 5, 0)));
    }
}
