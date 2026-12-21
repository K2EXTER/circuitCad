//! The bundled USB isolators (ADI ADuM3160/4160, ADuM3165/3166/4165/4166) measured at their data sheets' conditions: the regulated
//! VDD, the supply currents (both sides on, one side alone), the upstream pull-up into a host's 15 kΩ, and the leakage across the
//! barrier (docs/model-policy.md, section 5). The models only cover the supplies, the pull resistors, PGOOD and the barrier.
//!
//! `isolator_models_match_their_data_sheets` fails when a value leaves the data sheet by more than 5 %, or a switch (PIN, SPU,
//! PGOOD, the UVLO) does the wrong thing. `cargo test -p cli --test integration -- --ignored write_isolator_model_report` writes
//! `docs/models/usb_isolators.md` and the tables shown next to the parts (`crates/part-lib/model_checks.json`).

use super::checks;
use super::common::{Flags, ccad};
use serde_json::Value;

const FULL_SPEED: [&str; 2] = ["ADuM3160BRWZ", "ADuM4160BRWZ"];
const HIGH_SPEED: [&str; 4] = ["ADuM3165BRSZ", "ADuM3166BRSZ", "ADuM4165BRIZ", "ADuM4166BRIZ"];

/// The circuit's knobs: the two VBUS supplies (0 = left open), and for the full-speed parts PIN and SPU high or low.
#[derive(Clone, Copy)]
struct Setup {
    vbus1: f64,
    vbus2: f64,
    pin: bool,
    spu: bool,
    /// A peripheral's 1.5 kΩ pull-up from VDD2 on DD+ (high-speed parts)
    device: bool,
    /// The host's 15 kΩ pull-downs on UD+ and UD-
    host: bool,
    /// Volts from GND2 to GND1 (the barrier)
    across: f64,
}

const ON: Setup = Setup { vbus1: 5.0, vbus2: 5.0, pin: true, spu: true, device: false, host: false, across: 0.0 };

fn hs(part: &str) -> bool {
    HIGH_SPEED.contains(&part)
}

/// The script: U1 with its two sides on supplies of their own (side 2's ground floats on the barrier unless `across` is set).
fn script(part: &str, s: Setup) -> String {
    let (gnd2, vdd2, ddp, ddm, vbus2) = if hs(part) { ("11", "18", "12", "13", "20") } else { ("9", "14", "10", "11", "16") };
    let (udp, udm) = if hs(part) { ("8", "9") } else { ("7", "6") };
    let mut c = format!("new\nadd {part} as=U1\nnet GND U1.2\nnet VD1 U1.3\nnet G2 U1.{gnd2}\nnet VD2 U1.{vdd2}\nnet UDP U1.{udp}\nnet UDM U1.{udm}\nnet DDP U1.{ddp}\nnet DDM U1.{ddm}\n");
    let supply = |c: &mut String, name: &str, v: f64, plus: &str, minus: &str| {
        if v > 0.0 {
            *c += &format!("add V {v} as={name}\nnet {plus} {name}.+\nnet {minus} {name}.-\n");
        }
    };
    c += "net VB1 U1.1\n";
    c += &format!("net VB2 U1.{vbus2}\n");
    supply(&mut c, "V1", s.vbus1, "VB1", "GND");
    supply(&mut c, "V2", s.vbus2, "VB2", "G2");
    if s.across != 0.0 {
        c += &format!("add V {} as=VX\nnet G2 VX.+\nnet GND VX.-\n", s.across);
    }
    if !hs(part) {
        // PDEN to VDD1 (normal operation); SPU, SPD and PIN high or low
        c += "net VD1 U1.4\n";
        c += if s.spu { "net VD1 U1.5\nnet VD2 U1.13\n" } else { "net GND U1.5\nnet G2 U1.13\n" };
        c += if s.pin { "net VD2 U1.12\n" } else { "net G2 U1.12\n" };
    } else {
        c += "net PG U1.14\n";
    }
    if s.device {
        c += "add R 1.5k as=RP\nnet VD2 RP.1\nnet DDP RP.2\n";
    }
    if s.host {
        c += "add R 15k as=RH1\nadd R 15k as=RH2\nnet UDP RH1.1\nnet UDM RH2.1\nnet GND RH1.2 RH2.2\n";
    }
    c
}

/// The operating point's probes of `part` set up as `s`.
fn op(part: &str, s: Setup, probes: &str) -> Value {
    let a = ccad(&format!("{}dc probe={probes}\n", script(part, s)), Flags::default()).0;
    let v = a.iter().find(|v| v["cmd"] == "dc").unwrap_or_else(|| panic!("no dc answer: {a:?}")).clone();
    assert_eq!(v["ok"], true, "{part}: dc failed: {v}");
    v["probes"].clone()
}

