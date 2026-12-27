//! Events for the front end, drained once per tick.

use crate::entities::Entity;
use h3_space::frame::Position;
use h3_space::tiling::Cell;
use std::fmt;

/// Something that happened during a tick, for whoever owns the front end.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    TerrainChanged {
        at: Position,
    },
    /// Somebody dug out this much of a material.
    Gathered {
        by: Entity,
        at: Position,
        material: &'static str,
        cm3: u64,
    },
    Spawned {
        e: Entity,
    },
    Died {
        e: Entity,
    },
    /// An entity became active: in a loaded cell, within reach of the player.
    /// Scripts (M3) save their state here.
    Activated {
        e: Entity,
    },
    /// An entity went dormant: out of reach or out of loaded cells. Scripts
    /// restore their state here.
    Dormant {
        e: Entity,
    },
    /// A queued command did not apply; `reason` says why.
    CommandRejected {
        e: Entity,
        reason: RejectReason,
    },
    /// A queued parameter change was unknown or out of range.
    ParamRejected {
        name: String,
    },
    /// A creature's script failed; the error starts with its file and line.
    ScriptFailed {
        error: String,
    },
    AreaLoaded {
        cell: Cell,
    },
    AreaUnloaded {
        cell: Cell,
    },
    /// Something changed slots: the container and the number of each.
    ItemMoved {
        from: (u32, u16),
        to: (u32, u16),
    },
    CastFired {
        caster: Entity,
    },
}

/// Why a queued command did not apply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RejectReason {
    /// The target is dormant: not simulated, out of the player's reach.
    Dormant,
    /// The target cannot die: the camera.
    Unkillable,
}

impl fmt::Display for Event {
    /// One machine-readable line per event, for the front end's event feed:
    /// a snake_case name followed by the event's numbers.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Event::TerrainChanged { at } => {
                let [u, v, w] = h3_space::lorentz::to_half(&at.p);
                write!(
                    f,
                    "terrain_changed {} {} {} {u:.4} {v:.4} {w:.4}",
                    at.cell.i, at.cell.j, at.cell.k
                )
            }
            Event::Gathered {
                by, material, cm3, ..
            } => write!(f, "gathered {} {material} {cm3}", by.0),
            Event::Spawned { e } => write!(f, "spawned {}", e.0),
            Event::Died { e } => write!(f, "died {}", e.0),
            Event::Activated { e } => write!(f, "activated {}", e.0),
            Event::Dormant { e } => write!(f, "dormant {}", e.0),
            Event::CommandRejected { e, reason } => write!(f, "command_rejected {} {reason}", e.0),
            Event::ScriptFailed { error } => write!(f, "script_failed {error}"),
            Event::ParamRejected { name } => write!(f, "param_rejected {name}"),
            Event::AreaLoaded { cell } => write!(f, "area_loaded {} {} {}", cell.i, cell.j, cell.k),
            Event::AreaUnloaded { cell } => {
                write!(f, "area_unloaded {} {} {}", cell.i, cell.j, cell.k)
            }
            Event::ItemMoved { from, to } => {
                write!(f, "item_moved {}:{} {}:{}", from.0, from.1, to.0, to.1)
            }
            Event::CastFired { caster } => write!(f, "cast_fired {}", caster.0),
        }
    }
}

impl fmt::Display for RejectReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RejectReason::Dormant => write!(f, "dormant"),
            RejectReason::Unkillable => write!(f, "unkillable"),
        }
    }
}

#[derive(Default)]
pub struct EventBus {
    pending: Vec<Event>,
}

impl EventBus {
    pub fn push(&mut self, e: Event) {
        self.pending.push(e);
    }

    /// How many events are waiting to be drained.
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Take everything, in push order.
    pub fn drain(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drain_empties_and_preserves_order() {
        let mut bus = EventBus::default();
        bus.push(Event::Spawned { e: Entity(1) });
        bus.push(Event::Died { e: Entity(2) });
        bus.push(Event::AreaLoaded {
            cell: Cell::new(1, 2, 3),
        });
        bus.push(Event::ItemMoved {
            from: (1, 0),
            to: (1, 3),
        });

        let out = bus.drain();
        assert_eq!(out.len(), 4);
        assert_eq!(out[0], Event::Spawned { e: Entity(1) });
        assert_eq!(out[1], Event::Died { e: Entity(2) });
        assert_eq!(
            out[2],
            Event::AreaLoaded {
                cell: Cell::new(1, 2, 3)
            }
        );
        assert_eq!(
            out[3],
            Event::ItemMoved {
                from: (1, 0),
                to: (1, 3),
            }
        );

        // drained: the bus is empty again
        assert!(bus.drain().is_empty());
    }
}
