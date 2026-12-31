//! What the tests of the bundled parts share: a part by its name or its file, placed in a circuit by its pins' numbers, a source, and a
//! signal's value at a time. (A test file with another way of wiring, by the pins' names say, has a `place` of its own.)

use crate::*;
use part_lib::{EXAMPLES, PartDef};
use sch_core::SimKind;

/// The bundled part of this name.
pub(crate) fn part(name: &str) -> PartDef {
    EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<PartDef>(t).unwrap()).find(|p| p.name == name).unwrap_or_else(|| panic!("no bundled part {name}"))
}

/// The bundled part of the file `examples/FILE.part.json`.
pub(crate) fn part_file(file: &str) -> PartDef {
    serde_json::from_str(EXAMPLES.iter().find(|(n, _)| *n == file).unwrap_or_else(|| panic!("no {file}")).1).unwrap()
}

/// The part with its simulation pins (by number) wired to the given nets.
pub(crate) fn place(c: &mut Circuit, def: &PartDef, inst: &str, nets: &[(&str, &str)]) {
    let sim = def.sim.as_ref().unwrap_or_else(|| panic!("{} has no model", def.name));
    let nodes: Vec<usize> = sim
        .pins
        .iter()
        .map(|p| {
            let net = nets.iter().find(|(n, _)| n == p).unwrap_or_else(|| panic!("pin {p} of {} is not wired", def.name)).1;
            c.node(net)
        })
        .collect();
    match sim.kind {
        SimKind::Model => add_model_instance(c, inst, &sim.element, &sim.name, &sim.text, &nodes).unwrap(),
        SimKind::Subckt => add_subckt_instance(c, inst, &sim.name, &sim.text, &nodes).unwrap(),
    }
}

pub(crate) fn vs(c: &mut Circuit, name: &str, p: &str, n: &str, dc: f64) {
    let (p, n) = (c.node(p), c.node(n));
    c.add(Element::vdc(name, p, n, dc));
}

/// The value of the signal `name` at the first point at or after `t`.
pub(crate) fn at(r: &TranResult, name: &str, t: f64) -> f64 {
    let k = r.time.iter().position(|x| *x >= t).unwrap();
    r.signal(name).unwrap().values[k]
}
