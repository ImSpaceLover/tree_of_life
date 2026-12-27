//! Queued intents, applied at the next tick in a fixed order.

use crate::entities::Entity;
use h3_space::frame::Position;

/// An intent queued by the front end, a scenario or a replay. Commands
/// change nothing until a tick boundary flushes them.
#[derive(Clone, Debug)]
pub enum Command {
    Dig {
        at: Position,
        radius: f64,
    },
    Fill {
        at: Position,
        radius: f64,
    },
    Spawn {
        kind: u32,
        at: Position,
    },
    Despawn {
        e: Entity,
    },
    Damage {
        e: Entity,
        amount: f64,
    },
    /// Move `n` of what is in one slot to another. A slot is a container and its number.
    MoveItem {
        from: (u32, u16),
        to: (u32, u16),
        n: u64,
    },
    /// Throw `n` of what is in a slot on the ground in front of the body.
    Throw {
        from: (u32, u16),
        n: u64,
    },
    Cast {
        caster: Entity,
        program: u64,
    },
    SetParam {
        name: String,
        value: f64,
    },
}

impl Command {
    /// Fixed application order: dig/fill, spawn/despawn, damage,
    /// MoveItem and Throw, Cast, SetParam. Lower goes first.
    fn priority(&self) -> u8 {
        match self {
            Command::Dig { .. } | Command::Fill { .. } => 0,
            Command::Spawn { .. } | Command::Despawn { .. } => 1,
            Command::Damage { .. } => 2,
            Command::MoveItem { .. } | Command::Throw { .. } => 3,
            Command::Cast { .. } => 4,
            Command::SetParam { .. } => 5,
        }
    }

    /// Which group of the fixed order this command belongs to; for tests.
    #[cfg(test)]
    fn group(&self) -> &'static str {
        match self {
            Command::Dig { .. } | Command::Fill { .. } => "edit",
            Command::Spawn { .. } | Command::Despawn { .. } => "roster",
            Command::Damage { .. } => "damage",
            Command::MoveItem { .. } | Command::Throw { .. } => "item",
            Command::Cast { .. } => "cast",
            Command::SetParam { .. } => "param",
        }
    }
}

/// A queue of commands, flushed at tick boundaries.
#[derive(Default)]
pub struct CommandQueue {
    pending: Vec<Command>,
}

impl CommandQueue {
    pub fn push(&mut self, c: Command) {
        self.pending.push(c);
    }

    /// Take everything, sorted stably by priority (ties keep push order).
    pub fn drain(&mut self) -> Vec<Command> {
        let mut out = std::mem::take(&mut self.pending);
        out.sort_by_key(|c| c.priority());
        out
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use h3_space::tiling::Cell;

    fn pos() -> Position {
        Position::new(Cell::default(), [0.0, 0.0, 2.0, 2.0])
    }

    #[test]
    fn drain_comes_back_in_fixed_order() {
        let mut q = CommandQueue::default();
        // pushed in the wrong order on purpose
        q.push(Command::SetParam {
            name: "gravity".into(),
            value: 9.8,
        });
        q.push(Command::Spawn { kind: 1, at: pos() });
        q.push(Command::Dig {
            at: pos(),
            radius: 1.0,
        });
        q.push(Command::Cast {
            caster: Entity(1),
            program: 7,
        });
        q.push(Command::Damage {
            e: Entity(2),
            amount: 5.0,
        });
        q.push(Command::MoveItem {
            from: (1, 0),
            to: (1, 3),
            n: 5,
        });
        q.push(Command::Fill {
            at: pos(),
            radius: 2.0,
        });
        q.push(Command::Despawn { e: Entity(3) });
        assert_eq!(q.len(), 8);

        let out = q.drain();
        let groups: Vec<&str> = out.iter().map(|c| c.group()).collect();
        assert_eq!(
            groups,
            ["edit", "edit", "roster", "roster", "damage", "item", "cast", "param"]
        );
        // ties keep push order: the dig was pushed before the fill,
        // the spawn before the despawn
        assert!(matches!(out[0], Command::Dig { .. }));
        assert!(matches!(out[1], Command::Fill { .. }));
        assert!(matches!(out[2], Command::Spawn { .. }));
        assert!(matches!(out[3], Command::Despawn { .. }));
    }

    #[test]
    fn drain_empties_the_queue() {
        let mut q = CommandQueue::default();
        assert!(q.is_empty());
        q.push(Command::Dig {
            at: pos(),
            radius: 1.0,
        });
        assert_eq!(q.len(), 1);
        assert_eq!(q.drain().len(), 1);
        assert!(q.is_empty());
        assert!(q.drain().is_empty());
    }
}
