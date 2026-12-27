//! HUD and diagnostics: the status dictionaries GDScript reads.

use crate::HyperWorld;
use godot::prelude::*;
use h3core::player::Mode;

pub(crate) fn hud(hw: &mut HyperWorld) -> VarDictionary {
    let r = hw.world.params.r_meters;
    let pl = &hw.world.player;
    let st = hw.world.stats.clone();
    let mut d = VarDictionary::new();
    let mode = match (pl.mode, pl.grounded, pl.surface) {
        _ if pl.at_edge() => "the edge of the world",
        (Mode::Fly, _, _) => "free flight",
        (_, true, _) => "walking",
        _ if pl.gravity_ms2 > h3core::player::tuning::FELT_G => "falling to surface",
        _ => "drifting",
    };
    let speed = pl.speed_m_s(r);
    d.set("fly_speed", pl.fly_speed * hw.world.pace);
    d.set("mode", mode);
    d.set("world", hw.world.params.test.name());
    d.set("speed_m_s", speed);
    d.set("surface_m", pl.surface.map(|s| s * r).unwrap_or(-1.0));
    d.set("home_m", pl.home_distance() * r);
    d.set("fuel", pl.fuel);
    d.set("gravity", pl.gravity_ms2);
    d.set("headlamp", hw.world.headlamp);
    d.set("collision_view", hw.world.debug_collision);
    d.set("lamps", hw.world.lamps().count() as i64);
    d.set("holds_lamp", hw.world.holds_lamp());
    d.set("sun_moved", hw.world.sun_moved());
    d.set("uploads_pending", hw.uploads.len() as i64);
    d.set("cell", format!("{},{},{}", pl.cell.i, pl.cell.j, pl.cell.k));
    d.set("grappled", pl.grapple.is_some());
    d.set("brush_m", hw.world.dig_radius_m(hw.brush_scale));
    d.set("spell", hw.world.spell().label.as_str());
    d.set("free_building", hw.world.free_building);
    let label = |id: usize| h3core::materials::ALL[id].label;
    let aimed = hw.world.aimed_material().map_or("", label);
    d.set("aimed", aimed);
    let mut gathered = VarDictionary::new();
    for (id, cm3) in hw.world.gathered().into_iter().enumerate() {
        if cm3 > 0 {
            gathered.set(label(id), cm3 as f64 / 1e6);
        }
    }
    d.set("gathered", &gathered);
    d.set("items", hw.items.shown() as i64);
    d.set("no_room", hw.world.no_room_for().unwrap_or_default());
    d.set("solids", st.solids as i64);
    d.set("triangles", st.triangles as i64);
    d.set("meshes", hw.culling.meshes as i64);
    d.set("meshes_drawn", hw.culling.meshes_drawn as i64);
    d.set("tris_drawn", hw.culling.tris_drawn as i64);
    d.set("cull_ms", hw.culling.ms);
    d.set("voxel_nodes", st.voxel_nodes as i64);
    d.set("voxel_targets", st.voxel_targets as i64);
    d.set("nodes_empty", st.nodes_empty as i64);
    d.set("jobs", st.jobs_in_flight as i64);
    d.set("edits", st.edits as i64);
    d.set("core_ms", st.frame_ms);
    d.set("phases", &PackedFloat64Array::from(st.phase_ms.as_slice()));
    let (h, hd) = hw.world.home_in_camera();
    d.set("home_pos", HyperWorld::to_scene(&h));
    d.set("home_in_front", h[2] < 0.0);
    d.set("home_dist_m", hd * r);
    if let Some(a) = hw.world.grapple_in_camera() {
        d.set("anchor_pos", HyperWorld::to_scene(&a));
    }
    // comfort: how much unfelt motion there is (for the vignette), and which way
    // gravity pulls on screen (for the horizon ring)
    d.set("comfort", hw.world.comfort_motion());
    let (g, gm) = hw.world.gravity_camera();
    d.set(
        "gravity_dir",
        Vector3::new(g[0] as f32, g[1] as f32, g[2] as f32),
    );
    d.set("gravity_felt", gm);
    d.set("third_person", hw.world.third_person);
    // death (F3): the HUD shows the death overlay while the body is dead,
    // counting down to the automatic respawn
    d.set("life", if hw.world.is_dead() { "dead" } else { "alive" });
    d.set("respawn_in", hw.world.respawn_in());
    d.set("health", hw.world.body_health().unwrap_or(0.0));
    let (active, total) = hw.world.entity_counts();
    d.set("entities_active", active as i64);
    d.set("entities_total", total as i64);
    d
}

pub(crate) fn debug_orientation(hw: &mut HyperWorld) -> VarDictionary {
    let (d, n) = hw.world.surface_normal_local();
    let mut out = VarDictionary::new();
    out.set("pitch", hw.world.player.pitch);
    out.set("surface_m", d * hw.world.params.r_meters);
    out.set(
        "normal_body",
        Vector3::new(n[0] as f32, n[1] as f32, n[2] as f32),
    );
    out
}
