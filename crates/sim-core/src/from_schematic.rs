//! Build a simulation circuit from a schematic.

use crate::circuit::{BjtModel, Circuit, DiodeModel, Element};
use crate::spice_in::{add_model_instance, add_subckt_instance};
use crate::value::parse_part_value;
use crate::waveform::parse_source_full;
use sch_core::{extract, Kind, Schematic, SimKind};
use std::collections::HashMap;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub struct ConvertError {
    pub refdes: String,
    pub message: String,
}

impl fmt::Display for ConvertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.refdes, self.message)
    }
}

fn err(r: &str, m: impl Into<String>) -> ConvertError {
    ConvertError { refdes: r.to_string(), message: m.into() }
}

/// Parts with an explicit failure are reported as errors; parts that simply have nothing to
/// simulate (headers, parts without a model) become warnings on the circuit.
pub fn from_schematic(s: &Schematic) -> Result<Circuit, Vec<ConvertError>> {
    build(s, None, &[], &[], None)
}

/// Resistance and inductance of the copper between a net's supply pad and one pin, measured on the board
/// (`pcb_core::irdrop::wiring_resistances`). The pin gets a node of its own behind this resistor and inductor.
#[derive(Clone, Debug, PartialEq)]
pub struct WiringR {
    pub refdes: String,
    pub pin: String,
    pub ohm: f64,
    /// Inductance of the same copper (H); 0 = none. Matters for AC and fast transients, not for DC.
    pub henry: f64,
    /// Capacitance (F) of the same copper to the ground plane under it; 0 = none. Joins the pin's wire node to ground,
    /// which with the inductor makes the ringing of a long trace.
    pub farad: f64,
}

/// Highest quality factor of a pad's wiring L-C resonance (see the `.RD` resistor in `build`).
const WIRING_Q_MAX: f64 = 8.0;

/// Magnetic coupling between the wiring inductors of two pins (`pcb_core::irdrop::wiring_couplings`): the coupling
/// factor of `REF.PIN.LW` and `REF.PIN.LW`. Positive when both pins are read from their supply pad outward and the
/// copper runs the same way, which makes a supply trace and its return trace lower the loop inductance.
#[derive(Clone, Debug, PartialEq)]
pub struct WiringK {
    pub a: (String, String),
    pub b: (String, String),
    pub k: f64,
}

/// The circuit of `s` with the board's wiring resistance added in series with the listed pins
/// ("post-layout" simulation). Pins that are not in the schematic are ignored.
pub fn from_schematic_with_wiring(s: &Schematic, wiring: &[WiringR]) -> Result<Circuit, Vec<ConvertError>> {
    build(s, None, wiring, &[], None)
}

/// Like `from_schematic_with_wiring`, and the wiring inductors that `couplings` name are coupled (`Mutual`).
/// A coupling whose inductors are not both in the circuit is ignored.
pub fn from_schematic_with_layout(s: &Schematic, wiring: &[WiringR], couplings: &[WiringK]) -> Result<Circuit, Vec<ConvertError>> {
    build(s, None, wiring, couplings, None)
}

