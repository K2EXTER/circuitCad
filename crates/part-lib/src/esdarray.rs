//! ESD protection arrays for USB and other fast signal lines, made from one table (`esdarrays/*.esdarray.json`, one entry per
//! part) when the library is read, like the TVS diodes (`tvs.rs`). Two kinds:
//!
//! - "rail" (ST USBLC6-2, USBLC6-4): each line has a steering diode up to VBUS and one up from GND, and one TVS (a
//!   "transil") from GND to VBUS takes the surge: a positive pulse on a line goes through the upper diode and the TVS, a
//!   negative one through the lower diode.
//! - "to_gnd" (TI TPD2E2U06): each line has its own TVS to GND (breaking down on a positive pulse, conducting forward on a
//!   negative one).
//!
//! The model: the steering diodes from the table's forward voltage at its current with the dynamic resistance of the data
//! sheet's own example (ST 2.1: 0.5 Ω); the TVS's breakdown and series resistance from the table's clamping voltages at
//! two pulse currents (least squares), its breakdown held inside the table's VBR. Each line has its capacitance to GND (the
//! table's typical) as a capacitor: the diodes carry none.

use crate::PartDef;
use serde::{Deserialize, Serialize};
use serde_json::json;

const VT: f64 = 0.025852;
/// The current at which the TVS's breakdown voltage is set (the tables give VBR at 1 mA).
const IBV: f64 = 1e-3;

/// One part of the table.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub part: String,
    pub maker: String,
    /// "rail" or "to_gnd" (the module's comment).
    pub kind: String,
    pub package: String,
    pub datasheet: String,
    pub source: String,
    pub checked: String,
    /// The pin of each pad in the order of a `dual` package (pin 1 top left, down the left column, up the right); null leaves
    /// that place empty (the 5-pin DRL: its pins 4 and 5 are the right column's ends). A pin on several pads (a line that runs
    /// through the part: 1 and 6) is one pin.
    pub pads: Vec<Option<String>>,
    pub pitch: f64,
    pub row_spacing: f64,
    pub pad_len: f64,
    pub pad_width: f64,
    /// The body: its length along the columns and its width across them (mm), and its height (mm).
    pub body: (f64, f64),
    pub height: f64,
    /// The stand-off voltage (V) and the most leakage there (A).
    pub vrwm: f64,
    pub leak: f64,
    /// The TVS's breakdown voltage at 1 mA: min and max (V).
    pub vbr: (f64, Option<f64>),
    /// The steering diodes' forward voltage at a current (V, A) and their dynamic resistance (Ω) ("rail").
    #[serde(default)]
    pub vf: Option<(f64, f64)>,
    #[serde(default)]
    pub rd_steer: f64,
    /// The clamping voltage from a line to GND at pulse currents: (A, V).
    pub clamp: Vec<(f64, f64)>,
    /// The clamping voltages are the table's maxima (else typical).
    pub clamp_max: bool,
    /// A line's capacitance to GND: typical and max (pF).
    pub c_io: (f64, f64),
    pub esd: String,
    /// The peak pulse current (A) and power (W), 8/20 µs.
    #[serde(default)]
    pub ipp: Option<(f64, f64)>,
    pub tj: (f64, f64),
    /// How it is used (in the description).
    #[serde(rename = "use")]
    pub usage: String,
}

#[derive(Deserialize)]
struct Table {
    parts: Vec<Entry>,
}

const BUNDLED: &[&str] = &[include_str!("../esdarrays/usb.esdarray.json")];

/// The bundled entries (a file that does not read is a bug: the test reads them all).
pub fn bundled() -> Vec<Entry> {
    BUNDLED.iter().filter_map(|t| serde_json::from_str::<Table>(t).ok()).flat_map(|t| t.parts).collect()
}

/// Every bundled part (made once).
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| bundled().iter().filter_map(|e| make(e).ok()).collect())
}

fn g(x: f64) -> String {
    let s = format!("{x:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" { "0".into() } else { s.to_string() }
}

/// The model's numbers.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    /// The steering diode: saturation current (A) and series resistance (Ω) ("rail").
    pub is: f64,
    pub rd: f64,
    /// The TVS: breakdown voltage at 1 mA (V) and series resistance (Ω).
    pub bv: f64,
    pub rz: f64,
}

