//! JST wire-to-board PC board headers (XH, PH, VH, ZH, SH, EH and NH; top entry, and side entry where the catalog draws enough of
//! it), made from one table row per header and expanded into one library part per number of circuits ("B2B-XH-A" ...
//! "B20B-XH-A"), like `digitr.rs`.
//!
//! Every number comes from the series' catalog (www.jst-mfg.com/product/pdf/eng/e<series>.pdf, read 2026-12-20): the pitch, the
//! PC board layout (hole diameter or SMT land pattern, where the connector outline sits around the pins) and the header's
//! drawing and table (dimension A = (n - 1) x pitch between the end pins, B = the body's length, the depth and height of the
//! body, the circuit counts offered) and the ratings of its "Specifications" box (`rating`: the current per circuit with its wire,
//! the voltage, the temperature range). The catalogs give the holes but not the copper around them: the round pads are a choice
//! made here (kept at least 0.4 mm apart), said so in each part's description. What a catalog leaves out (NH's body length)
//! is an estimate, and the row's `about` says so.
//!
//! Frame: pin 1 at the origin, the pins going +x, +y up, as the board shows the part from its top. The catalogs' layouts are
//! drawn from the mounting surface (the top) too; where their pin 1 is on the right (XH, PH, ZH) the part is turned 180°.
//! Each row says which face is where (`facing`).
//!
//! Left out: VH's side entry (B□PS-VH), whose catalog gives the step in front of the pins but not where the body ends behind
//! them.

use crate::PartDef;
use serde_json::{json, Value};
use std::sync::OnceLock;

/// How the header is mounted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mount {
    /// Through-hole posts: the plated hole's diameter and the round pad around it (mm).
    Tht { drill: f64, pad: f64 },
    /// Surface mount (SH): the signal pads (w along the row, h across) and the two fixing pads (w, h), from the catalog's land
    /// pattern; `fix_gap` is from the end pin's centre to the fixing pad's inner edge, `fix_dy` the fixing pads' centre above the
    /// signal pads' centre (negative: below).
    Smt { pad: (f64, f64), fix: (f64, f64), fix_gap: f64, fix_dy: f64 },
}

/// Which way the housing goes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// From above (the posts stand up).
    Top,
    /// From the side, along the board (the posts lie down): the header sits at the board's edge.
    Side,
}

/// One header of the catalog (one row of the table here).
#[derive(Clone, Debug)]
pub struct Series {
    /// "XH", "PH" ...
    pub series: &'static str,
    pub entry: Entry,
    /// The part number with `{n}` for the number of circuits ("B{n}B-XH-A"; `{nn}` is two digits).
    pub pattern: &'static str,
    /// The circuit counts the catalog's table offers for this header.
    pub circuits: &'static [u32],
    pub pitch: f64,
    pub mount: Mount,
    /// The body: how far it reaches past each end pin along the row ((B - A) / 2), and its faces across the row from the pins'
    /// centre line (`front` on the +y side, `back` on the -y side; negative = the face is on the other side of the pins), its
    /// height above the board.
    pub overhang: f64,
    pub front: f64,
    pub back: f64,
    pub height: f64,
    /// The catalog's file name ("eXH.pdf"), what the description says about the series and about which face is where.
    pub pdf: &'static str,
    pub about: &'static str,
    pub facing: &'static str,
}

