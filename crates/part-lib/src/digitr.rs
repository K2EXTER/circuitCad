//! ROHM's digital transistors (bias resistor built-in transistors) of the E series in their three small flat-lead packages: DTC (NPN) and
//! DTA (PNP) with R1 = R2 = 2.2 kΩ (023, 123), 4.7 kΩ (143), 10 kΩ (114), 22 kΩ (124) and 47 kΩ (144); each in VMT3 (SOT-723, "M"),
//! EMT3F (SOT-416FL, "EB") and UMT3F (SOT-323FL, "UB"). 6 × 2 × 3 = 36 parts.
//!
//! From the data sheets (ROHM, DTx114E … DTx023E series, 2015–2016) the tables give each series' resistors, output current, input
//! voltage range, the minimum current gain and the ON / OFF input voltages; the packages give the power (150 mW, UMT3F 200 mW), the
//! marking and the lands (the "pattern of terminal position areas", a little larger). The built-in transistor is the one fitted to the
//! DTC114E / DTA114E's curves (`examples/DTx114E_TO-92.part.json`): the E series share it (the same fT 250 MHz, IC(max) 100 mA and
//! curves of the same shape). The 023 series has a stronger transistor for its 2.2 kΩ (VI(off) up to 0.8 V, VO(on) at II = 1 mA); its
//! Fig.3 (17 mA at II = 0.4 mA, 55 mA at 0.6 mA, VO = 10 V) gives BF ≈ 210.

use crate::PartDef;
use serde_json::{json, Value};
use std::sync::OnceLock;

/// One series' table row.
struct Ser {
    code: &'static str,
    /// R1 = R2, typ (Ω); the model's R1 and R2 when they differ from it (the 114E's fit to its curves).
    r: f64,
    fit_npn: Option<(f64, f64)>,
    fit_pnp: Option<(f64, f64)>,
    /// Output current IO (mA).
    io_ma: f64,
    /// Input voltage range of the NPN (V): −low to +high (the PNP's mirrored).
    vin: (f64, f64),
    /// GI min and the output current it is given at (mA).
    gi: (f64, f64),
    /// VI(on) min and its output current (mA); VI(off) max.
    vi_on: (f64, f64),
    vi_off: f64,
    /// II max at VI = 5 V (mA).
    ii_max_ma: f64,
    /// Marking of the DTC, the DTA.
    mark: (&'static str, &'static str),
}

const SERIES: [Ser; 6] = [
    Ser { code: "023", r: 2.2e3, fit_npn: None, fit_pnp: None, io_ma: 100.0, vin: (10.0, 12.0), gi: (20.0, 20.0), vi_on: (2.6, 5.0), vi_off: 0.8, ii_max_ma: 3.6, mark: ("65", "55") },
    Ser { code: "123", r: 2.2e3, fit_npn: None, fit_pnp: None, io_ma: 100.0, vin: (10.0, 12.0), gi: (20.0, 20.0), vi_on: (3.0, 20.0), vi_off: 0.5, ii_max_ma: 3.8, mark: ("22", "12") },
    Ser { code: "143", r: 4.7e3, fit_npn: None, fit_pnp: None, io_ma: 100.0, vin: (10.0, 30.0), gi: (30.0, 10.0), vi_on: (3.0, 20.0), vi_off: 0.5, ii_max_ma: 1.8, mark: ("23", "13") },
    Ser { code: "114", r: 10e3, fit_npn: Some((7.26e3, 8.23e3)), fit_pnp: Some((8.48e3, 9.92e3)), io_ma: 50.0, vin: (10.0, 40.0), gi: (30.0, 5.0), vi_on: (3.0, 10.0), vi_off: 0.5, ii_max_ma: 0.88, mark: ("24", "14") },
    Ser { code: "124", r: 22e3, fit_npn: None, fit_pnp: None, io_ma: 30.0, vin: (10.0, 40.0), gi: (56.0, 5.0), vi_on: (3.0, 5.0), vi_off: 0.5, ii_max_ma: 0.36, mark: ("25", "15") },
    Ser { code: "144", r: 47e3, fit_npn: None, fit_pnp: None, io_ma: 30.0, vin: (10.0, 40.0), gi: (68.0, 5.0), vi_on: (3.0, 2.0), vi_off: 0.5, ii_max_ma: 0.18, mark: ("26", "16") },
];