impl Model {
    /// The voltage of a steering diode at a forward current (V).
    fn steer(&self, i: f64) -> f64 {
        VT * (i / self.is + 1.0).ln() + self.rd * i
    }
    /// The voltage from a line to GND at a positive pulse current (V): the TVS, after the upper diode on a "rail" part.
    pub fn clamp(&self, rail: bool, i: f64) -> f64 {
        self.bv + VT * (i / IBV).ln() + self.rz * i + if rail { self.steer(i) } else { 0.0 }
    }
}

/// The model of an entry.
pub fn model(e: &Entry) -> Result<Model, String> {
    let rail = e.kind == "rail";
    if !rail && e.kind != "to_gnd" {
        return Err(format!("{}: kind は rail か to_gnd です", e.part));
    }
    if e.clamp.is_empty() || e.clamp.iter().any(|(i, v)| !(*i > 0.0 && *v > e.vbr.0)) {
        return Err(format!("{}: クランプ電圧は VBR より高い値を、正の電流で", e.part));
    }
    let (is, rd) = match (rail, e.vf) {
        (true, Some((vf, at))) => (at / ((vf - e.rd_steer * at) / VT).exp(), e.rd_steer),
        (true, None) => return Err(format!("{}: rail の部品には順方向電圧 vf が要ります", e.part)),
        (false, _) => (1e-14, 0.0),
    };
    let steer = Model { is, rd, bv: 0.0, rz: 0.0 };
    // what is left for the TVS above its 1 mA breakdown at each point: y = BV + Rz·I
    let pts: Vec<(f64, f64)> = e.clamp.iter().map(|&(i, v)| (i, v - VT * (i / IBV).ln() - if rail { steer.steer(i) } else { 0.0 })).collect();
    let n = pts.len() as f64;
    let (sx, sy) = pts.iter().fold((0.0, 0.0), |(a, b), (x, y)| (a + x, b + y));
    let sxx: f64 = pts.iter().map(|(x, _)| x * x).sum();
    let sxy: f64 = pts.iter().map(|(x, y)| x * y).sum();
    let (mut bv, mut rz) = if pts.len() > 1 {
        let rz = (n * sxy - sx * sy) / (n * sxx - sx * sx);
        ((sy - rz * sx) / n, rz)
    } else {
        (e.vbr.0, (sy - e.vbr.0 * sx) / sx)
    };
    let held = bv.clamp(e.vbr.0, e.vbr.1.unwrap_or(f64::INFINITY));
    if held != bv {
        bv = held;
        rz = pts.iter().map(|(x, y)| x * (y - bv)).sum::<f64>() / sxx;
    }
    Ok(Model { is, rd, bv, rz: rz.max(1e-3) })
}

/// The `.subckt` of an entry: its pins in the order lines…, VBUS, GND.
fn subckt(e: &Entry, m: &Model, lines: &[String], name: &str) -> String {
    let rail = e.kind == "rail";
    let mut t = vec![format!(".subckt {name} {}{} GND", lines.join(" "), if rail { " VBUS" } else { "" })];
    for (k, l) in lines.iter().enumerate() {
        let n = k + 1;
        if rail {
            t.push(format!("DU{n} {l} VBUS {name}_S"));
            t.push(format!("DD{n} GND {l} {name}_S"));
        } else {
            t.push(format!("DZ{n} GND {l} {name}_Z"));
        }
        t.push(format!("C{n} {l} GND {}p", g(e.c_io.0)));
    }
    if rail {
        t.push(format!("DZ GND VBUS {name}_Z"));
        t.push(format!(".model {name}_S D(IS={:.4e} N=1 RS={})", m.is, g(m.rd)));
    }
    t.push(format!(".model {name}_Z D(IS=1e-14 N=1 RS={} BV={} IBV={} NBV=1)", g(m.rz), g(m.bv), IBV));
    t.push(format!(".ends {name}"));
    t.join("\n")
}