const XH: &str = "2.5 mm ピッチ。趣味の電子工作でいちばんよく使う電線と基板のコネクタ (電源・モーター・センサーの線)。定格 3 A・250 V (AWG #22)、電線 AWG #30〜#22";
const PH: &str = "2.0 mm ピッチ。XH より小さく、リチウムポリマー電池の線・小さな基板どうしのつなぎでよく使う。電線 AWG #32〜#24 (コンタクト SPH-002T-P0.5S・SPH-004T-P0.5S)。相手はハウジング PHR-n";
const ZH: &str = "1.5 mm ピッチ。小さなモジュールや小型の機器の中で使う";
const SH: &str = "1.0 mm ピッチの面実装。電線 AWG #32〜#28 (コンタクト SSH-003T-P0.2-H)。相手はハウジング SHR-nV-S(-B)。左右の固定のパッド (MP、記号では NC) はどこにもつながず、はんだ付けして本体を留める。ランドはカタログの推奨パターンのとおり";
const EH: &str = "2.5 mm ピッチ。XH と同じピッチの、低い (トップ入りで 6 mm) コネクタ";
const NH: &str = "2.5 mm ピッチ。ハウジングが本体を包む形で、ヘッダは囲いのない板 (ウエハー) とピン。相手はハウジング H□P-SHF-AA。本体の長さはカタログの表に無いので、端のピンから半ピッチ (1.25 mm) の目安";
const UP_LOCK: &str = "ロックの側 (ハウジングの爪がかかる側) は 1 番ピンを左に見て上";
const SIDE_DOWN: &str = "差し込み口は 1 番ピンを左に見て下 (基板の縁に向けて置く)";
const SIDE_UP: &str = "差し込み口は 1 番ピンを左に見て上 (基板の縁に向けて置く)";

/// The ratings in a series' catalog ("Specifications", read 2026-12-20): the current per circuit with the wire it holds for, the
/// voltage (AC and DC alike), and the temperature range (the rise the current brings included).
pub struct Rating {
    pub amps: f64,
    pub wire: &'static str,
    pub volts: f64,
    pub t_min: f64,
    pub t_max: f64,
}

/// The ratings of a series (the side entry headers share their series' catalog box).
pub fn rating(series: &str) -> Option<Rating> {
    let r = |amps, wire, volts, t_min, t_max| Some(Rating { amps, wire, volts, t_min, t_max });
    match series {
        "XH" => r(3.0, "AWG #22", 250.0, -25.0, 85.0),
        "PH" => r(2.0, "AWG #24", 100.0, -40.0, 105.0),
        // 7 A for the shrouded header with AWG #18; the one here is the standard header
        "VH" => r(10.0, "AWG #16", 250.0, -40.0, 105.0),
        "ZH" => r(1.0, "AWG #26", 50.0, -25.0, 85.0),
        "SH" => r(1.0, "AWG #28", 50.0, -25.0, 85.0),
        "EH" => r(3.0, "AWG #22", 250.0, -25.0, 85.0),
        "NH" => r(3.0, "AWG #22", 250.0, -25.0, 85.0),
        _ => None,
    }
}

