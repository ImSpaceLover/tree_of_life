//! Items: what lies on the ground, what you carry, and how the one becomes the other.
//! What is dug out adds up where it was dug and drops there. It falls and comes to rest,
//! and close to you it flies into your satchel, as long as there is room.

use super::*;
use h3_engine::query::TerrainQuery;
use h3_game::container::{Container, Containers, Place};
use h3_game::items::{self, KindId, Kinds, Shape, Stack};
use h3_space::local::LocalFrame;
use std::collections::{BTreeMap, VecDeque};

/// The entity kind of what lies on the ground. It is in saves.
pub(super) const KIND_ITEM: u32 = 5;

/// The container that is your satchel, and how many rings it starts with.
pub const SATCHEL: u32 = 1;
const SATCHEL_RINGS: usize = 1;
/// The four places below the pouch, in key order.
pub const HOTBAR: u32 = 2;
pub const PLACES: usize = 4;

/// As large as a satchel may be made to hold what an old save has.
const SATCHEL_MOST_RINGS: usize = 2;

/// cm³ in a m³.
pub const M3: u64 = 1_000_000;
/// How much of a material fits in a slot.
const SLOT_CM3: u64 = 10_000 * M3;
/// So much of a material dug out drops at once; the rest when you stop.
const LUMP_CM3: u64 = 50 * M3;

/// Thousandths of what is broken that are left as items: nothing is lost.
pub(super) const ALL_OF_IT: u16 = 1000;

/// A scoop is paid so many ticks after it was taken. The streamer needs some of them, and
/// whatever it needs, the same digging pays on the same tick.
const PAID_AFTER: u64 = 12;
/// Ticks without anything new after which you have stopped digging.
const STOPPED_AFTER: u64 = 30;
/// Something dug out farther (m) than this from the last is another heap.
const HEAP_M: f64 = 10.0;

/// Items of a kind that lie this close (m) become one.
const JOIN_M: f64 = 2.0;
/// More than this many around you join wherever they lie.
const MOST_AROUND: usize = 200;

/// What lies within `PICK_M` (m) flies to you, `COMING_MS` (m/s) faster than you go, until
/// it is `TAKEN_M` away or you have left it behind. What you threw away must first have
/// been `LEFT_M` away.
const PICK_M: f64 = 3.0;
const COMING_MS: f64 = 10.0;
const TAKEN_M: f64 = 0.7;
const LEFT_BEHIND_M: f64 = 8.0;
const LEFT_M: f64 = 4.5;
const THROW_MS: f64 = 6.0;

/// The fastest anything falls (m/s).
const FALL_MS: f64 = 50.0;
/// What is left of its speed along the ground after a tick on it, and what of that into
/// the ground comes back.
const GRIP: f64 = 0.6;
const BOUNCE: f64 = 0.2;
/// It rests after so many ticks on the ground slower than this (m/s).
const STILL_MS: f64 = 0.6;
const STILL_TICKS: u32 = 6;
/// The most it is pushed out of the ground in a tick (m).
const OUT_M: f64 = 0.4;

/// Keep the old terrain indices stable. Growths stack by count.
pub(super) fn kinds() -> Kinds {
    let all = materials::ALL.iter().map(|m| items::Kind {
        id: m.id.into(),
        label: m.label.into(),
        color: m.color,
        shape: Shape::Lump,
        most: SLOT_CM3,
    });
    Kinds::new(all.chain(survival::goods::kinds()).collect())
}

/// How wide (m) an item with so much in it is: a heap 1,000 times as large is only about
/// twice as wide, or it would be a house.
fn width(n: u64) -> f64 {
    0.3 + 0.16 * (1.0 + n as f64 / M3 as f64).log10()
}

/// An item on the ground.
#[derive(Clone, Copy)]
pub(super) struct Lying {
    pub stack: Stack,
    /// Its middle, and how it is turned.
    pub frame: LocalFrame,
    /// The same a tick ago.
    last: Frame,
    /// In the frame's axes (m/s).
    vel: [f64; 3],
    /// It rests: nothing is done with it until the ground near it changes.
    pub still: bool,
    /// Ticks for which it has barely moved.
    slow: u32,
    /// You threw it away and haven't left it yet.
    pub thrown: bool,
    /// It is flying to you.
    coming: bool,
    /// Its place in the order in which they came to be.
    age: u64,
}

impl Lying {
    pub(super) fn new(stack: Stack, frame: LocalFrame) -> Lying {
        Lying {
            stack,
            frame,
            last: frame.anchor,
            vel: [0.0; 3],
            still: false,
            slow: 0,
            thrown: false,
            coming: false,
            age: 0,
        }
    }

    fn at(&self) -> Position {
        self.frame.anchor.pos()
    }

    fn go(&mut self, way: [f64; 3], far: f64) {
        self.frame.step(way.map(|x| x * far));
    }

