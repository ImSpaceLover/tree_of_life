//! Survival on one limb. The simulation owns the plants, harvest, pouch,
//! recipes, mana and enemy trigger. The renderer attaches models to stable sites.
use super::*;
use h3_engine::query::{dir_of, Probe};
use h3_game::items::{Kind as Item, Shape};

pub const MATERIALS: [&str; 5] = ["shoot", "bast", "rosin", "seed", "bolt_gland"];
pub(super) fn kinds() -> impl Iterator<Item = Item> {
    [
        ("Pale splinter", [0.8, 0.53, 0.32]),
        ("Bast fibre", [0.66, 0.73, 0.36]),
        ("Amber", [0.95, 0.48, 0.14]),
        ("Spring seed", [0.41, 0.87, 0.77]),
        ("Raw bolt gland", [0.62, 0.46, 0.67]),
    ]
    .into_iter()
    .zip(MATERIALS)
    .map(|((label, color), id)| Item {
        id: id.into(),
        label: label.into(),
        color,
        most: 99,
        shape: if id == "seed" {
            Shape::Fruit
        } else {
            Shape::Lump
        },
    })
}

pub(super) fn wand_input(i: &FrameInput) -> FrameInput {
    FrameInput {
        dig: i.dig,
        cast: i.cast || i.fill,
        respawn: i.respawn,
        player: Input {
            hook: false,
            toggle_fly: false,
            brake: false,
            up: 0.0,
            reel_fast: false,
            ..i.player
        },
        ..Default::default()
    }
}

// One composed walk. Metres ahead and to the right of the first footprint.
// The existing bark stays solid under the non-colliding stems and debris.
const BANK: &[(&str, f64, f64)] = &[
    ("shoot", 2.64, -0.75),
    ("bast", 2.25, 0.20),
    ("seam", 2.7, -0.60),
    ("rosin", 2.15, 1.85),
    ("rosin", 2.66, 2.05),
    ("rosin", 3.12, 1.94),
    ("spill", 2.6, 1.94),
    ("moult", 4.65, 3.1),
    ("tuft", 4.4, 4.15),
    ("tuft", 5.85, 2.75),
    // A second break beside the trail. Its resident wakes on approach.
    ("den", 5.5, -4.7),
    ("shoot", 5.05, -4.2),
    ("seam", 5.0, -4.25),
    ("rosin", 4.3, -3.4),
    ("rosin", 4.0, -3.25),
    ("bast", 5.2, -3.18),
    ("tuft", 5.64, -3.6),
    // Fringe, shaded banks and an open, walkable gap.
    ("tuft", 6.7, -1.7),
    ("tuft", 7.65, -2.02),
    ("bast", 7.3, -1.45),
    ("caps", 8.15, -1.26),
    ("bank", 8.3, -2.73),
    ("bank", 8.1, -4.1),
    ("tuft", 8.6, 3.6),
    ("caps", 9.15, 3.33),
    ("seed", 9.6, 3.46),
    ("bank", 9.84, 4.37),
    ("bank", 10.1, 5.86),
    ("bank", 10.05, -2.63),
    ("tuft", 10.23, -1.26),
    ("bank", 10.95, -4.08),
    ("bank", 11.63, -1.77),
    ("caps", 11.97, -0.88),
    ("bank", 11.55, 4.54),
    ("tuft", 11.69, 3.32),
    ("bank", 12.36, 6.13),
    ("bank", 13.42, 4.78),
    ("caps", 13.26, 3.39),
    ("tuft", 13.73, 3.91),
    ("bank", 13.21, -2.3),
    ("bank", 13.03, -3.87),
    ("tuft", 14.14, -0.81),
    ("seed", 14.36, -0.55),
    ("bank", 15.05, -1.44),
    ("bank", 15.54, 4.85),
    ("bank", 16.91, 4.08),
    ("caps", 16.53, 3.15),
    ("tuft", 17.44, 3.19),
    ("bank", 16.52, -2.3),
    ("caps", 17.1, -1.21),
    ("tuft", 17.79, -1.94),
    ("tuft", 19.13, -2.46),
    // Fan colonies on the exposed plates.
    ("lichen", 1.1, 3.09),
    ("lichen", 1.71, 3.64),
    ("lichen", 2.22, 4.12),
    ("lichen", 3.58, -2.55),
    ("lichen", 4.05, -2.37),
    ("lichen", 4.26, -1.73),
    ("lichen", 18.37, 2.88),
    ("lichen", 18.88, 3.58),
    ("lichen", 19.61, 2.72),
];

