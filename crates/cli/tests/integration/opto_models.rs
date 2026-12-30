//! The couplers with other outputs than a triac (photorelays, gate drivers, the Darlington TLP627M) and the TLP3062, PS817,
//! TLP621 and TLP624, measured at their data sheets' conditions (docs/model-policy.md, section 5). The models come from the
//! fit files (`crates/part-lib/fits/<part>.fit.json`) by `ccad fit` (`part_lib::fit::{opto, optoout, triac}`).
//!
//! `opto_models_match_their_data_sheets` fails when a model leaves a checked value by more than its row's tolerance.
//! `cargo test -p cli --test integration -- --ignored write_opto_model_report` writes `docs/models/optocouplers.md` and the
//! tables shown next to the parts (`crates/part-lib/model_checks.json`). The times are in `sim-core/tests_parts_power.rs`.

use super::checks;
use super::common::{Flags, ccad};
use serde_json::Value;

#[derive(Clone, Copy)]
enum What {
    /// The LED's voltage at `A`.
    Led(f64),
    /// The collector current (mA) at (IF A, VCE V).
    Ic(f64, f64),
    /// VCE (V) at (IF A, IC A).
    Sat(f64, f64),
    /// The on resistance (mOhm) at (IF A, ION A, °C).
    Ron(f64, f64, f64),
    /// The open contacts' leakage (nA) at V.
    Leak(f64),
    /// VOH or VOL (V): ±15 V, 200 Ohm to the middle.
    Swing(bool),
    /// The output's current (A) from VCC or into GND with this voltage across the switch (VCC = 30 V).
    Peak(bool, f64),
    /// The supply current (mA) at 30 V with the output high or low.
    Icc(bool),
    /// The triac's on-state voltage (V) at A.
    On(f64),
}

struct Row {
    part: &'static str,
    item: &'static str,
    at: &'static str,
    what: What,
    datasheet: f64,
    unit: &'static str,
    /// The tolerance (%); 0 when it is only shown
    tol: f64,
}

fn measure(r: &Row) -> f64 {
    let p = r.part;
    let led = |i: f64| format!("add {p} as=U1\nadd I {i} as=IF\nnet L U1.A IF.+\nnet GND U1.K IF.-\n");
    let (contacts, relay) = if p == "TLP225A" { (("U1.D", "U1.S"), true) } else { (("U1.D2", "U1.D1"), p.starts_with("TLP241")) };
    let driver = p.starts_with("TLP250");
    // the LED's current for a high output, and none for a low one
    let lit = |high: bool| if high { 8e-3 } else { 0.0 };
    let (circuit, probe, scale, temp) = match r.what {
        What::Led(i) => {
            let rest = if relay { format!("net GND {} {}\n", contacts.0, contacts.1) } else if driver { "net GND U1.8 U1.5\n".into() } else if p == "TLP3062" { "net GND U1.MT1 U1.MT2\n".into() } else { "net GND U1.C U1.E\n".into() };
            (led(i) + &rest, "V(L)", 1.0, None)
        }
        What::Ic(i, v) => (led(i) + &format!("add V {v} as=VC\nnet C U1.C VC.+\nnet GND U1.E VC.-\n"), "I(VC)", -1e3, None),
        What::Sat(i, ic) => (led(i) + &format!("add I {ic} as=IC\nnet C U1.C IC.+\nnet GND U1.E IC.-\n"), "V(C)", 1.0, None),
        What::Ron(i, ion, t) => (led(i) + &format!("add I {ion} as=IO\nnet C {} IO.+\nnet GND {} IO.-\n", contacts.0, contacts.1), "V(C)", 1e3 / ion, Some(t)),
        What::Leak(v) => (led(0.0) + &format!("add V {v} as=VO\nnet C {} VO.+\nnet GND {} VO.-\n", contacts.0, contacts.1), "I(VO)", -1e9, None),
        What::Swing(h) => (led(lit(h)) + "add V 15 as=VP\nadd V 15 as=VM\nadd R 200 as=RL\nnet P U1.8 VP.+\nnet M U1.5 VM.-\nnet O U1.6 RL.1\nnet GND VP.- VM.+ RL.2\n", "V(O)", 1.0, None),
        What::Peak(h, v) => {
            let vo = if h { 30.0 - v } else { v };
            (led(lit(h)) + &format!("add V 30 as=VP\nadd V {vo} as=VO\nnet P U1.8 VP.+\nnet O U1.6 VO.+\nnet GND U1.5 VP.- VO.-\n"), "I(VO)", if h { 1.0 } else { -1.0 }, None)
        }
        What::Icc(h) => (led(lit(h)) + "add V 30 as=VP\nnet P U1.8 VP.+\nnet GND U1.5 VP.-\n", "I(VP)", -1e3, None),
        // a supply and a resistor: a zero-cross triac does not close under a current source, whose voltage has no end while it is open
        What::On(i) => (led(20e-3) + &format!("add V 10 as=VM\nadd R {} as=RL\nnet P VM.+ RL.1\nnet C U1.MT2 RL.2\nnet GND U1.MT1 VM.-\n", (10.0 - r.datasheet) / i), "V(C)", 1.0, None),
    };
    let temp = temp.map_or(String::new(), |t| format!(" temp={t}"));
    let a = ccad(&format!("new\n{circuit}dc probe={probe}{temp}\n"), Flags::default()).0;
    let v: &Value = a.iter().find(|v| v["cmd"] == "dc").unwrap_or_else(|| panic!("no dc answer: {a:?}"));
    assert_eq!(v["ok"], true, "dc failed: {v} {a:?}");
    v["probes"][probe].as_f64().unwrap_or_else(|| panic!("{v}")) * scale
}

