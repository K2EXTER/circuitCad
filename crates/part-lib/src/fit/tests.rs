use super::*;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every `fits/*.fit.json` with its fit and the bundled part file's text, in the files' order. The fits are worked out once for all
/// the tests below and on all the cores (one after another they take 17 s, and each of four tests did them all again), the slow
/// kinds first (a Darlington's or a transistor's fit is a search in nine dimensions: TIP120's takes 3.6 s; started last, as the
/// files' order has them, they left the other cores idle and the fits took 6.3 s).
fn bundled() -> &'static [(Spec, Fitted, String)] {
    static FITS: std::sync::OnceLock<Vec<(Spec, Fitted, String)>> = std::sync::OnceLock::new();
    FITS.get_or_init(|| {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(root().join("fits"))
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.to_string_lossy().ends_with(".fit.json"))
            .collect();
        paths.sort();
        assert!(paths.len() >= 11, "{paths:?}");
        // a family file holds several parts (`variants`): each its own spec, named by its file in the messages
        let (paths, specs): (Vec<PathBuf>, Vec<Spec>) = paths.iter().flat_map(|p| Spec::load_all(p).unwrap().into_iter().map(move |s| (p.clone(), s))).unzip();
        let specs: Vec<(usize, Spec)> = specs.into_iter().enumerate().collect();
        let slow = |s: &Spec| match s {
            Spec::Darlington(_) => 0,
            Spec::Bjt(_) => 1,
            Spec::Mos(_) => 2,
            _ => 3,
        };
        let mut order: Vec<&(usize, Spec)> = specs.iter().collect();
        order.sort_by_key(|(k, s)| (slow(s), *k));
        let mut done = pcb_core::par::par_map(&order, |(k, s)| {
            let f = fit(s).unwrap_or_else(|e| panic!("{}: {e}", paths[*k].display()));
            let part = std::fs::read_to_string(root().join("examples").join(format!("{}.part.json", f.part))).unwrap();
            (*k, s.clone(), f, part)
        });
        done.sort_by_key(|x| x.0);
        done.into_iter().map(|(_, s, f, part)| (s, f, part)).collect()
    })
}

/// The two texts are the same once their numbers are taken out: for the notes that name a fit's values (TC1 = 0.0068/°C) when the
/// fit itself ended elsewhere on this system.
fn same_but_the_numbers(a: &str, b: &str) -> bool {
    let words = |t: &str| t.chars().filter(|c| !(c.is_ascii_digit() || ".eE+-".contains(*c))).collect::<String>();
    words(a) == words(b)
}

/// The two texts are the same but for numbers that differ in their last digit (1e-5 of the number): the text cut into runs of
/// the characters a number is written with, each run the same or both numbers that close.
fn same_but_the_last_digit(a: &str, b: &str) -> bool {
    let runs = |t: &str| {
        let mut out: Vec<String> = Vec::new();
        let mut num = None;
        for c in t.chars() {
            let n = c.is_ascii_digit() || ".eE+-".contains(c);
            if num != Some(n) {
                out.push(String::new());
                num = Some(n);
            }
            out.last_mut().unwrap().push(c);
        }
        out
    };
    let (ra, rb) = (runs(a), runs(b));
    ra.len() == rb.len()
        && ra.iter().zip(&rb).all(|(x, y)| {
            x == y
                || match (x.parse::<f64>(), y.parse::<f64>()) {
                    (Ok(p), Ok(q)) => (p - q).abs() <= 1e-5 * p.abs().max(q.abs()),
                    _ => false,
                }
        })
}

/// `NAME=value` pairs of the `.model` cards in the text (a `.subckt` has two: the channel and the body diode; a
/// name is prefixed with its model's name, `DBODY.RS`).
fn params(text: &str) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for card in text.lines().filter(|l| l.trim_start().starts_with(".model")) {
        let model = card.split_whitespace().nth(1).unwrap_or("");
        let inner = card.split_once('(').unwrap().1.trim_end_matches(')');
        for (k, v) in inner.split_whitespace().map(|kv| kv.split_once('=').unwrap()) {
            out.insert(format!("{model}.{k}"), v.parse().unwrap());
        }
    }
    out
}