pub(super) fn site_name(name: &str) -> Option<&'static str> {
    BANK.iter().map(|&(id, _, _)| id).find(|&id| id == name)
}

pub const BED: &str = "graft";
const SEVER_COST: f64 = 8.0;
const BOLT_COST: f64 = 18.0;
const VAULT_COST: f64 = 35.0;
const REACH: f64 = 3.8;
const GRAFT: &[(&str, u64)] = &[("shoot", 2), ("bast", 2), ("rosin", 1)];
const EXTRACT: &[(&str, u64)] = &[("bolt_gland", 1), ("rosin", 1)];
const INFUSE: &[(&str, u64)] = &[("seed", 1), ("bast", 1)];

pub struct Site {
    pub id: &'static str,
    pub anchor: Frame,
}

#[derive(Default)]
pub struct Opening {
    pub sites: Vec<Site>,
    pub mana: f64,
    pub bolt: bool,
    pub vault: bool,
    pub feedback: &'static str,
    pub(super) next_cut: u64,
    notice_until: u64,
    craft: bool,
    leap: bool,
}

impl World {
    pub fn traveller_frame(&self) -> LocalFrame {
        LocalFrame::new(self.shown, self.params.r_meters)
    }

    /// The wand aims from the body. Project the intended contact into the
    /// shoulder camera, even when the boom retracts at a wall.
    pub fn wand_sight(&self, opening: &Opening) -> [f64; 2] {
        let r = self.params.r_meters;
        let aim = match opening.target(self) {
            Some(Target::Spider(e)) => self.creatures.walkers[&e].frame.to_h([0.0, 0.5, 0.0]),
            Some(Target::Plant(i)) => {
                LocalFrame::new(opening.sites[i].anchor, r).to_h([0.0, 0.36, 0.0])
            }
            None => eyes(self).to_h([0.0, 0.0, if opening.bolt { -16.0 } else { -3.2 }]),
        };
        let [x, y, z] = LocalFrame::new(self.camera.frame, r).to_m(&aim);
        if z < -0.01 {
            [-x / z, y / z]
        } else {
            [0.0; 2]
        }
    }

    pub fn start_opening(&mut self) {
        self.camera.shoulder = true;
        self.third_person = true;
        if let Some(bag) = self.items.containers.get_mut(items::SATCHEL) {
            bag.grow(2);
        }
        self.wild = false;
        self.headlamp = true;
        self.free_building = false;
        if self.opening.is_none() {
            self.player.pitch = -0.32;
            self.opening = Some(Opening {
                mana: 100.0,
                ..Default::default()
            });
        }
    }

    pub fn opening_count(&self, id: &str) -> u64 {
        self.items
            .kinds
            .by_id(id)
            .zip(self.items.satchel())
            .map_or(0, |(k, c)| c.total(k))
    }

    pub fn shift_pocket(&mut self, from: u16, to: u16) {
        if self.opening.is_some() && self.time_scale == 0.0 && !self.is_dead() {
            self.move_item((items::SATCHEL, from), (items::SATCHEL, to), u64::MAX);
        }
    }

    pub fn use_wand(&mut self, leap: bool) {
        if self.is_dead() || self.time_scale <= 0.0 {
            return;
        }
        if let Some(o) = &mut self.opening {
            if leap {
                o.leap = true;
            } else {
                o.craft = true;
            }
        }
    }
}

enum Target {
    Plant(usize),
    Spider(Entity),
}

fn eyes(w: &World) -> LocalFrame {
    LocalFrame::new(
        Frame {
            cell: w.player.cell,
            m: w.player.camera(),
        },
        w.params.r_meters,
    )
}

fn visible(w: &World, from: Position, at: Position) -> bool {
    let way = toward(&from.p, &at.in_chart(from.cell));
    matches!(
        Ground(w.field()).probe(from, dir_of(&from.p, &way), from.dist(&at)),
        Probe::Miss
    )
}

impl Opening {
    pub fn bed(&self) -> Option<&Site> {
        self.sites.iter().find(|s| s.id == BED)
    }

