//! What holds items: slots on a piece of the hyperbolic plane ([`h3_space::h2`]). Your
//! satchel is one; so are a stash and, later, a chest or a wand.

use crate::items::{KindId, Kinds, Stack};
use h3_space::h2::{slots_within, MOST_RINGS};
use std::collections::BTreeMap;

/// Slots by their number, from the middle outward.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Container {
    rings: usize,
    slots: Vec<Option<Stack>>,
}

impl Container {
    pub fn row(slots: usize) -> Self {
        Self {
            rings: 0,
            slots: vec![None; slots],
        }
    }
    pub fn add_stack(&mut self, kinds: &Kinds, s: Stack) -> u64 {
        if s.own == 0 {
            return self.add(kinds, s.kind, s.n);
        }
        if let Some(slot) = self.slots.iter_mut().find(|x| x.is_none()) {
            *slot = Some(s);
            return 0;
        }
        s.n
    }

    pub fn new(rings: usize) -> Container {
        let mut c = Container {
            rings: 0,
            slots: vec![None],
        };
        c.grow(rings);
        c
    }
    pub fn rings(&self) -> usize {
        self.rings
    }
    /// Slots keep their numbers, so what is in them stays where it is. It never shrinks.
    pub fn grow(&mut self, rings: usize) {
        self.rings = rings.clamp(self.rings, MOST_RINGS);
        self.slots.resize(slots_within(self.rings), None);
    }

    pub fn slots(&self) -> &[Option<Stack>] {
        &self.slots
    }
    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }
    /// How much of a kind is in it.
    pub fn total(&self, kind: KindId) -> u64 {
        let all = self.slots.iter().flatten().filter(|s| s.kind == kind);
        all.fold(0, |sum, s| sum.saturating_add(s.n))
    }

    /// How much more of a kind fits in.
    pub fn room(&self, kinds: &Kinds, kind: KindId) -> u64 {
        let most = kinds.get(kind).most;
        let free = self.slots.iter().map(|s| match s {
            None => most,
            Some(s) if s.kind == kind => most.saturating_sub(s.n),
            Some(_) => 0,
        });
        free.fold(0, u64::saturating_add)
    }

    /// Top up interchangeable stacks without using free slots.
    pub fn join(&mut self, kinds: &Kinds, kind: KindId, mut n: u64) -> u64 {
        let most = kinds.get(kind).most;
        for s in self
            .slots
            .iter_mut()
            .flatten()
            .filter(|s| s.kind == kind && s.own == 0)
        {
            let some = n.min(most.saturating_sub(s.n));
            s.n += some;
            n -= some;
        }
        n
    }

    /// Put `n` in: first onto stacks of the same kind, then into free slots, the lowest
    /// numbers first. Returns how much didn't fit.
    pub fn add(&mut self, kinds: &Kinds, kind: KindId, mut n: u64) -> u64 {
        let most = kinds.get(kind).most;
        n = self.join(kinds, kind, n);
        for s in self.slots.iter_mut().filter(|s| s.is_none()) {
            let some = n.min(most);
            if some == 0 {
                break;
            }
            *s = Some(Stack::of(kind, some));
            n -= some;
        }
        n
    }

    /// Put a stack where nothing is, however large it is: saves from before there were
    /// slots may hold more than fits. False if there is something, or no such slot.
    pub fn put(&mut self, slot: usize, stack: Stack) -> bool {
        match self.slots.get_mut(slot) {
            Some(s) if s.is_none() && stack.n > 0 => {
                *s = Some(stack);
                true
            }
            _ => false,
        }
    }

    /// Take up to `n` out of one slot. Returns how much it was.
    pub fn take_from(&mut self, slot: usize, n: u64) -> u64 {
        let Some(at) = self.slots.get_mut(slot) else {
            return 0;
        };
        let Some(s) = at else { return 0 };
        let some = n.min(s.n);
        s.n -= some;
        if s.n == 0 {
            *at = None;
        }
        some
    }

    /// Take `n` of a kind from wherever it is, the outermost first. All or nothing.
    pub fn pay(&mut self, kind: KindId, n: u64) -> bool {
        if self.total(kind) < n {
            return false;
        }
        let mut left = n;
        for i in (0..self.slots.len()).rev() {
            if self.slots[i].is_some_and(|s| s.kind == kind) {
                left -= self.take_from(i, left);
            }
        }
        true
    }
}