fn p(v: &Value, name: &str) -> f64 {
    v[name].as_f64().unwrap_or_else(|| panic!("no probe {name} in {v}"))
}

#[derive(Clone, Copy)]
enum What {
    /// VDD1 against GND1, both sides on 5 V
    Vdd,
    /// The current VBUS1's supply gives, both sides on (no pull-up loads)
    Ibus1,
    /// The same, side 2 unpowered
    Ibus1Alone,
    /// VBUS2's current with side 1 unpowered
    Ibus2Alone,
    /// UD+ into the host's 15 kΩ with the pull-up on
    PullUp,
    /// The current through the barrier at 500 V dc, in nA (its resistor's; the supply's also carries the gmin of side 2's nodes)
    Leak,
}

struct Row {
    part: &'static str,
    item: &'static str,
    at: &'static str,
    what: What,
    datasheet: f64,
    unit: &'static str,
}

fn measure(r: &Row) -> f64 {
    let part = r.part;
    match r.what {
        What::Vdd => p(&op(part, ON, "V(VD1)"), "V(VD1)"),
        What::Ibus1 => -p(&op(part, Setup { pin: false, ..ON }, "I(V1)"), "I(V1)") * 1e3,
        What::Ibus1Alone => -p(&op(part, Setup { vbus2: 0.0, ..ON }, "I(V1)"), "I(V1)") * 1e3,
        What::Ibus2Alone => -p(&op(part, Setup { vbus1: 0.0, ..ON }, "I(V2)"), "I(V2)") * 1e6,
        What::PullUp => p(&op(part, Setup { host: true, device: hs(part), ..ON }, "V(UDP)"), "V(UDP)"),
        // the barrier's own resistor: the supply's current also carries the solver's gmin (1e-12 S from every node of side 2)
        What::Leak => p(&op(part, Setup { across: 500.0, ..ON }, "I(U1.Riso)"), "I(U1.Riso)").abs() * 1e9,
    }
}

fn rows() -> Vec<Row> {
    let mut rows = vec![];
    let r = |part, item, at, what, datasheet, unit| Row { part, item, at, what, datasheet, unit };
    for part in FULL_SPEED {
        rows.push(r(part, "VDD1 (中の LDO)", "VBUS1 = 5 V (ピン表: 3.3 V を作る)", What::Vdd, 3.3, "V"));
        rows.push(r(part, "VBUS1 の電流", "両側 5 V、12 Mbps (表 1 の IDD1(F) typ)", What::Ibus1, 6.0, "mA"));
        rows.push(r(part, "VBUS1 の電流 (側 2 なし)", "VBUS2 なし (表 1 の待ちの IDD1(I) typ)", What::Ibus1Alone, 1.7, "mA"));
        rows.push(r(part, "UD+ のプルアップ", "PIN・SPU が High、ホストの 15 kΩ へ (1.5 kΩ との分圧 3.3 × 15/16.5)", What::PullUp, 3.0, "V"));
        rows.push(r(part, "絶縁の漏れ電流", "GND1 と GND2 の間に 500 V dc (RI-O 10¹² Ω)", What::Leak, 0.5, "nA"));
    }
    for part in HIGH_SPEED {
        rows.push(r(part, "VDD1 (中の LDO)", "VBUS1 = 5 V (ピン表: 3.3 V を作る)", What::Vdd, 3.3, "V"));
        rows.push(r(part, "VBUS1 の電流", "両側 5 V、ハイスピードの待ち (表 1 の IDD1(HI) typ)", What::Ibus1, 48.0, "mA"));
        rows.push(r(part, "VBUS1 の電流 (側 2 なし)", "側 2 の電源なし (表 1 の IDD1(S) typ)", What::Ibus1Alone, 1.7, "mA"));
        rows.push(r(part, "VBUS2 の電流 (側 1 なし)", "VBUS2 = 5 V、側 1 の電源なし (表 1 の IDD2(S) typ)", What::Ibus2Alone, 40.0, "µA"));
        rows.push(r(part, "UD+ のプルアップ", "機器が DD+ を 1.5 kΩ で引き上げ、ホストの 15 kΩ へ (3.3 × 15/16.5)", What::PullUp, 3.0, "V"));
        rows.push(r(part, "絶縁の漏れ電流", "GND1 と GND2 の間に 500 V dc (RI-O 10¹² Ω)", What::Leak, 0.5, "nA"));
    }
    rows
}