/// The catalog's rows. The holes are the upper end of the printed tolerance (the catalogs ask for a larger hole on hard glass
/// epoxy boards); XH prints φ1.0 ±0.05 for 2 circuits and φ0.9 +0.1/0 for 3 or more, both made 1.0 here.
pub const SERIES: [Series; 13] = [
    Series {
        series: "XH",
        entry: Entry::Top,
        pattern: "B{n}B-XH-A",
        circuits: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 20],
        pitch: 2.5,
        mount: Mount::Tht { drill: 1.0, pad: 1.8 },
        overhang: 2.45,
        front: 2.35,
        back: 3.4,
        height: 7.0,
        pdf: "eXH.pdf",
        about: XH,
        facing: UP_LOCK,
    },
    // the catalog's C = 9.2 mm from the pins to the mating face (S□B-XH-A-1 has C = 7.6); the body is 7 + 4.5 deep, 6.1 high
    Series {
        series: "XH",
        entry: Entry::Side,
        pattern: "S{n}B-XH-A",
        circuits: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
        pitch: 2.5,
        mount: Mount::Tht { drill: 1.0, pad: 1.8 },
        overhang: 2.45,
        front: 2.3,
        back: 9.2,
        height: 6.1,
        pdf: "eXH.pdf",
        about: XH,
        facing: SIDE_DOWN,
    },
    Series {
        series: "PH",
        entry: Entry::Top,
        pattern: "B{n}B-PH-K-S",
        circuits: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
        pitch: 2.0,
        mount: Mount::Tht { drill: 0.8, pad: 1.4 },
        overhang: 1.95,
        front: 1.7,
        back: 2.8,
        height: 6.0,
        pdf: "ePH.pdf",
        about: PH,
        facing: "ピンに近い面 (1.7 mm) が 1 番ピンを左に見て上",
    },
    // layout: (6.25) from the pins to the mating face; header drawing: 7.6 deep, 4.8 high
    Series {
        series: "PH",
        entry: Entry::Side,
        pattern: "S{n}B-PH-K-S",
        circuits: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
        pitch: 2.0,
        mount: Mount::Tht { drill: 0.8, pad: 1.4 },
        overhang: 1.95,
        front: 6.25,
        back: 1.35,
        height: 4.8,
        pdf: "ePH.pdf",
        about: PH,
        facing: SIDE_UP,
    },
    Series {
        series: "VH",
        entry: Entry::Top,
        pattern: "B{n}P-VH",
        circuits: &[2, 3, 4, 5, 6, 7, 8, 9, 10],
        pitch: 3.96,
        mount: Mount::Tht { drill: 1.75, pad: 2.8 },
        overhang: 1.95,
        front: 3.7,
        back: 4.8,
        height: 10.9,
        pdf: "eVH.pdf",
        about: "3.96 mm ピッチ。大きな電流 (電源・ヒーター・モーター) 用。電線 AWG #22〜#16 (コンタクト SVH-21T-P1.1・SVH-41T-P1.1)",
        facing: "ピンに近い面 (3.7 mm) が 1 番ピンを左に見て上",
    },
    Series {
        series: "ZH",
        entry: Entry::Top,
        pattern: "B{n}B-ZR-3.4",
        circuits: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13],
        pitch: 1.5,
        mount: Mount::Tht { drill: 0.73, pad: 1.1 },
        overhang: 1.5,
        front: 1.3,
        back: 2.2,
        height: 4.5,
        pdf: "eZH.pdf",
        about: "1.5 mm ピッチ。小さなモジュールや小型の機器の中で使う。足の長さ 3.4 mm の型番で、1.6 mm の基板用 (0.6〜1.2 mm の基板は B□B-ZR、穴と外形は同じ)。穴は φ0.7 ±0.03 の上の端",
        facing: UP_LOCK,
    },
    // header drawing: 4.6 from the pins to the mating face, 1.4 behind them, 3.7 high
    Series {
        series: "ZH",
        entry: Entry::Side,
        pattern: "S{n}B-ZR-3.4",
        circuits: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13],
        pitch: 1.5,
        mount: Mount::Tht { drill: 0.73, pad: 1.1 },
        overhang: 1.5,
        front: 4.6,
        back: 1.4,
        height: 3.7,
        pdf: "eZH.pdf",
        about: ZH,
        facing: "足の長さ 3.4 mm の型番で、1.6 mm の基板用 (0.6〜1.2 mm の基板は S□B-ZR)。穴は φ0.7 ±0.03 の上の端。差し込み口は 1 番ピンを左に見て上 (基板の縁に向けて置く)",
    },
    Series {
        series: "SH",
        entry: Entry::Top,
        pattern: "BM{nn}B-SRSS-TB",
        circuits: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
        pitch: 1.0,
        mount: Mount::Smt { pad: (0.6, 1.55), fix: (1.2, 1.8), fix_gap: 0.7, fix_dy: 2.525 },
        overhang: 1.5,
        front: 3.625,
        back: -0.725,
        height: 4.25,
        pdf: "eSH.pdf",
        about: SH,
        facing: "4 極 (BM04B-SRSS-TB) は Qwiic・STEMMA QT の I²C の線 (GND・3.3V・SDA・SCL の順) に使われる。固定のパッドは 1 番ピンを左に見て上",
    },
    // layout: signal pads 4.0 to 5.55 above the fixing pads' lower edge, the outline 0.2 below that edge; header: 4.25 deep, 2.9 high
    Series {
        series: "SH",
        entry: Entry::Side,
        pattern: "SM{nn}B-SRSS-TB",
        circuits: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 20],
        pitch: 1.0,
        mount: Mount::Smt { pad: (0.6, 1.55), fix: (1.2, 1.8), fix_gap: 0.7, fix_dy: -3.875 },
        overhang: 1.5,
        front: -0.725,
        back: 4.975,
        height: 2.9,
        pdf: "eSH.pdf",
        about: SH,
        facing: "固定のパッドと差し込み口は 1 番ピンを左に見て下 (基板の縁に向けて置く)",
    },
    Series {
        series: "EH",
        entry: Entry::Top,
        pattern: "B{n}B-EH",
        circuits: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        pitch: 2.5,
        mount: Mount::Tht { drill: 1.0, pad: 1.8 },
        overhang: 2.5,
        front: 1.6,
        back: 2.2,
        height: 6.0,
        pdf: "eEH.pdf",
        about: EH,
        facing: "ロックの側 (ハウジングの爪がかかる側) は 1 番ピンを左に見て下",
    },
    // header drawing: 6.7 from the pins to the mating face, 6 + 2.2 deep, 4.2 high
    Series {
        series: "EH",
        entry: Entry::Side,
        pattern: "S{n}B-EH",
        circuits: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        pitch: 2.5,
        mount: Mount::Tht { drill: 1.0, pad: 1.8 },
        overhang: 2.5,
        front: 6.7,
        back: 1.5,
        height: 4.2,
        pdf: "eEH.pdf",
        about: EH,
        facing: SIDE_UP,
    },
    // header drawing: the wafer 5.6 deep with the pins 2.1 from one face, 3.2 high with the posts 6 above it
    Series {
        series: "NH",
        entry: Entry::Top,
        pattern: "B{n}P-SHF-1AA",
        circuits: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 21, 22, 24, 25],
        pitch: 2.5,
        mount: Mount::Tht { drill: 1.0, pad: 1.8 },
        overhang: 1.25,
        front: 2.1,
        back: 3.5,
        height: 9.2,
        pdf: "eNH.pdf",
        about: NH,
        facing: "ウエハーはピンから 2.1 mm と 3.5 mm (どちらの面が上かはカタログの図から決められないので、2.1 mm の面を上にした)。高さはウエハー 3.2 mm + ピン 6 mm",
    },
    // header drawing: the wafer 6 deep with the pins in its middle, 5.6 high
    Series {
        series: "NH",
        entry: Entry::Side,
        pattern: "BS{n}P-SHF-1AA",
        circuits: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25],
        pitch: 2.5,
        mount: Mount::Tht { drill: 1.0, pad: 1.8 },
        overhang: 1.25,
        front: 3.0,
        back: 3.0,
        height: 5.6,
        pdf: "eNH.pdf",
        about: NH,
        facing: "ピンは 5.5 mm 前に突き出る (基板の縁に向けて置く)",
    },
];

