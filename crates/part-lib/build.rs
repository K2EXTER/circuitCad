//! Writes `EXAMPLES`, the bundled parts' files (`examples/*.part.json`) as (name without `.part.json`, text), in the order of
//! `examples.order`, those it does not name after them by name: a part is bundled by putting its file there.

use std::path::Path;

fn main() {
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let (dir, order) = (Path::new(&root).join("examples"), Path::new(&root).join("examples.order"));
    println!("cargo:rerun-if-changed={}", order.display());
    println!("cargo:rerun-if-changed={}", dir.display());
    println!("cargo:rerun-if-changed=build.rs");
    let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".part.json").map(str::to_string)).collect();
    let first = std::fs::read_to_string(&order).unwrap();
    let place: std::collections::HashMap<&str, usize> = first.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).enumerate().map(|(i, n)| (n, i)).collect();
    names.sort_by(|a, b| (place.get(a.as_str()).unwrap_or(&usize::MAX), a).cmp(&(place.get(b.as_str()).unwrap_or(&usize::MAX), b)));
    let mut out = String::from("pub const EXAMPLES: &[(&str, &str)] = &[\n");
    for n in &names {
        out += &format!("    ({n:?}, include_str!({:?})),\n", dir.join(format!("{n}.part.json")).display().to_string());
    }
    out += "];\n";
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("examples.rs"), out).unwrap();
}
