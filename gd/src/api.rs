//! The `HyperWorld` methods GDScript calls.

use crate::HyperWorld;
use godot::classes::file_access::ModeFlags;
use godot::classes::{Camera3D, DirAccess, FileAccess, Os, ProjectSettings, ShaderMaterial};
use godot::global::Error;
use godot::prelude::*;
use h3core::edits::LoadError;
use h3core::player::Input as PlayerInput;
use h3core::world::{FrameInput, Loaded};

pub(crate) fn attach(hw: &mut HyperWorld, camera: Gd<Camera3D>, sky: Gd<ShaderMaterial>) {
    hw.camera = Some(camera);
    hw.sky = Some(sky);
    if let Some(dir) = scripts_dir() {
        hw.world.watch_scripts(dir);
    }
}

/// Creatures' scripts that can be changed while the game runs: `content/creatures` next
/// to the project, or next to the game. Without it the built-in ones are used.
fn scripts_dir() -> Option<std::path::PathBuf> {
    let project = ProjectSettings::singleton().globalize_path("res://");
    let game = Os::singleton().get_executable_path().get_base_dir();
    let project = format!("{project}../content/creatures");
    let game = format!("{game}/content/creatures");
    let mut all = [project, game].into_iter().map(std::path::PathBuf::from);
    all.find(|d| d.is_dir())
}

pub(crate) fn brush_target(hw: &mut HyperWorld) -> Variant {
    match hw.world.brush_target() {
        Some(q) => HyperWorld::to_scene(&q).to_variant(),
        None => Variant::nil(),
    }
}

pub(crate) fn get_setting(hw: &HyperWorld, name: GString) -> f64 {
    let p = &hw.world.params;
    match name.to_string().as_str() {
        "r_meters" => p.r_meters,
        "girth" => p.rules.girth,
        "branching" => p.rules.branching,
        "foliage" => p.rules.foliage,
        "density" => p.rules.density,
        "view" => p.view,
        "detail" => p.detail,
        "surface_g" => p.surface_g,
        "voxel_range" => p.voxel_range,
        "voxel_m" => p.voxel_m,
        "see_through" => p.see_through as i32 as f64,
        "seed" => p.seed as f64,
        "third_person" => hw.world.third_person as i32 as f64,
        "dig_cursor" => hw.dig_cursor as i32 as f64,
        "free_building" => hw.world.free_building as i32 as f64,
        "pace" => hw.world.pace,
        "wild" => hw.world.wild as i32 as f64,
        "test_radius_m" => p.test_radius * p.r_meters,
        _ => 0.0,
    }
}

pub(crate) fn set_setting(hw: &mut HyperWorld, name: GString, value: f64) -> bool {
    let p = &mut hw.world.params;
    match name.to_string().as_str() {
        "r_meters" => {
            p.r_meters = value;
            true
        }
        "girth" => {
            p.rules.girth = value;
            true
        }
        "branching" => {
            p.rules.branching = value;
            true
        }
        "foliage" => {
            p.rules.foliage = value;
            true
        }
        "density" => {
            p.rules.density = value;
            true
        }
        "view" => {
            p.view = value;
            false
        }
        "detail" => {
            p.detail = value;
            false
        }
        "surface_g" => {
            p.surface_g = value;
            false
        }
        "voxel_range" => {
            p.voxel_range = value;
            true
        }
        "voxel_m" => {
            p.voxel_m = value;
            true
        }
        "see_through" => {
            p.see_through = value > 0.5;
            false
        }
        "seed" => {
            p.seed = value as u32;
            true
        }
        "third_person" => {
            hw.world.third_person = value > 0.5;
            false
        }
        "pace" => {
            hw.world.pace = value.clamp(0.25, 4.0);
            false
        }
        "wild" => {
            hw.world.wild = value > 0.5;
            false
        }
        "free_building" => {
            hw.world.free_building = value > 0.5;
            false
        }
        "dig_cursor" => {
            hw.dig_cursor = value > 0.5;
            false
        }
        _ => false,
    }
}

