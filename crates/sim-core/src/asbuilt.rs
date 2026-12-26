//! The circuit as it stood on the bench (L16), for comparing a measurement with the simulation: the values read off the actual
//! parts, the output resistance of the generators (50 Ω on most), and the room's temperature. On the evaluation board these
//! explained more than half of the diodes' miss (18 °C instead of 27 °C) and all of the filter's (the generator's 50 Ω).
//!
//! The drawing keeps its nominal values: the conditions are applied to the circuit made from it.

use crate::circuit::{Circuit, Element};
use crate::parse_part_value;
use sch_core::{Component, Kind, Schematic};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AsBuilt {
    /// The room's temperature (°C); None: the analysis' own.
    pub room_c: Option<f64>,
    /// Output resistance of voltage sources: part number, Ω.
    pub source_ohm: Vec<(String, f64)>,
    /// Measured values of resistors, capacitors and inductors: part number, value.
    pub actual: Vec<(String, f64)>,
}

impl AsBuilt {
    pub fn is_empty(&self) -> bool {
        self.room_c.is_none() && self.source_ohm.is_empty() && self.actual.is_empty()
    }

    /// `c` (made from `s`) with the measured values and the sources' resistance in it, and what could not be applied. The room's
    /// temperature is left to the caller: it is one of the analysis' settings.
    pub fn apply(&self, mut c: Circuit, s: &Schematic) -> (Circuit, Vec<String>) {
        let mut notes = vec![];
        for (r, v) in &self.actual {
            if let Err(e) = scale_part(&mut c, s, r, *v) {
                notes.push(e);
            }
        }
        for (r, ohm) in self.source_ohm.iter().filter(|x| x.1 > 0.0) {
            let Some(i) = c.elements.iter().position(|e| matches!(e, Element::VSource { name, .. } if name.eq_ignore_ascii_case(r))) else {
                notes.push(format!("{r}: 電圧源がないので、出力抵抗を入れられません"));
                continue;
            };
            let name = c.elements[i].name().to_string();
            let inside = c.node(&format!("{name}.rs"));
            let Element::VSource { p, .. } = &mut c.elements[i] else { continue };
            let outside = std::mem::replace(p, inside);
            c.add(Element::Resistor { name: format!("{name}.RS"), a: inside, b: outside, r: *ohm });
        }
        (c, notes)
    }
}

/// What a part's value is: 'R', 'C' or 'L', for a basic part or a library part drawn as one.
pub fn value_kind(c: &Component) -> Option<char> {
    match c.kind {
        Kind::Resistor => Some('R'),
        Kind::Capacitor => Some('C'),
        Kind::Inductor => Some('L'),
        Kind::Custom => match c.custom.as_ref()?.glyph.as_str() {
            "resistor" => Some('R'),
            "capacitor" | "electrolytic" => Some('C'),
            "inductor" => Some('L'),
            _ => None,
        },
        _ => None,
    }
}

/// Scales the elements of part `r` that carry its value by measured / nominal (a library part's model has several in one part; what
/// a DC bias takes off a ceramic stays in proportion).
fn scale_part(c: &mut Circuit, s: &Schematic, r: &str, measured: f64) -> Result<(), String> {
    let flat = s.flat();
    let part = flat.components.iter().find(|x| x.refdes.eq_ignore_ascii_case(r)).ok_or_else(|| format!("{r}: 回路図にない部品です"))?;
    let kind = value_kind(part).ok_or_else(|| format!("{r}: 実測の値を入れられるのは、抵抗・コンデンサ・コイルです"))?;
    let nominal = parse_part_value(&part.value).map(|(v, _)| v).ok().filter(|v| *v > 0.0).ok_or_else(|| format!("{r}: 回路図の値「{}」が数字ではないので、実測の値と比べられません", part.value))?;
    if !(measured > 0.0) {
        return Err(format!("{r}: 実測の値は 0 より大きい数にしてください"));
    }
    let k = measured / nominal;
    let name = part.refdes.as_str();
    let inside = format!("{name}.");
    let plain = part.kind != Kind::Custom;
    let mut done = false;
    for e in &mut c.elements {
        // a basic part's own element (not its ESR), or any element of a library part's model
        let mine = if plain { e.name() == name } else { e.name() == name || e.name().starts_with(&inside) };
        if !mine {
            continue;
        }
        match (kind, e) {
            ('R', Element::Resistor { r, .. }) => *r *= k,
            ('C', Element::Capacitor { c, .. }) => *c *= k,
            ('L', Element::Inductor { l, .. }) => *l *= k,
            _ => continue,
        }
        done = true;
    }
    if done { Ok(()) } else { Err(format!("{r}: このモデルの値は変えられません (電圧で変わる式のモデルなど)")) }
}