/// The packages: suffix, ROHM's name, JEDEC-like name, footprint, power (W), half the pitch of pins 1–2 (e), the row spacing (e1),
/// the pad of pins 1 and 2 (w, h), pin 3's width.
const PACKAGES: [(&str, &str, &str, &str, f64, f64, f64, (f64, f64), f64); 3] = [
    ("M", "VMT3", "SOT-723", "SOT-723", 0.15, 0.40, 0.80, (0.42, 0.55), 0.52),
    ("EB", "EMT3F", "SOT-416FL", "SOT-416FL", 0.15, 0.50, 1.05, (0.50, 0.70), 0.50),
    ("UB", "UMT3F", "SOT-323FL", "SOT-323FL", 0.20, 0.65, 1.47, (0.56, 0.88), 0.56),
];

/// The built-in transistor of the E series, fitted to the DTx114E's curves, and the 023's stronger one.
const QDTC: &str = "NPN(IS=9.66e-15 BF=332 ISE=1.06e-16 NE=3.97 IKF=0.19 BR=1 RC=3 TF=6.4e-10 CJC=3e-12 CJE=5e-12 VAF=100)";
const QDTA: &str = "PNP(IS=3.75e-15 BF=201 ISE=1.12e-16 NE=3.61 IKF=1 BR=1 RC=3 TF=6.4e-10 CJC=3e-12 CJE=5e-12 VAF=100)";
const QDTC023: &str = "NPN(IS=9.66e-15 BF=210 ISE=1.06e-16 NE=3.97 IKF=0.3 BR=1 RC=1.5 TF=6.4e-10 CJC=3e-12 CJE=5e-12 VAF=60)";
const QDTA023: &str = "PNP(IS=3.75e-15 BF=210 ISE=1.12e-16 NE=3.61 IKF=1 BR=1 RC=1.5 TF=6.4e-10 CJC=3e-12 CJE=5e-12 VAF=60)";

fn kohm(r: f64) -> String {
    let k = r / 1e3;
    if (k - k.round()).abs() < 1e-9 { format!("{k:.0}") } else { format!("{k}") }
}