#[test]
fn the_bundled_models_are_what_their_readings_give() {
    for (spec, f, part) in bundled() {
        let d: crate::PartDef = serde_json::from_str(&part).unwrap();
        let sim = d.sim.unwrap();
        // the Python generator (SciPy) made them; the same steps here land on the same numbers on the system they were made on, apart
        // from the last digit of a BJT parameter (the old saturation solve stopped at a looser tolerance)
        let (was, now) = (params(&sim.text), params(&f.text));
        assert_eq!(was.keys().collect::<Vec<_>>(), now.keys().collect::<Vec<_>>(), "{}", f.part);
        // a transistor's model as written is inside the fit's ranges: the comparison below means something (BC547's BF sat a
        // rounding past its edge, and its measure was the 1e6 of a model out of range)
        if let Some(a) = objective(&spec, &sim.text) {
            assert!(a < 1e5, "{}: the bundled model is out of the fit's ranges ({a})", f.part);
        }
        let mut apart: Vec<String> = was.iter().filter(|(k, a)| (now[*k] - **a).abs() > 2e-3 * a.abs() + 1e-30).map(|(k, a)| format!("{k}: bundled {a}, fit {}", now[k])).collect();
        // the lines outside the `.model` cards (a MOSFET's series RD with its TC1, IRF3205's on macOS) can move as well
        if apart.is_empty() && !same_but_the_last_digit(&sim.text, &f.text) {
            apart.push("the lines outside the .model cards".to_string());
        }
        if !apart.is_empty() {
            // a transistor's fit is a search in nine dimensions: the last bit of exp and log differs between systems (Windows, Linux,
            // macOS), and the search can end in another place of a flat valley. Then the fit must match the readings as well as the
            // bundled model does, by the fit's own measure: within a quarter (BD139 ends at 1.54 on Linux, 1.82 on Windows and 2.04
            // on macOS)
            let (Some(a), Some(b)) = (objective(&spec, &sim.text), objective(&spec, &f.text)) else { panic!("{}: {apart:?}", f.part) };
            eprintln!("{}: bundled {a:.4}, fit {b:.4}: {apart:?}", f.part);
            assert!(b <= a * 1.25 + 1e-6, "{}: the fit matches the readings worse ({b:.4}) than the bundled model ({a:.4}): {apart:?}", f.part);
        }
        if apart.is_empty() {
            assert_eq!(sim.limits, f.limits, "{}", f.part);
        } else {
            // the fit ended elsewhere (and was let through above): the limits name its values (IRF3205's TC1 on macOS)
            assert!(sim.limits.len() == f.limits.len() && sim.limits.iter().zip(&f.limits).all(|(a, b)| same_but_the_numbers(a, b)), "{}: {:?} {:?}", f.part, sim.limits, f.limits);
        }
        assert_eq!(sim.origin.map(|o| o.source), Some(f.source.clone()), "{}", f.part);
        assert_eq!(d.datasheet, f.url, "{}", f.part);
    }
}

