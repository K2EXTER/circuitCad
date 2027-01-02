use crate::{extract, Kind, Schematic, SimKind};
use std::collections::HashMap;
use std::collections::BTreeSet;
use std::fmt::Write;

/// The node name `to_spice` writes for a net (ground is `0`, other characters become `_`).
pub fn node(name: &str) -> String {
    if name == "GND" {
        return "0".into();
    }
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect()
}

/// Which simulator the deck is for. Behavioural-source expressions differ between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    /// Our own expression syntax, as the part files write it.
    Generic,
    /// `if`/`step`/`limit`/`temp` rewritten for ngspice (see `ngspice.rs`).
    Ngspice,
}

/// SPICE deck for the schematic (components only; analysis cards are left to the user).
pub fn to_spice(s: &Schematic, title: &str) -> String {
    to_spice_for(s, title, Dialect::Generic)
}

/// `to_spice` for a given simulator.
pub fn to_spice_for(s: &Schematic, title: &str, dialect: Dialect) -> String {
    let s = &*s.flat();
    let mut pin_node: HashMap<(String, String), String> = HashMap::new();
    // two nets the characters turn into one name (CAP+ and CAP- both CAP_) get a number each after the first
    let mut used: BTreeSet<String> = BTreeSet::new();
    for n in extract(s) {
        let base = node(&n.name);
        let mut name = base.clone();
        let mut k = 2;
        while base != "0" && !used.insert(name.to_ascii_lowercase()) {
            name = format!("{base}_{k}");
            k += 1;
        }
        for p in &n.pins {
            pin_node.insert((p.refdes.clone(), p.pin.clone()), name.clone());
        }
    }
    let nd = |r: &str, p: &str| pin_node.get(&(r.to_string(), p.to_string())).cloned().unwrap_or_else(|| format!("NC_{r}_{p}"));

    let mut out = String::new();
    let _ = writeln!(out, "* {title}");
    let b = body(s, &nd);
    out.push_str(&b.cards);
    out.push_str(&b.models);
    out.push_str(&b.subckts);
    out.push_str(".end\n");
    match dialect {
        Dialect::Generic => out,
        // the whole deck: a switch part's card sits at the top level and its model in the model text
        Dialect::Ngspice => crate::ngspice::convert_text(&out),
    }
}

/// The parts of a sheet as cards: the elements, the `.model` lines they use, and the subcircuits of the library parts.
pub(crate) struct Body {
    pub cards: String,
    pub models: String,
    pub subckts: String,
}

/// The cards of a flat sheet; `nd` gives the node a part's pin is on.
pub(crate) fn body(s: &Schematic, nd: &dyn Fn(&str, &str) -> String) -> Body {
    cards(s, nd, false)
}

/// The cards of a part's model, which only our simulator reads: what the value of an R, L or C says besides its figure (TC1, ISAT,
/// LCURVE, a charge) stays, as it is.
pub(crate) fn model_body(s: &Schematic, nd: &dyn Fn(&str, &str) -> String) -> Body {
    cards(s, nd, true)
}