impl Series {
    /// The part number for `n` circuits.
    pub fn name(&self, n: u32) -> String {
        self.pattern.replace("{nn}", &format!("{n:02}")).replace("{n}", &n.to_string())
    }
}

fn pads(s: &Series, n: u32) -> Vec<Value> {
    let span = (n - 1) as f64 * s.pitch;
    let mut out: Vec<Value> = (0..n)
        .map(|i| {
            let x = i as f64 * s.pitch;
            match s.mount {
                Mount::Tht { drill, pad } => {
                    json!({"pin": (i + 1).to_string(), "x": x, "y": 0.0, "shape": if i == 0 { "rect" } else { "circle" }, "w": pad, "h": pad, "drill": drill})
                }
                Mount::Smt { pad, .. } => json!({"pin": (i + 1).to_string(), "x": x, "y": 0.0, "shape": "rect", "w": pad.0, "h": pad.1}),
            }
        })
        .collect();
    if let Mount::Smt { fix, fix_gap, fix_dy, .. } = s.mount {
        let dx = fix_gap + fix.0 / 2.0;
        for x in [-dx, span + dx] {
            out.push(json!({"pin": "MP", "x": x, "y": fix_dy, "shape": "rect", "w": fix.0, "h": fix.1}));
        }
    }
    out
}