/// The op amps, regulators and the TL431 (made by `tools/gen_opamp_models.py` and `gen_regulator_models.py` before M3):
/// the templates give the bundled model to the character, and the description and parameters the part has.
#[test]
fn the_templates_give_the_bundled_op_amps_and_regulators_exactly() {
    let mut n = 0;
    for (spec, f, part) in bundled() {
        if !matches!(spec, Spec::Opamp(_) | Spec::Regulator(_) | Spec::Shunt(_) | Spec::Reference(_) | Spec::SetLdo(_) | Spec::Buck(_) | Spec::BuckVm(_) | Spec::Gated(_) | Spec::ChargePump(_) | Spec::AudioAmp(_) | Spec::HBridge(_) | Spec::Triac(_)) {
            continue;
        }
        n += 1;
        let d: crate::PartDef = serde_json::from_str(&part).unwrap();
        let sim = d.sim.unwrap();
        // to the character but the last digit of a number: a fit to a graph (the ripple's high-passes) lands a rounding apart on
        // macOS (MCP1700's 7.62576e-08 for 7.62575e-08)
        assert!(same_but_the_last_digit(&sim.text, &f.text), "{}:
{}
{}", f.part, sim.text, f.text);
        if matches!(spec, Spec::Opamp(_)) {
            assert_eq!(d.description, f.description, "{}", f.part);
        }
        let back = edit::edit_part(part, f).unwrap();
        assert!(same_but_the_last_digit(&back, part), "{}: writing the model back changes the file", f.part);
    }
    assert_eq!(n, 175, "since 2026-12-31 the triacs BT137 to 139 and BTA16 (9) and the thyristors BT151 and BT169D; the LT1013, TLV2372 (2), OPA2340, MCP602 (2) and MCP6022 (2), the TL431 in TO-92, the LM338T, LM1084 (3), LM2931 and the DRV8871; the LMV358 and LMV321, the TLC272, LF353, LF356 and NE5534 (2 each), the LM2940T, LP2950CZ and MCP1702 (2 each) and the SN754410; the TL081, 082, 084, LM833 (2), OPA2134 (2), LM1875 and the XL1509 (4), the UA741 (2), the op amps in DIP (6) and the bucks TPS54331, TPS5430, TPS563201 and AP63200, 03, 05 (6); since 2026-12-30 the LM2576 (6), the LD1117V, the TLP3062, the other MOC30xxM (6), the other voltages of the MC79xx (6), the HT73xx-A (7), the XC6206 (2), the REF50xx (6) and the LM2596 (3), the NJM4559 and the NJM4580; the MC34063A, the ICL7660, the LM386, 9 op amps (ADA4522-1 since 2026-11-23, LM2904 and NJM4558 since 2026-12-06), 39 regulators (LM317L, XC6206P332MR, HT7333-A, the negative MC7905 and LM337; the 26 ADI ADP7142, ADP7118, ADP7102 and ADP7104 since 2026-12-15), the TL431, the REF5025, the LT3045, the bucks TPS62933 (P6), LM2596-ADJ and MP1584EN, the motor drivers DRV8833, L298N, TB6612FNG and L293D, the BT136-600E and the MOC3021M");
}

/// The transistors one data sheet gives with only their voltage different (TIP121, TIP122 … BD137) have no fit of their own: their
/// model is the fitted sibling's under their name, and their safe area ends at their own voltage.
#[test]
fn transistors_that_differ_by_their_voltage_have_their_siblings_model() {
    let part = |name: &str| -> crate::PartDef {
        let (_, t) = crate::EXAMPLES.iter().find(|(f, _)| f.split('_').next() == Some(name)).unwrap_or_else(|| panic!("{name}"));
        serde_json::from_str(t).unwrap()
    };
    for (of, name, volts) in [("TIP120", "TIP121", 80.0), ("TIP120", "TIP122", 100.0), ("TIP125", "TIP126", 80.0), ("TIP125", "TIP127", 100.0), ("BD139", "BD135", 45.0), ("BD139", "BD137", 60.0)] {
        let (a, b) = (part(of), part(name));
        let (sa, sb) = (a.sim.unwrap(), b.sim.unwrap());
        assert_eq!(sb.text, sa.text.replace(of, name), "{name}");
        assert_eq!((sb.name.as_str(), &sb.pins, &sb.limits), (name, &sa.pins, &sa.limits), "{name}");
        let r = b.ratings.unwrap();
        assert_eq!(r.v_max, Some(volts), "{name}");
        let soa = r.soa.unwrap();
        assert!(soa.curves.iter().all(|c| c.points.last().unwrap()[0] == volts), "{name}: {soa:?}");
    }
}

#[test]
fn writing_the_fit_back_changes_nothing_else_in_the_file() {
    for (_, f, part) in bundled() {
        let out = edit::edit_part(&part, &f).unwrap();
        // everything but the model's line is the same (the line itself is too unless a number moved: see above). A model is the
        // line of a `.model` card, or of a `.subckt` with its cards (a Darlington pair, a MOSFET with its body diode)
        let differ: Vec<_> = part.lines().zip(out.lines()).filter(|(a, b)| a != b).collect();
        assert_eq!(part.lines().count(), out.lines().count(), "{}", f.part);
        let model = |a: &str| ["\"text\": \".model", "\"text\": \".subckt"].iter().any(|t| a.trim_start().starts_with(t));
        // where the model's numbers moved (another system's fit), the limits that name them move too; nothing else does
        let moved = differ.iter().any(|(a, _)| model(a));
        assert!(differ.iter().all(|(a, b)| model(a) || (moved && same_but_the_numbers(a, b))), "{}: {differ:?}", f.part);
    }
}

#[test]
fn each_reading_has_a_row_and_the_rows_stay_near_the_readings() {
    for (s, f, _) in bundled() {
        let n = match &s {
            Spec::Diode(d) => {
                d.forward.points.len()
                    + d.hot.as_ref().map_or(0, |h| h.points.len())
                    + d.capacitance.points.len()
                    + d.zener.as_ref().map_or(0, |z| 2 * z.zz.len() - 1 + usize::from(z.zzt_typ.is_some()) + z.leak.len() + z.leak.iter().filter(|p| p[1] >= 1e-6).count())
            }
            Spec::Bjt(b) => b.hfe_norm.len() + b.vbe_on.len() + b.vbe_sat.len() + b.vce_sat.len() + b.cibo.len() + b.cobo.len(),
            Spec::Darlington(d) => {
                d.hfe.len() + d.vbe_on.len() + d.vbe_sat.len() + d.vce_sat.len() + if d.cib.len() >= 2 && d.cob.len() >= 2 { d.cib.len() + d.cob.len() } else { 0 }
                    // a driver array: the saturation at fixed input currents, the input's voltage, the clamp diode (compared only)
                    + d.sat_ib.len()
                    + d.input.len()
                    + d.array.as_ref().map_or(0, |a| usize::from(a.clamp_vf.is_some()))
            }
            Spec::Photodiode(p) => p.light_points.len() + usize::from(p.isc.is_some()) + 1 + usize::from(p.voc_tc.is_some()) + 1 + p.capacitance.len(),
            Spec::Optocoupler(o) => o.led.len() + usize::from(o.led_typ.is_some()) + o.output.len() + o.ctr_curve.len() + 1,
            // the LED's points, and what the output's figures and table give
            Spec::PhotoDarlington(o) => o.led.vf.len() + o.output.len() + o.ctr_curve.len() + 2,
            Spec::PhotoRelay(o) => o.led.vf.len() + 1 + o.ron_temp.as_ref().map_or(0, |t| t.points.len()) + o.t_on.len() + o.t_off.len(),
            Spec::OptoDriver(o) => o.led.vf.len() + 2 + o.high.peak.len() + o.low.peak.len(),
            Spec::Mos(m) => {
                let threshold = if m.transfer.is_some() { usize::from(m.vth_range.is_some()) } else { 1 };
                threshold + m.transfer.as_ref().map_or(0, |t| t.points.len()) + m.rds.len() + 2 + m.gfs.map_or(0, |_| 1) + m.body_diode.as_ref().map_or(0, |b| b.points.len()) + m.rds_temp.as_ref().map_or(0, |t| t.points.len())
            }
            // built from typ values with a template, not fitted: nothing to compare here (the measuring tests in
            // crates/cli/tests/integration/{opamp,regulator}_models.rs compare them with their data sheets)
            Spec::Opamp(_) | Spec::Regulator(_) | Spec::Shunt(_) => 0,
            // the PSRR shape against the table's and the graph's points
            Spec::Reference(r) => r.psrr.len(),
            Spec::SetLdo(r) => r.psrr.len(),
            // the frequency law against the table's RT points
            Spec::Buck(b) => if b.fsw.rt.len() >= 2 { b.fsw.rt.len() } else { 0 },
            Spec::BuckVm(_) => 2,
            // the three connections' saturation points and the oscillator's frequency
            Spec::Gated(_) => 7,
            // the driver's level into the table's load, CANH and CANL, the on resistance's points
            Spec::Rs485(_) => 1,
            Spec::Can(_) => 2,
            Spec::Mux(m) => m.ron.len(),
            // the output resistance's points, the oscillator open and with each capacitor, the supply current
            Spec::ChargePump(c) => c.rout.len() + 1 + c.fosc_cosc.len() + 1,
            // the two gains, the supply current, the input resistance, and the supply rejection (compared only)
            Spec::AudioAmp(a) => 4 + usize::from(a.psrr.is_some()),
            // the bipolar switches' saturation points, upper and lower, and the clamp diodes
            Spec::HBridge(h) => match &h.switches {
                super::hbridge::Switches::Bipolar { hs, ls, clamp } => hs.len() + ls.len() + usize::from(clamp.is_some()),
                super::hbridge::Switches::Mos { body, .. } => usize::from(body.is_some()),
            },
            // the on-state's points and the LED's
            Spec::Triac(t) => t.on_state.len() + t.led.as_ref().map_or(0, |l| l.vf.len()),
            // the template's own response times and VOL at the data sheet's conditions (comparator_models.rs measures them)
            Spec::Comparator(_) => 3,
            Spec::Ntc(n) => n.table.len(),
            Spec::Crystal(c) => 1 + usize::from(c.cl.is_some()),
            Spec::Tvs(_) => 3,
            Spec::Zener(z) => 2 + usize::from(z.zzk.is_some()) + usize::from(z.vf.is_some()) + usize::from(z.ir.is_some()),
            Spec::Relay(_) => 2,
            // each point of the curves, and the table's value (compared only)
            Spec::Bead(b) => b.impedance.points.len() + b.impedance.r.len() + usize::from(b.z_table.is_some()),
            Spec::CmChoke(c) => c.cm.points.len() + c.cm.r.len() + c.dm.points.len() + c.dm.r.len() + usize::from(c.z_table.is_some()) + usize::from(c.l_table.is_some()),
        };
        assert_eq!(f.rows.len(), n, "{}", f.part);
        // a reading the model's form cannot follow is said in a note (with its condition, or for a Darlington one note per item
        // with how many points: "VCE(sat) が 26 点で …"); the others stay near
        let said = |r: &super::Row| f.notes.iter().any(|n| n.starts_with(&r.item) && (n.contains(&r.at) || (matches!(s, Spec::Darlington(_)) && n.contains(" 点で "))));
        for r in f.rows.iter().filter(|r| !r.compare_only && !said(r)) {
            // voltages to 35 mV (a Schottky's hot curve is the loosest; twice that for a Darlington's two junctions), the rest to 25 %
            let volts = if matches!(s, Spec::Darlington(_)) { 0.07 } else { 0.035 };
            let ok = if r.unit == "V" { (r.model - r.datasheet).abs() < volts } else { r.error_pct().abs() < 25.0 };
            assert!(ok, "{} {} {}: {} vs {}", f.part, r.item, r.at, r.model, r.datasheet);
        }
    }
}

#[test]
fn too_few_or_impossible_readings_are_explained() {
    let diode = r#"{"kind": "diode", "part": "D", "name": "D", "source": "s", "forward": {"at": "x", "points": [[0.01, 0.7], [0.1, 0.8]]},
        "breakdown": {"v": 50, "i": 1e-6, "note": "n"}, "capacitance": {"at": "none"}}"#;
    let e = fit(&serde_json::from_str(diode).unwrap()).unwrap_err();
    assert!(e.contains("3 点以上"), "{e}");
    let mos = r#"{"kind": "mos", "part": "M", "name": "M", "source": "s", "vth": [2.0, 1e-3], "rds": [[1.5, 0.1, 1.0]], "caps": {"ciss": 1e-10, "crss": 1e-11}}"#;
    let e = fit(&serde_json::from_str(mos).unwrap()).unwrap_err();
    assert!(e.contains("しきい値より大きく"), "{e}");
    let e = Spec::load(&root().join("fits").join("no such part.fit.json")).unwrap_err();
    assert!(e.contains("no such part"), "{e}");
}

