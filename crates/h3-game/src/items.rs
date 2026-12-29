//! Kinds of items, which are data, and stacks of them.

/// Index into [`Kinds`]. It may differ between two versions of the game, so saves hold
/// the name instead.
pub type KindId = u16;

/// What an icon looks like, besides its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Something you have dug out.
    Lump,
    Mushroom,
    Fruit,
}

#[derive(Clone, Debug)]
pub struct Kind {
    /// Its name in saves and for scripts: never change it.
    pub id: String,
    /// Its name for people.
    pub label: String,
    /// sRGB.
    pub color: [f32; 3],
    pub shape: Shape,
    /// How much of it fits in one slot: cm³ of a material, pieces of anything else.
    pub most: u64,
}

/// All kinds of items there are.
#[derive(Clone, Debug, Default)]
pub struct Kinds(Vec<Kind>);

impl Kinds {
    /// Panics if two have the same name, or if nothing of one fits in a slot: the list
    /// is part of the game.
    pub fn new(all: Vec<Kind>) -> Kinds {
        for (i, k) in all.iter().enumerate() {
            assert!(k.most > 0, "nothing of {} fits in a slot", k.id);
            let twice = all[..i].iter().any(|o| o.id == k.id);
            assert!(!twice, "two kinds are called {}", k.id);
        }
        Kinds(all)
    }
    pub fn get(&self, id: KindId) -> &Kind {
        &self.0[id as usize]
    }
    pub fn by_id(&self, id: &str) -> Option<KindId> {
        self.0.iter().position(|k| k.id == id).map(|i| i as KindId)
    }
    pub fn iter(&self) -> impl Iterator<Item = (KindId, &Kind)> {
        self.0.iter().enumerate().map(|(i, k)| (i as KindId, k))
    }
}

/// So much of one kind. Never of nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    pub kind: KindId,
    pub n: u64,
    /// Identity of a unique item, or zero for interchangeable goods.
    pub own: u32,
}

impl Stack {
    pub fn of(kind: KindId, n: u64) -> Self {
        Self { kind, n, own: 0 }
    }
}
