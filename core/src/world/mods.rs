//! One immutable, ordered content snapshot per process, installed before the first world.
use super::{
    kinds::{Kind, KINDS},
    survival::{
        goods::{At, Good, Recipe, GOODS},
        wand::{About, Spell},
    },
};
use nanoserde::DeJson;
use std::{
    collections::{BTreeMap as Map, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[derive(DeJson)]
struct Manifest {
    api: u32,
    id: String,
    version: String,
    requires: Option<Vec<String>>,
    items: Option<Vec<Item>>,
    recipes: Option<Vec<Craft>>,
    mana: Option<Map<String, f64>>,
    creatures: Option<Map<String, Creature>>,
    sounds: Option<Map<String, String>>,
}
#[derive(DeJson)]
struct Item {
    id: String,
    label: String,
    model: String,
    about: String,
    stack: u32,
    health: Option<f64>,
    mana: Option<f64>,
}
#[derive(DeJson)]
struct Craft {
    makes: String,
    needs: Map<String, u32>,
    station: Option<String>,
}
#[derive(DeJson)]
struct Creature {
    toughness: Option<f64>,
    damage: Option<f64>,
    script: Option<String>,
}

#[derive(Default)]
pub struct Registry {
    pub packs: Vec<String>,
    pub sounds: Map<String, PathBuf>,
    pub(super) scripts: Map<String, PathBuf>,
    pub(super) items: Vec<Good>,
    pub(super) recipes: Vec<Recipe>,
    pub(super) spells: Map<&'static str, About>,
    pub(super) creatures: Map<u32, Kind>,
}
static ACTIVE: OnceLock<Registry> = OnceLock::new();
pub fn active() -> Option<&'static Registry> {
    ACTIVE.get()
}

fn valid(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 48
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
}

fn asset(root: &Path, name: &str, ext: &str) -> Result<PathBuf, String> {
    let p = root
        .join(name)
        .canonicalize()
        .map_err(|e| format!("{name}: {e}"))?;
    if !p.starts_with(root)
        || !p.is_file()
        || p.extension().and_then(|s| s.to_str()) != Some(ext)
        || p.metadata().map_err(|e| e.to_string())?.len() > 16 * 1024 * 1024
    {
        return Err(format!("invalid asset {name}"));
    }
    Ok(p)
}

fn read(root: &Path) -> Result<Vec<(PathBuf, Manifest)>, String> {
    let mut pending = Map::new();
    if !root.exists() {
        return Ok(vec![]);
    }
    for entry in fs::read_dir(root).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if !entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            continue;
        }
        let dir = entry.path().canonicalize().map_err(|e| e.to_string())?;
        if !dir.join("manifest.json").is_file() || dir.join("disabled").exists() {
            continue;
        }
        let file = asset(&dir, "manifest.json", "json")?;
        let data = fs::read_to_string(&file).map_err(|e| e.to_string())?;
        if data.len() > 512 * 1024 || pending.len() >= 128 {
            return Err("mod limit exceeded".into());
        }
        let m =
            Manifest::deserialize_json(&data).map_err(|e| format!("{}: {e:?}", file.display()))?;
        if m.api != 1
            || !valid(&m.id)
            || m.id == "base"
            || m.version.is_empty()
            || m.version.len() > 48
            || !m
                .version
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
            || pending.contains_key(&m.id)
        {
            return Err(format!(
                "invalid API, version or duplicate id in {}",
                file.display()
            ));
        }
        pending.insert(m.id.clone(), (dir, m));
    }
    let mut ordered = Vec::new();
    let mut done = BTreeSet::new();
    while !pending.is_empty() {
        let next = pending
            .iter()
            .find(|(_, (_, m))| m.requires.iter().flatten().all(|id| done.contains(id)));
        let Some((id, _)) = next else {
            return Err(format!(
                "missing or cyclic requirements: {:?}",
                pending.keys()
            ));
        };
        let id = id.clone();
        ordered.push(pending.remove(&id).unwrap());
        done.insert(id);
    }
    Ok(ordered)
}