/// One slot of one container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub container: u32,
    pub slot: u16,
}

/// All containers of a world, by id. Ids are never used again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Containers(BTreeMap<u32, Container>);

impl Containers {
    pub fn get(&self, id: u32) -> Option<&Container> {
        self.0.get(&id)
    }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut Container> {
        self.0.get_mut(&id)
    }
    pub fn insert(&mut self, id: u32, c: Container) {
        self.0.insert(id, c);
    }
    pub fn remove(&mut self, id: u32) -> Option<Container> {
        self.0.remove(&id)
    }
    pub fn iter(&self) -> impl Iterator<Item = (u32, &Container)> {
        self.0.iter().map(|(id, c)| (*id, c))
    }

    fn at(&mut self, p: Place) -> Option<&mut Option<Stack>> {
        self.0.get_mut(&p.container)?.slots.get_mut(p.slot as usize)
    }

    /// Move up to `n` from one slot to another. Onto the same kind it adds what fits;
    /// onto another it swaps, but only whole stacks. False if nothing changed.
    pub fn shift(&mut self, kinds: &Kinds, from: Place, to: Place, n: u64) -> bool {
        if from == to || n == 0 {
            return false;
        }
        let Some(have) = self.at(from).and_then(|s| *s) else {
            return false;
        };
        let Some(there) = self.at(to).map(|s| *s) else {
            return false;
        };
        let whole = n >= have.n;
        let most = kinds.get(have.kind).most;
        let (left, now) = match there {
            // a stack that is too large may go elsewhere, but it can't be made larger
            None if whole => (0, have.n),
            None => (have.n - n.min(most), n.min(most)),
            Some(t) if t.kind == have.kind && t.own == 0 && have.own == 0 => {
                let some = n.min(have.n).min(most.saturating_sub(t.n));
                (have.n - some, t.n + some)
            }
            Some(t) => {
                if whole {
                    *self.at(from).expect("it was there") = Some(t);
                    *self.at(to).expect("it was there") = Some(have);
                }
                return whole;
            }
        };
        let stack = |n: u64| (n > 0).then_some(Stack { n, ..have });
        *self.at(from).expect("it was there") = stack(left);
        *self.at(to).expect("it was there") = stack(now);
        left != have.n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::{Kind, Shape};
    use h3_space::rng::Rng;

    fn kinds() -> Kinds {
        let kind = |id: &str, most| Kind {
            id: id.into(),
            label: id.into(),
            color: [1.0; 3],
            shape: Shape::Lump,
            most,
        };
        Kinds::new(vec![kind("wood", 100), kind("resin", 100), kind("lamp", 1)])
    }
    fn at(container: u32, slot: u16) -> Place {
        Place { container, slot }
    }

    #[test]
    fn a_row_has_no_rings() {
        let mut c = Container::row(4);
        assert_eq!((c.slots().len(), c.rings()), (4, 0));
        assert!(c.put(3, Stack::of(0, 1)));
        assert!(!c.put(4, Stack::of(0, 1)));
    }

    #[test]
    fn join_leaves_free_slots_alone() {
        let mut c = Container::row(4);
        assert!(c.put(0, Stack::of(0, 95)));
        assert_eq!(c.join(&kinds(), 0, 10), 5);
        assert_eq!(c.slots(), &[Some(Stack::of(0, 100)), None, None, None]);
    }

    #[test]
    fn what_has_a_number_keeps_it() {
        let k = kinds();
        let mut c = Container::row(3);
        let a = Stack {
            kind: 2,
            n: 1,
            own: 7,
        };
        let b = Stack { own: 8, ..a };
        assert_eq!(c.add_stack(&k, a), 0);
        assert_eq!(c.add_stack(&k, b), 0);
        let mut all = Containers::default();
        all.insert(1, c);
        assert!(all.shift(&k, at(1, 0), at(1, 2), 1));
        assert_eq!(all.get(1).unwrap().slots(), &[None, Some(b), Some(a)]);
        assert!(all.shift(&k, at(1, 2), at(1, 1), 1));
        assert_eq!(all.get(1).unwrap().slots(), &[None, Some(a), Some(b)]);
    }

    /// Whatever is added, moved, split, swapped or paid, in whichever order: nothing is
    /// lost or made, no stack is empty and none is over its limit.
    #[test]
    fn nothing_is_lost_or_made() {
        let k = kinds();
        let mut moved = 0;
        for seed in 0..200 {
            let mut rng = Rng::new(seed);
            let mut below = |n: u64| (rng.next() * n as f64) as u64;
            let mut all = Containers::default();
            all.insert(1, Container::new(1));
            all.insert(7, Container::new(2));
            let mut want = [0u64; 3];
            for step in 0..400 {
                let kind = below(3) as KindId;
                let id = [1, 7][below(2) as usize];
                match below(8) {
                    0 | 1 => {
                        let n = below(150);
                        let room = all.get(id).unwrap().room(&k, kind);
                        let c = all.get_mut(id).unwrap();
                        let left = if kind == 2 {
                            (0..n)
                                .map(|i| {
                                    c.add_stack(
                                        &k,
                                        Stack {
                                            kind,
                                            n: 1,
                                            own: 1 + step * 150 + i as u32,
                                        },
                                    )
                                })
                                .sum()
                        } else {
                            c.add(&k, kind, n)
                        };
                        assert_eq!(n - left, n.min(room), "seed {seed}, step {step}");
                        want[kind as usize] += n - left;
                    }
                    2 => {
                        let slot = below(31) as usize;
                        let c = all.get_mut(id).unwrap();
                        let was = c.slots().get(slot).copied().flatten();
                        let some = c.take_from(slot, below(60));
                        if some > 0 {
                            want[was.unwrap().kind as usize] -= some;
                        }
                    }
                    3 => {
                        let n = below(120);
                        if all.get_mut(id).unwrap().pay(kind, n) {
                            want[kind as usize] -= n;
                        }
                    }
                    _ => {
                        // some of these slots, and one container, don't exist
                        let mut any = || {
                            let id = [1, 1, 7, 7, 7, 3][below(6) as usize];
                            // mostly those near the middle, where there is something
                            let slots = [6, 6, 31][below(3) as usize];
                            at(id, below(slots) as u16)
                        };
                        let (from, to) = (any(), any());
                        let before = all.clone();
                        let did = all.shift(&k, from, to, below(130));
                        assert_eq!(did, all != before, "seed {seed}, step {step}");
                        moved += did as u32;
                    }
                }
                for (kind, want) in want.iter().enumerate() {
                    let have: u64 = all.iter().map(|(_, c)| c.total(kind as KindId)).sum();
                    assert_eq!(have, *want, "seed {seed}, step {step}");
                }
                let mut stacks = all.iter().flat_map(|(_, c)| c.slots().iter().flatten());
                let mut ids = std::collections::BTreeSet::new();
                assert!(all
                    .iter()
                    .flat_map(|(_, c)| c.slots().iter().flatten())
                    .filter(|s| s.kind == 2)
                    .all(|s| s.own != 0 && ids.insert(s.own)));
                assert!(stacks.all(|s| s.n > 0 && s.n <= k.get(s.kind).most));
            }
        }
        assert!(moved > 200 * 20, "only {moved} moves");
    }

    #[test]
    fn stacks_fill_up_before_free_slots() {
        let k = kinds();
        let mut c = Container::new(1);
        assert_eq!(c.add(&k, 0, 130), 0);
        assert_eq!(c.add(&k, 1, 10), 0);
        assert_eq!(c.add(&k, 0, 80), 0);
        let of = |c: &Container| -> Vec<(KindId, u64)> {
            c.slots().iter().flatten().map(|s| (s.kind, s.n)).collect()
        };
        assert_eq!(of(&c), [(0, 100), (0, 100), (1, 10), (0, 10)]);
        assert_eq!(c.add(&k, 2, 9), 5, "four free slots, one lamp in each");
        assert!(!c.pay(0, 211), "there are 210");
        assert!(c.pay(0, 120), "the outermost goes first");
        assert_eq!(of(&c)[..3], [(0, 90), (1, 10), (2, 1)]);
    }

    #[test]
    fn moving_adds_swaps_and_splits() {
        let k = kinds();
        let mut all = Containers::default();
        let mut c = Container::new(1);
        assert!(c.put(0, Stack::of(0, 80)));
        assert!(c.put(1, Stack::of(0, 50)));
        assert!(c.put(2, Stack::of(1, 5)));
        assert!(!c.put(2, Stack::of(1, 5)) && !c.put(8, Stack::of(1, 5)));
        all.insert(1, c);
        let n = |all: &Containers, i: usize| all.get(1).unwrap().slots()[i].map(|s| (s.kind, s.n));
        assert!(all.shift(&k, at(1, 1), at(1, 0), 50), "only 20 fit");
        assert_eq!((n(&all, 0), n(&all, 1)), (Some((0, 100)), Some((0, 30))));
        assert!(!all.shift(&k, at(1, 1), at(1, 0), 50), "full");
        assert!(
            !all.shift(&k, at(1, 0), at(1, 2), 40),
            "half a stack can't swap"
        );
        assert!(all.shift(&k, at(1, 0), at(1, 2), 100));
        assert_eq!((n(&all, 0), n(&all, 2)), (Some((1, 5)), Some((0, 100))));
        assert!(all.shift(&k, at(1, 2), at(1, 7), 40));
        assert_eq!((n(&all, 2), n(&all, 7)), (Some((0, 60)), Some((0, 40))));
    }

    /// An old save may hold more of a kind than a slot does.
    #[test]
    fn a_stack_that_is_too_large_only_shrinks() {
        let k = kinds();
        let mut all = Containers::default();
        let mut c = Container::new(1);
        assert!(c.put(0, Stack::of(0, 900)));
        assert_eq!(c.add(&k, 0, 10), 0);
        assert_eq!(c.slots()[1], Some(Stack::of(0, 10)));
        all.insert(1, c);
        assert!(
            !all.shift(&k, at(1, 1), at(1, 0), 10),
            "nothing more goes on it"
        );
        assert!(
            all.shift(&k, at(1, 0), at(1, 5), 900),
            "but it can be moved"
        );
        assert!(all.shift(&k, at(1, 5), at(1, 0), 500));
        let c = all.get(1).unwrap();
        assert_eq!(c.slots()[0], Some(Stack::of(0, 100)));
        assert_eq!(c.slots()[5], Some(Stack::of(0, 800)));
    }

    #[test]
    fn a_larger_one_keeps_everything_in_place() {
        let k = kinds();
        let mut c = Container::new(1);
        c.add(&k, 0, 250);
        let before = c.slots().to_vec();
        c.grow(2);
        assert_eq!((c.rings(), c.slots().len()), (2, 29));
        assert_eq!(c.slots()[..8], before[..]);
        c.grow(0);
        assert_eq!(c.slots().len(), 29, "it never shrinks");
        c.grow(99);
        assert_eq!(c.rings(), MOST_RINGS);
    }
}