    /// One tick of falling.
    fn fall(&mut self, ground: &impl TerrainQuery) {
        let r_m = self.frame.r_meters;
        let half = 0.5 * width(self.stack.n);
        let gap = |f: &LocalFrame| ground.sample(&f.anchor.pos()).map(|d| d * r_m - half);
        // where nothing is known yet, it waits
        let Some(mut free) = gap(&self.frame) else {
            return;
        };
        let at = self.at();
        let g = self.frame.dir_to_m(&at, &ground.gravity(&at));
        let g = g.map(|x| x * r_m);
        for (v, g) in self.vel.iter_mut().zip(g) {
            *v += g * TICK_S;
        }
        let speed = len(self.vel);
        if speed < 1e-3 {
            // nothing pulls it
            self.slow += 1;
            self.still = self.slow >= STILL_TICKS;
            return;
        }
        let way = self.vel.map(|x| x / speed);
        let speed = speed.min(FALL_MS);
        self.vel = way.map(|x| x * speed);
        let mut left = speed * TICK_S;
        while left > 1e-6 && free > 0.0 {
            let step = left.min(free.max(0.05));
            self.go(way, step);
            left -= step;
            let Some(d) = gap(&self.frame) else { return };
            free = d;
        }
        if free > 0.0 {
            self.slow = 0;
            return;
        }
        // which way out is
        let h = 0.15;
        let side = |i: usize, h: f64| {
            let mut m = [0.0; 3];
            m[i] = h;
            ground.sample(&self.frame.to_h(m))
        };
        let slope = |i: usize| Some(side(i, h)? - side(i, -h)?);
        let (Some(x), Some(y), Some(z)) = (slope(0), slope(1), slope(2)) else {
            return;
        };
        let steep = len([x, y, z]);
        let pull = len(g).max(1e-9);
        // so deep that no side is nearer than another: up
        let out = if steep > 1e-12 {
            [x, y, z].map(|a| a / steep)
        } else {
            g.map(|a| -a / pull)
        };
        self.go(out, (-free).min(OUT_M));
        let into = dot(self.vel, out).min(0.0);
        for (v, n) in self.vel.iter_mut().zip(out) {
            let along = *v - into * n;
            *v = GRIP * along - BOUNCE * into * n;
        }
        // the ground carries it, and it is not still being pushed out
        let lies = dot(out, g) < 0.0 && -free < 0.5 * OUT_M;
        self.slow = if lies && len(self.vel) < STILL_MS {
            self.slow + 1
        } else {
            0
        };
        if self.slow >= STILL_TICKS {
            self.still = true;
            self.vel = [0.0; 3];
            // it lies flat, turned as it was
            let f = &self.frame;
            let (up, ahead) = (f.dir_to_h(out), scale(&f.anchor.m.col(2), -1.0));
            self.frame = LocalFrame::upright(self.at(), &up, &ahead, r_m);
        }
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// What was dug out lately and hasn't dropped yet.
#[derive(Clone, Copy)]
struct Heap {
    what: Tally,
    /// Where the last of it was dug, and when it was paid.
    at: Position,
    tick: u64,
}

pub(super) struct Items {
    pub kinds: Kinds,
    pub containers: Containers,
    pub lying: BTreeMap<Entity, Lying>,
    /// The next one's age.
    born: u64,
    /// When each edit is to be paid that the streamer has yet to answer...
    owed: VecDeque<(u64, u16)>,
    /// ...and what it answered.
    came: VecDeque<(u64, Yield)>,
    heap: Option<Heap>,
    /// There is some of this at your feet that doesn't fit into the satchel.
    no_room: Option<KindId>,
}

impl Default for Items {
    fn default() -> Items {
        Items {
            kinds: kinds(),
            containers: empty_satchel(SATCHEL_RINGS),
            lying: BTreeMap::new(),
            born: 0,
            owed: VecDeque::new(),
            came: VecDeque::new(),
            heap: None,
            no_room: None,
        }
    }
}

fn empty_satchel(rings: usize) -> Containers {
    let mut all = Containers::default();
    all.insert(SATCHEL, Container::new(rings));
    all
}

/// The satchel for what an older save has gathered, however much it is.
pub(super) fn satchel_of(kinds: &Kinds, have: &Tally) -> Containers {
    let have = materials::ALL.iter().zip(have);
    let have: Vec<Stack> = have
        .filter_map(|(m, &n)| kinds.by_id(m.id).map(|kind| Stack::of(kind, n)))
        .filter(|s| s.n > 0)
        .collect();
    for rings in SATCHEL_RINGS..=SATCHEL_MOST_RINGS {
        let mut c = Container::new(rings);
        if have.iter().all(|s| c.add(kinds, s.kind, s.n) == 0) {
            let mut all = Containers::default();
            all.insert(SATCHEL, c);
            return all;
        }
    }
    // too much for any: one slot for each, larger than allowed
    let mut all = empty_satchel(SATCHEL_MOST_RINGS);
    let c = all.get_mut(SATCHEL).expect("it was just put there");
    for (slot, s) in have.into_iter().enumerate() {
        c.put(slot, s);
    }
    all
}

impl Items {
    /// Top up the hotbar without claiming a new place. Unique items go straight
    /// into a free pocket, keeping their number.
    fn stow(&mut self, mut stack: Stack) -> u64 {
        if stack.own == 0 {
            if let Some(bar) = self.containers.get_mut(HOTBAR) {
                stack.n = bar.join(&self.kinds, stack.kind, stack.n);
            }
        }
        self.containers
            .get_mut(SATCHEL)
            .map_or(stack.n, |bag| bag.add_stack(&self.kinds, stack))
    }

    /// How many edits the streamer has yet to answer.
    pub(super) fn unpaid(&self) -> usize {
        self.owed.len()
    }
    /// `leaves` thousandths of what an edit breaks will be there as items.
    pub(super) fn owe(&mut self, now: u64, leaves: u16) {
        self.owed.push_back((now + PAID_AFTER, leaves));
    }
    /// The streamer answers in the order of the edits.
    pub(super) fn answer(&mut self, mut y: Yield) {
        let (due, leaves) = self.owed.pop_front().unwrap_or((0, ALL_OF_IT));
        for n in &mut y.what {
            *n = (*n as u128 * leaves as u128 / ALL_OF_IT as u128) as u64;
        }
        self.came.push_back((due, y));
    }
    /// The list of edits is another one: whatever is still to come belongs to the old one.
    pub(super) fn forget_owed(&mut self) {
        self.owed.clear();
        self.came.clear();
        self.heap = None;
    }

    pub(super) fn satchel(&self) -> Option<&Container> {
        self.containers.get(SATCHEL)
    }

    /// Whether `e` can go anywhere: everything but an item at rest.
    pub(super) fn moves(&self, e: Entity) -> bool {
        self.lying.get(&e).is_none_or(|l| !l.still)
    }

    /// The ground changed within `reach` (m) of `at`.
    pub(super) fn wake_near(&mut self, at: &Position, reach: f64) {
        for l in self.lying.values_mut().filter(|l| l.still) {
            if l.at().dist(at) * l.frame.r_meters < reach + 2.0 {
                (l.still, l.slow) = (false, 0);
            }
        }
    }
    /// What lies on the ground, the oldest first.
    pub(super) fn by_age(&self) -> Vec<(Entity, &Lying)> {
        let mut all: Vec<_> = self.lying.iter().map(|(&e, l)| (e, l)).collect();
        all.sort_by_key(|(_, l)| l.age);
        all
    }
    pub(super) fn wake_all(&mut self) {
        for l in self.lying.values_mut() {
            (l.still, l.slow) = (false, 0);
        }
    }
}

/// An item as it is on screen.
#[derive(Clone, Copy, Debug)]
pub struct ShownItem {
    pub entity: Entity,
    pub kind: KindId,
    /// Its middle: y is up.
    pub frame: LocalFrame,
    /// How wide it is (m).
    pub width: f64,
}

impl World {
    /// What there are for items.
    pub fn item_kinds(&self) -> &Kinds {
        &self.items.kinds
    }
    /// What holds items: your satchel is [`SATCHEL`].
    pub fn containers(&self) -> &Containers {
        &self.items.containers
    }
    /// How much of each material you carry (cm³).
    pub fn gathered(&self) -> Tally {
        std::array::from_fn(|id| {
            let kind = self.items.kinds.by_id(materials::ALL[id].id);
            let satchel = self.items.satchel();
            kind.zip(satchel).map_or(0, |(k, c)| c.total(k))
        })
    }
    /// Top up the hotbar, then the satchel. Returns how much didn't fit.
    pub fn give(&mut self, kind: KindId, n: u64) -> u64 {
        self.items.stow(Stack::of(kind, n))
    }
    /// What lies at your feet and doesn't fit into your satchel, if anything.
    pub fn no_room_for(&self) -> Option<&str> {
        let kind = self.items.no_room?;
        Some(&self.items.kinds.get(kind).label)
    }

    /// What lies on the ground (or falls, or flies to you), as of now.
    pub fn items(&self) -> impl Iterator<Item = ShownItem> + '_ {
        let k = self.engine.clock.phase();
        self.items.lying.iter().map(move |(&entity, l)| ShownItem {
            entity,
            kind: l.stack.kind,
            frame: LocalFrame::new(
                if l.still {
                    l.frame.anchor
                } else {
                    l.last.between(&l.frame.anchor, k)
                },
                l.frame.r_meters,
            ),
            width: width(l.stack.n),
        })
    }

    /// What lies where `op` changes the ground may fall, or be in it.
    pub(super) fn wake_items(&mut self, op: &EditOp) {
        let at = Position::new(op.cell, op.center);
        self.items.wake_near(&at, op.radius * self.params.r_meters);
    }

    /// Put an item into the world. It falls from where it is.
    pub(super) fn lay(&mut self, mut l: Lying) -> Entity {
        let at = l.at();
        l.age = self.items.born;
        self.items.born += 1;
        let e = self.engine.store.spawn_with(KIND_ITEM, at, None);
        self.engine.spatial.insert(e, at);
        self.items.lying.insert(e, l);
        e
    }

    fn take_away(&mut self, e: Entity) {
        self.items.lying.remove(&e);
        self.engine.store.despawn(e);
        self.engine.spatial.remove(e);
    }

    /// No items anywhere: neither on the ground nor with you.
    pub(super) fn clear_items(&mut self) {
        let all: Vec<Entity> = self.items.lying.keys().copied().collect();
        for e in all {
            self.take_away(e);
        }
        self.items = Items::default();
    }

    /// `y` was dug out: it goes on the heap, and large parts of it drop.
    fn heap_up(&mut self, y: &Yield) {
        for (id, cm3) in y.what.iter().enumerate().filter(|(_, &cm3)| cm3 > 0) {
            self.engine.bus.push(Event::Gathered {
                by: Entity(y.by),
                at: y.at,
                material: materials::ALL[id].id,
                cm3: *cm3,
            });
        }
        if y.what.iter().all(|&n| n == 0) {
            return;
        }
        let far = |h: &Heap| h.at.dist(&y.at) * self.params.r_meters > HEAP_M;
        if self.items.heap.as_ref().is_some_and(far) {
            self.drop_heap(0);
        }
        let mut what = self.items.heap.map_or(Tally::default(), |h| h.what);
        for (a, b) in what.iter_mut().zip(y.what) {
            *a = a.saturating_add(b);
        }
        self.items.heap = Some(Heap {
            what,
            at: y.at,
            tick: self.engine.now,
        });
        self.drop_heap(LUMP_CM3);
    }

    /// Drop every material of the heap of which there is at least so much.
    fn drop_heap(&mut self, least: u64) {
        let Some(mut h) = self.items.heap.take() else {
            return;
        };
        for (id, n) in h.what.iter_mut().enumerate() {
            let kind = self.items.kinds.by_id(materials::ALL[id].id);
            let Some(kind) = kind.filter(|_| *n > 0 && *n >= least) else {
                continue;
            };
            let stack = Stack::of(kind, std::mem::take(n));
            let g = Ground(self.field()).gravity(&h.at);
            let any = complete_basis(&h.at.p, &[]);
            let up = if mdot(&g, &g) > 1e-24 {
                scale(&g, -1.0)
            } else {
                any[1]
            };
            let mut f = LocalFrame::upright(h.at, &up, &any[0], self.params.r_meters);
            // each of them is turned another way, and none starts inside another
            f.turn(2.4 * self.items.born as f64);
            f.step([0.0, 0.0, -0.3]);
            self.lay(Lying::new(stack, f));
        }
        if h.what.iter().any(|&n| n > 0) {
            self.items.heap = Some(h);
        }
    }

    /// Everything dug out so far drops now, as far as it is known.
    pub(super) fn drop_all_dug(&mut self) {
        while let Some((_, y)) = self.items.came.pop_front() {
            self.heap_up(&y);
        }
        self.drop_heap(0);
    }

    /// One tick of all items.
    pub(super) fn tick_items(&mut self) {
        let now = self.engine.now;
        while self.items.came.front().is_some_and(|(due, _)| *due <= now) {
            let (_, y) = self.items.came.pop_front().expect("it is there");
            self.heap_up(&y);
        }
        if (self.items.heap).is_some_and(|h| now >= h.tick + STOPPED_AFTER) {
            self.drop_heap(0);
        }
        if !self.items.lying.is_empty() {
            self.move_items();
        }
        self.items.no_room = self.pick_up();
    }

    /// Whatever isn't at rest falls or flies; what comes to rest joins its like.
    fn move_items(&mut self) {
        let mut all = std::mem::take(&mut self.items.lying);
        let r_m = self.params.r_meters;
        let you = self.body_pos();
        let speed = COMING_MS + self.player.speed_m_s(r_m);
        let mut around = 0;
        let mut moved = vec![];
        let mut rested = vec![];
        {
            let ground = Ground(self.field());
            for (&e, l) in &mut all {
                l.frame.r_meters = r_m;
                if !self.engine.store.is_active(e) {
                    l.last = l.frame.anchor;
                    continue;
                }
                around += 1;
                if l.still {
                    continue;
                }
                l.last = l.frame.anchor;
                if l.coming {
                    let to = l.frame.to_m(&you);
                    let far = len(to).max(1e-9);
                    l.vel = to.map(|x| x / far * speed);
                    l.go(to.map(|x| x / far), (speed * TICK_S).min(far));
                } else {
                    l.fall(&ground);
                }
                moved.push((e, l.at()));
                if l.still {
                    rested.push(e);
                }
            }
        }
        self.items.lying = all;
        for (e, at) in moved {
            self.engine.store.set_pos(e, at);
            self.engine.spatial.move_to(e, at);
        }
        for e in rested {
            self.join_neighbour(e);
        }
        while around > MOST_AROUND && self.join_oldest() {
            around -= 1;
        }
    }

    /// `e` came to rest: if one of its kind rests beside it, the two are one from now on.
    fn join_neighbour(&mut self, e: Entity) {
        // an earlier one may have taken it in
        let Some(l) = self.items.lying.get(&e) else {
            return;
        };
        let (at, r_m) = (l.at(), l.frame.r_meters);
        let others = self.items.lying.iter();
        let near = others.filter_map(|(&o, x)| {
            let like = l.stack.own == 0
                && x.stack.own == 0
                && o != e
                && x.still
                && x.stack.kind == l.stack.kind;
            let far = like.then(|| x.at().dist(&at) * r_m)?;
            (far < JOIN_M).then_some((far, x.age, o))
        });
        let best = near.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        if let Some((_, age, o)) = best {
            let (from, to) = if age < l.age { (e, o) } else { (o, e) };
            self.join(from, to);
        }
    }

    /// The oldest around you joins the next of its kind. False if all kinds differ.
    fn join_oldest(&mut self) -> bool {
        let store = &self.engine.store;
        let all = self
            .items
            .lying
            .iter()
            .filter(|(&e, l)| l.stack.own == 0 && store.is_active(e));
        let mut all: Vec<_> = all.map(|(&e, l)| (l.age, l.stack.kind, e)).collect();
        all.sort();
        for (i, (_, kind, from)) in all.iter().enumerate() {
            if let Some((_, _, to)) = all[i + 1..].iter().find(|o| o.1 == *kind) {
                self.join(*from, *to);
                return true;
            }
        }
        false
    }

    fn join(&mut self, from: Entity, to: Entity) {
        let Some(l) = self.items.lying.get(&from).copied() else {
            return;
        };
        if let Some(t) = self.items.lying.get_mut(&to) {
            t.stack.n = t.stack.n.saturating_add(l.stack.n);
            t.thrown |= l.thrown;
            self.take_away(from);
        }
    }

    /// What is close flies to you, and what has arrived is yours. Returns a kind that is
    /// close and has no room.
    fn pick_up(&mut self) -> Option<KindId> {
        if self.is_dead() {
            for l in self.items.lying.values_mut() {
                l.coming = false;
            }
            return None;
        }
        let you = self.body_pos();
        let r_m = self.params.r_meters;
        let (mut no_room, mut arrived) = (None, vec![]);
        let items = &mut self.items;
        let satchel = items.containers.get(SATCHEL);
        let bar = items.containers.get(HOTBAR);
        for (&e, l) in &mut items.lying {
            if !self.engine.store.is_active(e) {
                l.coming = false;
                continue;
            }
            let far = l.at().dist(&you) * r_m;
            l.thrown &= far < LEFT_M;
            let near = far < if l.coming { LEFT_BEHIND_M } else { PICK_M };
            let wanted = near && !l.thrown;
            let room = wanted
                && (if l.stack.own != 0 {
                    satchel.is_some_and(|c| c.slots().iter().any(Option::is_none))
                } else {
                    satchel.is_some_and(|c| c.room(&items.kinds, l.stack.kind) > 0)
                        || bar.is_some_and(|c| c.clone().join(&items.kinds, l.stack.kind, 1) == 0)
                });
            if wanted && !room {
                no_room = Some(l.stack.kind);
            }
            if room && !l.coming {
                (l.still, l.slow) = (false, 0);
            }
            l.coming = room;
            if room && far < TAKEN_M {
                arrived.push((l.age, e));
            }
        }
        arrived.sort();
        for (_, e) in arrived {
            let stack = self.items.lying[&e].stack;
            let left = self.items.stow(stack);
            if left < stack.n {
                self.fights.sounds.emit("pickup", self.items.lying[&e].at());
            }
            if left == 0 {
                self.take_away(e);
            } else if let Some(l) = self.items.lying.get_mut(&e) {
                l.stack.n = left;
                (l.coming, l.vel) = (false, [0.0; 3]);
            }
        }
        no_room
    }

    /// The command to move something from slot to slot.
    pub(super) fn move_item(&mut self, from: (u32, u16), to: (u32, u16), n: u64) {
        let place = |(container, slot)| Place { container, slot };
        let items = &mut self.items;
        if (items.containers).shift(&items.kinds, place(from), place(to), n) {
            self.engine.bus.push(Event::ItemMoved { from, to });
        }
    }

    /// The command to throw something away: it flies where you look.
    pub(super) fn throw_item(&mut self, (container, slot): (u32, u16), n: u64) {
        if self.is_dead() {
            return;
        }
        let Some(c) = self.items.containers.get_mut(container) else {
            return;
        };
        let Some(stack) = c.slots().get(slot as usize).copied().flatten() else {
            return;
        };
        let n = c.take_from(slot as usize, n);
        if n == 0 {
            return;
        }
        let r_m = self.params.r_meters;
        let mut l = Lying::new(Stack { n, ..stack }, LocalFrame::new(self.body_at(), r_m));
        let (sin, cos) = self.player.pitch.sin_cos();
        let own = match self.player.mode {
            Mode::Fly => self.player.fly_vel,
            Mode::Walk => self.player.vel,
        };
        let ahead = [0.0, sin, -cos];
        l.vel = std::array::from_fn(|i| THROW_MS * ahead[i] + own[i] * r_m);
        l.thrown = true;
        self.lay(l);
    }

    /// Put back what a save has: the containers, and what lay on the ground with the
    /// handles it had. The store is the one from the save, or a new one.
    pub(super) fn take_items(&mut self, containers: Containers, lying: Vec<(Entity, Lying)>) {
        self.items = Items {
            containers,
            ..Default::default()
        };
        if self.items.satchel().is_none() {
            let c = Container::new(SATCHEL_RINGS);
            self.items.containers.insert(SATCHEL, c);
        }
        for (e, mut l) in lying {
            l.frame.r_meters = self.params.r_meters;
            let known = self.engine.store.kind(e) == Some(KIND_ITEM);
            if known && !self.items.lying.contains_key(&e) {
                l.age = self.items.born;
                self.items.born += 1;
                self.items.lying.insert(e, l);
                self.engine.store.set_pos(e, l.at());
                self.engine.spatial.move_to(e, l.at());
            } else {
                self.lay(l);
            }
        }
        // nothing is an item without something in it
        let mut empty = vec![];
        let store = &self.engine.store;
        store.each(&mut |e| {
            if store.kind(e) == Some(KIND_ITEM) && !self.items.lying.contains_key(&e) {
                empty.push(e);
            }
        });
        for e in empty {
            self.take_away(e);
        }
        self.prepare_pockets();
    }
}

pub mod probes {
    use super::*;