// The engine's tables borrow static names. Intern only on the single startup path.
fn intern(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn load(root: &Path) -> Result<Registry, String> {
    let mut r = Registry::default();
    for (dir, m) in read(root)? {
        r.packs.push(format!("{}@{}", m.id, m.version));
        let own = |id: &str| format!("{}:{id}", m.id);
        for item in m.items.into_iter().flatten() {
            let id = own(&item.id);
            let feeds = (
                item.health.unwrap_or_default(),
                item.mana.unwrap_or_default(),
            );
            if !valid(&item.id)
                || item.label.trim().is_empty()
                || item.label.len() > 100
                || !(1..=9999).contains(&item.stack)
                || ![feeds.0, feeds.1]
                    .iter()
                    .all(|x| (0.0..=10000.).contains(x))
                || r.items.len() >= 2048
                || r.items.iter().any(|g| g.id == id)
            {
                return Err(format!("invalid or duplicate item {id}"));
            }
            let model = GOODS
                .iter()
                .find(|g| g.model == item.model)
                .ok_or_else(|| format!("{id}: unknown model {}", item.model))?
                .model;
            r.items.push(Good {
                id: intern(id),
                label: intern(item.label),
                about: intern(item.about),
                model,
                most: item.stack.into(),
                feeds,
            });
        }
        for craft in m.recipes.into_iter().flatten() {
            let id = own(&craft.makes);
            let result = r
                .items
                .iter()
                .find(|g| g.id == id)
                .ok_or_else(|| format!("unknown output {id}"))?;
            if craft.needs.is_empty()
                || craft.needs.len() > 8
                || r.recipes.iter().any(|v| v.makes == id)
            {
                return Err(format!("invalid or duplicate recipe {id}"));
            }
            let mut needs = vec![];
            for (name, n) in craft.needs {
                if let Some((owner, _)) = name.split_once(':') {
                    if owner != m.id && !m.requires.iter().flatten().any(|d| d == owner) {
                        return Err(format!("{id}: declare dependency on {owner}"));
                    }
                }
                let g = GOODS
                    .iter()
                    .chain(&r.items)
                    .find(|g| g.id == name)
                    .ok_or_else(|| format!("{id}: unknown ingredient {name}"))?;
                if !(1..=9999).contains(&n) || name == id || g.most == 1 {
                    return Err(format!("invalid ingredient {name}"));
                }
                needs.push((g.id, n.into()));
            }
            let at = match craft.station.as_deref().unwrap_or("hand") {
                "hand" => At::Hand,
                "grafting" => At::Grafting,
                _ => return Err(format!("bad station for {id}")),
            };
            r.recipes.push(Recipe {
                makes: result.id,
                label: result.label,
                needs: Box::leak(needs.into_boxed_slice()),
                at,
            });
        }
        for (id, mana) in m.mana.into_iter().flatten() {
            let a = Spell::of_graft(&id)
                .ok_or_else(|| format!("unknown graft {id}"))?
                .about();
            if !(0.01..=10000.).contains(&mana) || r.spells.contains_key(a.graft) {
                return Err(format!("invalid or conflicting cost {id}"));
            }
            r.spells.insert(a.graft, About { mana, ..*a });
        }
        for (name, c) in m.creatures.into_iter().flatten() {
            let mut k = KINDS
                .iter()
                .find(|k| k.name == name)
                .ok_or_else(|| format!("unknown creature {name}"))?
                .clone();
            k.tough = c.toughness.unwrap_or(k.tough);
            k.bite.damage = c.damage.unwrap_or(k.bite.damage);
            if !(0.01..=1000.).contains(&k.tough)
                || !(0.0..=10000.).contains(&k.bite.damage)
                || r.creatures.contains_key(&k.id)
            {
                return Err(format!("invalid or conflicting creature {name}"));
            }
            if let Some(script) = c.script {
                let path = asset(&dir, &script, "luau")?;
                let src = fs::read_to_string(&path).map_err(|e| e.to_string())?;
                h3_script::Script::load(k.script.0, &src).map_err(|e| format!("{name}: {e}"))?;
                r.scripts.insert(name, path);
            }
            r.creatures.insert(k.id, k);
        }
        for (cue, file) in m.sounds.into_iter().flatten() {
            if r.sounds.contains_key(&cue) {
                return Err(format!("conflicting sound {cue}"));
            }
            r.sounds.insert(cue, asset(&dir, &file, "wav")?);
        }
    }
    Ok(r)
}

pub fn install(root: &Path) -> Result<(), String> {
    if ACTIVE.get().is_none() {
        let result = load(root);
        let err = result.as_ref().err().cloned();
        let _ = ACTIVE.set(result.unwrap_or_default());
        if let Some(e) = err {
            return Err(e);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dependencies_conflicts_assets_and_atomic_fallback() {
        let root = std::env::temp_dir().join(format!(
            "tree-mods-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let put = |id: &str, body: &str| {
            let dir = root.join(id);
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                dir.join("manifest.json"),
                format!(r#"{{"api":1,"id":"{id}","version":"1",{body}}}"#),
            )
            .unwrap();
        };
        put("alpha", r#""requires":["zeta"]"#);
        assert!(load(&root).is_err());
        put("zeta", r#""requires":["alpha"]"#);
        assert!(load(&root).is_err());
        put("zeta", r#""mana":{"graft_bolt":6}"#);
        let r = load(&root).unwrap();
        assert_eq!(r.packs, ["zeta@1", "alpha@1"]);
        assert_eq!(r.spells["graft_bolt"].mana, 6.);
        put("alpha", r#""mana":{"graft_bolt":7}"#);
        assert!(load(&root).is_err());
        fs::write(root.join("zeta/other.wav"), []).unwrap();
        put("alpha", r#""sounds":{"click":"../zeta/other.wav"}"#);
        assert!(load(&root).is_err());
        put(
            "alpha",
            r#""items":[{"id":"bad","label":"Bad","model":"sap","about":"","stack":0}]"#,
        );
        assert!(load(&root).is_err());
        fs::write(root.join("alpha/disabled"), []).unwrap();
        assert_eq!(load(&root).unwrap().packs, ["zeta@1"]);
        assert_eq!(Spell::Bolt.about().mana, 12.);
        fs::remove_dir_all(root).unwrap();
    }
}