#[test]
fn one_on_resistance_is_all_channel() {
    let mos = r#"{"kind": "mos", "part": "M", "name": "M", "source": "s", "vth": [2.0, 1e-3], "rds": [[10.0, 0.5, 1.2]], "caps": {"ciss": 2e-11, "crss": 4e-12}}"#;
    let f = fit(&serde_json::from_str(mos).unwrap()).unwrap();
    assert!(f.text.contains("RD=0 "), "{}", f.text);
    let r = f.rows.iter().find(|r| r.item == "RDS(on)").unwrap();
    assert!(r.error_pct().abs() < 1e-6, "{r:?}");
}

#[test]
fn a_last_digit_apart_is_the_same_text_but_a_changed_word_or_value_is_not() {
    assert!(same_but_the_last_digit("Crh0 rhi rh0 7.62576e-08\n", "Crh0 rhi rh0 7.62575e-08\n"));
    assert!(!same_but_the_last_digit("Rrh0 rh0 0 1k", "Rrh0 rh0 0 2k"));
    assert!(!same_but_the_last_digit("C 7.6e-08", "C 7.7e-08"));
    assert!(!same_but_the_last_digit("Elf lfa gnd in gnd 1", "Elf lfa gnd out gnd 1"));
}

/// A regulator's noise density graph: the fit finds the 1/f corner and the low-pass of points made from a known shape, and
/// the white level that keeps the table's rms over its band.
#[test]
fn a_noise_density_graph_gives_the_corner_and_the_fall() {
    let known = regulator::NoiseShape { corner: 1000.0, lowpass: Some((10f64.powf(5.5), 1.0)), white: 30e-9 };
    let points = [10.0, 100.0, 1e3, 1e4, 1e5, 3e5, 1e6].map(|f| [f, known.white * known.gain(f)]).to_vec();
    let s = regulator::NoiseCurve { points, from: String::new() }.fit();
    assert!((s.corner / 1000.0 - 1.0).abs() < 0.01, "{s:?}");
    let (f0, q) = s.lowpass.unwrap();
    assert!((f0 / 10f64.powf(5.5) - 1.0).abs() < 0.01 && (q - 1.0).abs() < 0.01, "{s:?}");
    assert!((s.white / 30e-9 - 1.0).abs() < 1e-6, "{s:?}");
    // flat and unfiltered over a band: the rms is the density times the root of the band
    let flat = regulator::NoiseShape { corner: 0.0, lowpass: None, white: 1.0 };
    assert!((flat.band(10.0, 100e3) / (100e3f64 - 10.0).sqrt() - 1.0).abs() < 1e-3);
}

