//! The bundled triacs (BT136 to 139, BTA16), thyristors (BT151, BT169D) and phototriac coupler (MOC3021M) measured at their data sheets' conditions, next to the
//! tables' typ values and the points read off their figures (docs/model-policy.md, section 5). The models are built from the
//! fit files (`crates/part-lib/fits/<part>.fit.json`, `kind: triac`) by `ccad fit` (`part_lib::fit::triac`).
//!
//! `triac_models_match_their_data_sheets` fails when a model leaves a value by more than 5 %.
//! `cargo test -p cli --test integration -- --ignored write_triac_model_report` writes `docs/models/triacs.md` and the tables
//! shown next to the parts (`crates/part-lib/model_checks.json`).

use super::checks;
use super::common::{Flags, ccad};
use serde_json::Value;

#[derive(Clone, Copy)]
enum What {
    /// The on-state voltage (V) with `amps` from MT2 to MT1, triggered.
    On(f64),
    /// The gate's voltage (V) at `amps` into it (BT136).
    Gate(f64),
    /// The LED's forward voltage (V) at `amps` (MOC3021M).
    Led(f64),
}

struct Row {
    part: &'static str,
    item: &'static str,
    at: &'static str,
    what: What,
    datasheet: f64,
    /// Checked (5 %); otherwise shown only
    tested: bool,
}

/// The LED current (A) the table guarantees each coupler closes at (IFT max).
fn ift(part: &str) -> f64 {
    match part {
        "MOC3020M" => 30e-3,
        "MOC3010M" | "MOC3021M" => 15e-3,
        "MOC3011M" | "MOC3022M" => 10e-3,
        "MOC3012M" | "MOC3023M" => 5e-3,
        _ => unreachable!("{part}"),
    }
}

/// The pins the main current enters and leaves by: a triac's MT2 and MT1, a thyristor's anode and cathode.
fn terminals(part: &str) -> (&'static str, &'static str) {
    if matches!(part, "BT151-500R" | "BT169D") { ("A", "K") } else { ("MT2", "MT1") }
}

/// The operating point's voltage of `probe`. ccad's current source pulls its current in at its − pin and pushes it out of its + pin.
fn measure(r: &Row) -> f64 {
    let c = match (r.part, r.what) {
        (p, What::On(i)) if p.starts_with("BT") => {
            let ((t2, t1), ig) = (terminals(p), if p.starts_with("BTA") { "150m" } else { "20m" });
            format!("add {p} as=Q1\nadd I {i} as=IM\nadd I {ig} as=IG\nnet A Q1.{t2} IM.+\nnet G Q1.G IG.+\nnet GND Q1.{t1} IM.- IG.-\n")
        }
        (p, What::Gate(i)) => {
            let (t2, t1) = terminals(p);
            format!("add {p} as=Q1\nadd I {i} as=IG\nadd R 1k as=RL\nnet A Q1.{t2} RL.1\nnet G Q1.G IG.+\nnet GND Q1.{t1} IG.- RL.2\n")
        }
        (p, What::On(i)) => format!("add {p} as=U1\nadd I {i} as=IM\nadd I {} as=IF\nnet A U1.MT2 IM.+\nnet L U1.A IF.+\nnet GND U1.MT1 IM.- IF.- U1.K\n", ift(p)),
        (p, What::Led(i)) => format!("add {p} as=U1\nadd I {i} as=IF\nnet L U1.A IF.+\nnet GND U1.K IF.- U1.MT1 U1.MT2\n"),
    };
    let probe = match r.what {
        What::On(_) => "V(A)",
        What::Gate(_) => "V(G)",
        What::Led(_) => "V(L)",
    };
    let a = ccad(&format!("new\n{c}dc probe={probe}\n"), Flags::default()).0;
    let v: &Value = a.iter().find(|v| v["cmd"] == "dc").unwrap_or_else(|| panic!("no dc answer: {a:?}"));
    assert_eq!(v["ok"], true, "dc failed: {v}");
    v["probes"][probe].as_f64().unwrap()
}