fn pct(model: f64, ds: f64) -> String {
    format!("{:+.1} %", (model / ds - 1.0) * 100.0)
}

#[test]
fn isolator_models_match_their_data_sheets() {
    let rows = rows();
    let values = checks::par_map(&rows, measure);
    let bad: Vec<String> = rows
        .iter()
        .zip(&values)
        .filter(|(r, m)| (*m / r.datasheet - 1.0).abs() > 0.05)
        .map(|(r, m)| format!("{} {} ({}): model {m:.4} {u}, data sheet {} {u}", r.part, r.item, r.at, r.datasheet, u = r.unit))
        .collect();
    assert!(bad.is_empty(), "models left their data sheets (docs/models/usb_isolators.md):\n{}", bad.join("\n"));
}

/// The switches: PIN low takes the pull-up away, SPU low moves it to UD- (low speed), the high-speed parts follow the device's
/// pull-up and drop it with no device, PGOOD goes low without side 1, and a VBUS below its UVLO leaves VDD unpowered.
#[test]
fn isolator_models_switch_as_their_pin_tables_say() {
    let host = Setup { host: true, ..ON };
    for part in FULL_SPEED {
        let v = op(part, Setup { pin: false, ..host }, "V(UDP),V(UDM)");
        assert!(p(&v, "V(UDP)") < 0.05 && p(&v, "V(UDM)") < 0.05, "{part}: PIN low, no pull-up: {v}");
        let v = op(part, Setup { spu: false, ..host }, "V(UDP),V(UDM)");
        assert!(p(&v, "V(UDP)") < 0.05 && (p(&v, "V(UDM)") - 3.0).abs() < 0.1, "{part}: SPU low, the pull-up on UD-: {v}");
        let v = op(part, ON, "V(DDP),V(G2)");
        assert!((p(&v, "V(DDP)") - p(&v, "V(G2)")).abs() < 0.01, "{part}: DD+ held low by its 15 kΩ: {v}");
    }
    for part in HIGH_SPEED {
        let v = op(part, host, "V(UDP)");
        assert!(p(&v, "V(UDP)") < 0.05, "{part}: no device, no pull-up: {v}");
        let v = op(part, ON, "V(PG),V(G2),V(VD2)");
        assert!((p(&v, "V(PG)") - p(&v, "V(VD2)")).abs() < 0.01, "{part}: PGOOD high with both sides on: {v}");
        let v = op(part, Setup { vbus1: 0.0, ..ON }, "V(PG),V(G2)");
        assert!((p(&v, "V(PG)") - p(&v, "V(G2)")).abs() < 0.05, "{part}: PGOOD low without side 1: {v}");
    }
    for part in FULL_SPEED.iter().chain(&HIGH_SPEED) {
        let v = op(part, Setup { vbus1: 3.4, ..ON }, "V(VD1),I(V1)");
        assert!(p(&v, "V(VD1)") < 0.1 && p(&v, "I(V1)").abs() < 1e-5, "{part}: VBUS1 at 3.4 V is below the UVLO: {v}");
    }
}

#[test]
#[ignore]
fn write_isolator_model_report() {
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
        let (ds, mm) = (format!("{:.3} {}", r.datasheet, r.unit), format!("{m:.3} {}", r.unit));
        body += &format!("| {} | {} | {ds} | {mm} | {} |\n", r.item, r.at, pct(m, r.datasheet));
        tables.last_mut().unwrap().2.push(part_lib::model_checks::CheckRow {
            item: r.item.into(),
            datasheet: ds.clone(),
            target: ds,
            condition: r.at.into(),
            model: mm,
            diff: pct(m, r.datasheet),
            tested: true,
        });
    }
    checks::write(tables, "2026-12-21");
    let text = format!(
        "# 同梱の USB アイソレータのモデルとデータシートの比べ\n\n\
         `crates/cli/tests/integration/isolator_models.rs` が作る表(`cargo test -p cli --test integration -- --ignored write_isolator_model_report`)。\
         方針は `docs/model-policy.md`。\n\n\
         - モデルは電源 (中の LDO・電流・UVLO)、プルアップとプルダウン、PGOOD、絶縁の R と C だけ。USB の通信は入っていない。\n\
         - 値は circuitCad の動作点で測った。合格の幅は ±5 %。PIN・SPU・PGOOD・UVLO の切り替えは `isolator_models_switch_as_their_pin_tables_say` が確かめる。\n{body}"
    );
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/models/usb_isolators.md");
    std::fs::write(&path, text).unwrap();
    println!("{body}");
}
