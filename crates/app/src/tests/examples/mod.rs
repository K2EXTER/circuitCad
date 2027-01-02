//! What wrote the samples of docs/examples: one ignored test each, `cargo test -p app write_NAME -- --ignored`, sorted by topic into the
//! files beside this one; here what they share. A generator is run again only for its own sample: many samples have been edited by hand
//! since (their notes, the parts brought up to date by tools/sync_samples.py), so look at `git diff` before keeping what it wrote.

mod analog;
mod arduino;
mod basics;
mod boards;
mod chips;
mod converters;
mod live_logic;
mod power;
mod signals;

use super::label_pin as label;
use super::*;
use crate::schematic::SheetSettings;

fn examples_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples")
}

/// Writes the sample with the settings of its tabs (the analysis, the sketches).
fn save(s: &sch_core::Schematic, name: &str, settings: SheetSettings) {
    let mut v = serde_json::to_value(s).unwrap();
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(examples_dir().join(name), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// A transient analysis of this length and step.
fn tran(stop: &str, step: &str) -> SheetSettings {
    SheetSettings { tran_stop: stop.into(), tran_step: step.into(), ..Default::default() }
}

/// The sketch of the board `u`, run by the real instructions.
fn real(u: &str, text: &str) -> SheetSettings {
    SheetSettings { sketches: [(u.to_string(), text.to_string())].into_iter().collect(), sketch_real: [u.to_string()].into_iter().collect(), ..Default::default() }
}

/// A library part with its pins (by name or number) on nets; the others are marked as left open on purpose. Gives its reference.
fn chip(s: &mut sch_core::Schematic, name: &str, at: (i32, i32), pins: &[(&str, &str)]) -> String {
    let family = [part_lib::fitfam::bundled_parts(), part_lib::fuse::bundled_parts(), part_lib::coil::bundled_parts(), part_lib::elcap::bundled_parts(), part_lib::leadcap::bundled_parts(), part_lib::tvs::bundled_parts()].into_iter().flatten().find(|p| p.name == name).cloned();
    let p = family.unwrap_or_else(|| library_part(name));
    let u = s.add_custom(p.symbol(), &p.default_value(), &p.footprint_name(), at, 0);
    for q in &p.pins {
        match pins.iter().find(|(n, _)| *n == q.name || *n == q.number) {
            Some((_, net)) => label_ic(s, u, &q.number, net),
            None => s.no_connects.push((s.components[u].refdes.clone(), q.number.clone())),
        }
    }
    s.components[u].refdes.clone()
}

/// A basic part lying down, each of its two pins on a net.
fn two(s: &mut sch_core::Schematic, kind: Kind, value: &str, at: (i32, i32), a: (&str, &str), b: (&str, &str)) -> usize {
    let c = s.add(kind, at, 0);
    if !value.is_empty() {
        s.components[c].value = value.into();
    }
    label(s, c, a.0, a.1);
    label(s, c, b.0, b.1);
    c
}

fn r(s: &mut sch_core::Schematic, value: &str, at: (i32, i32), a: &str, b: &str) -> usize {
    two(s, Kind::Resistor, value, at, ("1", a), ("2", b))
}

fn c(s: &mut sch_core::Schematic, value: &str, at: (i32, i32), a: &str, b: &str) -> usize {
    two(s, Kind::Capacitor, value, at, ("1", a), ("2", b))
}

fn v(s: &mut sch_core::Schematic, value: &str, at: (i32, i32), a: &str, b: &str) -> usize {
    two(s, Kind::VSource, value, at, ("+", a), ("-", b))
}

/// The same standing up (a resistor, a capacitor, a source).
fn upright(s: &mut sch_core::Schematic, kind: Kind, at: (i32, i32), value: &str, a: &str, b: &str) {
    let i = s.add(kind, at, 1);
    s.components[i].value = value.into();
    let (p1, p2) = if matches!(kind, Kind::VSource) { ("+", "-") } else { ("1", "2") };
    label(s, i, p1, a);
    label(s, i, p2, b);
}

/// The same for a pin of an IC taller than wide, whose corner pins `label` would lead up and down over the others: straight out of the side
/// the pin is on.
fn label_ic(s: &mut sch_core::Schematic, idx: usize, pin: &str, text: &str) {
    let (_, pt) = s.components[idx].pins().into_iter().find(|(n, _)| n == pin).unwrap_or_else(|| panic!("pin {pin}"));
    let c = s.components[idx].pos;
    let half = s.components[idx].pins().iter().map(|(_, p)| (p.0 - c.0).abs()).max().unwrap_or(0);
    if (pt.0 - c.0).abs() < half {
        return label(s, idx, pin, text);
    }
    let end = (pt.0 + 3 * (pt.0 - c.0).signum(), pt.1);
    s.wires.push(Wire { a: pt, b: end });
    s.labels.push(sch_core::Label { pos: end, text: text.into() });
}

/// `label`, but the stub leaves a pin on the left or right of a part sideways whatever the part's proportions (`label` goes by the
/// longer offset from the centre, and on a tall IC the stubs of its side pins ran up through the next pins).
fn side_label(s: &mut sch_core::Schematic, idx: usize, pin: &str, text: &str) {
    let (_, pt) = s.components[idx].pins().into_iter().find(|(n, _)| n == pin).unwrap_or_else(|| panic!("pin {pin}"));
    let c = s.components[idx].pos;
    let dx = pt.0 - c.0;
    let end = if dx.abs() >= 2 { (pt.0 + 3 * dx.signum(), pt.1) } else { (pt.0, pt.1 + 3 * (pt.1 - c.1).signum()) };
    s.wires.push(Wire { a: pt, b: end });
    s.labels.push(sch_core::Label { pos: end, text: text.into() });
}

/// The live logic samples (`schematic/live_logic.rs`): a 5 V supply V1 on VCC / GND, and a library part placed by name.
fn live_base() -> (sch_core::Schematic, impl Fn(&mut sch_core::Schematic, &str, (i32, i32)) -> usize) {
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    side_label(&mut s, v1, "+", "VCC");
    side_label(&mut s, v1, "-", "GND");
    let place = |s: &mut sch_core::Schematic, name: &str, at: (i32, i32)| {
        let d = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == name).unwrap();
        s.add_custom(one_block(d.symbol()), &d.default_value(), &d.footprint_name(), at, 0)
    };
    (s, place)
}