/// The part for `n` circuits of the series.
pub fn make(s: &Series, n: u32) -> Result<PartDef, String> {
    let name = s.name(n);
    let span = (n - 1) as f64 * s.pitch;
    let mut pins: Vec<Value> = (1..=n).map(|i| json!({"number": i.to_string(), "name": i.to_string(), "side": "left", "kind": "passive"})).collect();
    if matches!(s.mount, Mount::Smt { .. }) {
        // named NC so the ERC does not ask for it to be wired (the pad is only soldered to hold the body)
        pins.push(json!({"number": "MP", "name": "NC", "side": "right", "kind": "nc"}));
    }
    let land = match s.mount {
        Mount::Tht { drill, pad } => format!(
            "穴の位置と径 (φ{drill}) はカタログの基板の穴の図から。パッドの外径 φ{pad} はカタログに無いので、このソフトの目安 (となりのパッドと 0.4 mm 以上あける)"
        ),
        Mount::Smt { pad, fix, .. } => format!("ランドはカタログの推奨パターン (信号 {} × {} mm、固定 {} × {} mm)", pad.0, pad.1, fix.0, fix.1),
    };
    let (kind, way) = match s.entry {
        Entry::Top => ("トップ入り (上から差す)", "Vertical"),
        Entry::Side => ("サイド入り (基板と平行に横から差す)", "Horizontal"),
    };
    let v = json!({
        "name": name,
        "category": "コネクタ",
        "description": format!(
            "JST {} シリーズの{kind}の基板用ヘッダ、{n} 極。{}。{}。1 番ピンは角いパッドと本体の角の点 (ハウジングの No.1 の印と合わせる)。本体の外形はカタログの寸法 (長さ {:.2} mm × 奥行き {:.2} mm、高さ {} mm)。{land}。シミュレーションモデルなし (電線のつなぎ口)",
            s.series,
            s.about,
            s.facing,
            span + 2.0 * s.overhang,
            s.front + s.back,
            s.height,
        ),
        "datasheet": format!("https://www.jst-mfg.com/product/pdf/eng/{}", s.pdf),
        "prefix": "J",
        "value": name,
        "footprint_name": format!("JST_{}_{name}_1x{n:02}_P{:.2}mm_{way}", s.series, s.pitch),
        "height": s.height,
        "body": {
            "shape": "rect",
            "w": span + 2.0 * s.overhang,
            "h": s.front + s.back,
            "x": span / 2.0,
            "y": (s.front - s.back) / 2.0,
            "mark": "dot",
            "mark_pin": "1",
        },
        "pins": pins,
        "package": {"type": "explicit", "pads": pads(s, n), "holes": []},
    });
    let mut v = v;
    if let Some(r) = rating(s.series) {
        v["ratings"] = json!({
            "v_max": r.volts,
            "i_max": r.amps,
            "t_max": r.t_max,
            "rows": [
                {"name": "電流 (1 極あたり)", "value": format!("{} A", r.amps), "condition": format!("交流・直流。{} の電線で。細い電線では電流を少なく見る。何本かの極に分けて流すときも、1 極ごとにこの値まで", r.wire)},
                {"name": "電圧", "value": format!("{} V", r.volts), "condition": "交流・直流"},
                {"name": "使える温度", "value": format!("{}〜+{} °C", r.t_min, r.t_max), "condition": "電流による温度の上がりを含む"},
            ],
        });
    }
    serde_json::from_value(v).map_err(|e| format!("{name}: {e}"))
}