fn cards(s: &Schematic, nd: &dyn Fn(&str, &str) -> String, model: bool) -> Body {
    let mut out = String::new();
    let mut element_models = String::new();
    let mut diode_models = false;
    let mut npn_models = false;
    let mut included: BTreeSet<String> = BTreeSet::new();
    let (mut model_text, mut subckts) = (String::new(), String::new());
    for (ci, c) in s.components.iter().enumerate() {
        let r = &c.refdes;
        if c.dnp {
            let _ = writeln!(out, "* {r}: not fitted");
            continue;
        }
        let ours = |v: &str| ["ESR", "ESL", "BIAS", "DCR"].iter().any(|k| v.split_whitespace().any(|t| t.to_ascii_uppercase().starts_with(&format!("{k}="))));
        match c.kind {
            Kind::Resistor | Kind::Capacitor | Kind::Inductor if model && c.value.contains('=') && !ours(&c.value) => {
                let _ = writeln!(out, "{r} {} {} {}", nd(r, "1"), nd(r, "2"), c.value.trim());
            }
            Kind::Resistor | Kind::Capacitor | Kind::Inductor => {
                // "100n ESR=20m ESL=5n" / "10u DCR=0.1": expand the parasitics into series elements
                let mut tok = c.value.split_whitespace();
                let main = tok.next().unwrap_or("0");
                let get = |key: &str| c.value.split_whitespace().find_map(|t| t.to_ascii_uppercase().strip_prefix(&format!("{key}=")).map(|v| v.to_string()));
                let (n1, n2) = (nd(r, "1"), nd(r, "2"));
                match c.kind {
                    Kind::Capacitor if get("ESR").is_some() || get("ESL").is_some() || get("BIAS").is_some() => {
                        // BIAS=61: the capacitance left at the working DC voltage (the simulator does the same)
                        let main = match (get("BIAS").and_then(|b| b.parse::<f64>().ok()), crate::ngspice::spice_number(main)) {
                            (Some(b), Some(v)) if b > 0.0 => {
                                let _ = writeln!(out, "* {r}: {main} with {b}% lost to the DC bias");
                                format!("{:e}", v * (1.0 - b / 100.0))
                            }
                            _ => main.to_string(),
                        };
                        let mut from = n1;
                        if let Some(esr) = get("ESR") {
                            let _ = writeln!(out, "R{r}_ESR {from} {r}_esr {esr}");
                            from = format!("{r}_esr");
                        }
                        if let Some(esl) = get("ESL") {
                            let _ = writeln!(out, "L{r}_ESL {from} {r}_esl {esl}");
                            from = format!("{r}_esl");
                        }
                        let _ = writeln!(out, "{r} {from} {n2} {main}");
                    }
                    Kind::Inductor if get("DCR").is_some() => {
                        let _ = writeln!(out, "{r} {n1} {r}_dcr {main}");
                        let _ = writeln!(out, "R{r}_DCR {r}_dcr {n2} {}", get("DCR").unwrap());
                    }
                    _ => {
                        let _ = writeln!(out, "{r} {n1} {n2} {main}");
                    }
                }
            }
            Kind::Pot => {
                // the track as two resistors meeting at the wiper ("RVR1_A": a name starting with V would be a voltage source)
                let main = c.value.split_whitespace().next().unwrap_or("10k");
                let total = crate::ngspice::spice_number(main).unwrap_or(10e3);
                let (ra, rb) = crate::pot_split(total, crate::pot_position(&c.value));
                let _ = writeln!(out, "* {r}: potentiometer {main}, knob at {:.0}%", crate::pot_position(&c.value) * 100.0);
                let _ = writeln!(out, "R{r}_A {} {} {ra:e}", nd(r, "1"), nd(r, "2"));
                let _ = writeln!(out, "R{r}_B {} {} {rb:e}", nd(r, "2"), nd(r, "3"));
            }
            Kind::Diode | Kind::Led => {
                diode_models = true;
                let m = if c.kind == Kind::Led { "DLED" } else { "DDEF" };
                let _ = writeln!(out, "{r} {} {} {m}", nd(r, "A"), nd(r, "K"));
            }
            Kind::VSource => {
                // "5" -> "DC 5"; "SIN(0 1 1k) AC 1", "PULSE(...)", "DC 1.7 AC 1" are already source specs
                let (v, dip) = split_dip(c.value.trim());
                if let Some(dip) = dip {
                    let _ = writeln!(out, "* {r}: {dip} (an outage or a dip of the supply) is circuitCad's own; SPICE gets the wave without it");
                }
                let word = v.split(|ch: char| !ch.is_ascii_alphabetic()).next().unwrap_or("").to_ascii_uppercase();
                let spec = matches!(word.as_str(), "SIN" | "PULSE" | "PWL" | "EXP" | "SFFM" | "DC" | "AC");
                if spec {
                    let _ = writeln!(out, "{r} {} {} {v}", nd(r, "+"), nd(r, "-"));
                } else {
                    let _ = writeln!(out, "{r} {} {} DC {v}", nd(r, "+"), nd(r, "-"));
                }
            }
            Kind::ISource => {
                // ours pushes current out of +; SPICE's `I n1 n2` pushes it out of n2: the nodes go the other way round
                let v = c.value.trim();
                let word = v.split(|ch: char| !ch.is_ascii_alphabetic()).next().unwrap_or("").to_ascii_uppercase();
                let spec = matches!(word.as_str(), "SIN" | "PULSE" | "PWL" | "EXP" | "SFFM" | "DC" | "AC");
                let v = if spec { v.to_string() } else { format!("DC {v}") };
                let name = if r.to_ascii_uppercase().starts_with('I') { r.clone() } else { format!("I{r}") };
                let _ = writeln!(out, "{name} {} {} {v}", nd(r, "-"), nd(r, "+"));
            }
            Kind::Npn => {
                npn_models = true;
                let _ = writeln!(out, "{r} {} {} {} QNPN", nd(r, "C"), nd(r, "B"), nd(r, "E"));
            }
            Kind::Custom => {
                // a model of one unit: an instance per placed unit (XU1, XU1B); a model of the whole part: once (Q6)
                let per_unit = c.custom.as_ref().and_then(|x| x.sim.as_ref()).is_some_and(|m| !m.units.is_empty());
                if !per_unit && s.repeat_unit(ci) {
                    continue;
                }
                if let Some((card, model)) = c.custom.as_ref().and_then(|x| {
                    let nodes: Vec<String> = x.pins.iter().map(|p| nd(r, &p.number)).collect();
                    crate::model_sheet::cards(x, r, c.value.trim(), &nodes)
                }) {
                    let _ = writeln!(out, "{card}");
                    if !model.is_empty() {
                        let _ = writeln!(element_models, "{model}");
                    }
                    continue;
                }
                let Some((sym, sim)) = c.custom.as_ref().and_then(|x| Some((x, x.sim.as_ref()?))) else {
                    let _ = writeln!(out, "* {r} ({}): シミュレーションモデルなし", c.value);
                    continue;
                };
                let shown = c.shown_refdes();
                let r = if per_unit && sym.unit > 0 { &shown } else { r };
                let pins = sym.sim_pins().unwrap_or(&sim.pins);
                let mut nodes: Vec<String> = pins.iter().map(|p| nd(&c.refdes, p)).collect();
                // a MOSFET card has four nodes (D G S B); the part has three, so the body goes to the source
                if sim.kind == SimKind::Model && sim.element.eq_ignore_ascii_case("M") && nodes.len() == 3 {
                    nodes.push(nodes[2].clone());
                }
                let inst = match sim.kind {
                    SimKind::Subckt => format!("X{r}"),
                    SimKind::Model if r.starts_with(sim.element.as_str()) => r.clone(),
                    SimKind::Model => format!("{}{r}", sim.element),
                };
                let _ = writeln!(out, "{inst} {} {}", nodes.join(" "), sim.name);
                if included.insert(sim.name.to_ascii_lowercase()) {
                    let to = if sim.kind == SimKind::Model { &mut model_text } else { &mut subckts };
                    to.push_str(sim.text.trim_end());
                    to.push('\n');
                }
            }
            Kind::Header(_) | Kind::Ground | Kind::Power => {}
        }
    }
    let mut models = element_models;
    if diode_models {
        models.push_str(".model DDEF D\n.model DLED D(IS=1e-18 N=2 RS=5)\n");
    }
    if npn_models {
        models.push_str(".model QNPN NPN(BF=200)\n");
    }
    models.push_str(&model_text);
    Body { cards: out, models, subckts }
}

/// A source value split at its outage `DIP(start length [level])` (circuitCad's own: the wave before it is scaled to `level`, 0 by
/// default, from `start` for `length`): the wave without it, and the `DIP(...)` when there is one. Case is ignored; only a `DIP(`
/// outside parentheses counts.
pub fn split_dip(value: &str) -> (&str, Option<&str>) {
    let b = value.as_bytes();
    let mut depth = 0i32;
    for i in 0..b.len() {
        match b[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b'd' | b'D' if depth == 0 && value[i..].len() >= 4 && value[i..i + 4].eq_ignore_ascii_case("dip(") && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) => {
                return (value[..i].trim(), Some(value[i..].trim()));
            }
            _ => {}
        }
    }
    (value.trim(), None)
}