    pub fn recipe(&self) -> &'static [(&'static str, u64)] {
        if self.bed().is_none() {
            GRAFT
        } else if !self.bolt {
            EXTRACT
        } else if !self.vault {
            INFUSE
        } else {
            &[]
        }
    }

    fn notice(&mut self, w: &World, text: &'static str) {
        self.feedback = text;
        self.notice_until = w.engine.now + (1.7 / TICK_S) as u64;
    }

    fn seed(&mut self, w: &World) {
        let start = w.body_frame();
        let rest: Vec<_> = BANK
            .iter()
            .map(|&(_, ahead, side)| [side, 0.0, -ahead])
            .collect();
        let feet = w.feet(&start, &rest, 16., 21.);
        let mut sites = Vec::with_capacity(BANK.len() + 1);
        for (&(id, _, _), point) in BANK.iter().zip(feet) {
            let Some(point) = point else { continue };
            let mut anchor = start;
            anchor.step(point);
            sites.push(Site {
                id,
                anchor: anchor.anchor,
            });
        }
        // Keep all of the first supplies together. An optional outlying
        // tuft over a drop must never prevent the rest of the patch growing.
        if sites.len() >= BANK.len() * 3 / 4
            && ["shoot", "bast", "rosin", "seed", "den"]
                .iter()
                .all(|id| sites.iter().any(|s| s.id == *id))
            && sites.iter().filter(|s| s.id == "rosin").count() >= 2
        {
            self.sites = sites;
        }
    }

    fn stir_den(&mut self, w: &mut World) {
        let Some(den) = self.sites.iter_mut().find(|s| s.id == "den") else {
            return;
        };
        let here = w.body_pos();
        let nest = LocalFrame::new(den.anchor, w.params.r_meters);
        if here.dist(&nest.anchor.pos()) * nest.r_meters < 4.5
            && visible(w, here, nest.to_h([0., 0.6, 0.]))
        {
            w.enqueue(Command::Spawn {
                kind: KIND_SPIDER,
                at: nest.anchor.pos(),
            });
            den.id = "";
        }
    }

    fn target(&self, w: &World) -> Option<Target> {
        let eyes = eyes(w);
        let mut best = 1.0;
        let mut target = None;
        let mut consider = |at: Position, t: Target, radius: f64| {
            let [x, y, z] = eyes.to_m(&at);
            if z >= 0.0 || x * x + y * y + z * z > REACH * REACH {
                return;
            }
            // Allow extra vertical error on banked ground.
            let miss = x.hypot(y * 0.48) / (radius - z * 0.17);
            if miss >= 1.0 {
                return;
            }
            let miss = if matches!(t, Target::Spider(_)) {
                miss - 1.0
            } else {
                miss
            };
            if miss < best && visible(w, eyes.anchor.pos(), at) {
                best = miss;
                target = Some(t);
            }
        };
        for (&e, spider) in &w.creatures.walkers {
            if w.engine.store.kind(e) == Some(KIND_SPIDER) && w.engine.store.alive(e) {
                consider(spider.frame.to_h([0.0, 0.5, 0.0]), Target::Spider(e), 0.9);
            }
        }
        for (i, s) in self.sites.iter().enumerate() {
            if MATERIALS.contains(&s.id) {
                let f = LocalFrame::new(s.anchor, w.params.r_meters);
                consider(f.to_h([0.0, 0.36, 0.0]), Target::Plant(i), 0.44);
            }
        }
        target
    }

    pub fn focus(&self, w: &World) -> &'static str {
        match self.target(w) {
            Some(Target::Spider(_)) => "threadling",
            Some(Target::Plant(i)) => self.sites[i].id,
            None => "",
        }
    }

    fn sever(&mut self, w: &mut World) {
        if self.mana < SEVER_COST || w.engine.now < self.next_cut {
            return;
        }
        let Some(t) = self.target(w) else { return };
        match t {
            Target::Plant(i) => {
                let id = self.sites[i].id;
                let kind = w.items.kinds.by_id(id).unwrap();
                let n = if matches!(id, "shoot" | "bast") { 2 } else { 1 };
                if w.items
                    .satchel()
                    .is_none_or(|c| c.room(&w.items.kinds, kind) < n)
                {
                    self.notice(w, "Pouch full");
                    return;
                }
                w.give(kind, n);
                self.sites[i].id = "";
                self.notice(
                    w,
                    match id {
                        "shoot" => "+2  Splinters",
                        "bast" => "+2  Bast fibres",
                        "rosin" => "+1  Amber",
                        _ => "+1  Spring seed",
                    },
                );
            }
            Target::Spider(e) => {
                w.hurt(e, 35.0);
                if !w.engine.store.alive(e) {
                    w.give(w.items.kinds.by_id("bolt_gland").unwrap(), 1);
                    self.notice(w, "+1  Raw bolt gland");
                }
            }
        }
        self.mana -= SEVER_COST;
        self.next_cut = w.engine.now + (0.36 / TICK_S).ceil() as u64;
    }

    fn craft(&mut self, w: &mut World) {
        let recipe = self.recipe();
        if recipe.is_empty() {
            return;
        }
        if recipe.iter().any(|&(id, n)| w.opening_count(id) < n) {
            self.notice(w, "Missing ingredients");
            return;
        }
        if let Some(site) = self.bed() {
            let bed = LocalFrame::new(site.anchor, w.params.r_meters);
            let at = bed.to_h([0.0, 0.65, 0.0]);
            if at.dist(&w.body_pos()) * w.params.r_meters > 3.0 || !visible(w, w.body_pos(), at) {
                self.notice(w, "Move closer to the graft bed");
                return;
            }
            if self.bolt {
                self.vault = true;
                self.notice(w, "Vault infused");
            } else {
                self.bolt = true;
                self.notice(w, "Bolt extracted");
            }
        } else {
            let Some(bed) = w.stand_ahead(1.7, 0.0) else {
                self.notice(w, "Face a clear stretch of bark");
                return;
            };
            if !w.player.grounded
                || self.sites.iter().any(|s| {
                    !matches!(s.id, "" | "seam" | "spill")
                        && s.anchor.pos().dist(&bed.anchor.pos()) * w.params.r_meters < 0.85
                })
            {
                self.notice(w, "Clear the bark in front of you");
                return;
            }
            self.sites.push(Site {
                id: BED,
                anchor: bed.anchor,
            });
            self.notice(w, "Graft bed rooted");
        }
        for &(id, n) in recipe {
            let k = w.items.kinds.by_id(id).unwrap();
            let paid = w
                .items
                .containers
                .get_mut(items::SATCHEL)
                .unwrap()
                .pay(k, n);
            debug_assert!(paid);
        }
    }

    pub(super) fn tick(&mut self, w: &mut World) {
        let craft = std::mem::take(&mut self.craft);
        let leap = std::mem::take(&mut self.leap);
        if w.engine.now >= self.notice_until {
            self.feedback = "";
        }
        if w.is_dead() {
            return;
        }
        if self.sites.is_empty() && w.player.grounded {
            self.seed(w);
        }
        self.stir_den(w);
        self.mana = (self.mana + 12.0 * TICK_S).min(100.0);
        if craft {
            self.craft(w);
        }
        if leap && self.vault && w.player.grounded && self.mana >= VAULT_COST {
            w.player.vel[1] = 10.0 / w.params.r_meters;
            self.mana -= VAULT_COST;
        }
        if w.digging.is_some() {
            self.sever(w);
        } else if w.fights.casting
            && self.bolt
            && self.mana >= BOLT_COST
            && w.cast_bolt(w.engine.body)
        {
            self.mana -= BOLT_COST;
        }
    }
}

