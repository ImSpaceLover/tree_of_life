//! Behaviour as content: a creature's mind is a Luau file. It is given what the creature
//! senses, in metres in its own frame, and answers with where to go. It knows nothing of
//! hyperbolic space, and nothing it does can break or stall the game.
//!
//! ```luau
//! local spider = {}
//! function spider.think(self, world)
//!     self:walk(1.0, 0.2)
//! end
//! return spider
//! ```

use mlua::{Function, Lua, LuaOptions, StdLib, Table, Value, VmState};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};

/// Something a creature notices.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub id: u64,
    pub kind: String,
    /// Metres in the creature's frame: x right, y up, −z ahead.
    pub at: [f64; 3],
}

/// What a creature knows when it thinks.
#[derive(Clone, Debug, Default)]
pub struct Senses {
    pub keen: bool,
    pub tick: u64,
    /// How fast it goes (m/s).
    pub speed: f64,
    /// How far (m) it is from the nearest ground, and whether it is flying.
    pub height: f64,
    pub flies: bool,
    /// 100 is unhurt.
    pub health: f64,
    /// Everything in sight but itself.
    pub near: Vec<Seen>,
    /// The current near it, if there is one.
    pub current: Option<Stream>,
}

/// A current near a creature, in its own frame.
#[derive(Clone, Copy, Debug)]
pub struct Stream {
    /// The place in the middle of it that is nearest.
    pub at: [f64; 3],
    /// Which way what grows where the creature is leans, and how much: 1 is much.
    pub flow: [f64; 3],
}

/// What it decided: where to go (m/s ahead, rad/s to the left, and if it is to fly, m/s
/// up), and whether to bite.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Decision {
    pub ahead: f64,
    pub turn: f64,
    pub climb: Option<f64>,
    pub bite: bool,
}

/// How often a script may be interrupted (at every call and loop) before it has run too
/// long. Counted, not timed, so that every run of a world stops at the same place.
const BUDGET: u32 = 50_000;
/// Bytes one script may use.
const MEMORY: usize = 16 << 20;

/// What the functions a script calls work on.
#[derive(Default)]
struct Now {
    senses: Senses,
    decision: Decision,
    random: u64,
}

/// Behind a lock only so that a world can move between threads.
#[derive(Clone, Default)]
struct Shared(Arc<Mutex<Now>>);

impl Shared {
    fn get(&self) -> MutexGuard<'_, Now> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// A field of a content file that is only data.
#[derive(Clone, Debug, PartialEq)]
pub enum Datum {
    Number(f64),
    Text(String),
    Flag(bool),
}

/// Run `source`, which returns a table of numbers, texts and flags with names.
pub fn read_data(name: &str, source: &str) -> Result<BTreeMap<String, Datum>, String> {
    let read = || {
        let (lua, _) = sandbox()?;
        let made: Table = lua.load(source).set_name(format!("={name}")).eval()?;
        let mut all = BTreeMap::new();
        for pair in made.pairs::<String, Value>() {
            let (key, value) = pair?;
            let datum = match value {
                Value::Integer(i) => Datum::Number(i as f64),
                Value::Number(x) => Datum::Number(x),
                Value::String(s) => Datum::Text(s.to_str()?.to_string()),
                Value::Boolean(b) => Datum::Flag(b),
                _ => {
                    let what = format!("{name}: `{key}` is no number, text or flag");
                    return Err(mlua::Error::runtime(what));
                }
            };
            all.insert(key, datum);
        }
        Ok(all)
    };
    read().map_err(told)
}

/// Luau with nothing in it that could reach out of the game or stall it, and how much
/// longer it may run.
fn sandbox() -> mlua::Result<(Lua, Arc<AtomicU32>)> {
    let libs = StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::BIT | StdLib::UTF8;
    let lua = Lua::new_with(libs, LuaOptions::default())?;
    // chance comes from the world, or the same world would not repeat
    let math: Table = lua.globals().get("math")?;
    math.set("random", Value::Nil)?;
    math.set("randomseed", Value::Nil)?;
    for name in [
        "require",
        "loadstring",
        "collectgarbage",
        "getfenv",
        "setfenv",
        "newproxy",
        "print",
    ] {
        lua.globals().set(name, Value::Nil)?;
    }
    lua.set_memory_limit(MEMORY)?;
    lua.sandbox(true)?;
    let left = Arc::new(AtomicU32::new(BUDGET));
    let count = left.clone();
    lua.set_interrupt(move |_| match count.load(Relaxed) {
        0 => Err(mlua::Error::runtime("ran too long")),
        n => {
            count.store(n - 1, Relaxed);
            Ok(VmState::Continue)
        }
    });
    Ok((lua, left))
}

/// A script, ready to run.
pub struct Script {
    lua: Lua,
    think: Function,
    /// The `self` and `world` it is given.
    me: Table,
    world: Table,
    /// Each creature's `self.memory`.
    memory: BTreeMap<u64, Table>,
    now: Shared,
    left: Arc<AtomicU32>,
}

/// The message of an error, with its file and line but without the stack.
fn told(e: mlua::Error) -> String {
    let text = match &e {
        mlua::Error::CallbackError { cause, .. } => told((**cause).clone()),
        _ => e.to_string(),
    };
    let text = text.trim_start_matches("runtime error: ");
    let text = text.trim_start_matches("syntax error: ");
    text.lines().next().unwrap_or("unknown error").to_string()
}

impl Script {
    /// Compile and run `source`, which returns a table with a function `think`. `name`
    /// is the file named in errors.
    pub fn load(name: &str, source: &str) -> Result<Script, String> {
        Script::build(name, source).map_err(told)
    }