fn rows() -> Vec<Row> {
    let r = |part, item, at, what, datasheet, unit, tol| Row { part, item, at, what, datasheet, unit, tol };
    use What::*;
    let mut v = vec![];
    for p in ["PS817", "TLP621"] {
        v.push(if p == "PS817" { r(p, "LED の順電圧 VF", "IF = 20 mA (表の typ)", Led(20e-3), 1.2, "V", 5.0) } else { r(p, "LED の順電圧 VF", "IF = 10 mA (表の typ)", Led(10e-3), 1.15, "V", 5.0) });
        v.push(r(p, "コレクタ電流", "IF = 1 mA、VCE = 5 V (CTR の図 74 %)", Ic(1e-3, 5.0), 0.74, "mA", 10.0));
        v.push(r(p, "コレクタ電流", "IF = 5 mA、VCE = 7.5 V (図)", Ic(5e-3, 7.5), 6.5, "mA", 10.0));
        v.push(r(p, "コレクタ電流", "IF = 20 mA、VCE = 3.5 V (図)", Ic(20e-3, 3.5), 23.74, "mA", 10.0));
        v.push(if p == "PS817" { r(p, "VCE(sat)", "IF = 20 mA、IC = 1 mA (表の typ)", Sat(20e-3, 1e-3), 0.1, "V", 10.0) } else { r(p, "VCE(sat)", "IF = 6.5 mA、IC = 3 mA (図)", Sat(6.5e-3, 3e-3), 0.269, "V", 10.0) });
    }
    v.extend([
        r("TLP624", "LED の順電圧 VF", "IF = 10 mA (表の typ)", Led(10e-3), 1.15, "V", 5.0),
        r("TLP624", "コレクタ電流", "IF = 0.2 mA、VCE = 8 V (図)", Ic(0.2e-3, 8.0), 0.218, "mA", 10.0),
        r("TLP624", "コレクタ電流", "IF = 0.5 mA、VCE = 8 V (図)", Ic(0.5e-3, 8.0), 1.16, "mA", 10.0),
        r("TLP624", "コレクタ電流", "IF = 1 mA、VCE = 8 V (図)", Ic(1e-3, 8.0), 3.734, "mA", 10.0),
        r("TLP624", "コレクタ電流", "IF = 5 mA、VCE = 5 V (CTR の図 625 %)", Ic(5e-3, 5.0), 31.2, "mA", 10.0),
        r("TLP624", "VCE(sat)", "IF = 1 mA、IC = 1 mA (表の typ)", Sat(1e-3, 1e-3), 0.2, "V", 10.0),
        r("TLP627M", "LED の順電圧 VF", "IF = 10 mA (表の typ)", Led(10e-3), 1.25, "V", 5.0),
        r("TLP627M", "コレクタ電流", "IF = 0.25 mA、VCE = 1.2 V (CTR の図 10476 %)", Ic(0.25e-3, 1.2), 26.19, "mA", 12.0),
        r("TLP627M", "コレクタ電流", "IF = 1 mA、VCE = 1.3 V (図)", Ic(1e-3, 1.3), 70.21, "mA", 12.0),
        r("TLP627M", "コレクタ電流", "IF = 1 mA、VCE = 1 V (表の typ 6000 %)", Ic(1e-3, 1.0), 60.0, "mA", 0.0),
        r("TLP627M", "コレクタ電流", "IF = 2 mA、VCE = 1.3 V (図)", Ic(2e-3, 1.3), 106.2, "mA", 12.0),
        r("TLP627M", "VCE(sat)", "IF = 1 mA、IC = 10 mA (図の 25 °C)", Sat(1e-3, 10e-3), 0.83, "V", 5.0),
        r("TLP627M", "VCE(sat)", "IF = 10 mA、IC = 100 mA (図の 25 °C)", Sat(10e-3, 0.1), 0.98, "V", 5.0),
        r("TLP225A", "LED の順電圧 VF", "IF = 10 mA (表の typ)", Led(10e-3), 1.15, "V", 5.0),
        r("TLP225A", "オン抵抗 RON", "IF = 10 mA、ION = 500 mA (表の typ)", Ron(10e-3, 0.5, 25.0), 800.0, "mΩ", 5.0),
        r("TLP225A", "オフのときの漏れ", "VOFF = 60 V (図の 25 °C)", Leak(60.0), 3.3, "nA", 10.0),
        r("TLP241A", "LED の順電圧 VF", "IF = 10 mA (表の typ)", Led(10e-3), 1.27, "V", 5.0),
        r("TLP241A", "オン抵抗 RON", "IF = 5 mA、ION = 2 A、25 °C (表の typ)", Ron(5e-3, 2.0, 25.0), 60.0, "mΩ", 5.0),
        r("TLP241A", "オン抵抗 RON", "85 °C (図)", Ron(5e-3, 2.0, 85.0), 83.0, "mΩ", 5.0),
        r("TLP241A", "オン抵抗 RON", "−40 °C (図)", Ron(5e-3, 2.0, -40.0), 45.0, "mΩ", 5.0),
        r("TLP241B", "LED の順電圧 VF", "IF = 10 mA (表の typ)", Led(10e-3), 1.65, "V", 5.0),
        r("TLP241B", "オン抵抗 RON", "IF = 5 mA、ION = 2 A、25 °C (表の typ)", Ron(5e-3, 2.0, 25.0), 110.0, "mΩ", 5.0),
        r("TLP241B", "オン抵抗 RON", "110 °C (図)", Ron(5e-3, 2.0, 110.0), 190.0, "mΩ", 5.0),
        r("TLP250", "LED の順電圧 VF", "IF = 10 mA (表の typ)", Led(10e-3), 1.6, "V", 5.0),
        r("TLP250", "出力の High VOH", "±15 V、RL = 200 Ω (表の typ)", Swing(true), 12.8, "V", 3.0),
        r("TLP250", "出力の Low VOL", "±15 V、RL = 200 Ω (表の typ)", Swing(false), -14.2, "V", 3.0),
        r("TLP250", "吐き出す電流 IOPH", "VCC = 30 V、V8-6 = 4 V (表の typ)", Peak(true, 4.0), 1.5, "A", 5.0),
        r("TLP250", "吸い込む電流 IOPL", "VCC = 30 V、V6-5 = 2.5 V (表の typ)", Peak(false, 2.5), 2.0, "A", 5.0),
        r("TLP250", "電源電流 ICCH", "VCC = 30 V (表の typ)", Icc(true), 7.0, "mA", 5.0),
        r("TLP250", "電源電流 ICCL", "VCC = 30 V (表の typ)", Icc(false), 7.5, "mA", 5.0),
        r("TLP250H", "LED の順電圧 VF", "IF = 10 mA (表の typ)", Led(10e-3), 1.57, "V", 5.0),
        r("TLP250H", "出力の High VOH", "±15 V、RL = 200 Ω (表の typ)", Swing(true), 13.7, "V", 3.0),
        r("TLP250H", "出力の Low VOL", "±15 V、RL = 200 Ω (表の typ)", Swing(false), -14.9, "V", 3.0),
        r("TLP250H", "吐き出す電流 IOPH", "VCC = 30 V、V8-6 = 3.5 V (表の typ)", Peak(true, 3.5), 2.2, "A", 5.0),
        r("TLP250H", "吸い込む電流 IOPL", "VCC = 30 V、V6-5 = 2.5 V (表の typ)", Peak(false, 2.5), 2.4, "A", 5.0),
        r("TLP250H", "電源電流 ICCH", "VCC = 30 V (表の typ)", Icc(true), 1.9, "mA", 5.0),
        r("TLP250H", "電源電流 ICCL", "VCC = 30 V (表の typ)", Icc(false), 1.8, "mA", 5.0),
        r("TLP3062", "LED の順電圧 VF", "IF = 10 mA (表の typ)", Led(10e-3), 1.15, "V", 5.0),
        r("TLP3062", "オンの電圧 VTM", "ITM = 100 mA (表の typ)", On(0.1), 1.7, "V", 5.0),
    ]);
    v
}

