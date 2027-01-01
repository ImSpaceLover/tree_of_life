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
    spells: Option<Vec<Graft>>,
    species: Option<Vec<Species>>,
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

#[derive(DeJson)]
struct Graft {
    id: String,
    label: String,
    base: String,
    mana: f64,
    model: Option<String>,
    about: Option<String>,
    power: Option<f64>,
    range: Option<f64>,
    duration: Option<f64>,
    speed: Option<f64>,
    size: Option<f64>,
}
#[derive(DeJson)]
struct Species {
    id: String,
    kind: u32,
    base: String,
    toughness: Option<f64>,
    damage: Option<f64>,
    script: Option<String>,
    loot: Option<String>,
    wild: Option<f64>,
}
pub(super) struct AddedSpell {
    pub about: About,
    pub base: Spell,
    pub power: f64,
    pub range: f64,
    pub duration: f64,
    pub speed: f64,
    pub size: f64,
}

#[derive(Default)]
pub struct Registry {
    pub packs: Vec<String>,
    pub(super) added: Vec<AddedSpell>,
    pub(super) templates: Map<u32, &'static str>,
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
        for g in m.spells.into_iter().flatten() {
            let id = own(&g.id);
            let base = Spell::ALL
                .into_iter()
                .find(|s| s.about().graft == g.base)
                .ok_or_else(|| format!("{id}: unknown spell base {}", g.base))?;
            if !valid(&g.id)
                || g.label.trim().is_empty()
                || g.label.len() > 100
                || !(0.01..=10000.).contains(&g.mana)
                || r.items.len() >= 2048
                || r.items.iter().any(|v| v.id == id)
                || ![g.power, g.range, g.duration, g.speed, g.size]
                    .into_iter()
                    .flatten()
                    .all(|v| (0.1..=4.0).contains(&v))
            {
                return Err(format!("invalid or duplicate spell {id}"));
            }
            let model = GOODS
                .iter()
                .find(|v| match &g.model {
                    Some(name) => v.model == name,
                    None => v.id == g.base,
                })
                .ok_or_else(|| format!("{id}: unknown spell model"))?
                .model;
            let graft = intern(id);
            let label = intern(g.label);
            r.items.push(Good {
                id: graft,
                label,
                most: 1,
                model,
                about: intern(
                    g.about
                        .unwrap_or_else(|| format!("Graft. Based on {}", base.about().label)),
                ),
                feeds: (0., 0.),
            });
            r.added.push(AddedSpell {
                about: About {
                    graft,
                    label,
                    mana: g.mana,
                    has_power: base.about().has_power,
                },
                base,
                power: g.power.unwrap_or(1.),
                range: g.range.unwrap_or(1.),
                duration: g.duration.unwrap_or(1.),
                size: g.size.unwrap_or(1.),
                speed: g.speed.unwrap_or(1.),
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
        for v in m.species.into_iter().flatten() {
            let name = own(&v.id);
            if !valid(&v.id)
                || !(10000..=999999999).contains(&v.kind)
                || r.templates.len() >= 128
                || r.creatures.contains_key(&v.kind)
                || r.creatures.values().any(|k| k.name == name)
            {
                return Err(format!(
                    "invalid or duplicate species {name} or kind {}",
                    v.kind
                ));
            }
            let mut k = KINDS
                .iter()
                .find(|k| k.name == v.base)
                .ok_or_else(|| format!("{name}: unknown species base {}", v.base))?
                .clone();
            r.templates.insert(v.kind, k.name);
            k.id = v.kind;
            k.name = intern(name);
            k.wild = v.wild.unwrap_or(0.);
            if !(0.0..=10.).contains(&k.wild) {
                return Err(format!("invalid spawn weight {}", k.name));
            }
            if let Some(loot) = v.loot {
                k.leaves = GOODS
                    .iter()
                    .chain(&r.items)
                    .find(|g| g.id == loot)
                    .ok_or_else(|| format!("unknown loot {loot}"))?
                    .id;
            }
            r.register(
                &dir,
                k,
                Creature {
                    script: v.script,
                    toughness: v.toughness,
                    damage: v.damage,
                },
            )?;
        }
        for (name, c) in m.creatures.into_iter().flatten() {
            let k = KINDS
                .iter()
                .find(|k| k.name == name)
                .ok_or_else(|| format!("unknown creature {name}"))?
                .clone();
            r.register(&dir, k, c)?;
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

impl Registry {
    fn register(&mut self, dir: &Path, mut k: Kind, c: Creature) -> Result<(), String> {
        let name = k.name.to_string();
        k.tough = c.toughness.unwrap_or(k.tough);
        k.bite.damage = c.damage.unwrap_or(k.bite.damage);
        if !(0.01..=1000.).contains(&k.tough)
            || !(0.0..=10000.).contains(&k.bite.damage)
            || self.creatures.contains_key(&k.id)
        {
            return Err(format!("invalid or conflicting creature {name}"));
        }
        if let Some(script) = c.script {
            let path = asset(dir, &script, "luau")?;
            let src = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            h3_script::Script::load(k.script.0, &src).map_err(|e| format!("{name}: {e}"))?;
            self.scripts.insert(name, path);
        }
        self.creatures.insert(k.id, k);
        Ok(())
    }
    /// Leave weight one to the original habitat generator. Stable kind order
    /// makes the choice independent of folder names and file enumeration.
    pub(super) fn tenant(&self, roll: f64) -> Option<u32> {
        if self.templates.is_empty() {
            return None;
        }
        let added = self.creatures.range(10000..);
        let mut pick = roll * (1.0 + added.clone().map(|(_, k)| k.wild).sum::<f64>());
        for (&id, k) in added {
            if pick < k.wild {
                return Some(id);
            }
            pick -= k.wild;
        }
        None
    }
    pub fn species_signature(&self) -> String {
        self.templates
            .keys()
            .map(|id| format!("{}={}", self.creatures[id].name, id))
            .collect::<Vec<_>>()
            .join(",")
    }
}

pub fn install(root: &Path) -> Result<(), String> {
    static INIT: OnceLock<Result<(), String>> = OnceLock::new();
    INIT.get_or_init(|| {
        let result = load(root);
        let err = result.as_ref().err().cloned();
        let _ = ACTIVE.set(result.unwrap_or_default());
        if let Some(e) = err {
            return Err(e);
        }
        Ok(())
    })
    .clone()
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
        put(
            "alpha",
            r#""species":[{"id":"briar","kind":10500,"base":"spider","wild":1.0},{"id":"quiet","kind":10501,"base":"beetle"}]"#,
        );
        let registry = load(&root).unwrap();
        assert_eq!(registry.tenant(0.25), Some(10500));
        assert_eq!(registry.tenant(0.75), None);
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
