//! The bundled motor drivers (DRV8833, L298N, TB6612FNG) measured at their data sheets' conditions, next to the tables' typ values
//! (docs/model-policy.md, section 5). The models are built from the fit files (`crates/part-lib/fits/<part>.fit.json`,
//! `kind: hbridge`) by `ccad fit` (`part_lib::fit::hbridge`); here the simulator measures the parts as placed: the switches'
//! drops with a current through one output, and the supply currents.
//!
//! `motor_models_match_their_data_sheets` fails when a model leaves a value by more than 5 %.
//! `cargo test -p cli --test integration -- --ignored write_motor_model_report` writes `docs/models/motor_drivers.md` and the
//! tables shown next to the parts (`crates/part-lib/model_checks.json`).

use super::checks;
use super::common::{Flags, ccad};
use serde_json::Value;

/// The operating point's value of `probe` in a circuit.
fn dc(circuit: &str, probe: &str) -> f64 {
    let a = ccad(&format!("new\n{circuit}dc probe={probe}\n"), Flags::default()).0;
    let v: &Value = a.iter().find(|v| v["cmd"] == "dc").unwrap_or_else(|| panic!("no dc answer: {a:?}"));
    assert_eq!(v["ok"], true, "dc failed: {v}");
    v["probes"][probe].as_f64().unwrap_or_else(|| panic!("no {probe}: {v}"))
}

#[derive(Clone, Copy)]
enum What {
    /// The upper switch's drop (V) with `amps` out of the first output, driven high.
    High(f64),
    /// The lower switch's drop (V) with `amps` into the second output, driven low.
    Low(f64),
    /// The motor supply's current (A), the bridges driven but unloaded (`sleep`: the enable off)
    Supply { sleep: bool },
    /// The logic supply's current (A)
    Logic,
    /// The upper and the lower switch's drops together (V) with `amps` through the bridge (a table that gives only their sum)
    Both(f64),
}

#[derive(Clone, Copy)]
struct Row {
    part: &'static str,
    item: &'static str,
    at: &'static str,
    what: What,
    datasheet: f64,
    unit: &'static str,
    scale: f64,
}

/// Each part's circuit: its supply, its logic, and bridge A's inputs set to drive OUT1 high and OUT2 low.
fn circuit(part: &str, what: What) -> (String, String) {
    let (base, out1, out2, sense, vm) = match part {
        "DRV8833" => (
            format!(
                "add DRV8833 as=U1\nadd V 5 as=VM\nadd V 3.3 as=VL\nnet VM VM.+ U1.VM\nnet GND VM.- VL.- U1.GND U1.AIN2 U1.BIN1 U1.BIN2 U1.AISEN U1.BISEN\nnet L VL.+ U1.AIN1 {}\n",
                if matches!(what, What::Supply { sleep: true }) { "" } else { "U1.nSLEEP" }
            ),
            "U1.AOUT1",
            "U1.AOUT2",
            "GND",
            "VM",
        ),
        "L298N" => (
            "add L298N as=U1\nadd V 42 as=VM\nadd V 5 as=VL\nnet VM VM.+ U1.VS\nnet GND VM.- VL.- U1.GND U1.IN1 U1.IN2 U1.IN3 U1.IN4 U1.ENB U1.SENSE_A U1.SENSE_B\nnet L VL.+ U1.VSS U1.ENA\n"
                .to_string(),
            "U1.OUT1",
            "U1.OUT2",
            "GND",
            "VM",
        ),
        "TB6612FNG" => (
            format!(
                "add TB6612FNG as=U1
add V 5 as=VM
add V 3 as=VL
add V 3 as=VC
net VM VM.+ U1.VM1 U1.VM2 U1.VM3
net GND VM.- VL.- VC.- U1.GND U1.PGND1 U1.PGND2 U1.AIN2 U1.BIN1 U1.BIN2 U1.PWMB
net C VC.+ U1.VCC
net L VL.+ U1.AIN1 U1.PWMA {}
",
                if matches!(what, What::Supply { sleep: true }) { "" } else { "U1.STBY" }
            ),
            "U1.AO1",
            "U1.AO2",
            "GND",
            "VM",
        ),
        _ => unreachable!(),
    };
    // the L298's table drives IN1 high for the upper switch, IN2 low for the lower: IN1 = H, IN2 = L
    let base = if part == "L298N" && matches!(what, What::High(_) | What::Low(_)) { base.replace(" U1.IN1 ", " ").replace("U1.ENA", "U1.ENA U1.IN1") } else { base };
    // ccad's current source pulls its current in at its − pin and pushes it out of its + pin
    match what {
        What::High(i) => (format!("{base}add I {i} as=IL\nnet O {out1} IL.-\nnet GND IL.+\n"), format!("V({vm},O)")),
        What::Low(i) => (format!("{base}add I {i} as=IL\nnet O {out2} IL.+\nnet {vm} IL.-\n"), format!("V(O,{sense})")),
        What::Supply { .. } => (base, format!("I({vm})")),
        What::Logic if part == "TB6612FNG" => (base, "I(VC)".into()),
        What::Logic => (base, "I(VL)".into()),
        What::Both(_) => unreachable!("measured as High + Low"),
    }
}