pub(crate) fn inject_input(hw: &mut HyperWorld, input: VarDictionary) {
    let b = |k: &str| {
        input
            .get(k)
            .map(|v| v.try_to::<bool>().unwrap_or(false))
            .unwrap_or(false)
    };
    let f = |k: &str| {
        input
            .get(k)
            .map(|v| v.try_to::<f64>().unwrap_or(0.0))
            .unwrap_or(0.0)
    };
    let i = FrameInput {
        dig: b("dig"),
        fill: b("fill"),
        cast: b("cast"),
        set_home: b("set_home"),
        brush_scale: f("brush"),
        toggle_headlamp: b("headlamp"),
        toggle_lamp: b("lamp"),
        carry_lamp: b("carry_lamp"),
        move_sun: b("sun"),
        toggle_collision_view: b("collision_view"),
        player: PlayerInput {
            hook: b("hook"),
            toggle_fly: b("toggle_fly"),
            forward: f("forward"),
            up: f("up"),
            jump: b("jump"),
            pitch: f("pitch"),
            yaw: f("yaw"),
            ..Default::default()
        },
        ..Default::default()
    };
    hw.injected.push_back(i);
}

pub(crate) fn injected_pending(hw: &HyperWorld) -> i64 {
    hw.injected.len() as i64
}

pub(crate) fn set_gravity_now(hw: &mut HyperWorld, g: f64) {
    hw.world.params.surface_g = g;
}

pub(crate) fn regenerate(hw: &mut HyperWorld) {
    hw.world.regenerate();
}

pub(crate) fn respawn(hw: &mut HyperWorld) {
    hw.world.respawn();
}

pub(crate) fn is_dead(hw: &HyperWorld) -> bool {
    hw.world.is_dead()
}

pub(crate) fn respawn_in(hw: &HyperWorld) -> f64 {
    hw.world.respawn_in()
}

pub(crate) fn clear_edits(hw: &mut HyperWorld) {
    hw.world.clear_edits();
}

/// Write next to the old save and swap at the end, so a crash or a full disk
/// half way never costs the save that was there.
pub(crate) fn save_world(hw: &mut HyperWorld, path: GString) -> bool {
    // a test world must not take the place of the real one
    if hw.world.params.test != h3core::testworld::TestWorld::Default {
        return false;
    }
    let bytes = PackedByteArray::from(hw.world.save().as_slice());
    let tmp = GString::from(format!("{path}.tmp").as_str());
    {
        let Some(mut f) = FileAccess::open(&tmp, ModeFlags::WRITE) else {
            return false;
        };
        f.store_buffer(&bytes);
        f.flush();
        if f.get_error() != Error::OK {
            return false;
        }
    }
    DirAccess::rename_absolute(&tmp, &path) == Error::OK
}

/// Run one console line; the answer is exactly one line, errors included.
pub(crate) fn console(hw: &mut HyperWorld, line: GString) -> GString {
    let line = line.to_string();
    let words: Vec<&str> = line.split_whitespace().collect();
    if let ["model", args @ ..] = words.as_slice() {
        return GString::from(hw.model_command(args).as_str());
    }
    if let ["gait", args @ ..] = words.as_slice() {
        return GString::from(hw.gait_command(args).as_str());
    }
    if let ["cull", args @ ..] = words.as_slice() {
        return GString::from(hw.cull_command(args).as_str());
    }
    GString::from(h3core::console::run(&mut hw.world, &line).as_str())
}

pub(crate) fn load_world(hw: &mut HyperWorld, path: GString) -> GString {
    let Some(mut f) = FileAccess::open(&path, ModeFlags::READ) else {
        return "No save file found.".into();
    };
    let len = f.get_length() as i64;
    let bytes = f.get_buffer(len);
    // saves are made in the real world, so that is where they are loaded
    let test = std::mem::take(&mut hw.world.params.test);
    let loaded = hw.world.load(bytes.as_slice());
    if loaded.is_err() {
        hw.world.params.test = test;
    }
    match loaded {
        Ok(Loaded::Whole) => "".into(),
        Ok(Loaded::TerrainOnly) => "Loaded your terrain and your items, but where you and the creatures were is damaged: you are at the spawn.".into(),
        Ok(Loaded::NewTrees) => "Loaded. The game has new trees now. They stay as they were around your home, you, and all you dug or left somewhere; other places may have changed.".into(),
        Err(LoadError::UnsupportedFormat(_) | LoadError::UnknownRules(_)) => "This save was made by a newer version of the game.".into(),
        Err(e) => GString::from(format!("Could not read the save: {e:?}").as_str()),
    }
}
