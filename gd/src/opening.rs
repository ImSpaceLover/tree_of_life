//! Read-only view for the living tree HUD.
use crate::HyperWorld;
use godot::prelude::*;
use h3core::world::{items::SATCHEL, opening};

pub(crate) fn info(hw: &HyperWorld) -> VarDictionary {
    let w = &hw.world;
    let mut d = VarDictionary::new();
    let Some(o) = &w.opening else {
        return d;
    };
    let mut sites = PackedStringArray::new();
    for site in &o.sites {
        sites.push(&GString::from(site.id));
    }
    d.set("sites", &sites);
    let mut bag = PackedStringArray::new();
    if let Some(c) = w.containers().get(SATCHEL) {
        for slot in c.slots() {
            let id = slot.map_or("", |s| w.item_kinds().get(s.kind).id.as_str());
            bag.push(&GString::from(id));
        }
    }
    d.set("bag", &bag);
    let mut counts = VarDictionary::new();
    for name in opening::MATERIALS {
        counts.set(name, w.opening_count(name) as i64);
    }
    d.set("counts", &counts);
    let mut recipe = VarDictionary::new();
    for &(id, n) in o.recipe() {
        recipe.set(id, n as i64);
    }
    d.set("recipe", &recipe);
    let [x, y] = w.wand_sight(o);
    d.set("sight", Vector2::new(x as f32, y as f32));
    d.set("visible", w.avatar().is_some());
    d.set("pace", w.player.speed_m_s(w.params.r_meters));
    d.set("grounded", w.player.grounded);
    d.set("mana", o.mana);
    d.set("hp", w.body_health().unwrap_or(0.0));
    d.set("bolt", o.bolt);
    d.set("vault", o.vault);
    d.set("focus", o.focus(w));
    d.set("feedback", o.feedback);
    let (down, _) = w.gravity_camera();
    d.set("down", Vector2::new(down[0] as f32, -down[1] as f32));
    if let Some(site) = o.bed() {
        let [x, y, z] = w.body_frame().to_m(&site.anchor.pos());
        d.set("bed_m", x.hypot(y).hypot(z));
        d.set("bearing", x.atan2(-z));
    }
    d
}