fn rows() -> Vec<Row> {
    let r = |part, item, at, what, datasheet, unit, scale| Row { part, item, at, what, datasheet, unit, scale };
    vec![
        r("DRV8833", "上側のオン抵抗 RDS(ON)", "VM = 5 V、IO = 500 mA (表 7.5)", What::High(0.5), 200.0, "mΩ", 1e3 / 0.5),
        r("DRV8833", "下側のオン抵抗 RDS(ON)", "VM = 5 V、IO = 500 mA (表 7.5)", What::Low(0.5), 160.0, "mΩ", 1e3 / 0.5),
        r("DRV8833", "動作中の電源電流 IVM", "VM = 5 V、入力 0 V (表 7.5)", What::Supply { sleep: false }, 1.7, "mA", 1e3),
        r("DRV8833", "スリープの電源電流 IVMQ", "VM = 5 V、nSLEEP = 0 V (表 7.5)", What::Supply { sleep: true }, 1.6, "µA", 1e6),
        r("L298N", "上側の飽和電圧 VCEsat(H)", "IL = 1 A (表 5)", What::High(1.0), 1.35, "V", 1.0),
        r("L298N", "上側の飽和電圧 VCEsat(H)", "IL = 2 A (表 5)", What::High(2.0), 2.0, "V", 1.0),
        r("L298N", "下側の飽和電圧 VCEsat(L)", "IL = 1 A (表 5)", What::Low(1.0), 1.2, "V", 1.0),
        r("L298N", "下側の飽和電圧 VCEsat(L)", "IL = 2 A (表 5)", What::Low(2.0), 1.7, "V", 1.0),
        r("L298N", "VS の電流 IS", "Ven = H、Vi = L (表 5)", What::Supply { sleep: false }, 13.0, "mA", 1e3),
        r("L298N", "VSS の電流 ISS", "Ven = H、Vi = L (表 5)", What::Logic, 24.0, "mA", 1e3),
        r("TB6612FNG", "出力の飽和電圧 Vsat(U+L)", "VM = 5 V、IO = 1 A (電気的特性)", What::Both(1.0), 0.5, "V", 1.0),
        r("TB6612FNG", "出力の飽和電圧 Vsat(U+L)", "VM = 5 V、IO = 0.3 A (電気的特性)", What::Both(0.3), 0.15, "V", 1.0),
        r("TB6612FNG", "Vcc の電流 ICC", "Vcc = 3 V、STBY = Vcc (電気的特性)", What::Logic, 1.1, "mA", 1e3),
        r("TB6612FNG", "待機の VM の電流 IM(STB)", "VM = 5 V、STBY = 0 V (最大)", What::Supply { sleep: true }, 1.0, "µA", 1e6),
    ]
}

