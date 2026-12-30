//! The bundled diode models (1N4148, the bridge DB107, 1N4001, 1N4007, 1N5817, 1N5819, SS14, SS34, SS36, the LEDs WP7113SGD, SYD, QBC/D, SRC/DU, ID, 1N5408, 1N5822, UF4007, BAT54, the voltage siblings 1N4002 to 1N4006 and 1N5401 to 1N5404, UF4004, FR107, BAT85S, BAT43, the zeners 1N4728A,
//! 1N4733A, 1N4742A, the zeners made from Vishay's table (`ccad lineup`, `zeners/1N47xxA.zener.json`) and the photodiode BPW34) measured the way their data sheets measure them, next to the data sheets' numbers
//! (docs/model-policy.md, section 5). Runs the commands of `ccad` on small test circuits (`common::ccad`), like `regulator_models.rs`.
//!
//! `diode_models_match_their_data_sheets` fails when a model leaves its data sheet by more than the row's tolerance.
//! `cargo test -p cli --test integration -- --ignored write_diode_model_report` writes `docs/models/diodes.md`
//! and the tables shown next to the parts (`crates/part-lib/model_checks.json`).
//! The models are written by `ccad fit` from the readings of the data sheets in `crates/part-lib/fits/*.fit.json`.

use super::checks;

use serde_json::Value;
use super::common::{ccad, Flags};

fn run(script: &str) -> Vec<Value> {
    ccad(script, Flags::default()).0
}

fn answer<'a>(a: &'a [Value], cmd: &str) -> &'a Value {
    let v = a.iter().find(|v| v["cmd"] == cmd).unwrap_or_else(|| panic!("no answer for {cmd}: {a:?}"));
    assert_eq!(v["ok"], true, "{cmd} failed: {v}");
    v
}

/// Forward voltage at `i` amps, driven by a current source.
fn vf(part: &str, i: f64) -> f64 {
    let a = run(&format!("new\nadd {part} as=D1\nadd I {i} as=IF\nnet A IF.+ D1.A\nnet GND IF.- D1.K\ndc probe=V(A)\n"));
    answer(&a, "dc")["probes"]["V(A)"].as_f64().unwrap()
}

/// Reverse current (A) at `vr` volts across the diode.
fn ir(part: &str, vr: f64) -> f64 {
    let a = run(&format!("new\nadd {part} as=D1\nadd V {vr} as=VR\nnet K VR.+ D1.K\nnet GND VR.- D1.A\ndc probe=I(VR)\n"));
    answer(&a, "dc")["probes"]["I(VR)"].as_f64().unwrap().abs()
}