/// The part of an entry.
pub fn make(e: &Entry) -> Result<PartDef, String> {
    let rail = e.kind == "rail";
    let m = model(e)?;
    if e.pads.len() < 2 || !e.pads.len().is_multiple_of(2) {
        return Err(format!("{}: pads は 2 列ぶん (偶数個) 並べます", e.part));
    }
    // the protected lines in order (IO1, IO2, …), then VBUS and GND
    let mut lines: Vec<String> = e.pads.iter().flatten().filter(|p| p.starts_with("IO")).cloned().collect();
    lines.sort();
    lines.dedup();
    let mut names: Vec<String> = lines.clone();
    names.extend(["VBUS", "GND", "NC"].iter().filter(|n| e.pads.iter().flatten().any(|p| p == *n)).map(|n| n.to_string()));
    if rail != names.iter().any(|n| n == "VBUS") {
        return Err(format!("{}: rail の部品だけが VBUS の足を持ちます", e.part));
    }
    let pins: Vec<serde_json::Value> = names
        .iter()
        .map(|n| {
            let side = match n.as_str() {
                "VBUS" => "top",
                "GND" => "bottom",
                "NC" => "right",
                _ => "left",
            };
            json!({"number": n, "name": n, "side": side})
        })
        .collect();
    let half = e.pads.len() / 2;
    let y = |i: usize| ((half as f64 - 1.0) / 2.0 - i as f64) * e.pitch;
    let pads: Vec<serde_json::Value> = e
        .pads
        .iter()
        .enumerate()
        .filter_map(|(k, p)| {
            let p = p.as_ref()?;
            let (x, yy) = if k < half { (-e.row_spacing / 2.0, y(k)) } else { (e.row_spacing / 2.0, y(half - 1 - (k - half))) };
            let r = |v: f64| (v * 1000.0).round() / 1000.0;
            Some(json!({"pin": p, "x": r(x), "y": r(yy), "shape": "rect", "w": e.pad_len, "h": e.pad_width}))
        })
        .collect();
    let name: String = e.part.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let mut sim_pins = lines.clone();
    if rail {
        sim_pins.push("VBUS".into());
    }
    sim_pins.push("GND".into());
    let clamp_text = e.clamp.iter().map(|(i, v)| format!("{} A で {} V", g(*i), g(*v))).collect::<Vec<_>>().join("・");
    let description = format!(
        "{} {} ESD 保護アレイ ({} 本の線{}、{})。{}。線の容量は {} pF (最大 {} pF) と小さく、速い信号を乱さない。{} V までは {} nA 以下しか流れず、静電気 ({}) を GND へ逃がす。線から GND へのクランプ電圧は {} ({})。データシート ({}) の表から作った等価モデル",
        e.maker,
        e.part,
        lines.len(),
        if rail { " と VBUS" } else { "" },
        e.package,
        e.usage,
        g(e.c_io.0),
        g(e.c_io.1),
        g(e.vrwm),
        g(e.leak * 1e9),
        e.esd,
        clamp_text,
        if e.clamp_max { "最大" } else { "代表値" },
        e.source
    );
    let mut rows = vec![
        json!({"name": "動作電圧 VRWM", "value": format!("{} V", g(e.vrwm)), "condition": format!("漏れ電流 {} nA 以下", g(e.leak * 1e9))}),
        json!({"name": "降伏電圧 VBR", "value": match e.vbr.1 { Some(hi) => format!("{}〜{} V", g(e.vbr.0), g(hi)), None => format!("{} V 以上", g(e.vbr.0)) }, "condition": if rail { "VBUS と GND の間、1 mA" } else { "1 mA" }}),
    ];
    for (i, v) in &e.clamp {
        rows.push(json!({"name": "クランプ電圧", "value": format!("{} V ({})", g(*v), if e.clamp_max { "最大" } else { "代表値" }), "condition": format!("{} A、線から GND", g(*i))}));
    }
    if let Some((vf, at)) = e.vf {
        rows.push(json!({"name": "順方向電圧 VF", "value": format!("{} V", g(vf)), "condition": format!("IF = {} mA", g(at * 1e3))}));
    }
    rows.push(json!({"name": "線の容量", "value": format!("{} pF (最大 {} pF)", g(e.c_io.0), g(e.c_io.1)), "condition": "線と GND の間"}));
    if let Some((i, p)) = e.ipp {
        rows.push(json!({"name": "ピークパルス電流 IPP", "value": format!("{} A", g(i)), "condition": "8/20 µs"}));
        rows.push(json!({"name": "ピークパルス電力 PPP", "value": format!("{} W", g(p)), "condition": "8/20 µs"}));
    }
    rows.push(json!({"name": "ESD", "value": e.esd}));
    rows.push(json!({"name": "接合部の温度", "value": format!("{}〜+{} ℃", g(e.tj.0), g(e.tj.1))}));
    let limits = vec![
        format!("データシートの表の値から作った等価モデルです (メーカーのモデルではありません)。出典: {}。", e.source),
        if rail {
            format!(
                "上下の振り分けのダイオード (順方向 {} V を {} mA、動抵抗 {} Ω) と、VBUS と GND の間の TVS (1 mA で {} V、直列抵抗 {} Ω) で、線から GND へのクランプ電圧 ({}) に合わせました{}。",
                g(e.vf.map_or(0.0, |v| v.0)),
                g(e.vf.map_or(0.0, |v| v.1 * 1e3)),
                g(m.rd),
                g(m.bv),
                g(m.rz),
                clamp_text,
                if e.clamp_max { " (表の最大値なので、実物の多くはこれより低い電圧に抑えます)" } else { "" }
            )
        } else {
            format!("線ごとの GND への TVS (1 mA で {} V、直列抵抗 {} Ω) で、クランプ電圧 ({}、TLP で測った代表値) に合わせました。負の向きは TVS の順方向で GND から流します。", g(m.bv), g(m.rz), clamp_text)
        },
        format!("線の容量は代表値 {} pF の固定のコンデンサです (電圧による変化は入っていません)。", g(e.c_io.0)),
        "ESD のパルスの耐量と、配線のインダクタンスによる電圧の上乗せは入っていません。部品は口のすぐそばに置き、GND を短く太くつなぎます。".into(),
        crate::fit::LAST_WORD.into(),
    ];
    let pkg_tag: String = e.package.split(' ').next().unwrap_or("").to_string();
    let part = json!({
        "name": e.part,
        "category": "保護",
        "description": description,
        "datasheet": e.datasheet,
        "prefix": "U",
        "value": e.part,
        "glyph": "box",
        "pins": pins,
        "package": {"type": "explicit", "pads": pads, "holes": []},
        "footprint_name": format!("{pkg_tag}_{}", e.part),
        "height": e.height,
        "body": {"shape": "rect", "w": e.body.1, "h": e.body.0, "x": 0.0, "y": 0.0, "mark": "dot", "mark_pin": e.pads.iter().flatten().next().cloned().unwrap_or_default()},
        "sim": {
            "kind": "subckt",
            "element": "",
            "name": name,
            "text": subckt(e, &m, &lines, &name),
            "pins": sim_pins,
            "limits": limits,
            "origin": {"kind": "equivalent", "source": format!("{} の電気的特性の表 (VBR・VF・クランプ電圧・容量)", e.source)},
        },
        "ratings": {"v_max": e.vrwm, "t_max": e.tj.1, "rows": rows},
    });
    serde_json::from_value(part).map_err(|x| format!("{}: {x}", e.part))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every entry makes a clean part whose model clamps where its table says (within 5 %: the least squares through two
    /// points, the breakdown held inside the table's VBR), with its breakdown inside VBR and above the stand-off voltage.
    #[test]
    fn every_esd_array_makes_a_part_that_clamps_where_its_table_says() {
        let all = bundled();
        assert_eq!(all.len(), 4, "the table reads");
        for e in &all {
            let p = make(e).unwrap_or_else(|x| panic!("{x}"));
            assert!(!p.has_errors(), "{}: {:?}", e.part, p.validate());
            assert!(p.footprint().unwrap().tight_pads().is_empty(), "{}", e.part);
            let m = model(e).unwrap();
            assert!(m.bv >= e.vbr.0 && m.bv <= e.vbr.1.unwrap_or(f64::INFINITY) && m.bv > e.vrwm, "{}: {m:?}", e.part);
            for &(i, v) in &e.clamp {
                let got = m.clamp(e.kind == "rail", i);
                assert!((got - v).abs() / v < 0.05, "{}: {got} V at {i} A, the table {v} V", e.part);
            }
        }
        assert_eq!(bundled_parts().len(), 4);
        // a line that runs through the part is one pin on two pads; the DRL leaves the right column's middle empty
        let lc = bundled_parts().iter().find(|p| p.name == "USBLC6-2SC6").unwrap();
        assert_eq!(lc.pins.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["IO1", "IO2", "VBUS", "GND"]);
        assert_eq!(lc.footprint().unwrap().pads.len(), 6);
        let ti = bundled_parts().iter().find(|p| p.name == "TPD2E2U06DRL").unwrap();
        assert_eq!(ti.footprint().unwrap().pads.len(), 5);
    }
}