fn pct(model: f64, ds: f64) -> String {
    format!("{:+.1} %", (model / ds - 1.0) * 100.0)
}

#[test]
fn opto_models_match_their_data_sheets() {
    let rows = rows();
    let values = checks::par_map(&rows, measure);
    let bad: Vec<String> = rows
        .iter()
        .zip(&values)
        .filter(|(r, m)| r.tol > 0.0 && !((*m / r.datasheet - 1.0).abs() * 100.0 <= r.tol))
        .map(|(r, m)| format!("{} {} {}: model {m} {}, data sheet {}", r.part, r.item, r.at, r.unit, r.datasheet))
        .collect();
    assert!(bad.is_empty(), "models left their data sheets (docs/models/optocouplers.md):\n{}", bad.join("\n"));
}

#[test]
#[ignore]
fn write_opto_model_report() {
    let rows = rows();
    let values = checks::par_map(&rows, measure);
    let mut body = String::new();
    let mut tables: Vec<(String, String, Vec<part_lib::model_checks::CheckRow>)> = vec![];
    for (r, m) in rows.iter().zip(values) {
        if tables.last().is_none_or(|t| t.0 != r.part) {
            let file = part_lib::EXAMPLES.iter().find(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).is_ok_and(|d| d.name == r.part)).unwrap().0;
            let fit: Value = serde_json::from_str(&std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../part-lib/fits/{file}.fit.json"))).unwrap()).unwrap();
            let source = fit["source"].as_str().unwrap_or_default().to_string();
            body += &format!("\n## {}\n\nデータシート: {source}\n\n| 項目 | 条件・図や表 | データシート | モデル | 差 |\n|---|---|---|---|---|\n", r.part);
            tables.push((r.part.to_string(), source, vec![]));
        }
        let (tested, u) = (r.tol > 0.0, r.unit);
        let mark = if tested { "" } else { " (比べるだけ)" };
        body += &format!("| {}{mark} | {} | {:.3} {u} | {m:.3} {u} | {} |\n", r.item, r.at, r.datasheet, pct(m, r.datasheet));
        tables.last_mut().unwrap().2.push(part_lib::model_checks::CheckRow {
            item: r.item.into(),
            datasheet: format!("{:.3} {u}", r.datasheet),
            target: format!("{:.3} {u}", r.datasheet),
            condition: r.at.into(),
            model: format!("{m:.3} {u}"),
            diff: pct(m, r.datasheet),
            tested,
        });
    }
    checks::write(tables, "2026-12-30");
    let text = format!(
        "# 同梱のフォトカプラ・フォトリレー・ゲートドライバのモデルとデータシートの比べ\n\n\
         `crates/cli/tests/integration/opto_models.rs` が作る表(`cargo test -p cli --test integration -- --ignored write_opto_model_report`)。\
         方針は `docs/model-policy.md`、モデルを作るのは `ccad fit`(`kind: optocoupler`・`photodarlington`・`photorelay`・`optodriver`・`triac`、読みは `crates/part-lib/fits/` にある)。\
         PC817・LTV-817・4N35・TLP785 は `transistors.md`、MOC3021M は `triacs.md`。\n\n\
         - モデルの値は circuitCad の動作点で測った値。合格の幅は順電圧・オン抵抗・ドライバの電流が ±5 %、フォトカプラの電流が ±10 % (ダーリントンは ±12 %)、VOH・VOL が ±3 %。\n\
         - オン・オフの時間、伝達遅延、UVLO、ゼロクロスは `crates/sim-core/src/tests_parts_power.rs` が過渡解析で確かめる。\n{body}"
    );
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/models/optocouplers.md");
    std::fs::write(&path, text).unwrap();
    println!("{body}");
}