    fn build(name: &str, source: &str) -> mlua::Result<Script> {
        let (lua, left) = sandbox()?;
        let now = Shared::default();
        let (me, world) = (lua.create_table()?, lua.create_table()?);
        offer(&lua, &me, &world, &now)?;
        let made: Table = lua.load(source).set_name(format!("={name}")).eval()?;
        let think = made.get("think")?;
        Ok(Script {
            lua,
            think,
            me,
            world,
            memory: BTreeMap::new(),
            now,
            left,
        })
    }

    /// Creature `id` decides. After an error it should stay as it is.
    pub fn think(&mut self, id: u64, senses: Senses) -> Result<Decision, String> {
        self.run(id, senses).map_err(told)
    }

    fn run(&mut self, id: u64, senses: Senses) -> mlua::Result<Decision> {
        self.left.store(BUDGET, Relaxed);
        let memory = match self.memory.get(&id) {
            Some(t) => t.clone(),
            None => {
                let t = self.lua.create_table()?;
                self.memory.insert(id, t.clone());
                t
            }
        };
        self.me.set("memory", memory)?;
        self.me.set("keen", senses.keen)?;
        self.world.set("tick", senses.tick)?;
        *self.now.get() = Now {
            random: id.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ senses.tick,
            senses,
            decision: Decision::default(),
        };
        self.think.call::<()>((&self.me, &self.world))?;
        // what it put in place of `memory` is its memory now
        if let Ok(t) = self.me.get::<Table>("memory") {
            self.memory.insert(id, t);
        }
        Ok(self.now.get().decision)
    }

    /// Whether creature `id` has something called `what` in mind.
    pub fn remembers(&self, id: u64, what: &str) -> bool {
        let m = self.memory.get(&id);
        m.is_some_and(|m| m.contains_key(what).unwrap_or(false))
    }

    /// What creature `id` has in mind, for a save: numbers, text, flags and tables of
    /// them. Anything else, such as a function, is left out. Empty if there is nothing.
    pub fn memory(&self, id: u64) -> Vec<u8> {
        let kept = self.memory.get(&id).and_then(|t| written(t, 0));
        kept.filter(|b| b.len() > 5).unwrap_or_default()
    }

    /// Give creature `id` the memory that [`Script::memory`] wrote. Bytes that make no
    /// sense leave it without.
    pub fn remind(&mut self, id: u64, kept: &[u8]) {
        let mut left = kept;
        if let Some(Value::Table(t)) = read(&self.lua, &mut left, 0) {
            self.memory.insert(id, t);
        }
    }

