//! The bundled ferrite beads (the BLM18PG and BLM18AG series) and common-mode chokes (DLW21SN900SQ2, 744232090, 744821110)
//! measured with an AC current source, next to the impedance curves read off their data sheets (docs/model-policy.md,
//! section 5). The readings of a choke are its fit file's (`crates/part-lib/fits/<part>.fit.json`, `kind: cmchoke`), a
//! bead's its series' row (`crates/part-lib/beads/*.bead.json`, the same shape through `part_lib::bead`): the models are
//! written from them by the bead and choke fits (`part_lib::fit::emi`), and here the simulator measures the parts as placed.
//!
//! `emi_models_match_their_data_sheets` fails when a model leaves a reading by more than 25 %.
//! `cargo test -p cli --test integration -- --ignored write_emi_model_report` writes `docs/models/emi.md` and the tables
//! shown next to the parts (`crates/part-lib/model_checks.json`).

use super::checks;
use super::common::{Flags, ccad};
use serde_json::Value;
use std::f64::consts::PI;

/// The beads of the bundled series and the chokes.
fn parts() -> Vec<&'static str> {
    let beads = part_lib::bead::Series::bundled().into_iter().flat_map(|s| s.rows.into_iter().map(|r| &*r.part.leak()));
    beads.chain(["DLW21SN900SQ2", "744232090", "744821110"]).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    /// A two-lead part (a bead).
    Two,
    /// A choke's two lines side by side: A1 and B1 together, A2 and B2 together.
    Common,
    /// Out on one line and back on the other: in at A1, out at B1, A2 joined to B2.
    Differential,
}

/// The impedance (re, im) of `part` at `f` Hz, measured with 1 A AC into it.
fn impedance(part: &str, mode: Mode, f: f64) -> (f64, f64) {
    let nets = match mode {
        Mode::Two => "net A I1.- L1.1\nnet GND I1.+ L1.2\n",
        Mode::Common => "net A I1.- L1.A1 L1.B1\nnet GND I1.+ L1.A2 L1.B2\n",
        Mode::Differential => "net A I1.- L1.A1\nnet GND I1.+ L1.B1\nnet X L1.A2 L1.B2\n",
    };
    let a = ccad(&format!("new\nadd {part} as=L1\nadd I 1 as=I1\nvalue I1 DC 0 AC 1\n{nets}ac {f} {f} ppd=1 probe=V(A)\n"), Flags::default()).0;
    let v: &Value = a.iter().find(|v| v["cmd"] == "ac").unwrap_or_else(|| panic!("no ac answer: {a:?}"));
    assert_eq!(v["ok"], true, "ac failed: {v}");
    let s = &v["signals"]["V(A)"]["start"];
    let (mag, ph) = (10f64.powf(s["db"].as_f64().unwrap() / 20.0), s["phase_deg"].as_f64().unwrap().to_radians());
    // the source pushes the current out of A's side: V(A) = −Z · 1 A
    (-mag * ph.cos(), -mag * ph.sin())
}

#[derive(Clone, Copy)]
enum What {
    /// |Z| (Ω)
    Abs,
    /// The resistive part (Ω)
    Re,
    /// The loss (dB, positive) in series between two ports of this impedance (S21)
    Loss(f64),
    /// The inductance (µH): the reactance over ω
    MicroHenry,
}

struct Row {
    part: &'static str,
    item: String,
    at: String,
    mode: Mode,
    what: What,
    /// Hz
    f: f64,
    datasheet: f64,
    unit: &'static str,
    /// Checked against the reading (25 %); otherwise shown only
    tested: bool,
}

fn freq(f: f64) -> String {
    let g = |x: f64| format!("{}", (x * 1000.0).round() / 1000.0);
    if f >= 1e9 {
        format!("{} GHz", g(f / 1e9))
    } else if f >= 1e6 {
        format!("{} MHz", g(f / 1e6))
    } else {
        format!("{} kHz", g(f / 1e3))
    }
}