fn make(s: &Ser, npn: bool, pk: &(&str, &str, &str, &str, f64, f64, f64, (f64, f64), f64)) -> Result<PartDef, String> {
    let (suffix, rohm_pkg, jedec, fp, pd, e, e1, (w, h), w3) = *pk;
    let family = format!("{}{}E", if npn { "DTC" } else { "DTA" }, s.code);
    let name = format!("{family}{suffix}");
    let (r1, r2, fitted) = match if npn { s.fit_npn } else { s.fit_pnp } {
        Some((a, b)) => (a, b, true),
        None => (s.r, s.r, false),
    };
    let (qname, qmodel) = match (npn, s.code == "023") {
        (true, false) => ("QDTC", QDTC),
        (false, false) => ("QDTA", QDTA),
        (true, true) => ("QDTC023", QDTC023),
        (false, true) => ("QDTA023", QDTA023),
    };
    let text = format!(
        ".subckt {name} o i g\n* built-in bias resistors: R1 from the input to the base, R2 from the base to the GND pin (the emitter)\nR1 i b {r1}\nR2 b g {r2}\nQ1 o b g {qname}\n.model {qname} {qmodel}\n.ends {name}"
    );
    let sign = if npn { "" } else { "−" };
    let (lo, hi) = if npn { (s.vin.0, s.vin.1) } else { (s.vin.1, s.vin.0) };
    let rk = kohm(s.r);
    let mut limits = vec![format!(
        "ROHM {family} series のデータシートの表と図 (25 °C) から作った等価モデルです。中の抵抗は R1 = R2 = {rk} kΩ (表の typ。範囲は ±30 %、比 0.8〜1.2)。"
    )];
    limits.push(if fitted {
        "中の抵抗とトランジスタは、図 2 (OFF のときの出力電流) と図 3 (入力電流ごとの出力電流) にまとめて合わせたもの (TO-92 の同じ型と同じ)。".into()
    } else if s.code == "023" {
        "中のトランジスタは、図 3 (入力電流 0.4 mA で 17 mA、0.6 mA で 55 mA) から増幅率 210 に合わせました (E シリーズより強い)。".into()
    } else {
        "中のトランジスタは DTx114E の図に合わせたものを使います (同じ E シリーズで fT 250 MHz・IC 100 mA が同じ)。抵抗は表の typ です。".into()
    });
    limits.push("表の「DC current gain」は出力電流 ÷ 入力電流で、入力電流の一部は R2 に流れるので、中のトランジスタの増幅率より小さく見えます。".into());
    limits.push("扱わないもの: 温度による変化 (図の −40・100 °C)、入力の逆の電圧での保護、中の容量の詳しい値 (fT 250 MHz から TF だけ)。".into());
    let rows: Vec<Value> = vec![
        json!({"name": "VCC", "value": format!("{sign}50 V")}),
        json!({"name": "IO", "value": format!("{sign}{} mA (中のトランジスタは {sign}100 mA)", s.io_ma)}),
        json!({"name": "VIN", "value": format!("−{lo}〜+{hi} V")}),
        json!({"name": "R1・R2", "value": format!("{rk} kΩ ({}〜{} kΩ)", kohm(s.r * 0.7), kohm(s.r * 1.3))}),
        json!({"name": "VI(on) / VI(off)", "value": format!("{sign}{} V 以上で ON / {sign}{} V 以下で OFF", s.vi_on.0, s.vi_off), "condition": format!("ON は IO = {} mA、OFF は IO = 100 µA", s.vi_on.1)}),
        json!({"name": "GI (出力電流 ÷ 入力電流)", "value": format!("{} 以上", s.gi.0), "condition": format!("IO = {} mA", s.gi.1)}),
        json!({"name": "II", "value": format!("{} mA 以下", s.ii_max_ma), "condition": "VI = 5 V"}),
        json!({"name": "PD", "value": format!("{} mW", pd * 1e3), "condition": "基準のランドに実装"}),
        json!({"name": "捺印", "value": if npn { s.mark.0 } else { s.mark.1 }}),
    ];
    // from the top, y up: 1 and 2 below, 3 above
    let pads = json!([
        {"pin": "1", "x": -e, "y": -e1 / 2.0, "shape": "rect", "w": w, "h": h},
        {"pin": "2", "x": e, "y": -e1 / 2.0, "shape": "rect", "w": w, "h": h},
        {"pin": "3", "x": 0.0, "y": e1 / 2.0, "shape": "rect", "w": w3, "h": h},
    ]);
    let part = json!({
        "name": name,
        "category": "トランジスタ",
        "description": format!(
            "抵抗入りトランジスタ (デジタルトランジスタ) {} 50V {}mA、R1 = R2 = {rk}kΩ ({jedec} / ROHM {rohm_pkg}、ピン1=IN 2=GND 3=OUT、捺印 {})。入力にマイコンの出力を直接つなげ、外に抵抗が要らない。入力 {}V 以上で ON、{}V 以下で OFF。ROHM {family} series のデータシートの表と図から作った等価モデル",
            if npn { "NPN" } else { "PNP" },
            s.io_ma,
            if npn { s.mark.0 } else { s.mark.1 },
            s.vi_on.0,
            s.vi_off
        ),
        "datasheet": format!("https://fscdn.rohm.com/en/products/databook/datasheet/discrete/transistor/digital/{}eebtl-e.pdf", family.to_ascii_lowercase()),
        "prefix": "Q",
        "footprint_name": fp,
        "pins": [
            {"number": "1", "name": "IN", "side": "left", "kind": "input"},
            {"number": "3", "name": "OUT", "side": "top", "kind": "passive"},
            {"number": "2", "name": "GND", "side": "bottom", "kind": "passive"},
        ],
        "package": {"type": "explicit", "pads": pads},
        "sim": {"kind": "subckt", "name": name, "text": text, "pins": ["3", "1", "2"], "limits": limits, "origin": {"kind": "equivalent", "source": format!("ROHM {family} series データシート")}},
        "ratings": {"v_max": 50.0, "i_max": s.io_ma / 1e3, "p_max": pd, "t_max": 150.0, "derate_from": 25.0, "theta_ja": (150.0 - 25.0) / pd, "rows": rows},
    });
    serde_json::from_value(part).map_err(|e| format!("{name}: {e}"))
}

/// The 36 parts, made once.
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: OnceLock<Vec<PartDef>> = OnceLock::new();
    PARTS.get_or_init(|| {
        let mut out = vec![];
        for s in &SERIES {
            for npn in [true, false] {
                for pk in &PACKAGES {
                    match make(s, npn, pk) {
                        Ok(p) => out.push(p),
                        Err(e) => eprintln!("digitr: {e}"),
                    }
                }
            }
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 36 parts with the right names, pins, power and marking.
    #[test]
    fn every_series_and_package_is_a_part() {
        let parts = bundled_parts();
        assert_eq!(parts.len(), 36);
        let p = parts.iter().find(|p| p.name == "DTA023EEB").unwrap();
        let sym = p.symbol();
        assert_eq!(sym.ratings.as_ref().and_then(|r| r.p_max), Some(0.15));
        assert!(p.description.contains("捺印 55") && p.description.contains("PNP") && p.description.contains("2.2kΩ"), "{}", p.description);
        assert!(parts.iter().any(|p| p.name == "DTC144EUB" && p.symbol().ratings.and_then(|r| r.p_max) == Some(0.2)));
    }
}