/// Every header of every series in the table.
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: OnceLock<Vec<PartDef>> = OnceLock::new();
    PARTS.get_or_init(|| {
        let mut out = vec![];
        for s in &SERIES {
            for &n in s.circuits {
                match make(s, n) {
                    Ok(p) => out.push(p),
                    Err(e) => eprintln!("jst: {e}"),
                }
            }
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str) -> &'static PartDef {
        bundled_parts().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("{name} is not bundled"))
    }

    /// Every count of the table is a part that validates and builds its footprint, and no two rows make the same name.
    #[test]
    fn every_series_and_count_is_a_valid_part() {
        let total: usize = SERIES.iter().map(|s| s.circuits.len()).sum();
        assert_eq!(bundled_parts().len(), total);
        let names: std::collections::HashSet<&str> = bundled_parts().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names.len(), total, "a part number made twice");
        for p in bundled_parts() {
            assert!(!p.has_errors(), "{}: {:?}", p.name, p.validate());
            assert!(p.footprint().is_ok(), "{}", p.name);
        }
        for n in ["B2B-XH-A", "B20B-XH-A", "S2B-XH-A", "B2B-PH-K-S", "S16B-PH-K-S", "B10P-VH", "B13B-ZR-3.4", "S2B-ZR-3.4", "BM04B-SRSS-TB", "SM20B-SRSS-TB", "B2B-EH", "S15B-EH", "B25P-SHF-1AA", "BS23P-SHF-1AA"] {
            part(n);
        }
        assert!(part("S4B-XH-A").footprint_name.as_deref().unwrap().ends_with("Horizontal"));
    }

    /// The catalogs' dimensions: B = A + (B - A) for each series, and the pins at the pitch from pin 1 at the origin.
    #[test]
    fn bodies_and_pads_match_the_catalogs() {
        // (part, pitch, B from the catalog's table, depth)
        for (name, pitch, b, depth) in [
            ("B2B-XH-A", 2.5, 7.4, 5.75),
            ("B12B-XH-A", 2.5, 32.4, 5.75),
            ("B20B-XH-A", 2.5, 52.4, 5.75),
            ("S5B-XH-A", 2.5, 14.9, 11.5),
            ("B4B-PH-K-S", 2.0, 9.9, 4.5),
            ("B16B-PH-K-S", 2.0, 33.9, 4.5),
            ("S4B-PH-K-S", 2.0, 9.9, 7.6),
            ("B3P-VH", 3.96, 11.82, 8.5),
            ("B10P-VH", 3.96, 39.54, 8.5),
            ("B5B-ZR-3.4", 1.5, 9.0, 3.5),
            ("S5B-ZR-3.4", 1.5, 9.0, 6.0),
            ("BM04B-SRSS-TB", 1.0, 6.0, 2.9),
            ("BM16B-SRSS-TB", 1.0, 18.0, 2.9),
            ("SM04B-SRSS-TB", 1.0, 6.0, 4.25),
            ("B2B-EH", 2.5, 7.5, 3.8),
            ("B15B-EH", 2.5, 40.0, 3.8),
            ("S6B-EH", 2.5, 17.5, 8.2),
        ] {
            let p = part(name);
            let body = p.body.as_ref().unwrap();
            assert!((body.w - b).abs() < 1e-6, "{name}: B {} != {b}", body.w);
            assert!((body.h - depth).abs() < 1e-6, "{name}: depth {}", body.h);
            let fp = p.footprint().unwrap();
            let p1 = fp.pads.iter().find(|q| q.pin == "1").unwrap();
            let p2 = fp.pads.iter().find(|q| q.pin == "2").unwrap();
            assert!(p1.pos.x.abs() < 1e-9 && p1.pos.y.abs() < 1e-9, "{name}: pin 1 at the origin");
            assert!((p2.pos.x - pitch).abs() < 1e-9 && p2.pos.y.abs() < 1e-9, "{name}: pin 2 a pitch to the right");
        }
        // XH: pins 2.35 from the lock-side face and 3.4 from the other (the catalog's side view)
        let xh = part("B2B-XH-A").body.as_ref().unwrap();
        assert!((xh.y + xh.h / 2.0 - 2.35).abs() < 1e-9 && (xh.y - xh.h / 2.0 + 3.4).abs() < 1e-9);
        // XH side entry: the mating face C = 9.2 mm below the pins
        let s = part("S2B-XH-A").body.as_ref().unwrap();
        assert!((s.y - s.h / 2.0 + 9.2).abs() < 1e-9);
    }

    /// SH: the fixing pads 0.7 mm past the end pins, above the pins (top entry) or below them (side entry), not wired.
    #[test]
    fn sh_has_its_fixing_pads() {
        for (name, dy) in [("BM04B-SRSS-TB", 2.525), ("SM04B-SRSS-TB", -3.875)] {
            let p = part(name);
            let fp = p.footprint().unwrap();
            let mp: Vec<_> = fp.pads.iter().filter(|q| q.pin == "MP").collect();
            assert_eq!(mp.len(), 2);
            let xs: Vec<f64> = mp.iter().map(|q| q.pos.x).collect();
            assert!(xs.iter().any(|x| (x + 1.3).abs() < 1e-9) && xs.iter().any(|x| (x - 4.3).abs() < 1e-9), "{xs:?}");
            assert!(mp.iter().all(|q| (q.pos.y - dy).abs() < 1e-9), "{name}");
            assert!(fp.pads.iter().all(|q| q.drill.is_none()), "surface mount");
            assert_eq!(p.pins.iter().find(|q| q.number == "MP").map(|q| q.name.as_str()), Some("NC"));
        }
        // side entry: the outline from 0.2 below the fixing pads' lower edge (the land pattern's (0.2))
        let b = part("SM04B-SRSS-TB").body.as_ref().unwrap();
        assert!((b.y - b.h / 2.0 - (-3.875 - 0.9 - 0.2)).abs() < 1e-9);
    }

    /// The names: two digits for SH, the series' own pattern for the rest.
    /// Every header carries its series' catalog ratings (current per circuit, voltage, temperature).
    #[test]
    fn every_header_has_its_ratings() {
        for p in bundled_parts() {
            let r = p.ratings.as_ref().unwrap_or_else(|| panic!("{} has no ratings", p.name));
            assert!(r.i_max.is_some() && r.v_max.is_some() && r.t_max.is_some(), "{}", p.name);
            assert_eq!(r.rows.len(), 3, "{}", p.name);
        }
        let xh = part("B2B-XH-A").ratings.as_ref().unwrap();
        assert_eq!((xh.i_max, xh.v_max, xh.t_max), (Some(3.0), Some(250.0), Some(85.0)));
        let vh = part("B2P-VH").ratings.as_ref().unwrap();
        assert_eq!((vh.i_max, vh.v_max, vh.t_max), (Some(10.0), Some(250.0), Some(105.0)));
        let sh = part("BM02B-SRSS-TB").ratings.as_ref().unwrap();
        assert_eq!((sh.i_max, sh.v_max), (Some(1.0), Some(50.0)));
    }

    #[test]
    fn part_numbers() {
        let by = |p: &str| SERIES.iter().find(|s| s.pattern == p).unwrap();
        assert_eq!(by("B{n}B-XH-A").name(2), "B2B-XH-A");
        assert_eq!(by("BM{nn}B-SRSS-TB").name(4), "BM04B-SRSS-TB");
        assert_eq!(by("B{n}P-VH").name(10), "B10P-VH");
        assert_eq!(by("BS{n}P-SHF-1AA").name(19), "BS19P-SHF-1AA");
    }
}
