//! The loom and the game walk the same directed web. Only the caller knows
//! whether the wand could pay for a spell and where a hatch will happen.
use super::{goods::pockets, wand::Spell};

pub const SPELL_PAUSE: u64 = 6;
const BLOOM: u64 = 60;
const EDGE: u16 = u16::MAX;
const MAX_KNOTS: u16 = 256;
const MAX_CASTS: u8 = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Button {
    Left,
    Right,
    Steady,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Modifier {
    Swift,
    Heavy,
    Wide,
    Lasting,
    Frugal,
    Pursuit,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Knot {
    Cast(Button),
    Spell(Spell),
    Modifier(Modifier),
    /// The game calls it Branch. Here a branch is a limb of a tree.
    Fork,
    Hatch,
    LateBloom,
    Empty,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Placed {
    pub knot: Knot,
    pub side: u8,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Web {
    pub cells: [Option<Placed>; 29],
}

#[derive(Clone, Copy, Debug)]
pub struct Times {
    pub power: f64,
    pub duration: f64,
    pub range: f64,
    pub mana: f64,
    pub recharge: f64,
}
pub struct WandKind {
    pub id: &'static str,
    pub open: &'static [u16],
    pub recharge: u64,
    pub mana: f64,
    pub mana_s: f64,
    pub casts: &'static [(Button, Times)],
    /// The loom draws only the cells it has.
    pub bare: bool,
}
const LEFT: (Button, Times) = (
    Button::Left,
    Times {
        power: 1.,
        duration: 1.,
        range: 1.,
        mana: 1.,
        recharge: 1.,
    },
);
const RIGHT: (Button, Times) = (
    Button::Right,
    Times {
        power: 2.,
        duration: 2.,
        range: 1.5,
        mana: 2.5,
        recharge: 4.,
    },
);
const CONTINUOUS: (Button, Times) = (
    Button::Steady,
    Times {
        power: 0.1,
        duration: 0.1,
        range: 0.3,
        mana: 0.4,
        recharge: 0.25,
    },
);
pub static KINDS: [WandKind; 3] = [
    WandKind {
        id: "twig_wand",
        open: &[0, 1, 2, 3, 4, 5, 6, 7],
        recharge: 24,
        mana: 100.,
        mana_s: 3.,
        casts: &[LEFT, CONTINUOUS],
        bare: false,
    },
    WandKind {
        id: "ash_wand",
        open: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 11, 14, 17, 20, 23, 26],
        recharge: 21,
        mana: 100.,
        mana_s: 3.,
        casts: &[LEFT, RIGHT, CONTINUOUS],
        bare: false,
    },
    WandKind {
        id: SPLINTER,
        open: &[0, 1],
        recharge: 60,
        mana: 30.,
        mana_s: 1.,
        casts: &[(
            Button::Left,
            Times {
                power: 0.5,
                duration: 0.5,
                range: 0.5,
                mana: 1.,
                recharge: 1.,
            },
        )],
        bare: true,
    },
];
pub const SPLINTER: &str = "splinter_wand";
pub fn kind(id: &str) -> Option<&'static WandKind> {
    KINDS.iter().find(|k| k.id == id)
}

const EXTRA_GRAFTS: &[(Knot, &str)] = &[
    (Knot::Modifier(Modifier::Swift), "graft_swift"),
    (Knot::Modifier(Modifier::Heavy), "graft_heavy"),
    (Knot::Modifier(Modifier::Wide), "graft_wide"),
    (Knot::Modifier(Modifier::Lasting), "graft_lasting"),
    (Knot::Modifier(Modifier::Frugal), "graft_frugal"),
    (Knot::Modifier(Modifier::Pursuit), "graft_pursuit"),
    (Knot::Fork, "graft_fork"),
    (Knot::Hatch, "graft_hatch"),
    (Knot::LateBloom, "graft_bloom"),
];
impl Knot {
    pub fn id(self) -> &'static str {
        match self {
            Self::Cast(Button::Left) => "left",
            Self::Cast(Button::Right) => "right",
            Self::Cast(Button::Steady) => "steady",
            Self::Empty => "empty",
            _ => self.graft().unwrap(),
        }
    }
    pub fn of_graft(id: &str) -> Option<Self> {
        Spell::of_graft(id).map(Self::Spell).or_else(|| {
            EXTRA_GRAFTS
                .iter()
                .find(|(_, name)| *name == id)
                .map(|p| p.0)
        })
    }
    pub fn graft(&self) -> Option<&'static str> {
        match self {
            Self::Spell(s) => Some(s.about().graft),
            _ => EXTRA_GRAFTS.iter().find(|(k, _)| k == self).map(|p| p.1),
        }
    }
}

