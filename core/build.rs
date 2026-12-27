//! Every file in `content/spells` is a digging spell: this lists them for
//! `src/world/spells.rs`, so that a new one needs no code.

use std::fmt::Write;
use std::path::Path;

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content/spells");
    println!("cargo:rerun-if-changed={}", dir.display());
    let files = std::fs::read_dir(&dir).expect("content/spells is there");
    let mut files: Vec<_> = files.map(|f| f.expect("a file").path()).collect();
    files.retain(|f| f.extension().is_some_and(|e| e == "luau"));
    files.sort();
    let mut list = String::from("&[\n");
    for f in files {
        println!("cargo:rerun-if-changed={}", f.display());
        let id = f.file_stem().and_then(|s| s.to_str()).expect("a name");
        let path = f.to_str().expect("a path in UTF-8");
        writeln!(list, "({id:?}, include_str!({path:?})),").expect("it is a string");
    }
    list.push(']');
    let out = std::env::var("OUT_DIR").expect("cargo sets it");
    std::fs::write(Path::new(&out).join("spells.rs"), list).expect("it can be written");
}