    /// Creature `id` is gone.
    pub fn forget(&mut self, id: u64) {
        self.memory.remove(&id);
    }
}

/// Tables in tables are kept so deep, and so many bytes of a memory.
const DEEPEST: u32 = 4;
const MOST_KEPT: usize = 16 << 10;

/// `value` in bytes: a tag, then what it is. None for what can't be kept.
fn write(value: &Value, depth: u32) -> Option<Vec<u8>> {
    let tagged = |tag: u8, rest: &[u8]| [&[tag][..], rest].concat();
    let number = |x: f64| tagged(1, &x.to_le_bytes());
    match value {
        Value::Boolean(b) => Some(vec![0, *b as u8]),
        Value::Integer(i) => Some(number(*i as f64)),
        Value::Number(x) => Some(number(*x)),
        Value::String(s) => {
            let s = s.as_bytes();
            let all = [&(s.len() as u32).to_le_bytes()[..], &s].concat();
            (s.len() <= MOST_KEPT).then(|| tagged(2, &all))
        }
        Value::Table(t) => written(t, depth),
        _ => None,
    }
}

/// A table and what in it can be kept, always in the same order.
fn written(t: &Table, depth: u32) -> Option<Vec<u8>> {
    if depth >= DEEPEST {
        return None;
    }
    let mut all = vec![];
    for (key, value) in t.pairs::<Value, Value>().flatten() {
        if matches!(key, Value::Table(_)) {
            continue;
        }
        if let (Some(k), Some(v)) = (write(&key, depth), write(&value, depth + 1)) {
            all.push([k, v].concat());
        }
    }
    all.sort();
    let mut out = vec![3];
    out.extend_from_slice(&(all.len() as u32).to_le_bytes());
    out.extend(all.concat());
    (out.len() <= MOST_KEPT).then_some(out)
}

/// The next value `write` wrote, taken off `left`.
fn read(lua: &Lua, left: &mut &[u8], depth: u32) -> Option<Value> {
    fn take<'a>(left: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (a, b) = left.split_at_checked(n)?;
        *left = b;
        Some(a)
    }
    let count = |b: &[u8]| Some(u32::from_le_bytes(b.try_into().ok()?) as usize);
    match take(left, 1)?[0] {
        0 => Some(Value::Boolean(take(left, 1)?[0] != 0)),
        1 => Some(Value::Number(f64::from_le_bytes(
            take(left, 8)?.try_into().ok()?,
        ))),
        2 => {
            let n = count(take(left, 4)?)?;
            lua.create_string(take(left, n)?).ok().map(Value::String)
        }
        3 if depth < DEEPEST => {
            let n = count(take(left, 4)?)?;
            let t = lua.create_table().ok()?;
            for _ in 0..n {
                let key = read(lua, left, depth + 1)?;
                let value = read(lua, left, depth + 1)?;
                // not every number can be a key
                t.raw_set(key, value).ok()?;
            }
            Some(Value::Table(t))
        }
        _ => None,
    }
}

fn number(x: f64, what: &str) -> mlua::Result<f64> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(mlua::Error::runtime(format!("{what} is not a number")))
    }
}