fn measure(r: &Row) -> f64 {
    if let What::Both(i) = r.what {
        let one = |what| Row { what, ..*r };
        return measure(&one(What::High(i))) + measure(&one(What::Low(i)));
    }
    let (c, probe) = circuit(r.part, r.what);
    dc(&c, &probe).abs() * r.scale
}

fn show(v: f64) -> String {
    if v.abs() >= 100.0 { format!("{v:.0}") } else if v.abs() >= 10.0 { format!("{v:.1}") } else { format!("{v:.3}") }
}

fn pct(model: f64, ds: f64) -> String {
    format!("{:+.1} %", (model / ds - 1.0) * 100.0)
}

#[test]
fn motor_models_match_their_data_sheets() {
    let rows = rows();
    let values = checks::par_map(&rows, measure);
    let bad: Vec<String> = rows
        .iter()
        .zip(&values)
        .filter(|(r, m)| (*m / r.datasheet - 1.0).abs() > 0.05)
        .map(|(r, m)| format!("{} {} {}: model {m} {}, data sheet {}", r.part, r.item, r.at, r.unit, r.datasheet))
        .collect();
    assert!(bad.is_empty(), "models left their data sheets (docs/models/motor_drivers.md):\n{}", bad.join("\n"));
}

#[test]
#[ignore]
fn write_motor_model_report() {
    let rows = rows();
    let values = checks::par_map(&rows, measure);
    let mut body = String::new();
    let mut tables: Vec<(String, String, Vec<part_lib::model_checks::CheckRow>)> = vec![];
    for (r, m) in rows.iter().zip(values) {
        if tables.last().is_none_or(|t| t.0 != r.part) {
            let file = part_lib::EXAMPLES.iter().find(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).is_ok_and(|d| d.name == r.part)).unwrap().0;
            let fit: Value = serde_json::from_str(&std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../part-lib/fits/{file}.fit.json"))).unwrap()).unwrap();
            let source = fit["source"].as_str().unwrap_or_default().to_string();
            body += &format!("\n## {}\n\nデータシート: {source}\n\n| 項目 | 条件 | データシート | モデル | 差 |\n|---|---|---|---|---|\n", r.part);
            tables.push((r.part.to_string(), source, vec![]));
        }
        body += &format!("| {} | {} | {} {u} | {} {u} | {} |\n", r.item, r.at, show(r.datasheet), show(m), pct(m, r.datasheet), u = r.unit);
        tables.last_mut().unwrap().2.push(part_lib::model_checks::CheckRow {
            item: r.item.into(),
            datasheet: format!("{} {}", show(r.datasheet), r.unit),
            target: format!("{} {}", show(r.datasheet), r.unit),
            condition: r.at.into(),
            model: format!("{} {}", show(m), r.unit),
            diff: pct(m, r.datasheet),
            tested: true,
        });
    }
    checks::write(tables, "2026-12-06");
    let text = format!(
        "# 同梱のモータードライバのモデルとデータシートの比べ\n\n\
         `crates/cli/tests/integration/motor_models.rs` が作る表(`cargo test -p cli --test integration -- --ignored write_motor_model_report`)。\
         方針は `docs/model-policy.md`、モデルを作るのは `ccad fit`(`kind: hbridge`、読みは `crates/part-lib/fits/` にある)。\n\n\
         - モデルの値は、ブリッジ A を正転 (OUT1 = H、OUT2 = L) にして、OUT1 から GND へ・電源から OUT2 へ電流を流し、circuitCad の動作点で測ったスイッチの電圧降下と電源の電流。\n\
         - TB6612FNG の表は上と下の飽和電圧の和 Vsat(U+L) だけなので、上と下を別々に測って足す。待機の電流は表の最大値 (モデルはそれに合わせた)。
\
         - 合格の幅は ±5 %。\n\
         - 真理値表・スリープ・低電圧の停止・電流のチョッピング (DRV8833) は `crates/sim-core/src/tests_parts_power.rs` が過渡解析で確かめる。\n{body}"
    );
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/models/motor_drivers.md");
    std::fs::write(&path, text).unwrap();
    println!("{body}");
}
