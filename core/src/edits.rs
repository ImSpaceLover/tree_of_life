//! The edit layer: an ordered list of dig/fill spheres on top of the generated
//! terrain, indexed by the cells they touch, and its save-file format.
//!
//! Edits are stored as operations rather than voxels, so every chunk at every level
//! of detail sees exactly the same terrain, and a save is small.

use crate::field::{cells_near, LocalOp};
use crate::lorentz::*;
use crate::params::{RulesA, WorldParams, GEN_VERSION};
use crate::tiling::*;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditMode {
    Dig,
    Fill,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditOp {
    /// The cell whose chart `center` is expressed in.
    pub cell: Cell,
    pub center: V4,
    /// Geodesic radius (R).
    pub radius: f64,
    pub mode: EditMode,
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
    /// The ops touching `cell`, in order, in its chart.
    pub fn local_ops(&self, cell: Cell) -> Vec<LocalOp> {
        let Some(ids) = self.by_cell.get(&cell) else { return vec![] };
        ids.iter()
            .map(|&i| {
                let op = &self.ops[i as usize];
                let center = if op.cell == cell { op.center } else { hnorm(&chart_map(op.cell, cell).apply(&op.center)) };
                LocalOp { center, radius: op.radius, mode: op.mode }
            })
            .collect()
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
    /// Indices of the ops touching `cell`, in order.
    pub fn ops_in(&self, cell: Cell) -> &[u32] {
        self.by_cell.get(&cell).map(|v| v.as_slice()).unwrap_or(&[])
    }
}

const MAGIC: &[u8; 4] = b"TOL1";
/// Save format: 1 = parameters and edits; 2 = also lamps.
const FORMAT: u32 = 2;

fn put_cell_point(b: &mut Vec<u8>, cell: Cell, p: &V4) {
    for v in [cell.i, cell.j, cell.k] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    for v in p {
        b.extend_from_slice(&v.to_le_bytes());
    }
}

/// Serialize the world's parameters, edits and lamps.
pub fn save(params: &WorldParams, edits: &EditLayer, lamps: &[Lamp]) -> Vec<u8> {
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
    }
    b.extend_from_slice(&(lamps.len() as u32).to_le_bytes());
    for l in lamps {
        put_cell_point(&mut b, l.cell, &l.pos);
    }
    b
}

#[derive(Debug, PartialEq)]
pub enum LoadError {
    NotASave,
    UnsupportedFormat(u32),
    Truncated,
}

pub struct Loaded {
    pub gen_version: i64,
    pub seed: u32,
    pub r_meters: f64,
    pub rules: RulesA,
    pub edits: EditLayer,
    pub lamps: Vec<Lamp>,
}

/// Parse a save. The caller decides what to do if `gen_version` differs from the
/// current one (the edits were made on terrain from older rules).
pub fn load(data: &[u8]) -> Result<Loaded, LoadError> {
    let mut at = 0usize;
    let mut take = |n: usize| -> Result<&[u8], LoadError> {
        let s = data.get(at..at + n).ok_or(LoadError::Truncated)?;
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
    let gen_version = i64::from_le_bytes(take(8)?.try_into().unwrap());
    let seed = u32::from_le_bytes(take(4)?.try_into().unwrap());
    let mut f = || -> Result<f64, LoadError> { Ok(f64::from_le_bytes(take(8)?.try_into().unwrap())) };
    let r_meters = f()?;
    let mut rules = RulesA::default();
    rules.girth = f()?;
    rules.branching = f()?;
    rules.foliage = f()?;
    rules.density = f()?;
    drop(f);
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
        let mode = if take(1)?[0] == 0 { EditMode::Dig } else { EditMode::Fill };
        edits.push(EditOp { cell: Cell::new(i[0], i[1], i[2]), center: [c[0], c[1], c[2], c[3]], radius: c[4], mode });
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
            lamps.push(Lamp { cell: Cell::new(i[0], i[1], i[2]), pos: p });
        }
    }
    Ok(Loaded { gen_version, seed, r_meters, rules, edits, lamps })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn save_roundtrip() {
        let params = WorldParams::default();
        let mut e = EditLayer::default();
        e.push(EditOp { cell: Cell::new(3, -4, 2), center: to_h(0.3, 0.4, 1.5), radius: 0.004, mode: EditMode::Dig });
        e.push(EditOp { cell: Cell::new(1 << 40, 7, -9), center: to_h(0.9, 0.1, 1.1), radius: 0.01, mode: EditMode::Fill });
        let lamps = vec![Lamp { cell: Cell::new(2, 3, -1), pos: to_h(0.5, 0.5, 1.5) }];
        let bytes = save(&params, &e, &lamps);
        let l = load(&bytes).unwrap();
        assert_eq!(l.seed, params.seed);
        assert_eq!(l.gen_version, GEN_VERSION);
        assert_eq!(l.edits.ops, e.ops);
        assert_eq!(l.lamps, lamps);
        // a version-1 save (no lamps) still loads
        let mut v1 = bytes[..bytes.len() - 4 - 7 * 8].to_vec();
        v1[4..8].copy_from_slice(&1u32.to_le_bytes());
        let l1 = load(&v1).unwrap();
        assert_eq!(l1.edits.ops, e.ops);
        assert!(l1.lamps.is_empty());
        assert_eq!(load(&bytes[..bytes.len() - 3]).err(), Some(LoadError::Truncated));
        assert_eq!(load(b"nope").err(), Some(LoadError::NotASave));
    }
    #[test]
    fn ops_reach_every_cell_they_touch() {
        let mut e = EditLayer::default();
        // a ball straddling the corner of four cells and the face to the parent
        let cells = e.push(EditOp { cell: Cell::new(5, 5, 0), center: to_h(1.0, 1.0, 1.98), radius: 0.05, mode: EditMode::Dig });
        assert!(cells.contains(&Cell::new(5, 5, 0)) && cells.contains(&Cell::new(6, 6, 0)));
        assert!(cells.contains(&Cell::new(5, 5, 0).parent()));
        assert_eq!(e.local_ops(Cell::new(6, 5, 0)).len(), 1);
    }
}