/// The zener voltage (the reverse voltage) carrying `i` amps of breakdown current from a current source.
fn vz(part: &str, i: f64) -> f64 {
    let a = run(&format!("new
add {part} as=D1
add I {i} as=IZ
net K IZ.+ D1.K
net GND IZ.- D1.A
dc probe=V(K)
"));
    answer(&a, "dc")["probes"]["V(K)"].as_f64().unwrap()
}

/// The zener's dynamic resistance at `i` amps (the voltage over ±1 % of the current).
fn zz(part: &str, i: f64) -> f64 {
    (vz(part, i * 1.01) - vz(part, i * 0.99)) / (0.02 * i)
}

/// Junction capacitance (F) at `vr` volts of reverse bias: the diode behind 100 kohm forms a low-pass; its gain at a frequency
/// near the corner gives C. `guess` places the frequency.
fn cap(part: &str, vr: f64, guess: f64) -> f64 {
    cap_r(part, vr, guess, 100e3)
}

/// [`cap`] through `r` ohms: a diode with a large IS (a big Schottky) drops its reverse bias across 100 kohm.
fn cap_r(part: &str, vr: f64, guess: f64, r: f64) -> f64 {
    let f = 1.0 / (2.0 * std::f64::consts::PI * r * guess);
    let a = run(&format!(
        "new\nadd {part} as=D1\nadd V 1 as=VS\nvalue VS DC {} AC 1\nadd R {r} as=R1\nnet S VS.+ R1.1\nnet X R1.2 D1.A\nnet GND VS.- D1.K\nac {f} {f} ppd=1 probe=V(x)\n",
        -vr
    ));
    let db = answer(&a, "ac")["signals"]["V(X)"]["start"]["db"].as_f64().unwrap();
    let h = 10f64.powf(db / 20.0);
    (1.0 / (h * h) - 1.0).sqrt() / (2.0 * std::f64::consts::PI * f * r)
}

struct Row {
    part: &'static str,
    item: String,
    /// Data sheet min / typ / max, in `unit`.
    ds: [Option<f64>; 3],
    unit: &'static str,
    /// Where in the data sheet, and its conditions.
    at: String,
    /// The model's value in `unit`.
    measure: Box<dyn Fn() -> f64 + Send + Sync>,
    /// Allowed distance from the typ (or the max when only that is given) in `unit`; None = only reported.
    tol: Option<f64>,
}

const VISHAY_4148: &str = "Vishay 1N4148 データシート (Document Number 81857, Rev. 1.6, 2024-11)。25 °C";
const ONSEMI_400X: &str = "onsemi 1N4001〜1N4007 データシート (1N4001/D Rev. 18, 2024-06)。25 °C";
const ONSEMI_581X: &str = "onsemi 1N5817〜1N5819 データシート (1N5817/D Rev. 11, 2021-08)。25 °C";
const VISHAY_5400: &str = "Vishay 1N5400〜1N5408 データシート (Document Number 88516, Revision 19-Dec-2025)。25 °C";
const VISHAY_5820: &str = "Vishay 1N5820〜1N5822 データシート (Document Number 88526, Revision 05-Apr-2019)。25 °C";
const VISHAY_UF400X: &str = "Vishay UF4001〜UF4007 データシート (Document Number 88755, Revision 06-Apr-2020)。25 °C";
const ONSEMI_BAT54: &str = "onsemi BAT54L データシート (BAT54LT1/D Rev. 18, 2024-11)。25 °C";
const VISHAY_BAT85S: &str = "Vishay BAT85S データシート (Document Number 85513, Rev. 2.2, 07-Nov-2024)。25 °C";
const VISHAY_BAT4X: &str = "Vishay BAT42・BAT43 データシート (Document Number 85660, Rev. 2.2, 12-May-2025)。25 °C";
const EIC_FR10X: &str = "EIC FR101〜FR107-STR データシート (Rev. 03, October 29, 2020)。25 °C";
const VISHAY_47XX: &str = "Vishay 1N4728A〜1N4761A のデータシート (Document Number 85816, Rev. 2.7, 2024-11) の表。25 °C";
const ZENER_47XX: &str = "onsemi 1N4728A Series (1N4728A/D Rev. 2, 2002-01) と Vishay 1N4728A〜1N4761A (Document Number 85816, Rev. 2.7, 2024-11) のデータシート。25 °C";
const VISHAY_BPW34: &str = "Vishay BPW34, BPW34S データシート (Document Number 81521, Rev. 2.1, 2011-08)。25 °C、光は 950 nm";
const VISHAY_SS1X: &str = "Vishay SS12〜SS16 データシート (Document Number 88746, Revision 23-Apr-2020)。25 °C";
const KINGBRIGHT_WP7113: &str = "Kingbright WP7113SGD・WP7113SYD・WP7113QBC/D・WP7113SRC/DU・WP7113ID データシート。Ta = 25 °C";
const VISHAY_SS3X: &str = "Vishay SS32〜SS36 データシート (Document Number 88751, Revision 23-Apr-2020)。25 °C";

/// The voltage between two pins of a part (`from` to `to`) carrying `i` amps from a current source into `from`.
fn v_between(part: &str, from: &str, to: &str, i: f64) -> f64 {
    let a = run(&format!("new
add {part} as=D1
add I {i} as=IF
net A IF.+ D1.{from}
net GND IF.- D1.{to}
dc probe=V(A)
"));
    answer(&a, "dc")["probes"]["V(A)"].as_f64().unwrap()
}

/// A bridge rectifier's whole drop: `i` amps into AC1 and out of AC2, with + and - joined (the load, shorted), so the current
/// goes AC1 -> + through one element and - -> AC2 through another.
fn bridge_drop(part: &str, i: f64) -> f64 {
    let a = run(&format!("new
add {part} as=D1
add I {i} as=IF
net A IF.+ D1.AC1
net GND IF.- D1.AC2
net L D1.+ D1.-
dc probe=V(A)
"));
    answer(&a, "dc")["probes"]["V(A)"].as_f64().unwrap()
}

fn source(part: &str) -> &'static str {
    match part {
        "DB107" => "Diodes Inc. DB101〜DB107 データシート (DS21211 Rev. 5-3)。25 °C",
        "1N4148" => VISHAY_4148,
        "1N5817" | "1N5819" => ONSEMI_581X,
        "SS14" => VISHAY_SS1X,
        "SS34" | "SS36" => VISHAY_SS3X,
        "WP7113SGD" | "WP7113SYD" | "WP7113QBC-D" | "WP7113SRC-DU" | "WP7113ID" => KINGBRIGHT_WP7113,
        "1N5408" | "1N5401" | "1N5402" | "1N5403" | "1N5404" => VISHAY_5400,
        "1N5822" => VISHAY_5820,
        "UF4007" | "UF4004" => VISHAY_UF400X,
        "BAT54" => ONSEMI_BAT54,
        "BAT85S" => VISHAY_BAT85S,
        "BAT43" => VISHAY_BAT4X,
        "FR107" => EIC_FR10X,
        "1N4728A" | "1N4733A" | "1N4742A" => ZENER_47XX,
        p if TABLE_ZENERS.iter().any(|z| z.0 == p) => VISHAY_47XX,
        "BPW34" => VISHAY_BPW34,
        _ => ONSEMI_400X,
    }
}

/// The zeners made from Vishay's table (document 85816, page 2): part, VZ nom (V), IZT1 (mA), IZT2 (mA), IR max (µA),
/// VR (V), ZZT typ (Ω), ZZK max (Ω).
#[allow(clippy::type_complexity)]
const TABLE_ZENERS: &[(&str, f64, f64, f64, f64, f64, f64, f64)] = &[
    ("1N4730A", 3.9, 64.0, 1.0, 50.0, 1.0, 9.0, 400.0),
    ("1N4731A", 4.3, 58.0, 1.0, 10.0, 1.0, 9.0, 400.0),
    ("1N4732A", 4.7, 53.0, 1.0, 10.0, 1.0, 8.0, 500.0),
    ("1N4734A", 5.6, 45.0, 1.0, 10.0, 2.0, 5.0, 600.0),
    ("1N4735A", 6.2, 41.0, 1.0, 10.0, 3.0, 2.0, 700.0),
    ("1N4736A", 6.8, 37.0, 1.0, 10.0, 4.0, 3.5, 700.0),
    ("1N4737A", 7.5, 34.0, 0.5, 10.0, 5.0, 4.0, 700.0),
    ("1N4738A", 8.2, 31.0, 0.5, 10.0, 6.0, 4.5, 700.0),
    ("1N4739A", 9.1, 28.0, 0.5, 10.0, 7.0, 5.0, 700.0),
    ("1N4740A", 10.0, 25.0, 0.25, 10.0, 7.6, 7.0, 700.0),
    ("1N4744A", 15.0, 17.0, 0.25, 5.0, 11.4, 14.0, 700.0),
    ("1N4746A", 18.0, 14.0, 0.25, 5.0, 13.7, 20.0, 750.0),
    ("1N4747A", 20.0, 12.5, 0.25, 5.0, 15.2, 22.0, 750.0),
    ("1N4749A", 24.0, 10.5, 0.25, 5.0, 18.2, 25.0, 750.0),
    ("1N4729A", 3.6, 69.0, 1.0, 100.0, 1.0, 10.0, 400.0),
    ("1N4741A", 11.0, 23.0, 0.25, 5.0, 8.4, 8.0, 700.0),
    ("1N4743A", 13.0, 19.0, 0.25, 5.0, 9.9, 10.0, 700.0),
    ("1N4745A", 16.0, 15.5, 0.25, 5.0, 12.2, 16.0, 700.0),
    ("1N4748A", 22.0, 11.5, 0.25, 5.0, 16.7, 23.0, 750.0),
    ("1N4750A", 27.0, 9.5, 0.25, 5.0, 20.6, 35.0, 750.0),
    ("1N4751A", 30.0, 8.5, 0.25, 5.0, 22.8, 40.0, 1000.0),
    ("1N4752A", 33.0, 7.5, 0.25, 5.0, 25.1, 45.0, 1000.0),
    ("1N4753A", 36.0, 7.0, 0.25, 5.0, 27.4, 50.0, 1000.0),
    ("1N4754A", 39.0, 6.5, 0.25, 5.0, 29.7, 60.0, 1000.0),
    ("1N4755A", 43.0, 6.0, 0.25, 5.0, 32.7, 70.0, 1500.0),
    ("1N4756A", 47.0, 5.5, 0.25, 5.0, 35.8, 80.0, 1500.0),
    ("1N4757A", 51.0, 5.0, 0.25, 5.0, 38.8, 95.0, 1500.0),
    ("1N4758A", 56.0, 4.5, 0.25, 5.0, 42.6, 110.0, 2000.0),
    ("1N4759A", 62.0, 4.0, 0.25, 5.0, 47.1, 125.0, 2000.0),
    ("1N4760A", 68.0, 3.7, 0.25, 5.0, 51.7, 150.0, 2000.0),
    ("1N4761A", 75.0, 3.3, 0.25, 5.0, 56.0, 175.0, 2000.0),
];

fn rows() -> Vec<Row> {
    let mut v = vec![];
    // 1N4148: Fig. 1 at 25 C (read from the graph), the table's VF max, CD max, IR max
    for (i, typ, label) in [(0.1e-3, 0.499, "0.1 mA"), (1e-3, 0.610, "1 mA"), (10e-3, 0.730, "10 mA"), (100e-3, 0.877, "100 mA")] {
        v.push(Row {
            part: "1N4148",
            item: format!("順方向電圧 ({label})"),
            ds: [None, Some(typ), if label == "10 mA" { Some(1.0) } else { None }],
            unit: "V",
            at: format!("図 1 の 25 °C (グラフから読んだ){}", if label == "10 mA" { "。表の VF は max 1 V" } else { "" }),
            measure: Box::new(move || vf("1N4148", i)),
            tol: Some(0.015),
        });
    }
    v.push(Row { part: "1N4148", item: "接合容量 (0 V)".into(), ds: [None, None, Some(4.0)], unit: "pF", at: "CD: VR = 0 V、f = 1 MHz (max だけ)".into(), measure: Box::new(|| cap("1N4148", 0.0, 4e-12) * 1e12), tol: Some(0.2) });
    v.push(Row { part: "1N4148", item: "逆電流 (20 V)".into(), ds: [None, None, Some(25.0)], unit: "nA", at: "IR: VR = 20 V (max だけ。図 3 の typ は約 15 nA)".into(), measure: Box::new(|| ir("1N4148", 20.0) * 1e9), tol: None });
    // 1N4001 to 1N4007: Figure 1 at 25 C, the table's VF typ, Figure 3 (one data sheet, the same fit; only the voltages differ)
    for (part, rated) in [("1N4001", 50.0), ("1N4002", 100.0), ("1N4003", 200.0), ("1N4004", 400.0), ("1N4005", 600.0), ("1N4006", 800.0), ("1N4007", 1000.0)] {
        for (i, typ) in [(0.2, 0.824), (0.5, 0.871), (1.0, 0.916), (2.0, 0.983), (4.0, 1.072)] {
            v.push(Row {
                part,
                item: format!("順方向電圧 ({i} A)"),
                ds: [None, Some(typ), None],
                unit: "V",
                at: "図 1 の 25 °C (グラフから読んだ)".into(),
                measure: Box::new(move || vf(part, i)),
                tol: Some(0.02),
            });
        }
        v.push(Row { part, item: "順方向電圧 (表、1 A)".into(), ds: [None, Some(0.93), Some(1.1)], unit: "V", at: "VF: IF = 1 A、TJ = 25 °C (表。図 1 の 0.916 V とは 1.5% 違う)".into(), measure: Box::new(move || vf(part, 1.0)), tol: Some(0.03) });
        // up to the rated voltage (the 1N4001's 50 V; beyond it the model breaks down)
        for (vr, typ) in [(1.0, 15.0), (4.0, 9.1), (10.0, 5.92), (30.0, 3.76), (150.0, 2.35)].into_iter().filter(|p| p.0 < rated) {
            v.push(Row {
                part,
                item: format!("接合容量 ({vr} V)"),
                ds: [None, Some(typ), None],
                unit: "pF",
                at: "図 3 (容量の代表特性、グラフから読んだ)".into(),
                measure: Box::new(move || cap(part, vr, typ * 1e-12) * 1e12),
                tol: Some(0.15 * typ),
            });
        }
        v.push(Row { part, item: format!("逆電流 ({rated} V)"), ds: [None, Some(0.05), Some(10.0)], unit: "µA", at: "IR: 定格の直流電圧、TJ = 25 °C".into(), measure: Box::new(move || ir(part, rated) * 1e6), tol: None });
    }
    // 1N5817 / 1N5819: Figure 7 at 25 C (shared by 1N5817 to 1N5819), the table's VF max, IR max (no capacitance in the data
    // sheet). The two models are the same fit; the table's max differ.
    for (part, maxes, rated) in [("1N5817", [0.32, 0.45, 0.75], 20.0), ("1N5819", [0.34, 0.6, 0.9], 40.0)] {
        for (i, typ) in [(0.05, 0.259), (0.1, 0.282), (0.5, 0.359), (1.0, 0.412), (2.5, 0.577), (4.0, 0.695)] {
            v.push(Row {
                part,
                item: format!("順方向電圧 ({i} A)"),
                ds: [None, Some(typ), None],
                unit: "V",
                at: "図 7 の 25 °C (グラフから読んだ。1N5817〜1N5819 で共通)".into(),
                measure: Box::new(move || vf(part, i)),
                tol: Some(0.02),
            });
        }
        for (i, max) in [0.1, 1.0, 3.0].into_iter().zip(maxes) {
            v.push(Row { part, item: format!("順方向電圧 (表、{i} A)"), ds: [None, None, Some(max)], unit: "V", at: "vF: 表の max (パルスで測る)".into(), measure: Box::new(move || vf(part, i)), tol: None });
        }
        v.push(Row { part, item: format!("逆電流 ({rated} V)"), ds: [None, None, Some(1.0)], unit: "mA", at: "IR: 定格の直流電圧、TL = 25 °C (表の max。モデルは IS の分しか流れない)".into(), measure: Box::new(move || ir(part, rated) * 1e3), tol: None });
    }
    // SS14: Fig. 3 at 25 C (the solid curves are SS12 to SS14), the table's VF max, Fig. 5 (solid), IR max
    for (i, typ) in [(0.05, 0.2975), (0.1, 0.3191), (0.5, 0.3787), (1.0, 0.4194)] {
        v.push(Row { part: "SS14", item: format!("順方向電圧 ({i} A)"), ds: [None, Some(typ), None], unit: "V", at: "図 3 の 25 °C、SS12〜SS14 の実線 (グラフから読んだ)".into(), measure: Box::new(move || vf("SS14", i)), tol: Some(0.02) });
    }
    v.push(Row { part: "SS14", item: "順方向電圧 (表、1 A)".into(), ds: [None, None, Some(0.5)], unit: "V", at: "VF: 表の max (パルスで測る)".into(), measure: Box::new(|| vf("SS14", 1.0)), tol: None });
    for (vr, typ) in [(1.0, 184.7), (5.0, 109.8), (10.0, 81.0), (20.0, 56.7)] {
        v.push(Row { part: "SS14", item: format!("接合容量 ({vr} V)"), ds: [None, Some(typ), None], unit: "pF", at: "図 5 (f = 1 MHz)、SS12〜SS14 の実線 (グラフから読んだ)".into(), measure: Box::new(move || cap("SS14", vr, typ * 1e-12) * 1e12), tol: Some(0.15 * typ) });
    }
    // SS34, SS36: Fig. 3 at 25 C (solid SS32 to SS34, dashed SS35 and SS36, read from the curves' vector outlines), the
    // table's VF max at 3 A, Fig. 5 (measured through 1 kohm: a large IS drops the bias across 100 kohm), IR max
    #[allow(clippy::type_complexity)]
    let ss3x: [(&'static str, [(f64, f64); 4], f64, [(f64, f64); 4], f64, &'static str); 2] = [
        ("SS34", [(0.1, 0.2852), (0.3, 0.3167), (1.0, 0.3641), (3.0, 0.4226)], 0.5, [(1.0, 907.5), (5.0, 462.3), (10.0, 327.7), (20.0, 224.7)], 40.0, "SS32〜SS34 の実線"),
        ("SS36", [(0.1, 0.3644), (0.3, 0.3999), (1.0, 0.4446), (3.0, 0.5378)], 0.75, [(1.0, 397.6), (5.0, 229.1), (10.0, 180.7), (20.0, 125.4)], 60.0, "SS35・SS36 の破線"),
    ];
    for (part, fwd, vmax, caps, rated, curve) in ss3x {
        for (i, typ) in fwd {
            v.push(Row { part, item: format!("順方向電圧 ({i} A)"), ds: [None, Some(typ), None], unit: "V", at: format!("図 3 の 25 °C、{curve} (PDF の曲線の線から読んだ)"), measure: Box::new(move || vf(part, i)), tol: Some(0.02) });
        }
        v.push(Row { part, item: "順方向電圧 (表、3 A)".into(), ds: [None, None, Some(vmax)], unit: "V", at: "VF: 表の max (パルスで測る)".into(), measure: Box::new(move || vf(part, 3.0)), tol: None });
        for (vr, typ) in caps {
            v.push(Row { part, item: format!("接合容量 ({vr} V)"), ds: [None, Some(typ), None], unit: "pF", at: format!("図 5 (f = 1 MHz)、{curve} (PDF の曲線の線から読んだ)"), measure: Box::new(move || cap_r(part, vr, typ * 1e-12, 1e3) * 1e12), tol: Some(0.15 * typ) });
        }
        v.push(Row { part, item: format!("逆電流 ({rated} V)"), ds: [None, None, Some(0.5)], unit: "mA", at: "IR: 定格の直流電圧、TA = 25 °C (表の max。モデルは IS の分しか流れない)".into(), measure: Box::new(move || ir(part, rated) * 1e3), tol: None });
    }
    // the 5 mm LEDs: the IF-VF figure (read from the curve's vector line), the table's VF typ / max at 20 mA (the ID: 10 mA), IR max at 5 V,
    // the table's capacitance (green, yellow, bright red; the blue's and the ID's sheets give none)
    #[allow(clippy::type_complexity)]
    let leds: [(&'static str, [(f64, f64); 4], f64, (f64, f64), f64, Option<f64>); 5] = [
        ("WP7113SGD", [(1e-3, 1.8463), (5e-3, 1.9494), (10e-3, 2.0374), (20e-3, 2.2097)], 20e-3, (2.2, 2.5), 10.0, Some(15.0)),
        ("WP7113SYD", [(1e-3, 1.8039), (5e-3, 1.8977), (10e-3, 1.9508), (20e-3, 2.0114)], 20e-3, (2.0, 2.5), 10.0, Some(25.0)),
        ("WP7113QBC-D", [(1e-3, 2.5928), (5e-3, 2.8254), (10e-3, 3.0194), (20e-3, 3.3154)], 20e-3, (3.3, 4.0), 50.0, None),
        ("WP7113SRC-DU", [(1e-3, 1.6843), (5e-3, 1.7607), (10e-3, 1.8071), (20e-3, 1.8564)], 20e-3, (1.85, 2.5), 10.0, Some(45.0)),
        ("WP7113ID", [(1e-3, 1.6549), (5e-3, 1.8116), (10e-3, 1.9120), (18e-3, 1.9907)], 10e-3, (1.9, 2.3), 10.0, None),
    ];
    for (part, fwd, itab, (vtyp, vmax), irmax, c) in leds {
        for (i, typ) in fwd {
            v.push(Row { part, item: format!("順方向電圧 ({} mA)", i * 1e3), ds: [None, Some(typ), None], unit: "V", at: "Forward Current vs. Forward Voltage の図 (PDF の曲線の線から読んだ)".into(), measure: Box::new(move || vf(part, i)), tol: Some(0.03) });
        }
        v.push(Row { part, item: format!("順方向電圧 (表、{} mA)", itab * 1e3), ds: [None, Some(vtyp), Some(vmax)], unit: "V", at: "VF: 表の typ と max (±0.1 V の測定の許容差)".into(), measure: Box::new(move || vf(part, itab)), tol: Some(0.1) });
        v.push(Row { part, item: "逆電流 (5 V)".into(), ds: [None, None, Some(irmax)], unit: "µA", at: "IR: VR = 5 V (表の max)".into(), measure: Box::new(move || ir(part, 5.0) * 1e6), tol: None });
        if let Some(c) = c {
            v.push(Row { part, item: "容量 (0 V)".into(), ds: [None, Some(c), None], unit: "pF", at: "C: 表の typ".into(), measure: Box::new(move || cap(part, 0.0, c * 1e-12) * 1e12), tol: Some(0.2 * c) });
        }
    }
    // 1N5408, 1N5822, UF4007: their figures at 25 C and the tables' max; BAT54: the table's typ and max
    // (part, forward points, the table's max, (VR, the figure's C, the table's typ C), figure, tolerance of VF, the capacitance
    // measured through this resistance)
    #[allow(clippy::type_complexity)]
    let graphs: [(&'static str, &[(f64, f64)], (f64, f64), (f64, f64, f64), &'static str, f64, f64); 8] = [
        ("1N5408", &[(0.5, 0.7385), (1.0, 0.7767), (3.0, 0.8619), (10.0, 1.0127)], (3.0, 1.2), (4.0, 30.62, 30.0), "図 3", 0.03, 100e3),
        // 1N5401 to 1N5404: the 1N5408's fit with their own voltages (one data sheet)
        ("1N5401", &[(0.5, 0.7385), (1.0, 0.7767), (3.0, 0.8619), (10.0, 1.0127)], (3.0, 1.2), (4.0, 30.62, 30.0), "図 3", 0.03, 100e3),
        ("1N5402", &[(0.5, 0.7385), (1.0, 0.7767), (3.0, 0.8619), (10.0, 1.0127)], (3.0, 1.2), (4.0, 30.62, 30.0), "図 3", 0.03, 100e3),
        ("1N5403", &[(0.5, 0.7385), (1.0, 0.7767), (3.0, 0.8619), (10.0, 1.0127)], (3.0, 1.2), (4.0, 30.62, 30.0), "図 3", 0.03, 100e3),
        ("1N5404", &[(0.5, 0.7385), (1.0, 0.7767), (3.0, 0.8619), (10.0, 1.0127)], (3.0, 1.2), (4.0, 30.62, 30.0), "図 3", 0.03, 100e3),
        ("1N5822", &[(0.1, 0.2771), (1.0, 0.3934), (3.0, 0.4735), (10.0, 0.6336)], (3.0, 0.525), (5.0, 234.6, 0.0), "図 3", 0.03, 1e3),
        // UF4007: no single diode follows this curve and leaks under the table's 10 uA at once (63 mV off at best, 80 as fitted to every
        // point); the leakage is the maker's promise and the curve a typical one, so the curve gives way (it leaked 161 uA before)
        ("UF4007", &[(0.05, 0.7619), (0.2, 0.9767), (0.5, 1.1748), (1.0, 1.3991)], (1.0, 1.7), (4.0, 16.49, 17.0), "図 4", 0.085, 1e3),
        ("UF4004", &[(0.05, 0.6798), (0.2, 0.7751), (0.5, 0.8567), (1.0, 0.9449), (2.0, 1.0476)], (1.0, 1.0), (4.0, 16.49, 17.0), "図 3", 0.02, 1e3),
    ];
    for (part, points, (imax, vmax), (vr, cfig, ctab), fig, vtol, cr) in graphs {
        for &(i, typ) in points {
            v.push(Row { part, item: format!("順方向電圧 ({i} A)"), ds: [None, Some(typ), None], unit: "V", at: format!("{fig} の 25 °C (グラフから読んだ)"), measure: Box::new(move || vf(part, i)), tol: Some(vtol) });
        }
        v.push(Row { part, item: format!("順方向電圧 (表、{imax} A)"), ds: [None, None, Some(vmax)], unit: "V", at: "VF: 表の max (パルスで測る)".into(), measure: Box::new(move || vf(part, imax)), tol: None });
        v.push(Row {
            part,
            item: format!("接合容量 ({vr} V)"),
            ds: [None, Some(cfig), None],
            unit: "pF",
            at: if ctab > 0.0 { format!("容量の図 (グラフから読んだ)。表の typ は {ctab} pF") } else { "容量の図 (グラフから読んだ)".into() },
            measure: Box::new(move || cap_r(part, vr, cfig * 1e-12, cr) * 1e12),
            tol: Some(0.15 * cfig),
        });
    }
    // DB107 (bridge): one element (AC1 to +) along Figure 2, the table's VF max per element, and the bridge's whole drop
    // (AC1 to AC2 through two elements: twice the element's VF)
    for (i, typ) in [(0.02, 0.6467), (0.1, 0.7442), (0.5, 0.8656), (1.0, 0.9297), (5.0, 1.1472)] {
        v.push(Row { part: "DB107", item: format!("順方向電圧 (1 素子、{i} A)"), ds: [None, Some(typ), None], unit: "V", at: "図 2 の 25 °C (グラフから読んだ)、AC1 → +".into(), measure: Box::new(move || v_between("DB107", "AC1", "+", i)), tol: Some(0.02) });
    }
    v.push(Row { part: "DB107", item: "順方向電圧 (表、1 素子、1 A)".into(), ds: [None, None, Some(1.1)], unit: "V", at: "VF: 表の max (1 素子あたり)".into(), measure: Box::new(|| v_between("DB107", "AC1", "+", 1.0)), tol: None });
    v.push(Row { part: "DB107", item: "ブリッジの電圧の落ち (1 A)".into(), ds: [None, Some(2.0 * 0.9297), None], unit: "V", at: "AC1 → + → (負荷を短絡) → - → AC2 の 2 素子。図 2 の 1 A の 2 倍".into(), measure: Box::new(|| bridge_drop("DB107", 1.0)), tol: Some(0.04) });
    for (i, typ, max) in [(0.1e-3, 0.22, 0.24), (1e-3, 0.29, 0.32), (10e-3, 0.35, 0.4), (30e-3, 0.41, 0.5), (100e-3, 0.52, 0.8)] {
        v.push(Row { part: "BAT54", item: format!("順方向電圧 ({} mA)", i * 1e3), ds: [None, Some(typ), Some(max)], unit: "V", at: "VF: 表の typ と max".into(), measure: Box::new(move || vf("BAT54", i)), tol: Some(0.015) });
    }
    v.push(Row { part: "BAT54", item: "全容量 (1 V)".into(), ds: [None, Some(7.6), Some(10.0)], unit: "pF", at: "CT: VR = 1 V、f = 1 MHz (表。図 4 は 8.1 pF)".into(), measure: Box::new(|| cap("BAT54", 1.0, 7.6e-12) * 1e12), tol: Some(1.2) });
    // FR107: Figure 4 at 25 C (to 2 A; the fit leaves out 5 and 10 A), the table's VF max; no capacitance figure, the table's CJ
    for (i, typ) in [(0.05, 0.6753), (0.2, 0.7876), (0.5, 0.8867), (1.0, 0.9911), (2.0, 1.1241)] {
        v.push(Row { part: "FR107", item: format!("順方向電圧 ({i} A)"), ds: [None, Some(typ), None], unit: "V", at: "図 4 の 25 °C (グラフから読んだ)".into(), measure: Box::new(move || vf("FR107", i)), tol: Some(0.03) });
    }
    v.push(Row { part: "FR107", item: "順方向電圧 (表、1 A)".into(), ds: [None, None, Some(1.3)], unit: "V", at: "VF: 表の max (パルスで測る)".into(), measure: Box::new(|| vf("FR107", 1.0)), tol: None });
    v.push(Row { part: "FR107", item: "接合容量 (4 V)".into(), ds: [None, Some(50.0), None], unit: "pF", at: "CJ: 表の typ (1 MHz。図は無い)".into(), measure: Box::new(|| cap_r("FR107", 4.0, 50e-12, 1e3) * 1e12), tol: Some(7.5) });
    // BAT85S: Figure 1 at 25 C against the table's max, Figure 4 against the table's max; BAT43: Figure 2 at 25 C against the
    // table's range and max (above 50 mA the model leaves the curve: said in the fit), Figure 4 against the table's typ
    for (i, typ, max) in [(0.1e-3, 0.2063, 0.24), (1e-3, 0.2697, 0.32), (10e-3, 0.3495, 0.4), (30e-3, 0.4193, 0.5), (100e-3, 0.5871, 0.8)] {
        v.push(Row { part: "BAT85S", item: format!("順方向電圧 ({} mA)", i * 1e3), ds: [None, Some(typ), Some(max)], unit: "V", at: "図 1 の 25 °C (グラフから読んだ) と表の max".into(), measure: Box::new(move || vf("BAT85S", i)), tol: Some(0.015) });
    }
    v.push(Row { part: "BAT85S", item: "容量 (1 V)".into(), ds: [None, Some(7.94), Some(10.0)], unit: "pF", at: "図 4 (グラフから読んだ) と表の CD の max (f = 1 MHz)".into(), measure: Box::new(|| cap("BAT85S", 1.0, 7.94e-12) * 1e12), tol: Some(1.2) });
    for (i, min, typ, max, tol) in [(2e-3, Some(0.26), 0.27, 0.33, Some(0.015)), (15e-3, None, 0.371, 0.45, Some(0.015)), (50e-3, None, 0.5319, 0.0, Some(0.02)), (200e-3, None, 0.8278, 1.0, None)] {
        v.push(Row {
            part: "BAT43",
            item: format!("順方向電圧 ({} mA)", i * 1e3),
            ds: [min, Some(typ), if max > 0.0 { Some(max) } else { None }],
            unit: "V",
            at: if tol.is_some() { "図 2 の 25 °C (グラフから読んだ) と表".into() } else { "図 2 の 25 °C と表の max (50 mA より上は曲線が曲がり、モデルは高く出る。報告だけ)".into() },
            measure: Box::new(move || vf("BAT43", i)),
            tol,
        });
    }
    v.push(Row { part: "BAT43", item: "容量 (1 V)".into(), ds: [None, Some(6.65), None], unit: "pF", at: "図 4 (グラフから読んだ)。表の CD は typ 7 pF (f = 1 MHz)".into(), measure: Box::new(|| cap("BAT43", 1.0, 6.65e-12) * 1e12), tol: Some(1.0) });
    v.push(Row { part: "SS14", item: "逆電流 (40 V)".into(), ds: [None, None, Some(0.2)], unit: "mA", at: "IR: 定格の直流電圧、TA = 25 °C (表の max。モデルは IS の分しか流れない)".into(), measure: Box::new(|| ir("SS14", 40.0) * 1e3), tol: None });
    // zeners: the table's VZ (min / nom / max at IZT), the rise of VZ from 1 mA (onsemi Figure 7's dynamic resistance
    // integrated), Zz at 5 mA (Figure 7), the table's ZZT and ZZK max, IR max, the capacitance at 0 V (Figure 9)
    // 3.14 is the 1N4728A's minimum zener voltage (V), not pi
    #[allow(clippy::type_complexity, clippy::approx_constant)]
    let zeners: [(&str, [f64; 3], f64, [f64; 2], f64, [f64; 2], f64, [f64; 2], f64); 3] = [
        ("1N4728A", [3.14, 3.3, 3.47], 76e-3, [0.5285, 1.096], 70.9, [10.0, 400.0], 100.0, [1.0, 1.0], 355.0),
        ("1N4733A", [4.85, 5.1, 5.36], 49e-3, [0.1806, 0.2445], 9.22, [7.0, 550.0], 10.0, [1.0, 1.0], 195.0),
        ("1N4742A", [11.4, 12.0, 12.6], 21e-3, [0.05517, 0.1295], 7.16, [9.0, 700.0], 5.0, [9.1, 9.1], 96.0),
    ];
    for (part, [vmin, vnom, vmax], izt, [rise5, rise20], zz5, [zzt, zzk], irmax, [vr, _], c0) in zeners {
        v.push(Row { part, item: format!("ツェナー電圧 ({} mA)", izt * 1e3), ds: [Some(vmin), Some(vnom), Some(vmax)], unit: "V", at: "VZ: 表の公称 (min〜max は個体差) と試験電流 IZT".into(), measure: Box::new(move || vz(part, izt)), tol: Some(0.01 * vnom) });
        for (i, rise) in [(5e-3, rise5), (20e-3, rise20)] {
            v.push(Row {
                part,
                item: format!("電圧の上がり (1 → {} mA)", i * 1e3),
                ds: [None, Some(rise), None],
                unit: "V",
                at: "onsemi の図 7 の動抵抗 (交流で測る) を 1 mA から積分 (グラフから読んだ。低い電圧のツェナーでは図 8 の直流の点と食い違い、モデルは両方の間)".into(),
                measure: Box::new(move || vz(part, i) - vz(part, 1e-3)),
                tol: None,
            });
        }
        // the knee's DC point (onsemi Figure 8: the typical leakage at 80 % of the nominal voltage), where it is breakdown current
        if let Some((v_knee, i_knee)) = match part {
            "1N4728A" => Some((2.64, 5.527e-3)),
            "1N4733A" => Some((4.08, 41.4e-6)),
            _ => None,
        } {
            v.push(Row {
                part,
                item: format!("膝の電圧 ({})", if i_knee >= 1e-3 { format!("{:.1} mA", i_knee * 1e3) } else { format!("{:.0} µA", i_knee * 1e6) }),
                ds: [None, Some(v_knee), None],
                unit: "V",
                at: "onsemi の図 8 (公称の 80 % の電圧で流れる電流の代表値、グラフから読んだ)".into(),
                measure: Box::new(move || vz(part, i_knee)),
                tol: Some(0.2),
            });
        }
        v.push(Row { part, item: "動抵抗 (5 mA)".into(), ds: [None, Some(zz5), None], unit: "Ω", at: "onsemi の図 7 (60 Hz。降伏の傾きが 1 つの形では、膝の柔らかさと急な立ち上がりを同時には合わせきれない)".into(), measure: Box::new(move || zz(part, 5e-3)), tol: None });
        v.push(Row { part, item: format!("動抵抗 ZZT ({} mA)", izt * 1e3), ds: [None, Some(zzt), None], unit: "Ω", at: "Vishay の表の typ (1 kHz。onsemi の表は max だけ)".into(), measure: Box::new(move || zz(part, izt)), tol: None });
        v.push(Row { part, item: "動抵抗 ZZK (1 mA)".into(), ds: [None, None, Some(zzk)], unit: "Ω", at: "表の max".into(), measure: Box::new(move || zz(part, 1e-3)), tol: None });
        v.push(Row { part, item: format!("逆電流 ({vr} V)"), ds: [None, None, Some(irmax)], unit: "µA", at: "IR: 表の max".into(), measure: Box::new(move || ir(part, vr) * 1e6), tol: None });
        v.push(Row { part, item: "接合容量 (0 V)".into(), ds: [None, Some(c0), None], unit: "pF", at: "onsemi の図 9 (グラフから読んだ。降伏の裾の電流があるので 1 kΩ 越しに測る)".into(), measure: Box::new(move || cap_r(part, 0.0, c0 * 1e-12, 1e3) * 1e12), tol: Some(0.15 * c0) });
    }
    // the zeners made from Vishay's table alone: VZ at IZT, ZZT (typ), ZZK at IZK (max), VF at 200 mA (max), IR at VR (max)
    for &(part, vnom, izt, izk, irmax, vr, zzt, zzk) in TABLE_ZENERS {
        let (izt, izk) = (izt * 1e-3, izk * 1e-3);
        v.push(Row { part, item: format!("ツェナー電圧 ({} mA)", izt * 1e3), ds: [Some(vnom * 0.95), Some(vnom), Some(vnom * 1.05)], unit: "V", at: "VZ: 表の公称 (±5 %) と試験電流 IZT1".into(), measure: Box::new(move || vz(part, izt)), tol: Some(0.01 * vnom) });
        // the 1N4729A: a slope of 10 Ohm at 69 mA would put its ZZK over the table's 400 Ohm, so it sits lower
        v.push(Row { part, item: format!("動抵抗 ZZT ({} mA)", izt * 1e3), ds: [None, Some(zzt), None], unit: "Ω", at: "表の typ (1 kHz)".into(), measure: Box::new(move || zz(part, izt)), tol: Some(if part == "1N4729A" { 0.15 } else { 0.1 } * zzt) });
        v.push(Row { part, item: format!("動抵抗 ZZK ({} mA)", izk * 1e3), ds: [None, None, Some(zzk)], unit: "Ω", at: "表の max (IZT2)".into(), measure: Box::new(move || zz(part, izk)), tol: None });
        v.push(Row { part, item: "順方向電圧 (200 mA)".into(), ds: [None, None, Some(1.2)], unit: "V", at: "VF: 絶対最大定格の表の max".into(), measure: Box::new(move || vf(part, 0.2)), tol: Some(0.02) });
        v.push(Row { part, item: format!("逆電流 ({vr} V)"), ds: [None, None, Some(irmax)], unit: "µA", at: "IR: 表の max".into(), measure: Box::new(move || ir(part, vr) * 1e6), tol: None });
    }
    // BPW34: the light current, the short-circuit current, the open-circuit voltage, the dark current, the capacitance (the table)
    v.push(Row { part: "BPW34", item: "光電流 Ira (1 mW/cm²)".into(), ds: [Some(40.0), Some(50.0), None], unit: "µA", at: "VR = 5 V (表。図 3 は光の強さに比例)".into(), measure: Box::new(|| lit("BPW34", 1.0, 5.0) * 1e6), tol: Some(5.0) });
    v.push(Row { part: "BPW34", item: "光電流 Ira (0.1 mW/cm²)".into(), ds: [None, Some(5.0), None], unit: "µA", at: "VR = 5 V (図 3、グラフから読んだ)".into(), measure: Box::new(|| lit("BPW34", 0.1, 5.0) * 1e6), tol: Some(0.5) });
    v.push(Row { part: "BPW34", item: "短絡電流 Ik (1 mW/cm²)".into(), ds: [None, Some(47.0), None], unit: "µA", at: "表 (モデルは光電流 50 µA のまま)".into(), measure: Box::new(|| lit("BPW34", 1.0, 0.0) * 1e6), tol: Some(5.0) });
    v.push(Row { part: "BPW34", item: "開放電圧 Vo (1 mW/cm²)".into(), ds: [None, Some(0.35), None], unit: "V", at: "表".into(), measure: Box::new(|| open_v("BPW34", 1.0)), tol: Some(0.02) });
    v.push(Row { part: "BPW34", item: "暗電流 Iro (10 V)".into(), ds: [None, Some(2.0), Some(30.0)], unit: "nA", at: "表 (光なし)".into(), measure: Box::new(|| lit("BPW34", 0.0, 10.0) * 1e9), tol: Some(0.5) });
    for (vr, typ, max) in [(0.0, 70.0, None), (3.0, 25.0, Some(40.0))] {
        v.push(Row { part: "BPW34", item: format!("容量 CD ({vr} V)"), ds: [None, Some(typ), max], unit: "pF", at: "表 (f = 1 MHz、光なし)".into(), measure: Box::new(move || cap("BPW34", vr, typ * 1e-12) * 1e12), tol: Some(0.15 * typ) });
    }
    v
}

/// The reverse current (A) of a photodiode lit to `ee` mW/cm² (its IRRAD pin) with `vr` volts across it (0: short circuit).
fn lit(part: &str, ee: f64, vr: f64) -> f64 {
    let a = run(&format!("new
add {part} as=D1
add V {vr} as=VR
add V {ee} as=VL
net K VR.+ D1.K
net L VL.+ D1.L
net GND VR.- VL.- D1.A
dc probe=I(VR)
"));
    answer(&a, "dc")["probes"]["I(VR)"].as_f64().unwrap().abs()
}

/// The open-circuit voltage (A to K) of a photodiode lit to `ee` mW/cm² (1 Gohm keeps the node defined).
fn open_v(part: &str, ee: f64) -> f64 {
    let a = run(&format!("new
add {part} as=D1
add V {ee} as=VL
add R 1G as=RX
net X D1.A RX.1
net L VL.+ D1.L
net GND VL.- D1.K RX.2
dc probe=V(X)
"));
    answer(&a, "dc")["probes"]["V(X)"].as_f64().unwrap()
}

fn show(v: f64) -> String {
    let a = v.abs();
    if a == 0.0 {
        "0".into()
    } else if a >= 100.0 {
        format!("{v:.1}")
    } else if a >= 1.0 {
        format!("{v:.3}")
    } else {
        format!("{v:.4}")
    }
}

/// The report as Markdown, and the rows shown on the screen (one table per part).
fn report() -> (String, Vec<(String, String, Vec<part_lib::model_checks::CheckRow>)>) {
    let mut out = String::new();
    let mut part = "";
    let mut tables: Vec<(String, String, Vec<part_lib::model_checks::CheckRow>)> = vec![];
    let rows = rows();
    let values = checks::par_map(&rows, |r| (r.measure)());
    for (r, v) in rows.iter().zip(values) {
        if r.part != part {
            part = r.part;
            tables.push((part.to_string(), source(part).to_string(), vec![]));
            out += &format!("\n## {part}\n\nデータシート: {}\n\n| 項目 | データシート (min / typ / max) | 条件・図や表 | モデル | 差 |\n|---|---|---|---|---|\n", source(part));
        }
        let ds = r.ds.iter().map(|x| x.map(show).unwrap_or_else(|| "—".into())).collect::<Vec<_>>().join(" / ");
        let target = r.ds[1].or(r.ds[2]);
        let diff = target.map(|t| if v >= t { format!("+{}", show(v - t)) } else { show(v - t) }).unwrap_or_else(|| "—".into());
        out += &format!("| {} | {ds} {u} | {} | {} {u} | {diff} |\n", r.item, r.at, show(v), u = r.unit);
        let unit = |t: String| if t == "—" { t } else { format!("{t} {}", r.unit) };
        tables.last_mut().unwrap().2.push(part_lib::model_checks::CheckRow {
            item: r.item.clone(),
            datasheet: format!("{ds} {}", r.unit),
            target: match (r.ds[1], r.ds[2]) {
                (Some(t), _) => format!("{} {}", show(t), r.unit),
                (None, Some(m)) => format!("max {} {}", show(m), r.unit),
                _ => "—".into(),
            },
            condition: r.at.clone(),
            model: unit(show(v)),
            diff: unit(diff),
            tested: r.tol.is_some(),
        });
    }
    (out, tables)
}

#[test]
fn diode_models_match_their_data_sheets() {
    let mut bad = vec![];
    let rows = rows();
    let values = checks::par_map(&rows, |r| (r.measure)());
    for (r, v) in rows.iter().zip(values) {
        let target = r.ds[1].or(r.ds[2]);
        if let (Some(t), Some(tol)) = (target, r.tol)
            && ((v - t).abs() > tol || !v.is_finite())
        {
            bad.push(format!("{} {}: model {} {}, data sheet {:?} ({})", r.part, r.item, show(v), r.unit, r.ds, r.at));
        }
    }
    assert!(bad.is_empty(), "models left their data sheets (docs/models/diodes.md):\n{}", bad.join("\n"));
}

#[test]
#[ignore]
fn write_diode_model_report() {
    let (body, tables) = report();
    checks::write(tables, "2026-11-14");
    let text = format!(
        "# 同梱のダイオードのモデルとデータシートの比べ\n\n\
         `crates/cli/tests/integration/diode_models.rs` が作る表(`cargo test -p cli --test integration -- --ignored write_diode_model_report`)。\
         方針は `docs/model-policy.md`、モデルを作るのは `ccad fit`(データシートから読んだ値は `crates/part-lib/fits/` にある)。\n\n\
         - データシートの値は、各表の上に書いたデータシートの表と、描画したグラフから読んだ(2026-11-12。1N5817・1N5819 は 2026-11-14)。グラフの読み取りは 1% ほどの誤差がある。\n\
         - モデルの値は、データシートの条件に近い回路で circuitCad のシミュレータが測ったもの。接合容量は、100 kΩ と組んだローパスの利得から求めた。\n\
         - 「差」はモデル − typ(typ が無い行は max)。合格の幅はテストの各行(順方向電圧は ±15〜20 mV、接合容量は ±15%)。逆電流は比べるだけ(モデルは IS の分しか流れない)。\n{body}"
    );
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/models/diodes.md");
    std::fs::write(&path, text).unwrap();
    println!("{body}");
}