/// The functions scripts can call.
fn offer(lua: &Lua, me: &Table, world: &Table, now: &Shared) -> mlua::Result<()> {
    let n = now.clone();
    let walk = move |_: &Lua, (_, ahead, turn): (Table, f64, Option<f64>)| {
        let d = &mut n.get().decision;
        d.ahead = number(ahead, "the speed")?;
        d.turn = number(turn.unwrap_or(0.0), "the turn")?;
        d.climb = None;
        Ok(())
    };
    me.set("walk", lua.create_function(walk)?)?;
    let n = now.clone();
    let fly = move |_: &Lua, (_, ahead, turn, climb): (Table, f64, Option<f64>, Option<f64>)| {
        let d = &mut n.get().decision;
        d.ahead = number(ahead, "the speed")?;
        d.turn = number(turn.unwrap_or(0.0), "the turn")?;
        d.climb = Some(number(climb.unwrap_or(0.0), "the climb")?);
        Ok(())
    };
    me.set("fly", lua.create_function(fly)?)?;
    let n = now.clone();
    let bite = move |_: &Lua, _: Table| {
        n.get().decision.bite = true;
        Ok(())
    };
    me.set("bite", lua.create_function(bite)?)?;
    let n = now.clone();
    let health = move |_: &Lua, _: Table| Ok(n.get().senses.health);
    me.set("health", lua.create_function(health)?)?;
    let n = now.clone();
    let speed = move |_: &Lua, _: Table| Ok(n.get().senses.speed);
    me.set("speed", lua.create_function(speed)?)?;
    let n = now.clone();
    let height = move |_: &Lua, _: Table| Ok(n.get().senses.height);
    me.set("height", lua.create_function(height)?)?;
    let n = now.clone();
    let flies = move |_: &Lua, _: Table| Ok(n.get().senses.flies);
    me.set("flies", lua.create_function(flies)?)?;

    let place = |lua: &Lua, s: &Seen| {
        let t = lua.create_table()?;
        let [x, y, z] = s.at;
        t.set("x", x)?;
        t.set("y", y)?;
        t.set("z", z)?;
        t.set("distance", (x * x + y * y + z * z).sqrt())?;
        Ok::<Table, mlua::Error>(t)
    };
    // where a thing seen before is now, or nil when it is out of sight
    let n = now.clone();
    let pos_of = move |lua: &Lua, (_, target): (Table, Table)| {
        // ids are strings to scripts: a number would lose digits
        let id: String = target.get("id")?;
        let n = n.get();
        let seen = n.senses.near.iter().find(|s| s.id.to_string() == id);
        seen.map(|s| place(lua, s)).transpose()
    };
    me.set("pos_of", lua.create_function(pos_of)?)?;

    let n = now.clone();
    let nearby = move |lua: &Lua, radius: f64| {
        let n = n.get();
        let mut near: Vec<(f64, &Seen)> = n
            .senses
            .near
            .iter()
            .map(|s| (s.at.iter().map(|x| x * x).sum::<f64>().sqrt(), s))
            .filter(|(d, _)| *d <= radius)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
        let out = lua.create_table()?;
        for (_, s) in near {
            let t = place(lua, s)?;
            t.set("id", s.id.to_string())?;
            t.set("kind", s.kind.as_str())?;
            out.push(t)?;
        }
        Ok(out)
    };
    world.set("nearby", lua.create_function(nearby)?)?;
    let n = now.clone();
    // the middle of the current near it, and `flow`: which way things lean in it
    let current = move |lua: &Lua, ()| {
        let table = |[x, y, z]: [f64; 3]| {
            let t = lua.create_table()?;
            t.set("x", x)?;
            t.set("y", y)?;
            t.set("z", z)?;
            t.set("distance", (x * x + y * y + z * z).sqrt())?;
            Ok::<Table, mlua::Error>(t)
        };
        let Some(c) = n.get().senses.current else {
            return Ok(None);
        };
        let t = table(c.at)?;
        t.set("flow", table(c.flow)?)?;
        Ok(Some(t))
    };
    world.set("current", lua.create_function(current)?)?;
    let n = now.clone();
    let random = move |_: &Lua, ()| {
        // splitmix64
        let mut n = n.get();
        let r = &mut n.random;
        *r = r.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = *r;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Ok(((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64)
    };
    world.set("random", lua.create_function(random)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn think(body: &str) -> Result<Decision, String> {
        let source = format!("return {{ think = function(self, world)\n{body}\nend }}");
        Script::load("test.luau", &source)?.think(1, senses())
    }
    fn senses() -> Senses {
        Senses {
            keen: false,
            tick: 7,
            speed: 1.5,
            height: 3.0,
            flies: true,
            health: 60.0,
            near: vec![
                Seen {
                    id: u64::MAX - 1,
                    kind: "player".into(),
                    at: [3.0, 0.0, -4.0],
                },
                Seen {
                    id: 9,
                    kind: "spider".into(),
                    at: [0.0, 1.0, 0.0],
                },
            ],
            current: None,
        }
    }

    #[test]
    fn it_senses_and_decides() {
        let d = think(
            "assert(self:speed() == 1.5 and self:health() == 60 and world.tick == 7)
             local all = world.nearby(10)
             assert(#all == 2 and all[1].kind == 'spider' and all[1].distance == 1)
             assert(#world.nearby(4) == 1)
             local you = all[2]
             local at = self:pos_of(you)
             assert(at.x == 3 and at.z == -4 and at.distance == 5)
             assert(self:pos_of({ id = '12' }) == nil)
             self:bite()
             self:walk(2, -0.5)",
        );
        let want = Decision {
            ahead: 2.0,
            turn: -0.5,
            climb: None,
            bite: true,
        };
        assert_eq!(d, Ok(want));
        let d = think("self:walk(1) if self:flies() then self:fly(5, 1, self:height()) end");
        let want = Decision {
            ahead: 5.0,
            turn: 1.0,
            climb: Some(3.0),
            bite: false,
        };
        assert_eq!(d, Ok(want));
        let d = think("self:fly(5) self:walk(1)");
        assert_eq!(d.unwrap().climb, None, "the last word counts");
        assert!(think("self:fly(1, 0, 0/0)").is_err());
    }

    #[test]
    fn it_feels_a_current() {
        let source = "return { think = function(self, world)
            local c = world.current()
            if not c then return end
            assert(c.x == 3 and c.z == -4 and c.distance == 5)
            assert(c.flow.y == 0.5 and c.flow.distance == 0.5)
            self:walk(1)
        end }";
        let mut script = Script::load("test.luau", source).unwrap();
        assert_eq!(script.think(1, senses()).unwrap().ahead, 0.0);
        let near = Senses {
            current: Some(Stream {
                at: [3.0, 0.0, -4.0],
                flow: [0.0, 0.5, 0.0],
            }),
            ..senses()
        };
        assert_eq!(script.think(1, near).unwrap().ahead, 1.0);
    }

    #[test]
    fn it_reaches_nothing_outside() {
        for name in [
            "io",
            "os",
            "debug",
            "require",
            "package",
            "loadstring",
            "getfenv",
            "setfenv",
            "collectgarbage",
            "math.random",
        ] {
            assert_eq!(
                think(&format!("assert({name} == nil)")),
                Ok(Decision::default()),
                "{name}"
            );
        }
        for change in ["math.pi = 3", "string.rep = nil", "table.insert = nil"] {
            assert!(think(change).unwrap_err().contains("readonly"), "{change}");
        }
    }

    #[test]
    fn it_can_not_stall_or_eat_the_game() {
        for body in [
            "while true do end",
            "while true do pcall(function() while true do end end) end",
        ] {
            assert!(think(body).unwrap_err().contains("ran too long"), "{body}");
        }
        assert!(
            think("local t = {} while true do t[#t + 1] = string.rep('x', 1e6) .. #t end").is_err()
        );
        assert!(think("local function f() return f() end f()").is_err());
        assert!(Script::load("a.luau", "while true do end").is_err());
        assert!(think("self:walk(0 / 0)")
            .unwrap_err()
            .contains("not a number"));
    }

    #[test]
    fn errors_name_the_file_and_line() {
        assert_eq!(
            think("local x = 1\nerror('no legs')"),
            Err("test.luau:3: no legs".to_string())
        );
        assert!(think("nothing.at = 1")
            .unwrap_err()
            .starts_with("test.luau:2: "));
        let e = Script::load("bad.luau", "local x =\n= 1").err().unwrap();
        assert!(e.starts_with("bad.luau:2: "), "{e}");
        assert!(Script::load("empty.luau", "").is_err());
        assert!(Script::load("none.luau", "return {}").is_err());
    }

    /// What it had in mind comes back in another run of the script, all but what is no
    /// more than code; damaged, it comes back as nothing.
    #[test]
    fn memory_can_be_kept() {
        let source = "return { think = function(self, world)
            local m = self.memory
            if m.n == nil then
                m.n, m.on, m.who = 2.5, false, { id = '18446744073709551614', at = { 7, 8 } }
                m.f = function() end
                m.me = m
            else
                assert(m.on == false and m.who.id == '18446744073709551614' and m.f == nil)
                self:walk(m.n, m.who.at[2])
            end
        end }";
        let mut a = Script::load("a.luau", source).unwrap();
        assert!(a.memory(4).is_empty());
        a.think(4, senses()).unwrap();
        let kept = a.memory(4);
        assert_eq!(kept, a.memory(4));
        let mut b = Script::load("a.luau", source).unwrap();
        b.remind(4, &kept);
        let d = b.think(4, senses()).unwrap();
        assert_eq!((d.ahead, d.turn), (2.5, 8.0));
        for n in 0..kept.len() {
            let mut c = Script::load("a.luau", source).unwrap();
            c.remind(4, &kept[..n]);
            assert!(!c.remembers(4, "n"), "cut at {n}");
            c.think(4, senses()).unwrap();
        }
        for i in 0..kept.len() {
            let mut bad = kept.clone();
            bad[i] ^= 0xff;
            Script::load("a.luau", source).unwrap().remind(4, &bad);
        }
    }

    #[test]
    fn memory_is_each_ones_own_and_chance_repeats() {
        let source = "return { think = function(self, world)
            self.memory.n = (self.memory.n or 0) + 1
            self:walk(self.memory.n, world.random())
        end }";
        let run = || {
            let mut s = Script::load("m.luau", source).unwrap();
            let mut out = vec![];
            for (id, tick) in [(1, 0), (2, 0), (1, 1), (1, 2)] {
                let senses = Senses { tick, ..senses() };
                out.push(s.think(id, senses).unwrap());
            }
            s.forget(1);
            assert_eq!(s.think(1, senses()).unwrap().ahead, 1.0);
            out
        };
        let a = run();
        assert_eq!(
            a.iter().map(|d| d.ahead).collect::<Vec<_>>(),
            [1.0, 1.0, 2.0, 3.0]
        );
        assert_eq!(a, run());
        for w in a.windows(2) {
            assert_ne!(w[0].turn, w[1].turn);
        }
        assert!(a.iter().all(|d| (0.0..1.0).contains(&d.turn)));
    }
}