/// What happens to one pin in a pin fault.
#[derive(Clone, Debug, PartialEq)]
pub enum PinHow {
    /// The pin is disconnected: it sits on a node of its own.
    Open,
    /// The pin is joined to ground.
    Ground,
    /// The pin is joined to the named net (a solder bridge to a neighbour).
    Join(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PinFaultSpec {
    pub refdes: String,
    /// Pin as the schematic names it (`Component::pins()`): "1", "A", "C", a library pin number, ...
    pub pin: String,
    pub how: PinHow,
}

/// The circuit of `s` with one pin of one part disconnected, grounded or bridged to another net.
/// The rest of the part keeps its connections, so the fault is faithful for library ICs as well.
pub fn from_schematic_with_pin_fault(s: &Schematic, f: &PinFaultSpec) -> Result<Circuit, Vec<ConvertError>> {
    build(s, Some(f), &[], &[], None)
}

/// The circuit of `s` with its parts joined as `nets` says ((part, pin) → net, the names of the flattened schematic) instead of by
/// its wires: a breadboard wired differently from the schematic (`sch_core::breadboard::board_nets`). A pin not in `nets` is on a
/// node of its own. `wiring` adds resistance in series with pins as in `from_schematic_with_wiring` (the supplies' leads).
pub fn from_schematic_with_nets(s: &Schematic, nets: &std::collections::BTreeMap<(String, String), String>, wiring: &[WiringR]) -> Result<Circuit, Vec<ConvertError>> {
    build(s, None, wiring, &[], Some(nets))
}

fn build(s: &Schematic, fault: Option<&PinFaultSpec>, wiring: &[WiringR], couplings: &[WiringK], nets: Option<&std::collections::BTreeMap<(String, String), String>>) -> Result<Circuit, Vec<ConvertError>> {
    let s = &*s.flat();
    let mut c = Circuit::new();
    let mut pin_node: HashMap<(String, String), usize> = HashMap::new();
    match nets {
        Some(given) => {
            for ((r, p), n) in given {
                let n = c.node(n);
                pin_node.insert((r.clone(), p.clone()), n);
            }
        }
        None => {
            for net in extract(s) {
                let n = c.node(&net.name);
                for p in net.pins {
                    pin_node.insert((p.refdes, p.pin), n);
                }
            }
        }
    }
    if let Some(f) = fault {
        let node = match &f.how {
            PinHow::Open => c.node(&format!("{}.{}.open", f.refdes, f.pin)),
            PinHow::Ground => 0,
            PinHow::Join(net) => c.node(net),
        };
        pin_node.insert((f.refdes.clone(), f.pin.clone()), node);
    }
    // A pin with several pads (a tact switch with two legs per side) has one wiring entry per pad: the legs are in parallel
    let merged: Vec<WiringR> = {
        let mut order: Vec<(String, String)> = vec![];
        let mut by_pin: HashMap<(String, String), Vec<&WiringR>> = HashMap::new();
        for w in wiring {
            let key = (w.refdes.clone(), w.pin.clone());
            if !by_pin.contains_key(&key) {
                order.push(key.clone());
            }
            by_pin.entry(key).or_default().push(w);
        }
        let parallel = |v: Vec<f64>| -> f64 {
            let g: f64 = v.iter().filter(|x| **x > 0.0).map(|x| 1.0 / x).sum();
            if g > 0.0 { 1.0 / g } else { 0.0 }
        };
        order
            .into_iter()
            .map(|key| {
                let legs = &by_pin[&key];
                WiringR {
                    refdes: key.0.clone(),
                    pin: key.1.clone(),
                    ohm: parallel(legs.iter().map(|w| w.ohm).collect()),
                    henry: parallel(legs.iter().map(|w| w.henry).collect()),
                    farad: legs.iter().map(|w| w.farad).sum(),
                }
            })
            .collect()
    };
    // net --R-- --L-- pin
    for w in merged.iter().filter(|w| w.ohm > 0.0 || w.henry > 0.0) {
        let key = (w.refdes.clone(), w.pin.clone());
        if let Some(&net_node) = pin_node.get(&key) {
            let m = c.node(&format!("{}.{}.wire", w.refdes, w.pin));
            let mut from = net_node;
            if w.ohm > 0.0 {
                let mid = if w.henry > 0.0 { c.node(&format!("{}.{}.wirel", w.refdes, w.pin)) } else { m };
                c.add(Element::Resistor { name: format!("{}.{}.RW", w.refdes, w.pin), a: from, b: mid, r: w.ohm });
                from = mid;
            }
            if w.henry > 0.0 {
                c.add(Element::Inductor { name: format!("{}.{}.LW", w.refdes, w.pin), a: from, b: m, l: w.henry });
                // The copper's own loss (skin effect, dielectric, radiation) keeps a real trace's resonance from ringing for ever,
                // but the lumped R is only milliohms: Q in the thousands, a GHz ring that no step size can settle and the
                // transient crawls at picosecond steps. A resistor across the inductor caps Q at `WIRING_Q_MAX`; DC is unchanged.
                if w.farad > 0.0 {
                    c.add(Element::Resistor { name: format!("{}.{}.RD", w.refdes, w.pin), a: from, b: m, r: WIRING_Q_MAX * (w.henry / w.farad).sqrt() });
                }
            }
            if w.farad > 0.0 {
                c.add(Element::Capacitor { name: format!("{}.{}.CW", w.refdes, w.pin), a: m, b: 0, c: w.farad });
            }
            pin_node.insert(key, m);
        }
    }
    for (n, w) in couplings.iter().enumerate() {
        let name = |p: &(String, String)| format!("{}.{}.LW", p.0, p.1);
        let have = |n: &str| c.elements.iter().any(|e| e.name() == n);
        let (l1, l2) = (name(&w.a), name(&w.b));
        if w.k != 0.0 && have(&l1) && have(&l2) {
            c.add(Element::Mutual { name: format!("K{}.{}.{}", n, w.a.0, w.b.0), l1, l2, k: w.k.clamp(-0.99, 0.99) });
        }
    }
    // pins on no net at all get a private node so elements can still be built
    let mut lone = 0;
    let mut node_of = |c: &mut Circuit, r: &str, p: &str| -> usize {
        match pin_node.get(&(r.to_string(), p.to_string())) {
            Some(&n) => n,
            None => {
                lone += 1;
                c.node(&format!("{r}.{p}.nc{lone}"))
            }
        }
    };

    let mut errors = vec![];
    for (ci, comp) in s.components.iter().enumerate() {
        let r = comp.refdes.as_str();
        // not fitted: the board is built without it (its nets stay, by the names they have on the schematic)
        if comp.dnp {
            continue;
        }
        match comp.kind {
            Kind::Resistor | Kind::Capacitor | Kind::Inductor => {
                let (x, extra) = match parse_part_value(&comp.value) {
                    Ok(v) => v,
                    Err(m) => {
                        errors.push(err(r, m));
                        continue;
                    }
                };
                let (a, b) = (node_of(&mut c, r, "1"), node_of(&mut c, r, "2"));
                if comp.kind == Kind::Resistor && x <= 0.0 {
                    errors.push(err(r, "抵抗値は正の値にしてください"));
                    continue;
                }
                let get = |k: &str| extra.iter().find(|(n, _)| n == k).map(|(_, v)| *v).filter(|v| *v > 0.0);
                let allowed: &[&str] = match comp.kind {
                    Kind::Capacitor => &["ESR", "ESL", "IC", "BIAS"],
                    Kind::Inductor => &["DCR"],
                    _ => &[],
                };
                if let Some((k, _)) = extra.iter().find(|(k, _)| !allowed.contains(&k.as_str())) {
                    errors.push(err(r, format!("{k} はこの部品では使えません (使えるもの: {})", if allowed.is_empty() { "なし".to_string() } else { allowed.join(", ") })));
                    continue;
                }
                // BIAS=61: a ceramic capacitor that loses 61 % of its capacitance at its working DC voltage (a constant, as in the library
                // parts' "DCバイアスで下がる量")
                if get("BIAS").is_some_and(|b| b > 95.0) {
                    errors.push(err(r, "BIAS (DCバイアスで下がる容量) は 0〜95 (%) で入れてください (例: BIAS=60)"));
                    continue;
                }
                match comp.kind {
                    Kind::Resistor => c.add(Element::Resistor { name: r.into(), a, b, r: x }),
                    Kind::Capacitor => {
                        // a --ESR-- --ESL-- C -- b
                        let mut from = a;
                        if let Some(esr) = get("ESR") {
                            let m = c.node(&format!("{r}.esr"));
                            c.add(Element::Resistor { name: format!("{r}.ESR"), a: from, b: m, r: esr });
                            from = m;
                        }
                        if let Some(esl) = get("ESL") {
                            let m = c.node(&format!("{r}.esl"));
                            c.add(Element::Inductor { name: format!("{r}.ESL"), a: from, b: m, l: esl });
                            from = m;
                        }
                        c.add(Element::Capacitor { name: r.into(), a: from, b, c: x * (1.0 - get("BIAS").unwrap_or(0.0) / 100.0) });
                        if let Some((_, ic)) = extra.iter().find(|(k, _)| k == "IC") {
                            c.set_initial_voltage(r, *ic);
                        }
                    }
                    _ => {
                        // a -- L -- DCR -- b
                        let mut to = b;
                        if let Some(dcr) = get("DCR") {
                            let m = c.node(&format!("{r}.dcr"));
                            c.add(Element::Resistor { name: format!("{r}.DCR"), a: m, b: to, r: dcr });
                            to = m;
                        }
                        c.add(Element::Inductor { name: r.into(), a, b: to, l: x });
                    }
                }
            }
            Kind::Pot => {
                // the track as two resistors meeting at the wiper: `VR1.A` (pin 1 to the wiper) and `VR1.B` (the wiper to pin 3)
                let total = match parse_part_value(&comp.value) {
                    Ok((x, _)) if x > 0.0 => x,
                    Ok(_) => {
                        errors.push(err(r, "ボリュームの抵抗値は正の値にしてください (例: 10k POS=50)"));
                        continue;
                    }
                    Err(m) => {
                        errors.push(err(r, m));
                        continue;
                    }
                };
                let (ra, rb) = sch_core::pot_split(total, sch_core::pot_position(&comp.value));
                let (a, w, b) = (node_of(&mut c, r, "1"), node_of(&mut c, r, "2"), node_of(&mut c, r, "3"));
                c.add(Element::Resistor { name: format!("{r}.A"), a, b: w, r: ra });
                c.add(Element::Resistor { name: format!("{r}.B"), a: w, b, r: rb });
            }
            Kind::VSource => {
                let src = match parse_source_full(&comp.value) {
                    Ok(w) => w,
                    Err(m) => {
                        errors.push(err(r, format!("電源の値「{}」: {m}", comp.value)));
                        continue;
                    }
                };
                let (p, n) = (node_of(&mut c, r, "+"), node_of(&mut c, r, "-"));
                c.add(Element::VSource { name: r.into(), p, n, wave: src.wave, ac: src.ac });
            }
            Kind::ISource => {
                let src = match parse_source_full(&comp.value) {
                    Ok(w) => w,
                    Err(m) => {
                        errors.push(err(r, format!("電流源の値「{}」: {m}", comp.value)));
                        continue;
                    }
                };
                // a positive value pushes current out of + into the circuit: it runs through the source from - to +
                let (from, to) = (node_of(&mut c, r, "-"), node_of(&mut c, r, "+"));
                c.add(Element::ISource { name: r.into(), from, to, wave: src.wave, ac: src.ac });
            }
            Kind::Diode | Kind::Led => {
                let (a, k) = (node_of(&mut c, r, "A"), node_of(&mut c, r, "K"));
                // same parameters as the generic models written by the SPICE export
                let model = if comp.kind == Kind::Led { DiodeModel { is: 1e-18, n: 2.0, rs: 5.0, ..DiodeModel::default() } } else { DiodeModel::default() };
                c.add(Element::Diode { name: r.into(), a, k, model });
            }
            Kind::Npn => {
                let (cc, b, e) = (node_of(&mut c, r, "C"), node_of(&mut c, r, "B"), node_of(&mut c, r, "E"));
                c.add(Element::Bjt { name: r.into(), c: cc, b, e, model: BjtModel { bf: 200.0, ..BjtModel::default() } });
            }
            Kind::Header(_) | Kind::Ground | Kind::Power => {}
            Kind::Custom => {
                // a model of one unit (a dual op amp's channel): every placed unit is an instance of it, named after the unit
                // from B on (U1, U1B); a model of the whole part: once, by the part's first placement (Q6)
                let per_unit = comp.custom.as_ref().and_then(|x| x.sim.as_ref()).is_some_and(|m| !m.units.is_empty());
                if !per_unit && s.repeat_unit(ci) {
                    continue;
                }
                let Some((sym, sim)) = comp.custom.as_ref().and_then(|x| Some((x, x.sim.as_ref()?))) else {
                    c.warnings.push(format!("{r} ({}): シミュレーションモデルがないため無視します", comp.value));
                    continue;
                };
                let pins = sym.sim_pins().unwrap_or(&sim.pins);
                let nodes: Vec<usize> = pins.iter().map(|p| node_of(&mut c, r, p)).collect();
                let inst = if per_unit && sym.unit > 0 { comp.shown_refdes() } else { r.to_string() };
                let res = match sim.kind {
                    SimKind::Model => add_model_instance(&mut c, &inst, &sim.element, &sim.name, &sim.text, &nodes),
                    SimKind::Subckt => add_subckt_instance(&mut c, &inst, &sim.name, &sim.text, &nodes),
                };
                if let Err(m) = res {
                    errors.push(err(r, m));
                }
            }
        }
    }
    move_contacts(s, &mut c);
    if errors.is_empty() { Ok(c) } else { Err(errors) }
}

/// The switches whose contact moves in a transient run (`Component::contact`): the source inside the model that holds the position
/// follows the motion (0 V at rest at the start, so the DC point and the other analyses see the switch as it rests).
fn move_contacts(s: &Schematic, c: &mut Circuit) {
    for comp in s.components.iter() {
        let Some(m) = &comp.contact else { continue };
        let Some((_, source)) = crate::live_logic::switch_of(comp) else { continue };
        for e in &mut c.elements {
            if let crate::Element::VSource { name, wave, .. } = e
                && *name == source
            {
                *wave = crate::waveform::Waveform::Pwl(m.steps());
            }
        }
    }
}