impl Web {
    fn set(&mut self, cell: usize, knot: Knot, side: u8) {
        self.cells[cell] = Some(Placed { knot, side });
    }
    pub fn first() -> Self {
        Self::of_sockets(false, [Some(Spell::Sever), None, Some(Spell::Light), None]).0
    }
    pub fn handmade() -> Self {
        Self::of_sockets(false, [None; 4]).0
    }
    /// What is on a wand of this kind when you find or make it.
    pub fn of_kind(kind: &WandKind) -> Self {
        let mut w = Self::handmade();
        match kind.id {
            SPLINTER => {
                w.cells = [None; 29];
                w.set(1, Knot::Cast(Button::Left), 0);
                w.set(0, Knot::Spell(Spell::Construct), 3);
            }
            "ash_wand" => w.grow_into_ash(),
            _ => {}
        }
        w
    }
    pub fn grow_into_ash(&mut self) {
        let taken = self.cells[3].is_some();
        if !taken {
            self.set(3, Knot::Empty, 3)
        }
        self.set(17, Knot::Cast(Button::Right), if taken { 3 } else { 0 });
    }
    pub fn of_sockets(
        ash: bool,
        [first, second, steady, hit]: [Option<Spell>; 4],
    ) -> (Self, Option<Spell>) {
        let mut w = Self { cells: [None; 29] };
        w.set(1, Knot::Cast(Button::Left), 6);
        w.set(
            5,
            Knot::Cast(Button::Steady),
            if steady.map(Spell::effect) == Some(Spell::Perception) {
                3
            } else {
                6
            },
        );
        if ash {
            w.grow_into_ash()
        }
        let mut attached = false;
        for (i, s) in [(2, first), (3, second), (6, steady)] {
            if i == 3 && !ash {
                continue;
            }
            let hatch = s.map(Spell::effect) == Some(Spell::Bolt) && hit.is_some();
            attached |= hatch;
            w.set(
                i,
                s.map_or(Knot::Empty, Knot::Spell),
                if hatch { 0 } else { 3 },
            );
        }
        if let Some(spell) = hit.filter(|_| attached) {
            w.set(0, Knot::Hatch, 6);
            w.set(7, Knot::Spell(spell), 3);
            (w, None)
        } else {
            (w, hit)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Numbers {
    pub power: f64,
    pub duration: f64,
    pub reach: f64,
    pub active: f64,
    pub cast: f64,
    pub size: f64,
    pub speed: f64,
    pub pursuit: bool,
    pub mana: f64,
    /// How far left of where it would go (radians), below 0 to the right.
    pub turn: f64,
}
/// A Branch turns its first arm this far to the left and the other to the right.
pub const ARC: f64 = 8. * std::f64::consts::PI / 180.;
impl Default for Numbers {
    fn default() -> Self {
        Self {
            power: 1.,
            duration: 1.,
            reach: 1.,
            active: 1.,
            cast: 1.,
            size: 1.,
            speed: 1.,
            pursuit: false,
            mana: 1.,
            turn: 0.,
        }
    }
}
impl Numbers {
    pub fn for_spell(times: Times, mods: &[Modifier], spell: Spell) -> Self {
        let mut n = Numbers {
            power: times.power,
            duration: times.duration,
            reach: times.range,
            active: times.range,
            cast: times.range,
            mana: times.mana,
            ..Self::default()
        };
        if let Some(g) = spell.definition() {
            n.power *= g.power;
            n.duration *= g.duration;
            n.reach *= g.range;
            n.active *= g.range;
            n.cast *= g.range;
            n.speed *= g.speed;
            n.size *= g.size;
        }
        for m in mods {
            match m {
                Modifier::Pursuit => {
                    n.pursuit = true;
                    n.reach *= 1.5;
                    n.mana *= 1.4;
                }
                Modifier::Swift => {
                    n.speed *= 2.;
                    n.reach *= 1.5;
                    n.mana *= 1.3;
                }
                Modifier::Heavy => {
                    n.power *= 2.;
                    n.mana *= 1.8;
                }
                Modifier::Wide => {
                    n.size *= 2.;
                    n.cast *= 2.;
                    n.mana *= 1.6;
                }
                Modifier::Lasting => {
                    n.duration *= 3.;
                    n.mana *= 1.8;
                }
                Modifier::Frugal => {
                    n.mana *= 0.4;
                    if spell.about().has_power {
                        n.power *= 0.5
                    } else if spell.effect() == Spell::Construct {
                        n.cast *= 0.5
                    } else {
                        n.duration *= 0.5
                    }
                }
            }
        }
        n
    }
}
fn neighbour(cell: u16, side: u8) -> u16 {
    pockets().slots[cell as usize].next[side as usize].unwrap_or(EDGE)
}

#[derive(Clone, Debug)]
pub struct Shot {
    pub button: Button,
    pub slow: f64,
    times: Times,
    counts: [u8; 29],
    casts: u8,
    passed: u16,
}
#[derive(Clone, Debug, Default)]
pub struct Arm {
    pub cell: u16,
    mods: Vec<Modifier>,
    /// The last spell on this arm, and whether it was cast.
    last: Option<(Spell, bool)>,
    visited: u32,
    /// How far the Branches since the last spell turn the next one, and how many they are.
    turn: f64,
    branches: i32,
    // A proposed cast becomes a repeat only once its caller pays.
    pending: Option<u16>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Open,
    Closed,
    Edge,
    CastType,
    Loop,
    Limit,
    NothingToHatch,
    /// The next knot doesn't fit behind this spell.
    Unfit(Spell),
}
#[derive(Debug)]
pub enum Step {
    Cast {
        cell: u16,
        spell: Spell,
        by: Numbers,
        mana: f64,
        next: Arm,
    },
    Split(Arm, Arm),
    Hatch {
        after: Option<u64>,
        rest: Arm,
    },
    End(Why),
}
impl Shot {
    pub fn start(web: &Web, kind: &WandKind, button: Button) -> Option<(Self, Arm)> {
        let &(_, times) = kind.casts.iter().find(|(b, _)| *b == button)?;
        let (&i, p) = kind.open.iter().find_map(|i| {
            web.cells[*i as usize]
                .filter(|p| p.knot == Knot::Cast(button))
                .map(|p| (i, p))
        })?;
        Some((
            Self {
                button,
                slow: 1.,
                times,
                counts: [0; 29],
                casts: 0,
                passed: 0,
            },
            Arm {
                cell: neighbour(i, p.side),
                ..Default::default()
            },
        ))
    }
    pub fn recharge(&self, kind: &WandKind) -> u64 {
        (kind.recharge as f64 * self.times.recharge * self.slow).round() as u64
    }
}
impl Arm {
    pub fn cast(mut self, done: bool) -> Self {
        if let Some(last) = &mut self.last {
            last.1 = done
        }
        if done {
            self.visited = 0;
        }
        self
    }
}

/// After a spell only a path goes on. The next spell needs a Hatch or a Late Bloom first.
fn fits(after_spell: bool, knot: Knot) -> bool {
    match knot {
        Knot::Cast(_) => false,
        Knot::Fork | Knot::Hatch | Knot::LateBloom => true,
        _ => !after_spell,
    }
}

/// What the arrow out of a knot shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrow {
    /// Nothing is behind the knot.
    None,
    Whole(u16),
    /// What is there doesn't fit.
    Cut,
}
const FRESH: u8 = 1;
const AFTER_SPELL: u8 = 2;

impl Web {
    fn knot(&self, kind: &WandKind, cell: u16) -> Option<Placed> {
        self.cells[kind.open.contains(&cell).then_some(cell)? as usize]
    }

    /// The cells a knot points at, the second one only for a Fork.
    fn ahead(cell: u16, p: Placed) -> impl Iterator<Item = (usize, u16)> {
        let arms = if p.knot == Knot::Fork { 2 } else { 1 };
        (0..arms).map(move |arm| (arm, neighbour(cell, (p.side + 3 * arm as u8) % 7)))
    }

    /// How a line leaves a knot that it came to like this.
    fn leaves(knot: Knot, came: u8) -> u8 {
        match knot {
            Knot::Spell(_) => AFTER_SPELL,
            Knot::Fork => came,
            _ => FRESH,
        }
    }

    /// Lines come fresh to these knots. Note how they come to all the others, but leave
    /// those as they are where one came before.
    fn follow(&self, kind: &WandKind, came: &mut [u8; 29], from: impl Fn(Knot) -> bool) {
        let before = *came;
        let mut lines: Vec<(u16, u8)> = kind
            .open
            .iter()
            .filter(|&&i| self.knot(kind, i).is_some_and(|p| from(p.knot)))
            .map(|&i| (i, FRESH))
            .collect();
        while let Some((cell, how)) = lines.pop() {
            let i = cell as usize;
            if before[i] != 0 || came[i] & how != 0 {
                continue;
            }
            came[i] |= how;
            let p = self.knot(kind, cell).unwrap();
            let how = Self::leaves(p.knot, how);
            lines.extend(Self::ahead(cell, p).filter_map(|(_, next)| {
                let knot = self.knot(kind, next)?.knot;
                (p.knot != Knot::Empty && fits(how == AFTER_SPELL, knot)).then_some((next, how))
            }));
        }
    }

    /// Every knot that a line from this button comes to, also where it is too long to be
    /// listed whole.
    pub fn line(&self, kind: &WandKind, button: Button) -> Vec<u16> {
        let mut came = [0; 29];
        self.follow(kind, &mut came, |k| k == Knot::Cast(button));
        let on = |&i: &u16| {
            let knot = self.knot(kind, i).map(|p| p.knot);
            came[i as usize] != 0 && !matches!(knot, Some(Knot::Cast(_)))
        };
        kind.open.iter().copied().filter(on).collect()
    }

    /// Two for each cell, the second only for a Fork. A knot that no button leads to is
    /// judged by the loose knots that lead to it, and otherwise as if a line began there.
    pub fn arrows(&self, kind: &WandKind) -> [Arrow; 58] {
        let mut came = [0; 29];
        self.follow(kind, &mut came, |k| matches!(k, Knot::Cast(_)));
        self.follow(kind, &mut came, |k| {
            !matches!(k, Knot::Cast(_) | Knot::Fork)
        });
        self.follow(kind, &mut came, |k| k == Knot::Fork);
        let mut arrows = [Arrow::None; 58];
        for &cell in kind.open {
            let i = cell as usize;
            let Some(p) = self.cells[i] else { continue };
            for (arm, next) in Self::ahead(cell, p) {
                let Some(target) = self.knot(kind, next) else {
                    continue;
                };
                let goes_on = [FRESH, AFTER_SPELL].into_iter().any(|how| {
                    p.knot != Knot::Empty
                        && came[i] & how != 0
                        && fits(Self::leaves(p.knot, how) == AFTER_SPELL, target.knot)
                });
                arrows[2 * i + arm] = if goes_on {
                    Arrow::Whole(next)
                } else {
                    Arrow::Cut
                };
            }
        }
        arrows
    }
}

pub fn advance(web: &Web, kind: &WandKind, shot: &mut Shot, arm: Arm) -> Step {
    walk_to_event(web, kind, shot, arm, |_, _, _| {})
}

/// The observer lets the loom record even the knots passed in zero time.
fn walk_to_event(
    web: &Web,
    kind: &WandKind,
    shot: &mut Shot,
    mut arm: Arm,
    mut visit: impl FnMut(u16, Knot, &[Modifier]),
) -> Step {
    if let Some(cell) = arm.pending.take() {
        if matches!(arm.last, Some((_, false))) {
            shot.counts[cell as usize] -= 1;
            shot.casts -= 1;
        }
    }
    loop {
        let cell = arm.cell;
        if shot.passed >= MAX_KNOTS || shot.casts >= MAX_CASTS {
            return Step::End(Why::Limit);
        }
        if cell == EDGE {
            return Step::End(Why::Edge);
        }
        if !kind.open.contains(&cell) {
            return Step::End(Why::Closed);
        }
        let Some(Placed { knot, side }) = web.cells[cell as usize] else {
            return Step::End(Why::Open);
        };
        // a cast type ends every line, and says so itself
        let cast = matches!(knot, Knot::Cast(_));
        if let Some((spell, _)) = arm.last.filter(|_| !cast && !fits(true, knot)) {
            return Step::End(Why::Unfit(spell));
        }
        if arm.visited & (1 << cell) != 0 {
            return Step::End(Why::Loop);
        }
        arm.visited |= 1 << cell;
        shot.passed += 1;
        visit(cell, knot, &arm.mods);
        arm.cell = neighbour(cell, side);
        match knot {
            Knot::Cast(_) => return Step::End(Why::CastType),
            Knot::Empty => return Step::End(Why::Open),
            Knot::Modifier(m) => arm.mods.push(m),
            Knot::Fork => {
                // half as far each time, or two arms would go the same way
                let turn = ARC * 0.5f64.powi(arm.branches);
                arm.branches += 1;
                let mut other = arm.clone();
                other.cell = neighbour(cell, (side + 3) % 7);
                arm.turn += turn;
                other.turn -= turn;
                return Step::Split(arm, other);
            }
            Knot::Spell(spell) => {
                let mut by = Numbers::for_spell(shot.times, &arm.mods, spell);
                by.turn = std::mem::take(&mut arm.turn);
                arm.branches = 0;
                if arm.mods.contains(&Modifier::Heavy) {
                    shot.slow = 2.;
                }
                arm.mods.clear();
                let count = &mut shot.counts[cell as usize];
                let mana = spell.about().mana * by.mana * (1u64 << *count) as f64;
                *count += 1;
                shot.casts += 1;
                arm.pending = Some(cell);
                // Keep identity for crafting, saves and cost. Effects use the same path as native casts.
                let spell = spell.effect();
                arm.last = Some((spell, true));
                return Step::Cast {
                    cell,
                    spell,
                    by,
                    mana,
                    next: arm,
                };
            }
            Knot::Hatch | Knot::LateBloom => match arm.last.take() {
                None => continue,
                Some((_, false)) => return Step::End(Why::NothingToHatch),
                Some(_) => {
                    let mut after = None;
                    if knot == Knot::LateBloom {
                        let mut ticks = BLOOM;
                        while shot.passed < MAX_KNOTS && kind.open.contains(&arm.cell) {
                            let i = arm.cell;
                            if arm.visited & (1 << i) != 0 {
                                break;
                            }
                            let Some(Placed {
                                knot: Knot::LateBloom,
                                side,
                            }) = web.cells[i as usize]
                            else {
                                break;
                            };
                            visit(i, knot, &arm.mods);
                            ticks += BLOOM;
                            shot.passed += 1;
                            arm.visited |= 1 << i;
                            arm.cell = neighbour(i, side);
                        }
                        after = Some(ticks);
                    }
                    // there is room for a spell again, also behind knots passed before
                    arm.visited = 0;
                    return Step::Hatch { after, rest: arm };
                }
            },
        }
    }
}

#[derive(Debug)]
pub struct Line {
    pub depth: u8,
    pub branch: char,
    pub cell: u16,
    pub knot: Knot,
    /// Every knot this step passed, also those that take no time.
    pub passed: Vec<u16>,
    pub modifiers: Vec<Modifier>,
    pub mana: f64,
    pub end: Option<Why>,
}
#[derive(Debug, Default)]
pub struct Trace {
    pub lines: Vec<Line>,
    pub mana: f64,
    pub every: u64,
}
pub fn trace(web: &Web, kind: &WandKind, button: Button) -> Trace {
    let mut t = Trace::default();
    let Some((mut shot, root)) = Shot::start(web, kind, button) else {
        return t;
    };
    let mut arms = vec![(root, 0u8, ' ', Some(0u64))];
    let mut letter = 0;
    let mut longest = 0;
    while let Some((arm, depth, branch, mut elapsed)) = arms.pop() {
        let mut line = Line {
            depth,
            branch,
            cell: arm.cell,
            knot: Knot::Empty,
            passed: vec![],
            modifiers: arm.mods.clone(),
            mana: 0.,
            end: None,
        };
        let step = walk_to_event(web, kind, &mut shot, arm, |cell, knot, mods| {
            line.cell = cell;
            line.passed.push(cell);
            line.knot = knot;
            line.modifiers = mods.to_vec();
            if let Knot::Modifier(m) = knot {
                line.modifiers.push(m);
            }
        });
        match step {
            Step::Cast { mana, next, .. } => {
                line.mana = mana;
                t.mana += mana;
                if let Some(n) = &mut elapsed {
                    *n += SPELL_PAUSE;
                    longest = longest.max(*n);
                }
                arms.push((next.cast(true), depth, branch, elapsed));
            }
            Step::Split(a, b) => {
                let name = |i: u16| char::from(b'A' + (i % 26) as u8);
                arms.push((b, depth + 1, name(letter + 1), elapsed));
                arms.push((a, depth + 1, name(letter), elapsed));
                letter += 2;
            }
            Step::Hatch { rest, .. } => arms.push((rest, depth + 1, branch, None)),
            Step::End(r) => line.end = Some(r),
        }
        t.lines.push(line);
    }
    t.every = longest + shot.recharge(kind);
    t
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    Closed,
    CastType,
    Nothing,
    PouchFull,
}

impl Web {
    fn placed(&mut self, cell: u16) -> Result<&mut Placed, No> {
        self.cells
            .get_mut(cell as usize)
            .ok_or(No::Closed)?
            .as_mut()
            .ok_or(No::Nothing)
    }

    fn movable(&self, kind: &WandKind, cell: u16) -> Result<usize, No> {
        if !kind.open.contains(&cell) {
            return Err(No::Closed);
        }
        let i = cell as usize;
        if matches!(
            self.cells[i],
            Some(Placed {
                knot: Knot::Cast(_),
                ..
            })
        ) {
            return Err(No::CastType);
        }
        Ok(i)
    }

    pub fn put(&mut self, kind: &WandKind, cell: u16, knot: Knot) -> Result<Option<Knot>, No> {
        let i = self.movable(kind, cell)?;
        if matches!(knot, Knot::Cast(_)) {
            return Err(No::CastType);
        }
        Ok(self.cells[i]
            .replace(Placed { knot, side: 0 })
            .map(|old| old.knot))
    }

    pub fn move_to(&mut self, kind: &WandKind, from: u16, to: u16) -> Result<(), No> {
        let a = self.movable(kind, from)?;
        let b = self.movable(kind, to)?;
        self.cells[a].ok_or(No::Nothing)?;
        self.cells.swap(a, b);
        Ok(())
    }

    pub fn take(&mut self, cell: u16) -> Result<Knot, No> {
        let knot = self.placed(cell)?.knot;
        if matches!(knot, Knot::Cast(_)) {
            return Err(No::CastType);
        }
        self.cells[cell as usize] = None;
        Ok(knot)
    }

    pub fn turn(&mut self, cell: u16, by: i8) -> Result<(), No> {
        let p = self.placed(cell)?;
        p.side = (i16::from(p.side) + i16::from(by)).rem_euclid(7) as u8;
        Ok(())
    }

    /// The grafting station keeps the knot's direction, even when emptied.
    pub fn exchange(&mut self, cell: u16, knot: Option<Knot>) -> Result<Option<Knot>, No> {
        let p = self.placed(cell)?;
        if matches!(p.knot, Knot::Cast(_)) || matches!(knot, Some(Knot::Cast(_))) {
            return Err(No::CastType);
        }
        let old = std::mem::replace(&mut p.knot, knot.unwrap_or(Knot::Empty));
        Ok((old != Knot::Empty).then_some(old))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use h3_space::rng::Rng;
    use Button::*;
    use Knot::{Cast, Empty, Fork, Hatch, LateBloom, Modifier as M, Spell as S};
    use Modifier::*;
    use Spell::*;

    fn web(entries: &[(usize, Knot, u8)]) -> Web {
        let mut w = Web { cells: [None; 29] };
        for &(i, knot, side) in entries {
            w.cells[i] = Some(Placed { knot, side });
        }
        w
    }
    fn line(knots: &[Knot]) -> Web {
        let mut w = web(&[(1, Cast(Left), 6)]);
        for (i, &knot) in knots.iter().enumerate() {
            w.cells[i + 2] = Some(Placed { knot, side: 6 });
        }
        w
    }
    #[derive(Default)]
    struct Walk {
        casts: Vec<(u16, Spell, Numbers, f64)>,
        ends: Vec<Why>,
        hatches: Vec<Option<u64>>,
        slow: f64,
    }
    fn walk(w: &Web, b: Button, mut done: impl FnMut() -> bool) -> Walk {
        let mut out = Walk::default();
        let Some((mut shot, arm)) = Shot::start(w, &KINDS[1], b) else {
            return out;
        };
        let mut arms = vec![arm];
        let mut steps = 0;
        while let Some(a) = arms.pop() {
            steps += 1;
            assert!(steps <= 513);
            match advance(w, &KINDS[1], &mut shot, a) {
                Step::Split(a, b) => {
                    arms.push(b);
                    arms.push(a)
                }
                Step::Cast {
                    cell,
                    spell,
                    by,
                    mana,
                    next,
                } => {
                    out.casts.push((cell, spell, by, mana));
                    arms.push(next.cast(done()))
                }
                Step::Hatch { after, rest } => {
                    out.hatches.push(after);
                    arms.push(rest)
                }
                Step::End(r) => out.ends.push(r),
            }
        }
        assert!(shot.passed <= 256 && out.casts.len() <= 64);
        out.slow = shot.slow;
        out
    }
    fn left(w: &Web) -> Walk {
        walk(w, Left, || true)
    }
    fn spells(w: &Walk) -> Vec<Spell> {
        w.casts.iter().map(|x| x.1).collect()
    }
    fn near(x: f64, y: f64) {
        assert!((x - y).abs() < 1e-8, "{x} vs {y}")
    }
    #[test]
    fn it_goes_where_knots_point() {
        let mut w = web(&[
            (1, Cast(Left), 6),
            (2, S(Bolt), 6),
            (3, Hatch, 0),
            (0, S(Silk), 4),
        ]);
        let a = left(&w);
        assert_eq!(
            a.casts.iter().map(|x| x.1).collect::<Vec<_>>(),
            [Bolt, Silk]
        );
        assert_eq!(a.ends, [Why::Open]);
        w.cells[2].as_mut().unwrap().side = 3;
        assert_eq!(left(&w).ends, [Why::Closed]);
        assert_eq!(left(&w).casts.len(), 1);
    }
    #[test]
    fn one_spell_a_line() {
        for behind in [
            &[S(Light)][..],
            &[M(Swift), S(Light)],
            &[M(Swift), Hatch, S(Light)],
            &[Empty],
        ] {
            let a = left(&line(&[&[S(Bolt)], behind].concat()));
            assert_eq!(spells(&a), [Bolt], "{behind:?}");
            assert_eq!(a.ends, [Why::Unfit(Bolt)], "{behind:?}");
        }
        let a = left(&line(&[S(Bolt), Hatch, M(Swift), S(Light)]));
        assert_eq!(spells(&a), [Bolt, Light]);
        near(a.casts[1].3, 0.39);
        let a = left(&line(&[S(Bolt), LateBloom, S(Light)]));
        assert_eq!(spells(&a), [Bolt, Light]);
    }
    #[test]
    fn a_branch_fans_out() {
        let turns = |knots: &[(usize, Knot, u8)]| -> Vec<f64> {
            let a = left(&web(knots));
            a.casts.iter().map(|c| c.2.turn / ARC).collect()
        };
        let same = |a: Vec<f64>, b: &[f64]| {
            assert_eq!(a.len(), b.len(), "{a:?}");
            for (a, b) in a.iter().zip(b) {
                near(*a, *b)
            }
        };
        let start = (1, Cast(Left), 0);
        same(turns(&[(1, Cast(Left), 0), (0, S(Bolt), 3)]), &[0.]);
        same(
            turns(&[start, (0, Fork, 3), (4, S(Bolt), 3), (7, S(Light), 3)]),
            &[1., -1.],
        );
        // one behind another turns half as far, so that no two arms go the same way
        let free = |i: u16| KINDS[1].open.contains(&i) && ![0, 1, 4, 7].contains(&i);
        let (side, inner, outer) = (0..7)
            .map(|side| (side, neighbour(4, side), neighbour(4, (side + 3) % 7)))
            .find(|a| free(a.1) && free(a.2))
            .unwrap();
        same(
            turns(&[
                start,
                (0, Fork, 3),
                (4, Fork, side),
                (inner as usize, S(Bolt), 3),
                (outer as usize, S(Bolt), 3),
                (7, S(Light), 3),
            ]),
            &[1.5, 0.5, -1.],
        );
        // it waits with the line, and one spell uses it up
        same(
            turns(&[
                (1, Cast(Left), 6),
                (2, S(Bolt), 0),
                (0, Fork, 3),
                (7, Hatch, 1),
                (6, S(Silk), 3),
            ]),
            &[0., -1.],
        );
        let side = (0..7).find(|&side| free(neighbour(6, side))).unwrap();
        same(
            turns(&[
                start,
                (0, Fork, 3),
                (7, S(Bolt), 1),
                (6, Hatch, side),
                (neighbour(6, side) as usize, S(Silk), 3),
            ]),
            &[-1., 0.],
        );
    }
    #[test]
    fn a_fork_only_splits() {
        let a = left(&web(&[
            (1, Cast(Left), 0),
            (0, Fork, 3),
            (4, S(Bolt), 3),
            (7, S(Light), 3),
        ]));
        assert_eq!(spells(&a), [Bolt, Light]);
        let a = left(&web(&[
            (1, Cast(Left), 6),
            (2, S(Bolt), 0),
            (0, Fork, 3),
            (4, S(Light), 3),
            (7, Hatch, 1),
            (6, S(Silk), 3),
        ]));
        assert_eq!(spells(&a), [Bolt, Silk]);
        assert!(a.ends.contains(&Why::Unfit(Bolt)));
        let a = left(&web(&[
            (1, Cast(Left), 6),
            (2, S(Bolt), 6),
            (3, Hatch, 0),
            (0, Fork, 3),
            (4, S(Light), 3),
            (7, S(Silk), 3),
        ]));
        assert_eq!(spells(&a), [Bolt, Light, Silk]);
    }
    #[test]
    fn what_is_not_cast_does_nothing() {
        let w = line(&[S(Bolt), M(Heavy), S(Silk)]);
        assert_eq!(left(&w).slow, 1.);
        assert_eq!(trace(&w, &KINDS[0], Left).mana, 12.);
    }
    /// What the arrow of the knot in `cell` shows on an ash wand.
    fn arrow(knots: &[(usize, Knot, u8)], cell: usize) -> [Arrow; 2] {
        let a = web(knots).arrows(&KINDS[1]);
        [a[2 * cell], a[2 * cell + 1]]
    }
    #[test]
    fn arrows_show_what_fits() {
        // Bolt in 2 points at 3
        let behind = |knot| arrow(&[(2, S(Bolt), 6), (3, knot, 3)], 2)[0];
        for knot in [S(Light), M(Swift), Empty, Cast(Left)] {
            assert_eq!(behind(knot), Arrow::Cut, "{knot:?}");
        }
        for knot in [Hatch, LateBloom, Fork] {
            assert_eq!(behind(knot), Arrow::Whole(3), "{knot:?}");
        }
        let swift = |knot| arrow(&[(2, M(Swift), 6), (3, knot, 3)], 2)[0];
        assert_eq!(swift(S(Light)), Arrow::Whole(3));
        assert_eq!(swift(Cast(Left)), Arrow::Cut);
        // an empty knot ends the line, whatever is behind it
        for knot in [S(Light), Hatch, Empty, Cast(Left)] {
            assert_eq!(arrow(&[(2, Empty, 6), (3, knot, 3)], 2)[0], Arrow::Cut);
        }
        assert_eq!(
            arrow(&[(1, Cast(Left), 6), (2, Empty, 3)], 1)[0],
            Arrow::Whole(2)
        );
        // bare, closed and off the web, with and without a line that comes there
        for side in 0..7 {
            assert_eq!(arrow(&[(2, S(Bolt), side)], 2)[0], Arrow::None);
            assert_eq!(arrow(&[(26, S(Bolt), side)], 26)[0], Arrow::None);
        }
        // only a Fork has a second arrow
        assert_eq!(arrow(&[(2, S(Bolt), 6), (3, Hatch, 3)], 2)[1], Arrow::None);
    }
    #[test]
    fn arrows_of_a_fork() {
        // the Fork in 0 leads to a Light in 4 and a Hatch in 7
        let arms = [(0, Fork, 3), (4, S(Light), 3), (7, Hatch, 3)];
        let with = |more: &[_]| arrow(&[&arms, more].concat(), 0);
        let whole = [Arrow::Whole(4), Arrow::Whole(7)];
        let cut = [Arrow::Cut, Arrow::Whole(7)];
        assert_eq!(with(&[]), whole);
        assert_eq!(with(&[(1, Cast(Left), 0)]), whole);
        assert_eq!(with(&[(1, Cast(Left), 6), (2, S(Bolt), 0)]), cut);
        // no button leads to the Bolt
        assert_eq!(with(&[(2, S(Bolt), 0)]), cut);
        // a line from Left and one behind a Bolt on Right
        let both = [(1, Cast(Left), 0), (2, Cast(Right), 6), (3, S(Bolt), 0)];
        assert_eq!(with(&both), whole);
        let both = [(1, Cast(Left), 6), (2, S(Bolt), 0), (3, M(Swift), 0)];
        // the line of a button counts more than a knot that hangs loose
        assert_eq!(with(&both), cut);
    }
    #[test]
    fn arrows_agree_with_the_walk() {
        let mut steps = [0; 2];
        random(|w, b, _| {
            let arrows = w.arrows(&KINDS[1]);
            let Some((mut shot, arm)) = Shot::start(w, &KINDS[1], b) else {
                return;
            };
            let first = w
                .cells
                .iter()
                .position(|p| p.is_some_and(|p| p.knot == Cast(b)));
            let mut arms = vec![(first.unwrap() as u16, arm)];
            while let Some((mut from, arm)) = arms.pop() {
                let step = walk_to_event(w, &KINDS[1], &mut shot, arm, |cell, knot, _| {
                    if !matches!(knot, Cast(_)) {
                        let out = &arrows[2 * from as usize..][..2];
                        assert!(
                            out.contains(&Arrow::Whole(cell)),
                            "{from} to {cell}: {out:?}"
                        );
                        steps[0] += 1;
                    }
                    from = cell;
                });
                match step {
                    Step::Cast { next, .. } => arms.push((from, next.cast(true))),
                    Step::Hatch { rest, .. } => arms.push((from, rest)),
                    Step::Split(a, b) => arms.extend([(from, b), (from, a)]),
                    Step::End(Why::Unfit(_)) if w.cells[from as usize].unwrap().knot != Fork => {
                        assert_eq!(arrows[2 * from as usize], Arrow::Cut);
                        steps[1] += 1;
                    }
                    Step::End(_) => {}
                }
            }
        });
        assert!(steps.iter().all(|&n| n > 1000), "{steps:?}");
    }
    /// The Fork is come to a second time, now with room for a spell.
    #[test]
    fn a_hatch_makes_room_at_the_same_fork() {
        for path in [Hatch, LateBloom] {
            let a = left(&web(&[
                (1, Cast(Left), 6),
                (2, S(Bolt), 0),
                (0, Fork, 3),
                (4, S(Light), 3),
                (7, path, 0),
            ]));
            assert_eq!(spells(&a), [Bolt, Light], "{path:?}");
        }
    }
    #[test]
    fn a_line_gets_to_all_its_knots() {
        let mut far = 0;
        random(|w, b, _| {
            let t = trace(w, &KINDS[1], b);
            if t.lines.iter().any(|l| l.end == Some(Why::Limit)) {
                return;
            }
            let passed: std::collections::BTreeSet<u16> =
                t.lines.iter().flat_map(|l| l.passed.clone()).collect();
            for cell in w.line(&KINDS[1], b) {
                assert!(passed.contains(&cell), "{b:?} {cell}: {w:?}");
                far += 1;
            }
        });
        assert!(far > 1000, "{far}");
        // the first arm goes round until the limit, the other one is in the line too
        let w = web(&[
            (1, Cast(Left), 0),
            (0, Fork, 3),
            (4, S(Sever), 1),
            (3, Hatch, 6),
            (7, S(Light), 3),
            (2, S(Bolt), 6),
        ]);
        assert_eq!(w.line(&KINDS[0], Left), [0, 3, 4, 7]);
    }
    #[test]
    fn touching_is_not_chained() {
        let w = web(&[(1, Cast(Left), 6), (2, S(Sever), 3), (3, S(Bolt), 0)]);
        let a = left(&w);
        assert_eq!(a.casts.len(), 1);
        assert_eq!(a.casts[0].1, Sever);
    }
    #[test]
    fn modifiers_multiply_the_next_spell_only() {
        let a = left(&line(&[M(Swift), M(Swift), S(Bolt), Hatch, S(Bolt)]));
        let f = a.casts[0].2;
        assert_eq!((f.speed, f.reach), (4., 2.25));
        near(a.casts[0].3, 12. * 1.69);
        assert_eq!(a.casts[1].2, Numbers::default());
        near(a.casts[1].3, 12.);
    }
    #[test]
    fn a_modifier_that_changes_nothing_still_costs() {
        let a = left(&line(&[M(Swift), S(Light)]));
        let f = a.casts[0].2;
        near(a.casts[0].3, 0.39);
        assert_eq!((f.duration, f.active), (1., 1.));
    }
    #[test]
    fn frugal_finds_something() {
        for s in [Bolt, Light, Bind, Construct] {
            let f = left(&line(&[M(Frugal), S(s)])).casts[0].2;
            assert_eq!(f.mana, 0.4);
            assert_eq!(
                match s {
                    Bolt => f.power,
                    Construct => f.cast,
                    _ => f.duration,
                },
                0.5
            );
        }
    }
    #[test]
    fn a_fork_copies_what_waits() {
        let w = web(&[
            (1, Cast(Left), 6),
            (2, M(Heavy), 0),
            (0, Fork, 2),
            (3, S(Bolt), 3),
            (6, S(Impulse), 3),
        ]);
        let a = left(&w);
        assert_eq!(a.casts.len(), 2);
        for (_, s, f, mana) in a.casts {
            assert_eq!(f.power, 2.);
            near(mana, 1.8 * s.about().mana);
        }
        let w = web(&[
            (1, Cast(Left), 0),
            (0, Fork, 1),
            (2, M(Heavy), 6),
            (3, S(Bolt), 3),
            (5, S(Impulse), 3),
        ]);
        let a = left(&w);
        assert_eq!(a.casts[0].2.power, 2.);
        assert_eq!(a.casts[1].2.power, 1.);
    }
    #[test]
    fn cast_types_multiply() {
        for (b, d, r, m) in [
            (Left, 1., 1., 0.3),
            (Right, 2., 1.5, 0.75),
            (Steady, 0.1, 0.3, 0.12),
        ] {
            let w = web(&[(1, Cast(b), 6), (2, S(Light), 3)]);
            let (_, _, f, cost) = walk(&w, b, || true).casts[0];
            near(cost, m);
            assert_eq!((f.duration, f.active, f.cast, f.reach), (d, r, r, r));
        }
    }
    #[test]
    fn loops_double() {
        let a = left(&web(&[(1, Cast(Left), 6), (2, S(Sever), 6), (3, Hatch, 1)]));
        assert_eq!((a.casts[0].3, a.casts[1].3, a.casts[2].3), (4., 8., 16.));
        assert_eq!(a.ends, [Why::Limit]);
    }
    #[test]
    fn everything_ends() {
        for (a, b) in [(M(Swift), M(Swift)), (Fork, Fork), (S(Sever), Hatch)] {
            let w = web(&[(1, Cast(Left), 6), (2, a, 6), (3, b, 1)]);
            let x = walk(&w, Left, || false);
            assert!(x
                .ends
                .iter()
                .any(|r| matches!(r, Why::Loop | Why::Limit | Why::NothingToHatch)));
            assert!(x.casts.len() <= 2);
        }
    }
    fn random(mut test: impl FnMut(&Web, Button, &mut Rng)) {
        let mut rng = Rng::new(711);
        let knots = [
            M(Lasting),
            M(Wide),
            M(Heavy),
            M(Frugal),
            M(Swift),
            S(Sever),
            S(Silk),
            S(Bolt),
            S(Light),
            Fork,
            Fork,
            Hatch,
            LateBloom,
            Empty,
        ];
        for _ in 0..5000 {
            let mut w = Web::first();
            w.grow_into_ash();
            for &i in KINDS[1].open {
                let c = &mut w.cells[i as usize];
                let knot = match *c {
                    Some(Placed {
                        knot: Knot::Cast(b),
                        ..
                    }) => Cast(b),
                    _ => knots[rng.range(0., knots.len() as f64) as usize],
                };
                *c = Some(Placed {
                    knot,
                    side: rng.range(0., 7.) as u8,
                });
            }
            for b in [Left, Right, Steady] {
                test(&w, b, &mut rng)
            }
        }
    }
    #[test]
    fn random_webs_end() {
        random(|w, b, r| {
            walk(w, b, || r.next() < 0.5);
        });
    }
    #[test]
    fn late_blooms_add_up() {
        let a = left(&line(&[S(Bolt), LateBloom, LateBloom, S(Impulse)]));
        assert_eq!(a.hatches, [Some(120)]);
        assert_eq!(a.casts[1].1, Impulse);
        let a = left(&line(&[LateBloom, S(Bolt)]));
        assert!(a.hatches.is_empty());
        assert_eq!(a.casts[0].1, Bolt);
    }
    #[test]
    fn nothing_hatches_from_a_skipped_spell() {
        let a = walk(&line(&[S(Bolt), Hatch, S(Light)]), Left, || false);
        assert_eq!(a.ends, [Why::NothingToHatch]);
        assert!(a.hatches.is_empty());
    }
    #[test]
    fn heavy_slows_once() {
        let w = line(&[M(Heavy), S(Bolt), Hatch, M(Heavy), S(Silk)]);
        assert_eq!(left(&w).slow, 2.);
        assert_eq!(trace(&w, &KINDS[0], Left).every, 54);
    }
    #[test]
    fn the_trace_says_what_the_shot_does() {
        random(|w, b, _| {
            let t = trace(w, &KINDS[1], b);
            let a = walk(w, b, || true);
            let lines: Vec<_> = t
                .lines
                .iter()
                .filter(|l| l.end.is_none() && matches!(l.knot, S(_)))
                .map(|l| (l.cell, l.knot, l.mana))
                .collect();
            assert_eq!(
                lines,
                a.casts
                    .iter()
                    .map(|&(i, s, _, m)| (i, S(s), m))
                    .collect::<Vec<_>>()
            );
            assert_eq!(t.mana, a.casts.iter().map(|x| x.3).sum::<f64>());
        });
    }
    #[test]
    fn the_first_webs() {
        let mut w = Web::first();
        assert_eq!(
            w,
            web(&[
                (1, Cast(Left), 6),
                (2, S(Sever), 3),
                (5, Cast(Steady), 6),
                (6, S(Light), 3)
            ])
        );
        assert_eq!(
            Web::handmade(),
            web(&[
                (1, Cast(Left), 6),
                (2, Empty, 3),
                (5, Cast(Steady), 6),
                (6, Empty, 3)
            ])
        );
        w.grow_into_ash();
        assert_eq!(
            w.cells[17],
            Some(Placed {
                knot: Cast(Right),
                side: 0
            })
        );
        assert_eq!(
            w.cells[3],
            Some(Placed {
                knot: Empty,
                side: 3
            })
        );
        w.cells[3] = Some(Placed {
            knot: S(Silk),
            side: 1,
        });
        w.cells[17] = None;
        let old = w.clone();
        w.grow_into_ash();
        assert_eq!(w.cells[..8], old.cells[..8]);
        assert_eq!(w.cells[17].unwrap().side, 3);
    }
    #[test]
    fn sockets_become_webs() {
        let options = |i| {
            std::iter::once(None).chain(
                Spell::ALL
                    .into_iter()
                    .filter(move |s| crate::world::saving::legacy_spell(*s, i))
                    .map(Some),
            )
        };
        for a in options(0) {
            for b in options(1) {
                for c in options(2) {
                    for hit in options(3) {
                        let sockets = [a, b, c, hit];
                        let (w, extra) = Web::of_sockets(true, sockets);
                        let mut before: Vec<_> = sockets.into_iter().flatten().collect();
                        let mut after: Vec<_> = w
                            .cells
                            .iter()
                            .flatten()
                            .filter_map(|p| if let S(s) = p.knot { Some(s) } else { None })
                            .chain(extra)
                            .collect();
                        before.sort();
                        after.sort();
                        assert_eq!(before, after);
                        for (button, s) in [(Left, a), (Right, b), (Steady, c)] {
                            let x = walk(&w, button, || true);
                            let h = hit.filter(|_| s == Some(Bolt));
                            assert_eq!(x.hatches.len(), usize::from(h.is_some()));
                            assert_eq!(
                                x.casts.iter().map(|v| v.1).collect::<Vec<_>>(),
                                s.filter(|s| *s != Perception)
                                    .into_iter()
                                    .chain(h)
                                    .collect::<Vec<_>>()
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_new_knot_points_inward() {
        let mut w = Web::first();
        assert_eq!(w.put(&KINDS[0], 3, Fork), Ok(None));
        assert_eq!(
            w.cells[3],
            Some(Placed {
                knot: Fork,
                side: 0
            })
        );
        assert_eq!(w.put(&KINDS[0], 2, M(Heavy)), Ok(Some(S(Sever))));
        assert_eq!(
            w.cells[2],
            Some(Placed {
                knot: M(Heavy),
                side: 0
            })
        );
    }
    #[test]
    fn moving_keeps_the_side() {
        let mut w = web(&[(2, S(Sever), 3), (0, Fork, 6)]);
        let old = w.clone();
        w.move_to(&KINDS[0], 2, 4).unwrap();
        assert_eq!(w.cells[4], old.cells[2]);
        assert_eq!(w.cells[2], None);
        w.move_to(&KINDS[0], 0, 4).unwrap();
        assert_eq!(w.cells[4], old.cells[0]);
        assert_eq!(w.cells[0], old.cells[2]);
    }
    #[test]
    fn cast_types_only_turn() {
        let mut w = Web::first();
        w.grow_into_ash();
        for cell in [1, 5, 17] {
            let before = w.clone();
            assert_eq!(w.put(&KINDS[1], cell, Empty), Err(No::CastType));
            assert_eq!(w.move_to(&KINDS[1], cell, 2), Err(No::CastType));
            assert_eq!(w.move_to(&KINDS[1], 2, cell), Err(No::CastType));
            assert_eq!(w.take(cell), Err(No::CastType));
            assert_eq!(w.exchange(cell, None), Err(No::CastType));
            assert_eq!(w, before);
            w.turn(cell, 1).unwrap();
            assert_ne!(w, before);
        }
    }
    #[test]
    fn closed_cells_take_nothing() {
        let mut w = Web::first();
        for (i, c) in [(1, 12), (0, 8), (1, 29), (0, u16::MAX)] {
            assert_eq!(w.put(&KINDS[i], c, Hatch), Err(No::Closed));
            assert_eq!(w.move_to(&KINDS[i], 2, c), Err(No::Closed));
            assert_eq!(w, Web::first());
        }
    }
    #[test]
    fn turning_goes_round() {
        let mut w = web(&[(0, Empty, 0)]);
        for _ in 0..7 {
            w.turn(0, 1).unwrap();
        }
        assert_eq!(w.cells[0].unwrap().side, 0);
        w.turn(0, -1).unwrap();
        assert_eq!(w.cells[0].unwrap().side, 6);
    }
    #[test]
    fn exchange_keeps_place_and_side() {
        let mut w = Web::first();
        assert_eq!(w.exchange(2, None), Ok(Some(S(Sever))));
        assert_eq!(
            w.cells[2],
            Some(Placed {
                knot: Empty,
                side: 3
            })
        );
        assert_eq!(w.exchange(2, Some(Fork)), Ok(None));
        assert_eq!(
            w.cells[2],
            Some(Placed {
                knot: Fork,
                side: 3
            })
        );
        assert_eq!(w.exchange(3, Some(Hatch)), Err(No::Nothing));
        assert_eq!(w.take(2), Ok(Fork));
        assert_eq!(w.cells[2], None);
    }
}
