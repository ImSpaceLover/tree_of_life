//! Events for the front end, drained once per tick.

use crate::entities::Entity;
use h3_space::frame::Position;
use h3_space::tiling::Cell;

/// Something that happened during a tick, for whoever owns the front end.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    TerrainChanged { at: Position },
    Spawned { e: Entity },
    Died { e: Entity },
    AreaLoaded { cell: Cell },
    AreaUnloaded { cell: Cell },
    ItemMoved { item: u32 },
    CastFired { caster: Entity },
}

#[derive(Default)]
pub struct EventBus {
    pending: Vec<Event>,
}

impl EventBus {
    pub fn push(&mut self, e: Event) {
        self.pending.push(e);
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
        bus.push(Event::ItemMoved { item: 9 });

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
        assert_eq!(out[3], Event::ItemMoved { item: 9 });

        // drained: the bus is empty again
        assert!(bus.drain().is_empty());
    }
}