/// Project the same slot order the item container uses into a Poincaré disc.
pub fn pouch() -> Vec<[[f32; 2]; 7]> {
    h3_space::h2::Tiling::new(2)
        .slots
        .iter()
        .map(|s| {
            s.corners()
                .map(|[x, y, t]| [(x / (t + 1.0)) as f32, (y / (t + 1.0)) as f32])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::creatures::tests::{run, small_branch};
    use super::*;

    fn play() -> World {
        let mut w = small_branch(100.0);
        w.start_opening();
        run(&mut w, 2);
        let sites = &w.opening.as_ref().unwrap().sites;
        assert!(sites.len() >= 8);
        for id in ["bank", "caps", "lichen", "moult", "den"] {
            assert!(sites.iter().any(|s| s.id == id), "missing {id}");
        }
        assert!(BANK.len() < 64); // room for the bed in the save
        w
    }

    fn use_bed(w: &mut World) {
        w.use_wand(false);
        run(w, 1);
    }

    #[test]
    fn pouch_shifts_whole_stacks_across_two_rings() {
        let mut w = play();
        assert_eq!(pouch().len(), 29);
        w.give(w.item_kinds().by_id("bast").unwrap(), 2);
        w.toggle_pause();
        w.shift_pocket(0, 28);
        w.shift_pocket(28, 29);
        let c = w.items.satchel().unwrap();
        assert!(c.slots()[0].is_none());
        assert_eq!(c.slots()[28].unwrap().n, 2);
    }

    #[test]
    fn sever_uses_aim_and_cannot_harvest_twice() {
        let mut w = play();
        let original = w.save();
        let input = FrameInput {
            dig: true,
            toggle_headlamp: true,
            toggle_lamp: true,
            player: Input {
                hook: true,
                toggle_fly: true,
                ..Default::default()
            },
            ..Default::default()
        };
        w.update(TICK_S, &input);
        assert_eq!(w.player.mode, Mode::Walk);
        assert!(w.headlamp && w.player.grapple.is_none());
        assert_eq!(w.lamps().count(), 0);
        assert_eq!(w.opening_count("bast"), 2);
        assert!(w.opening.as_ref().unwrap().mana < 100.0);
        run(&mut w, 25);
        w.update(TICK_S, &input);
        assert_eq!(w.opening_count("bast"), 2);
        assert_eq!(w.edits.len(), 0);
        let picked = w.save();
        w.load(&original).unwrap();
        assert_eq!(w.opening_count("bast"), 0);
        w.load(&picked).unwrap();
        assert_eq!(w.opening_count("bast"), 2);
        assert_eq!(w.opening.as_ref().unwrap().sites[1].id, "");
    }

    #[test]
    fn gland_requires_extraction_then_vault_requires_a_seed() {
        let mut w = play();
        let give = |w: &mut World, id, n| {
            assert_eq!(w.give(w.item_kinds().by_id(id).unwrap(), n), 0);
        };
        give(&mut w, "shoot", 2);
        use_bed(&mut w);
        assert_eq!(w.opening_count("shoot"), 2);
        give(&mut w, "bast", 4);
        give(&mut w, "rosin", 2);
        use_bed(&mut w);
        assert!(w.opening.as_ref().unwrap().bed().is_none());
        let cut = FrameInput {
            dig: true,
            ..Default::default()
        };
        w.update(TICK_S, &cut);
        use_bed(&mut w);
        assert!(w.opening.as_ref().unwrap().bed().is_some());
        assert_eq!(w.opening_count("shoot"), 0);
        assert!(w.creatures.walkers.is_empty());
        // Bring the den into the player's line of sight on the test cylinder.
        let nest = w.stand_ahead(3.9, 0.0).unwrap();
        let o = w.opening.as_mut().unwrap();
        o.sites.iter_mut().find(|s| s.id == "den").unwrap().anchor = nest.anchor;
        for _ in 0..440 {
            w.update(TICK_S, &cut);
            w.sync_streamer();
            if w.opening_count("bolt_gland") == 1 {
                break;
            }
        }
        assert_eq!(w.opening_count("bolt_gland"), 1);
        let cast = FrameInput {
            fill: true,
            ..Default::default()
        };
        w.update(TICK_S, &cast);
        assert!(w.glows().is_empty());
        let before = w.save();
        w.load(&before).unwrap();
        run(&mut w, 5);
        use_bed(&mut w);
        assert_eq!(w.opening_count("bolt_gland"), 0);
        assert!(w.opening.as_ref().unwrap().bolt);
        w.update(TICK_S, &cast);
        assert!(!w.glows().is_empty());
        use_bed(&mut w);
        assert!(!w.opening.as_ref().unwrap().vault);
        give(&mut w, "seed", 1);
        use_bed(&mut w);
        assert!(w.opening.as_ref().unwrap().vault);
        assert_eq!(w.opening_count("seed"), 0);
        let after = w.save();
        w.load(&after).unwrap();
        run(&mut w, 10);
        assert!(w.opening.as_ref().unwrap().vault);
        w.use_wand(true);
        run(&mut w, 4);
        assert!(w.player.vel[1] * w.params.r_meters > 7.0);
        let mana = w.opening.as_ref().unwrap().mana;
        w.use_wand(true);
        run(&mut w, 1);
        assert!(w.opening.as_ref().unwrap().mana >= mana);
    }
}