/// A family file: each version is the base with its own fields over it (objects field by field), its `${NAME}` filled from
/// its `vars`; a name not in `vars` is an error that names the version.
#[test]
fn a_family_file_gives_each_version_over_the_base() {
    let v: serde_json::Value = serde_json::from_str(
        r#"{"base": {"part": "X", "vout": 1.0, "description": "${P}: ${V} out", "temp": {"from": "fig 6", "points": [[25, 0]]}},
            "variants": [{"part": "X-3.3", "vars": {"P": "X-3.3", "V": "3.3 V"}, "vout": 3.3, "temp": {"points": [[25, 0], [85, 0.1]]}},
                         {"part": "X-5", "vars": {"P": "X-5", "V": "5 V"}}]}"#,
    )
    .unwrap();
    let s = family_specs(&v).unwrap();
    assert_eq!(s.len(), 2);
    assert_eq!(s[0]["description"], "X-3.3: 3.3 V out");
    assert_eq!(s[0]["vout"], 3.3);
    assert_eq!(s[0]["temp"]["from"], "fig 6", "an object's other fields stay");
    assert_eq!(s[0]["temp"]["points"].as_array().unwrap().len(), 2, "an array is replaced whole");
    assert_eq!((s[1]["part"].as_str(), s[1]["vout"].as_f64()), (Some("X-5"), Some(1.0)));
    let bad: serde_json::Value = serde_json::from_str(r#"{"base": {"description": "${Q}"}, "variants": [{"part": "Y", "vars": {}}]}"#).unwrap();
    let e = family_specs(&bad).unwrap_err();
    assert!(e.contains("Y") && e.contains("${Q}"), "{e}");
}