    /// What 200 items cost a tick (µs): all of them falling at once, and lying there.
    pub fn items() -> Vec<(String, f64)> {
        let mut w = World::new(WorldParams {
            view: 1.0,
            voxel_range: 0.2,
            ..WorldParams::default()
        });
        w.enter_world(TestWorld::Cylinder, Some(220.0));
        let still = FrameInput::default();
        for _ in 0..600 {
            w.update(TICK_S, &still);
            w.sync_streamer();
        }
        scatter(&mut w, MOST_AROUND);
        let mut took = vec![];
        for _ in 0..600 {
            w.apply_commands();
            let t0 = Instant::now();
            w.tick_items();
            took.push(t0.elapsed().as_secs_f64() * 1e6);
        }
        let mean = |t: &[f64]| t.iter().sum::<f64>() / t.len() as f64;
        // the first ticks fall, the last ones lie
        let (falling, lying) = (mean(&took[..60]), mean(&took[500..]));
        let left = w.items().count();
        let restless = w.items.lying.values().filter(|l| !l.still).count();
        let failed =
            falling > 2000.0 || lying > 200.0 || left < MOST_AROUND * 9 / 10 || restless > 0;
        vec![
            ("falling_us_per_tick".into(), falling),
            ("lying_us_per_tick".into(), lying),
            ("items".into(), left as f64),
            ("restless".into(), restless as f64),
            ("failed".into(), failed as u8 as f64),
        ]
    }