/// Reads "R1=9.97k, C1 101n" (commas, semicolons, spaces or lines between; `=` or a space after the part number).
pub fn read_pairs(text: &str) -> Result<Vec<(String, f64)>, String> {
    let t = text.replace(['=', ',', ';', '、', '\t', '\n', '\r', ':'], " ");
    let words: Vec<&str> = t.split_whitespace().collect();
    if !words.len().is_multiple_of(2) {
        return Err("「R1=9.97k, C1=101n」のように、部品番号と値を組で並べてください".into());
    }
    words.chunks(2).map(|w| crate::parse_value(w[1]).map(|v| (w[0].to_string(), v)).ok_or_else(|| format!("{} の値「{}」を数字で入れてください (例: 9.97k)", w[0], w[1]))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{dc_op, from_schematic, transient, TranSettings};
    use sch_core::{Label, Schematic};

    fn put(s: &mut Schematic, kind: Kind, value: &str, x: i32, nets: &[&str]) {
        let i = s.add(kind, (x, 20), 0);
        s.components[i].value = value.into();
        for ((_, pos), n) in s.components[i].pins().into_iter().zip(nets) {
            s.labels.push(Label { pos, text: (*n).into() });
        }
    }

    /// The evaluation board's RC filter: a generator, then 1 kΩ and 100 nF twice; and a diode behind 10 kΩ on 3.319 V.
    fn board() -> Schematic {
        let mut s = Schematic::default();
        put(&mut s, Kind::VSource, "PULSE(0 1 0 1u 1u 5m 10m)", 20, &["SIG", "GND"]);
        put(&mut s, Kind::Resistor, "1k", 40, &["SIG", "F1"]);
        put(&mut s, Kind::Capacitor, "100n ESR=10m", 60, &["F1", "GND"]);
        put(&mut s, Kind::Resistor, "1k", 80, &["F1", "F2"]);
        put(&mut s, Kind::Capacitor, "100n", 100, &["F2", "GND"]);
        put(&mut s, Kind::VSource, "3.319", 120, &["V33", "GND"]);
        put(&mut s, Kind::Resistor, "10k", 140, &["V33", "A3"]);
        put(&mut s, Kind::Diode, "", 160, &["A3", "GND"]);
        s
    }

    fn rise(c: &Circuit) -> f64 {
        let r = transient(c, &TranSettings { tstop: 5e-3, tstep: 2e-6, uic: true }).unwrap();
        let v = &r.signal("V(F2)").unwrap().values;
        let at = |x: f64| r.time[v.iter().position(|y| *y >= x).unwrap()];
        at(0.9) - at(0.1)
    }

    #[test]
    fn the_generators_resistance_slows_the_filter_as_measured() {
        let s = board();
        let c = from_schematic(&s).unwrap();
        // the board read 0.61 ms; with an ideal generator and the nominal values the prediction was 0.586 ms
        assert!((rise(&c) - 0.586e-3).abs() < 3e-6, "{}", rise(&c));
        let (d, notes) = AsBuilt { source_ohm: vec![("v1".into(), 50.0)], actual: vec![("C1".into(), 101e-9), ("C2".into(), 101e-9)], ..Default::default() }.apply(c, &s);
        assert!(notes.is_empty());
        assert!((rise(&d) - 0.612e-3).abs() < 3e-6, "{}", rise(&d));
    }

    #[test]
    fn a_measured_value_replaces_the_nominal_one_and_what_cannot_is_told() {
        let s = board();
        let c = from_schematic(&s).unwrap();
        let cond = AsBuilt { actual: vec![("R3".into(), 9981.0), ("C1".into(), 101e-9), ("D1".into(), 1.0), ("R9".into(), 1.0)], ..Default::default() };
        let (d, notes) = cond.apply(c.clone(), &s);
        assert_eq!(notes.len(), 2, "{notes:?}");
        let value = |c: &Circuit, n: &str| c.elements.iter().find(|e| e.name() == n).cloned().unwrap();
        assert!(matches!(value(&d, "R3"), Element::Resistor { r, .. } if (r - 9981.0).abs() < 1e-6));
        assert!(matches!(value(&d, "C1"), Element::Capacitor { c, .. } if (c - 101e-9).abs() < 1e-15));
        assert_eq!(value(&d, "C1.ESR"), value(&c, "C1.ESR"), "the ESR is not the value");
        // a colder room: the diode's forward voltage rises by about 2 mV/K
        let vf = |c: &Circuit| dc_op(c).unwrap().voltage("A3").unwrap();
        let up = vf(&d.at_temperature(18.0)) - vf(&d);
        assert!(up > 0.014 && up < 0.024, "{up}");
    }

    #[test]
    fn pairs_are_read_however_they_are_separated() {
        assert_eq!(read_pairs("R1=9.97k, C1 101n\nL2:2").unwrap(), vec![("R1".to_string(), 9970.0), ("C1".to_string(), 1.01e-7), ("L2".to_string(), 2.0)]);
        assert_eq!(read_pairs("  ").unwrap(), vec![]);
        assert!(read_pairs("R1 9.97k C1").is_err() && read_pairs("R1=x").is_err());
    }
}