fn rows() -> Vec<Row> {
    let r = |part, item, at, what, datasheet, tested| Row { part, item, at, what, datasheet, tested };
    let mut v = vec![
        r("BT136-600E", "オンの電圧 VT", "IT = 5 A (表 6)", What::On(5.0), 1.4, true),
        r("BT136-600E", "オンの電圧 VT", "IT = 2 A (図 10 の 25 °C max から)", What::On(2.0), 1.22, true),
        r("BT136-600E", "ゲートトリガ電圧 VGT", "IG = IGT 2.5 mA (表 6)", What::Gate(2.5e-3), 0.7, true),
        r("BT137-600E", "オンの電圧 VT", "IT = 10 A (表 7)", What::On(10.0), 1.3, true),
        r("BT137-600E", "オンの電圧 VT", "IT = 3 A (図 10 の 25 °C max から)", What::On(3.0), 1.049, true),
        r("BT138-600E", "オンの電圧 VT", "IT = 15 A (表 7)", What::On(15.0), 1.4, true),
        r("BT138-600E", "オンの電圧 VT", "IT = 4 A (図 10 の 25 °C max から)", What::On(4.0), 1.195, true),
        r("BT139-600E", "オンの電圧 VT", "IT = 20 A (表 7)", What::On(20.0), 1.2, true),
        r("BT139-600E", "オンの電圧 VT", "IT = 5 A (図 10 の 25 °C max から)", What::On(5.0), 0.964, true),
        r("BTA16-600B", "オンの電圧 VT (最大)", "IT = 22.5 A (表 2)", What::On(22.5), 1.55, true),
        r("BTA16-600B", "オンの電圧 VT (最大)", "IT = 10 A (図 6)", What::On(10.0), 1.344, true),
        r("BTA16-600B", "オンの電圧 VT (最大)", "IT = 5 A (図 6)", What::On(5.0), 1.258, true),
        r("BT151-500R", "オンの電圧 VT", "IT = 23 A (表 6)", What::On(23.0), 1.4, true),
        r("BT151-500R", "オンの電圧 VT", "IT = 5 A (図 10 の 25 °C max から)", What::On(5.0), 0.937, true),
        r("BT151-500R", "ゲートトリガ電圧 VGT", "IG = IGT 2 mA (表 6)", What::Gate(2e-3), 0.6, true),
        r("BT169D", "オンの電圧 VT", "IT = 1.2 A (表 7)", What::On(1.2), 1.25, true),
        r("BT169D", "オンの電圧 VT", "IT = 0.3 A (図 10 の 25 °C max から)", What::On(0.3), 0.963, true),
        r("BT169D", "ゲートトリガ電圧 VGT", "IG = 0.2 mA (表 7)", What::Gate(0.2e-3), 0.5, true),
        r("MOC3021M", "オンの電圧 VTM", "ITM = 100 mA (表)", What::On(0.1), 1.8, true),
        r("MOC3021M", "オンの電圧 VTM", "ITM = 600 mA (図 3)", What::On(0.6), 2.94, true),
        r("MOC3021M", "LED の順電圧 VF", "IF = 1 mA (図 2)", What::Led(1e-3), 1.07, true),
        r("MOC3021M", "LED の順電圧 VF", "IF = 10 mA (図 2)", What::Led(10e-3), 1.2, true),
        r("MOC3021M", "LED の順電圧 VF", "IF = 10 mA (表の typ)", What::Led(10e-3), 1.15, false),
        r("MOC3021M", "LED の順電圧 VF", "IF = 100 mA (図 2)", What::Led(0.1), 1.59, true),
    ];
    // its siblings: one table and the same figures; closed at each one's own IFT max
    for p in ["MOC3010M", "MOC3011M", "MOC3012M", "MOC3020M", "MOC3022M", "MOC3023M"] {
        v.push(r(p, "オンの電圧 VTM", "ITM = 100 mA、IF = IFT の max (表)", What::On(0.1), 1.8, true));
        v.push(r(p, "LED の順電圧 VF", "IF = 10 mA (図 2)", What::Led(10e-3), 1.2, true));
    }
    v
}

fn pct(model: f64, ds: f64) -> String {
    format!("{:+.1} %", (model / ds - 1.0) * 100.0)
}

#[test]
fn triac_models_match_their_data_sheets() {
    let rows = rows();
    let values = checks::par_map(&rows, measure);
    let bad: Vec<String> = rows
        .iter()
        .zip(&values)
        .filter(|(r, m)| r.tested && (*m / r.datasheet - 1.0).abs() > 0.05)
        .map(|(r, m)| format!("{} {} {}: model {m} V, data sheet {}", r.part, r.item, r.at, r.datasheet))
        .collect();
    assert!(bad.is_empty(), "models left their data sheets (docs/models/triacs.md):\n{}", bad.join("\n"));
}

#[test]
#[ignore]
fn write_triac_model_report() {
    let rows = rows();
    let values = checks::par_map(&rows, measure);
    let mut body = String::new();
    let mut tables: Vec<(String, String, Vec<part_lib::model_checks::CheckRow>)> = vec![];
    for (r, m) in rows.iter().zip(values) {
        if tables.last().is_none_or(|t| t.0 != r.part) {
            let def = part_lib::EXAMPLES.iter().filter_map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).ok()).find(|d| d.name == r.part).unwrap();
            let source = def.sim.and_then(|s| s.origin).map(|o| o.source).unwrap_or_default();
            body += &format!("\n## {}\n\nデータシート: {source}\n\n| 項目 | 条件・図や表 | データシート | モデル | 差 |\n|---|---|---|---|---|\n", r.part);
            tables.push((r.part.to_string(), source, vec![]));
        }
        let mark = if r.tested { "" } else { " (比べるだけ)" };
        body += &format!("| {}{mark} | {} | {:.3} V | {m:.3} V | {} |\n", r.item, r.at, r.datasheet, pct(m, r.datasheet));
        tables.last_mut().unwrap().2.push(part_lib::model_checks::CheckRow {
            item: r.item.into(),
            datasheet: format!("{:.3} V", r.datasheet),
            target: format!("{:.3} V", r.datasheet),
            condition: r.at.into(),
            model: format!("{m:.3} V"),
            diff: pct(m, r.datasheet),
            tested: r.tested,
        });
    }
    checks::write(tables, "2026-12-31");
    let text = format!(
        "# 同梱のトライアック・サイリスタとフォトトライアックカプラのモデルとデータシートの比べ\n\n\
         `crates/cli/tests/integration/triac_models.rs` が作る表(`cargo test -p cli --test integration -- --ignored write_triac_model_report`)。\
         方針は `docs/model-policy.md`、モデルを作るのは `ccad fit`(`kind: triac`、読みは `crates/part-lib/fits/` にある)。\n\n\
         - モデルの値は、ゲートに 20 mA (BTA16 は 150 mA、MOC30xxM は LED に IFT の max) 流して点けたまま、MT2 から MT1 へ (サイリスタは A から K へ) 電流を流して circuitCad の動作点で測った電圧。\n\
         - 合格の幅は ±5 %。図と表で値の違うものは、図に合わせ、表の値は比べるだけ。\n\
         - 点く・消える (トリガー・保持電流・交流のゼロで消える) は `crates/sim-core/src/tests_parts_power.rs` が過渡解析で確かめる。\n{body}"
    );
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/models/triacs.md");
    std::fs::write(&path, text).unwrap();
    println!("{body}");
}