    /// Put `n` items 4 m above the ground in front of you, 3 m apart.
    pub(super) fn scatter(w: &mut World, n: usize) {
        let wood = w.items.kinds.by_id("wood").expect("there is wood");
        for i in 0..n {
            let mut f = w.body_frame();
            let (row, col) = (i / 10, i % 10);
            f.step([3.0 * col as f64 - 13.5, 4.0, -6.0 - 3.0 * row as f64]);
            w.lay(Lying::new(Stack::of(wood, M3), f));
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::creatures::tests::{run, small_branch, spider};
    use super::*;
    use h3_space::rng::Rng;

    /// All there is of each material: with you, on the ground, and on its way there.
    pub fn everywhere(w: &World) -> Tally {
        let mut all = w.gathered();
        let mut more = |id: usize, n: u64| all[id] += n;
        for l in w.items.lying.values() {
            more(l.stack.kind as usize, l.stack.n);
        }
        let came = w.items.came.iter().map(|(_, y)| y.what);
        for what in came.chain(w.items.heap.map(|h| h.what)) {
            (0..what.len()).for_each(|id| more(id, what[id]));
        }
        all
    }

    fn dug(w: &mut World) -> Tally {
        let mut all = Tally::default();
        for e in w.drain_events() {
            if let Event::Gathered { material, cm3, .. } = e {
                all[materials::by_id(material).unwrap()] += cm3;
            }
        }
        all
    }

    fn wood(w: &World, n: u64) -> Stack {
        let kind = w.items.kinds.by_id("wood").unwrap();
        Stack::of(kind, n)
    }

    /// An item so many metres right of, above and behind your middle.
    fn put(w: &mut World, stack: Stack, at: [f64; 3]) -> Entity {
        let mut f = w.body_frame();
        f.step(at);
        w.lay(Lying::new(stack, f))
    }

    fn far(w: &World, e: Entity) -> f64 {
        w.items.lying[&e].at().dist(&w.body_pos()) * w.params.r_meters
    }

    /// How far (m) its underside is above the ground.
    fn above(w: &World, e: Entity) -> f64 {
        let l = &w.items.lying[&e];
        w.height_above_ground(&l.frame, [0.0; 3]).unwrap() - 0.5 * width(l.stack.n)
    }

    /// Dig here and there, walk about, throw things away and pick them up: what was dug
    /// out is always somewhere, to the cm³.
    #[test]
    fn nothing_dug_is_lost_or_made() {
        std::thread::scope(|s| {
            for seed in 0..3 {
                s.spawn(move || {
                    let mut w = small_branch(20.0);
                    w.free_building = true;
                    let mut rng = Rng::new(seed);
                    let (mut want, mut most, mut thrown) = (Tally::default(), 0, 0);
                    dug(&mut w);
                    for step in 0..120 {
                        let mut f = FrameInput {
                            brush_scale: rng.range(0.3, 2.0),
                            dig: rng.next() < 0.5,
                            ..Default::default()
                        };
                        f.player.forward = (rng.next() < 0.6) as u8 as f64;
                        f.player.yaw = rng.range(-1.0, 1.0);
                        f.player.pitch = rng.range(-0.8, 0.6);
                        if rng.next() < 0.2 {
                            let slot = (rng.next() * 9.0) as u16;
                            let n = (rng.next() * 60e6) as u64;
                            w.enqueue(Command::Throw {
                                from: (SATCHEL, slot),
                                n,
                            });
                            thrown += 1;
                        }
                        for _ in 0..12 {
                            w.update(TICK_S, &f);
                            w.sync_streamer();
                            (f.player.yaw, f.player.pitch) = (0.0, 0.0);
                        }
                        // what came is told when it is paid
                        for (a, b) in want.iter_mut().zip(dug(&mut w)) {
                            *a += b;
                        }
                        let mut have = everywhere(&w);
                        for (_, y) in &w.items.came {
                            (0..have.len()).for_each(|i| have[i] -= y.what[i]);
                        }
                        assert_eq!(have, want, "seed {seed}, step {step}");
                        most = most.max(w.items().count());
                    }
                    let have = w.gathered();
                    assert!(have.iter().sum::<u64>() > 10 * M3, "{have:?}");
                    assert!(most > 3 && thrown > 5, "{most} items, {thrown} thrown");
                });
            }
        });
    }

    /// The same digging, walking and throwing ends the same whatever the frame rate.
    #[test]
    fn items_do_not_depend_on_the_frame_rate() {
        let play = |fps: f64| {
            let mut w = small_branch(20.0);
            let mut t = 0;
            let mut phase = |w: &mut World, ticks: u64, f: FrameInput| {
                t += ticks;
                let end = w.engine_tick() + ticks;
                while w.engine_tick() < end {
                    w.update(1.0 / fps, &f);
                    w.sync_streamer();
                }
            };
            let look = |pitch| {
                let mut f = FrameInput::default();
                f.player.pitch = pitch;
                f
            };
            let dig = FrameInput {
                dig: true,
                brush_scale: 1.0,
                ..Default::default()
            };
            let mut walk = FrameInput::default();
            walk.player.forward = 1.0;
            w.update(0.0, &look(-0.6));
            phase(&mut w, 180, dig);
            phase(&mut w, 180, FrameInput::default());
            phase(&mut w, 120, walk);
            w.enqueue(Command::Throw {
                from: (SATCHEL, 0),
                n: 3 * M3,
            });
            w.enqueue(Command::MoveItem {
                from: (SATCHEL, 0),
                to: (SATCHEL, 5),
                n: 2 * M3,
            });
            phase(&mut w, 180, FrameInput::default());
            let mut lying: Vec<_> = w.items.by_age().iter().map(|(_, l)| **l).collect();
            lying.sort_by_key(|l| (l.stack.kind, l.stack.n / 10_000));
            let slots = w.containers().get(SATCHEL).unwrap().slots().to_vec();
            (slots, lying)
        };
        let ends = std::thread::scope(|s| {
            let all = [30.0, 60.0, 144.0].map(|fps| s.spawn(move || play(fps)));
            all.map(|h| h.join().unwrap())
        });
        assert!(ends[0].0[0].is_some() && ends[0].0[5].is_some());
        assert!(!ends[0].1.is_empty());
        for (slots, lying) in &ends[1..] {
            // what the streamer has worked out by now and what physics works out for
            // itself differ in the last digits, and so does what a scoop takes
            let alike = |a: &Stack, b: &Stack| a.kind == b.kind && a.n.abs_diff(b.n) < 1000;
            for (a, b) in slots.iter().zip(&ends[0].0) {
                let same = a
                    .zip(*b)
                    .map_or(a.is_none() && b.is_none(), |(a, b)| alike(&a, &b));
                assert!(same, "{a:?} {b:?}");
            }
            assert_eq!(lying.len(), ends[0].1.len());
            for (a, b) in lying.iter().zip(&ends[0].1) {
                assert!(alike(&a.stack, &b.stack), "{:?} {:?}", a.stack, b.stack);
                let apart = a.at().dist(&b.at()) * a.frame.r_meters;
                assert!(apart < 0.25, "{apart} m apart");
            }
        }
    }

    /// It falls, lies on the ground and stays there; when the ground goes it falls on,
    /// and filled in it comes out on top.
    #[test]
    fn it_lies_where_it_fell_until_the_ground_goes() {
        let mut w = small_branch(20.0);
        let stack = wood(&w, 8 * M3);
        let e = put(&mut w, stack, [0.0, 3.0, -9.0]);
        run(&mut w, 240);
        assert!(w.items.lying[&e].still);
        assert!(above(&w, e).abs() < 0.12, "{} m", above(&w, e));
        let there = w.items.lying[&e].at();
        run(&mut w, 120);
        assert_eq!(w.items.lying[&e].at(), there);
        for (dig, name) in [(true, "dug"), (false, "filled")] {
            let r_m = w.params.r_meters;
            let at = w.items.lying[&e].at();
            let radius = 3.0 / r_m;
            for _ in 0..12 {
                let on = w.stand(&LocalFrame::new(w.items.lying[&e].frame.anchor, r_m));
                let at = on.map_or(at, |f| f.anchor.pos());
                w.enqueue(if dig {
                    Command::Dig { at, radius }
                } else {
                    Command::Fill { at, radius }
                });
                run(&mut w, 5);
            }
            run(&mut w, 240);
            assert!(w.items.lying[&e].still, "{name}");
            assert!(above(&w, e).abs() < 0.15, "{name}: {} m", above(&w, e));
            let moved = w.items.lying[&e].at().dist(&at) * r_m;
            assert!(moved > 0.8, "{name}: it moved {moved} m");
        }
    }

    #[test]
    fn two_with_numbers_stay_two() {
        let mut w = small_branch(220.0);
        let pair = [7, 8].map(|own| Stack { own, ..wood(&w, 1) });
        let a = put(&mut w, pair[0], [0.0, 2.0, -9.0]);
        let b = put(&mut w, pair[1], [0.5, 2.0, -9.0]);
        run(&mut w, 200);
        assert!(w.items.lying[&a].still && w.items.lying[&b].still);
        probes::scatter(&mut w, MOST_AROUND);
        run(&mut w, 200);
        assert_eq!(w.items().count(), MOST_AROUND);
        let here = w.body_frame();
        for (e, s) in [a, b].into_iter().zip(pair) {
            assert_eq!(w.items.lying[&e].stack, s);
            w.items.lying.get_mut(&e).unwrap().frame = here;
        }
        w.pick_up();
        assert_eq!(&w.items.satchel().unwrap().slots()[..2], &pair.map(Some));
    }

    #[test]
    fn neighbours_join_and_there_are_never_too_many() {
        let mut w = small_branch(20.0);
        for x in [-0.6, 0.0, 0.6] {
            let stack = wood(&w, M3);
            put(&mut w, stack, [x, 2.0, -9.0]);
        }
        let bark = Stack::of(1, 5);
        put(&mut w, bark, [0.0, 3.0, -9.0]);
        run(&mut w, 200);
        let mut lying: Vec<_> = w.items.lying.values().map(|l| l.stack).collect();
        lying.sort_by_key(|s| s.kind);
        assert_eq!(lying, [wood(&w, 3 * M3), bark]);

        let mut w = small_branch(220.0);
        probes::scatter(&mut w, MOST_AROUND + 30);
        run(&mut w, 200);
        assert_eq!(w.items().count(), MOST_AROUND);
        let all: u64 = w.items.lying.values().map(|l| l.stack.n).sum();
        assert_eq!(all, (MOST_AROUND as u64 + 30) * M3);
    }

    /// What is close comes to you, but not what you have just thrown away, and what
    /// doesn't fit stays.
    #[test]
    fn it_comes_to_you_if_there_is_room() {
        let mut w = small_branch(20.0);
        let stack = wood(&w, 30);
        let near = put(&mut w, stack, [2.0, 0.5, 0.0]);
        let away = put(&mut w, stack, [6.0, 0.5, 0.0]);
        run(&mut w, 60);
        assert!(!w.items.lying.contains_key(&near) && w.items.lying.contains_key(&away));
        assert_eq!(w.gathered()[materials::WOOD], 30);
        assert_eq!(
            w.drain_sounds().filter(|(cue, _)| cue == "pickup").count(),
            1
        );

        w.player.pitch = -1.2;
        w.enqueue(Command::Throw {
            from: (SATCHEL, 0),
            n: 10,
        });
        run(&mut w, 1);
        let (&e, _) = w.items.lying.iter().find(|(_, l)| l.stack.n == 10).unwrap();
        run(&mut w, 300);
        assert!(far(&w, e) < PICK_M, "{} m", far(&w, e));
        assert_eq!(w.gathered()[materials::WOOD], 20, "you threw it away");
        let mut f = w.body_frame();
        let back = f.anchor.pos();
        f.step([0.0, 1.0, 8.0]);
        w.teleport_to(f.anchor.pos());
        run(&mut w, 5);
        w.teleport_to(back);
        run(&mut w, 60);
        assert_eq!(w.gathered()[materials::WOOD], 30);

        // full but for 7 cm³
        let kinds = w.items.kinds.clone();
        let c = w.items.containers.get_mut(SATCHEL).unwrap();
        c.add(&kinds, 0, 8 * SLOT_CM3 - 37);
        assert_eq!(c.room(&kinds, 0), 7);
        put(&mut w, stack, [2.0, 0.5, 0.0]);
        run(&mut w, 120);
        assert_eq!(w.gathered()[materials::WOOD], 8 * SLOT_CM3);
        assert_eq!(w.no_room_for(), Some("Wood"));
        assert_eq!(w.items().count(), 2);
        assert!(w.items.lying.values().any(|l| l.stack.n == 23));
        // the dead pick up nothing
        w.items.containers = empty_satchel(1);
        w.enqueue(Command::Damage {
            e: w.engine.body,
            amount: 1e9,
        });
        run(&mut w, 60);
        assert!(w.is_dead() && w.no_room_for().is_none());
        assert_eq!(w.gathered(), Tally::default());
    }

    /// Items on the ground, thrown or not, and every slot come back from a save; so does
    /// what a creature has in mind.
    #[test]
    fn a_save_keeps_items_and_minds() {
        let mut w = small_branch(20.0);
        let e = spider(&mut w);
        w.order_creatures(None);
        run(&mut w, 30);
        let kinds = w.items.kinds.clone();
        let mut c = Container::new(2);
        assert!(c.put(17, Stack::of(3, 11)));
        c.add(&kinds, 0, 12);
        let mut other = Container::new(0);
        other.add(&kinds, 5, 3);
        w.items.containers.insert(SATCHEL, c);
        w.items.containers.insert(40, other);
        let stack = wood(&w, 77);
        let lies = put(&mut w, stack, [6.0, 1.0, 0.0]);
        run(&mut w, 120);
        let falls = put(&mut w, stack, [9.0, 5.0, 0.0]);
        w.items.lying.get_mut(&falls).unwrap().thrown = true;
        let mind = w.minds.memories([(e, KIND_SPIDER)].into_iter());
        assert_eq!(mind.len(), 1, "it is after you");
        let bytes = w.save();

        let mut v = World::new(WorldParams {
            view: 1.0,
            voxel_range: 0.2,
            voxel_m: 4.0,
            ..WorldParams::default()
        });
        assert!(v.load(&bytes).is_ok());
        assert_eq!(v.containers(), w.containers());
        assert_eq!(v.minds.memories([(e, KIND_SPIDER)].into_iter()), mind);
        for x in [lies, falls] {
            let (a, b) = (&w.items.lying[&x], &v.items.lying[&x]);
            assert_eq!((a.stack, a.still, a.thrown), (b.stack, b.still, b.thrown));
            assert_eq!(a.frame.anchor.m.0, b.frame.anchor.m.0);
        }
        assert_eq!(v.save(), v.save());

        // cut anywhere, what was read before the cut is there
        let tail = w.save_living();
        let mut full = vec![];
        w.write_items(&mut full);
        for n in 1..tail.len() {
            match saving::read_living(&tail[..n]) {
                Ok(_) => panic!("cut at {n}, and nothing is missing"),
                Err(saving::Unread::Newer(v)) => panic!("version {v}"),
                Err(saving::Unread::Damaged(kept)) if n >= 4 + full.len() => {
                    assert_eq!(kept.containers, *w.containers());
                    assert_eq!(kept.lying.len(), 2);
                }
                Err(_) => {}
            }
        }
    }

    /// However much an older save has, all of it is there.
    #[test]
    fn what_older_saves_have_fits() {
        let k = kinds();
        let total = |c: &Container| -> Vec<u64> { k.iter().map(|(id, _)| c.total(id)).collect() };
        for (have, rings) in [
            ([5, 0, 7, 0, 0, 1], 1),
            ([SLOT_CM3 * 6, 9, 9, 0, 0, 0], 1),
            ([SLOT_CM3 * 6, 9, 9, 9, 0, 0], 2),
            ([SLOT_CM3 * 90, 9, 9, 9, 1, 2], 2),
        ] {
            let all = satchel_of(&k, &have);
            let c = all.get(SATCHEL).unwrap();
            // Legacy inventories carry no counted growths or organs.
            let mut expected = have.to_vec();
            expected.extend(survival::goods::GOODS.iter().map(|_| 0));
            assert_eq!((total(c), c.rings()), (expected, rings));
        }
    }
}
