//! The data sheets' tables of the bundled parts: the limits (minimum and maximum) every part's model is measured against in the
//! simulator (`sim-core/tests_tables.rs`), kept apart from the typical curves the models were fitted to. They come from the
//! readings files (`fitfam::tables`), the makers' tables (`tvs`, `schottky`, `mosfet`) and, for the parts with a file of their own in
//! `examples/`, `part_tables.json` (part name → `table`).

use serde::Deserialize;

/// A limit of the data sheet's table (its minimum or maximum, not the typical curves the model was fitted to). Every variant has
/// some, and `sim-core/tests_fitfam.rs` measures every part against its own: a slip in a graph's axis, a swapped pin or a model that
/// does not solve shows there. Amps, volts, ohms and farads, as magnitudes for a PNP or a P channel too.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Limit {
    /// hFE at a collector current and a collector-emitter voltage.
    Hfe { min: f64, #[serde(default)] max: Option<f64>, ic: f64, vce: f64 },
    /// VCE(sat), and VBE(sat) when the table has it.
    Sat { vce: f64, #[serde(default)] vbe: Option<f64>, ic: f64, ib: f64 },
    /// A forward voltage (every diode of the part).
    Vf { max: f64, at: f64 },
    /// A leakage at a reverse voltage.
    Ir { max: f64, vr: f64 },
    /// A capacitance at a reverse voltage.
    Cap { max: f64, vr: f64 },
    /// A zener or breakdown voltage at a reverse current.
    Vz { min: f64, #[serde(default)] max: Option<f64>, at: f64 },
    /// A clamping voltage at a pulse current.
    Clamp { max: f64, at: f64 },
    /// VGS(th), the gate on the drain.
    Vth { min: f64, #[serde(default)] max: Option<f64>, id: f64 },
    Rds { max: f64, vgs: f64, id: f64 },
    /// The body diode's forward voltage.
    Vsd { max: f64, at: f64 },
    /// A regulator's output at an input voltage and a load.
    Vout { min: f64, max: f64, vin: f64, io: f64 },
    Dropout { max: f64, io: f64 },
    /// A regulator's own current without a load.
    Iq { max: f64 },
}

/// A limit as a readings file has it (`table`).
#[derive(Clone, Debug, Deserialize)]
pub struct Check {
    #[serde(flatten)]
    pub limit: Limit,
    /// The other direction of a bidirectional part (a line below the ground).
    #[serde(default)]
    pub below: bool,
    /// The model is let past the limit up to here, for the reason `because` gives (the data sheet's own typical curve is past its table).
    #[serde(default)]
    pub allow: Option<f64>,
    #[serde(default)]
    pub because: String,
}

impl Check {
    fn of(limit: Limit) -> Check {
        Check { limit, below: false, allow: None, because: String::new() }
    }
}

/// (part name, its limits) of every bundled part that has some.
pub fn all() -> Vec<(String, Vec<Check>)> {
    #[derive(Deserialize)]
    struct Entry {
        table: Vec<Check>,
    }
    let own: std::collections::BTreeMap<String, Entry> = serde_json::from_str(include_str!("../part_tables.json")).unwrap_or_default();
    let mut out: Vec<(String, Vec<Check>)> = own.into_iter().map(|(n, e)| (n, e.table)).collect();
    out.extend(crate::fitfam::tables());
    for s in crate::tvs::Series::bundled() {
        for r in &s.rows {
            for bi in [false, true] {
                let (vbr, it, vrwm, ir, vc, ipp) = (r.3, r.5 * 1e-3, r.6, r.ir(bi), r.8, r.9);
                let one = [Limit::Vz { min: vbr, max: Some(r.4), at: it }, Limit::Clamp { max: vc, at: ipp }, Limit::Ir { max: ir, vr: vrwm }];
                let mut t: Vec<Check> = one.iter().cloned().map(Check::of).collect();
                if bi {
                    t.extend(one.into_iter().map(|l| Check { below: true, ..Check::of(l) }));
                }
                out.push((r.part(bi), t));
            }
        }
    }
    for s in crate::schottky::Series::bundled() {
        for r in &s.rows {
            // the parts with a file of their own have their limits above
            if !out.iter().any(|(n, _)| *n == r.0) {
                out.push((r.0.clone(), vec![Check::of(Limit::Vf { max: s.groups[r.3].vf_max, at: s.if_av }), Check::of(Limit::Ir { max: s.ir_max_ma * 1e-3, vr: r.2 })]));
            }
        }
    }
    for s in crate::mosfet::Series::bundled() {
        for p in &s.packages {
            let [vgs, id, _, max] = s.rds_on;
            out.push((p.part.clone(), vec![Check { allow: Some(s.vth[2] * 1.05), because: "しきい値は伝達特性の図 (大きい電流) から決めた。2 乗則なので、250 µA では少し高く出る".into(), ..Check::of(Limit::Vth { min: s.vth[0], max: Some(s.vth[2]), id: 250e-6 }) }, Check::of(Limit::Rds { max, vgs, id }), Check::of(Limit::Vsd { max: s.vsd[2], at: s.vsd[0] })]));
        }
    }
    out
}

/// Every bundled part with a model, whichever table or file it comes from (the first of a name, as the library has it).
pub fn modelled_parts() -> Vec<crate::PartDef> {
    let mut seen = std::collections::HashSet::new();
    let files = crate::EXAMPLES.iter().filter_map(|(_, t)| serde_json::from_str::<crate::PartDef>(t).ok());
    let made = [crate::fitfam::bundled_parts(), crate::tvs::bundled_parts(), crate::schottky::bundled_parts(), crate::mosfet::bundled_parts(), crate::digitr::bundled_parts(), crate::ptc::bundled_parts(), crate::esdarray::bundled_parts()];
    files.chain(made.into_iter().flatten().cloned()).filter(|p| p.sim.is_some() && seen.insert(p.name.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tables' names are bundled parts with a model, once each, and every exception gives its reason.
    #[test]
    fn every_table_is_a_bundled_parts() {
        let parts: std::collections::HashSet<String> = modelled_parts().into_iter().map(|p| p.name).collect();
        let mut seen = std::collections::HashSet::new();
        for (name, t) in all() {
            assert!(parts.contains(&name), "{name}: no such part");
            assert!(seen.insert(name.clone()), "{name}: two tables");
            assert!(!t.is_empty(), "{name}: an empty table");
            assert!(t.iter().all(|c| c.allow.is_some() != c.because.is_empty()), "{name}: `allow` and `because` go together");
        }
        assert!(seen.len() > 700, "{}", seen.len());
    }
}