fn fit_file(part: &str) -> Value {
    if let Some((series, row)) = part_lib::bead::Series::find(part) {
        let b = series.spec(&row);
        let pts = |v: &[[f64; 2]]| serde_json::json!(v);
        let t = b.z_table.as_ref().unwrap();
        return serde_json::json!({"kind": "bead", "source": b.common.source, "impedance": {"at": b.impedance.at, "points": pts(&b.impedance.points), "r": pts(&b.impedance.r)}, "z_table": {"value": t.value, "f": t.f, "note": t.note}});
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../part-lib/fits/{part}.fit.json"));
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

fn points(v: &Value) -> Vec<(f64, f64)> {
    v.as_array().map_or(vec![], |a| a.iter().map(|p| (p[0].as_f64().unwrap() * 1e6, p[1].as_f64().unwrap())).collect())
}

/// The model's value for a row.
fn measure(r: &Row) -> f64 {
    let (re, im) = impedance(r.part, r.mode, r.f);
    match r.what {
        What::Abs => re.hypot(im),
        What::Re => re,
        What::Loss(z0) => 20.0 * ((2.0 * z0 + re).hypot(im) / (2.0 * z0)).log10(),
        What::MicroHenry => im / (2.0 * PI * r.f) * 1e6,
    }
}

fn rows() -> Vec<Row> {
    let mut v = vec![];
    for part in parts() {
        let fit = fit_file(part);
        let curves: Vec<(&str, Mode, &Value)> = if fit["kind"] == "bead" {
            vec![("", Mode::Two, &fit["impedance"])]
        } else {
            vec![("コモンモード ", Mode::Common, &fit["cm"]), ("ディファレンシャルモード ", Mode::Differential, &fit["dm"])]
        };
        for (name, mode, c) in curves {
            let fig = c["at"].as_str().unwrap_or_default();
            for (f, y) in points(&c["points"]) {
                match c["s21_ref"].as_f64() {
                    Some(z0) => v.push(Row { part, item: format!("{}の減衰", name.trim_end()), at: format!("{} ({fig})", freq(f)), mode, what: What::Loss(z0), f, datasheet: -y, unit: "dB", tested: true }),
                    None => v.push(Row { part, item: format!("{name}|Z|"), at: format!("{} ({fig})", freq(f)), mode, what: What::Abs, f, datasheet: y, unit: "Ω", tested: true }),
                }
            }
            // the resistive part: a small part of |Z| (under a tenth) is shown only, as in the fit
            let abs: Vec<(f64, f64)> = points(&c["points"]);
            for (f, r) in points(&c["r"]) {
                let z = abs.iter().find(|p| p.0 == f).map_or(f64::MAX, |p| p.1);
                v.push(Row { part, item: format!("{name}R"), at: format!("{} ({fig})", freq(f)), mode, what: What::Re, f, datasheet: r, unit: "Ω", tested: r >= 0.1 * z });
            }
        }
        let table = |key: &str| fit[key].is_object().then(|| (fit[key]["value"].as_f64().unwrap(), fit[key]["f"].as_f64().unwrap(), fit[key]["note"].as_str().unwrap_or_default().to_string()));
        let mode = if fit["kind"] == "bead" { Mode::Two } else { Mode::Common };
        if let Some((z, f, note)) = table("z_table") {
            let item = if mode == Mode::Two { "|Z| (表の値)" } else { "コモンモード |Z| (表の値)" };
            v.push(Row { part, item: item.into(), at: format!("{} ({note})", freq(f)), mode, what: What::Abs, f, datasheet: z, unit: "Ω", tested: false });
        }
        if let Some((l, f, note)) = table("l_table") {
            v.push(Row { part, item: "コモンモードのインダクタンス (表の値)".into(), at: format!("{} ({note})", freq(f)), mode, what: What::MicroHenry, f, datasheet: l * 1e6, unit: "µH", tested: false });
        }
    }
    v
}

fn show(v: f64) -> String {
    if v.abs() >= 100.0 { format!("{v:.0}") } else if v.abs() >= 10.0 { format!("{v:.1}") } else if v.abs() >= 1.0 { format!("{v:.2}") } else { format!("{v:.3}") }
}

fn pct(model: f64, ds: f64) -> String {
    format!("{:+.1} %", (model / ds - 1.0) * 100.0)
}

#[test]
fn emi_models_match_their_data_sheets() {
    let rows = rows();
    let values = checks::par_map(&rows, measure);
    let bad: Vec<String> = rows
        .iter()
        .zip(&values)
        .filter(|(r, m)| r.tested && (*m / r.datasheet - 1.0).abs() > 0.25)
        .map(|(r, m)| format!("{} {} {}: model {m} {}, data sheet {}", r.part, r.item, r.at, r.unit, r.datasheet))
        .collect();
    assert!(bad.is_empty(), "models left their data sheets (docs/models/emi.md):\n{}", bad.join("\n"));
    // the choke's two modes are apart: the common mode far above the differential at the same frequency (DLW21SN900SQ2, 100 MHz)
    let (c, d) = (impedance("DLW21SN900SQ2", Mode::Common, 1e8), impedance("DLW21SN900SQ2", Mode::Differential, 1e8));
    assert!(c.0.hypot(c.1) > 10.0 * d.0.hypot(d.1), "common {c:?}, differential {d:?}");
}

#[test]
#[ignore]
fn write_emi_model_report() {
    let rows = rows();
    let values = checks::par_map(&rows, measure);
    let mut body = String::new();
    let mut tables: Vec<(String, String, Vec<part_lib::model_checks::CheckRow>)> = vec![];
    for (r, m) in rows.iter().zip(values) {
        if tables.last().is_none_or(|t| t.0 != r.part) {
            let fit = fit_file(r.part);
            let source = fit["source"].as_str().unwrap_or_default().to_string();
            let name = part_lib::EXAMPLES.iter().filter_map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).ok()).find(|d| d.name == r.part).map(|d| d.name).unwrap();
            body += &format!("\n## {name}\n\nデータシート: {source}\n\n| 項目 | 条件・図や表 | データシート | モデル | 差 |\n|---|---|---|---|---|\n");
            tables.push((r.part.to_string(), source, vec![]));
        }
        let mark = if r.tested { "" } else { " (比べるだけ)" };
        // a table cell's own bars (|Z|) are written \|
        let esc = |t: &str| t.replace('|', "\\|");
        body += &format!("| {}{mark} | {} | {} {u} | {} {u} | {} |\n", esc(&r.item), esc(&r.at), show(r.datasheet), show(m), pct(m, r.datasheet), u = r.unit);
        tables.last_mut().unwrap().2.push(part_lib::model_checks::CheckRow {
            item: r.item.clone(),
            datasheet: format!("{} {}", show(r.datasheet), r.unit),
            target: format!("{} {}", show(r.datasheet), r.unit),
            condition: r.at.clone(),
            model: format!("{} {}", show(m), r.unit),
            diff: pct(m, r.datasheet),
            tested: r.tested,
        });
    }
    checks::write(tables, "2026-12-06");
    let text = format!(
        "# 同梱のフェライトビーズとコモンモードチョークのモデルとデータシートの比べ\n\n\
         `crates/cli/tests/integration/emi_models.rs` が作る表(`cargo test -p cli --test integration -- --ignored write_emi_model_report`)。\
         方針は `docs/model-policy.md`、モデルを作るのは `ccad fit`(`kind: bead` と `cmchoke`。チョークの曲線の読みは `crates/part-lib/fits/`、ビーズはシリーズの表 `crates/part-lib/beads/` にある)。\n\n\
         - モデルの値は、部品に 1 A の交流の電流を流して circuitCad の AC 解析で測ったインピーダンス。\n\
         - コモンモードは 2 本の線を並べて (A1 と B1、A2 と B2 をつなぐ)、ディファレンシャルモードは片方の線で行ってもう片方で戻る (A2 と B2 をつなぐ) つなぎ方。\n\
         - 減衰 (dB) は、部品を 2 つのポートの間に直列に入れたときの S21 (差動は 100 Ω のポート) を正の dB にしたもの。\n\
         - 合格の幅は ±25 %。R が |Z| の 1 割より小さい点と、表の値 (曲線の読みと別の値) は比べるだけ。\n{body}"
    );
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/models/emi.md");
    std::fs::write(&path, text).unwrap();
    println!("{body}");
}
