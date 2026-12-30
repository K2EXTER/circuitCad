//! Resistor networks in one row of pins (Bourns 4600X, thick film): bussed (circuit 101: every resistor from pin 1 to a pin of
//! its own) and isolated (102: a resistor between each pair of pins). One data sheet, whose table of popular values and whose
//! drawing (the length follows the number of pins) are expanded here into one part per circuit, number of pins and resistance; a
//! circuit with its number of pins is one row of the parts list, with a drum of the resistances (`drumfam.rs`).

use crate::PartDef;
use crate::drumfam::{Family, Member};
use serde_json::json;

const DATASHEET: &str = "https://www.bourns.com/docs/product-datasheets/4600x.pdf";
const SOURCE: &str = "Bourns 4600X Series データシート (REV. 10/1/20)";

/// (circuit, pins): the ones shops sell most; the data sheet has 4 to 14 pins.
const KINDS: &[(u32, usize)] = &[(101, 5), (101, 6), (101, 7), (101, 8), (101, 9), (101, 10), (102, 4), (102, 6), (102, 8), (102, 10)];

/// The data sheet's popular values (circuits 101 and 102), as the codes of its part numbers.
const CODES: &[u32] = &[
    100, 220, 270, 330, 390, 470, 560, 680, 820, 101, 121, 151, 181, 221, 271, 331, 391, 471, 561, 681, 821, 102, 122, 152, 182, 202, 222, 272, 332, 392, 472, 562, 682, 822, 103, 123, 153, 183, 203, 223, 273, 333, 393, 473,
    563, 683, 823, 104, 124, 154, 184, 224, 274, 334, 394, 474, 564, 684, 824, 105,
];

fn ohms(code: u32) -> f64 {
    f64::from(code / 10) * 10f64.powi((code % 10) as i32)
}

fn text(ohm: f64) -> String {
    format!("{}Ω", crate::passive::eng(ohm).replace("Meg", "M"))
}

/// ± Ohm: 1 Ohm below 50 Ohm, else 2 %.
fn tolerance(ohm: f64) -> (f64, &'static str) {
    if ohm < 50.0 { (1.0, "±1 Ω") } else { (ohm * 0.02, "±2 %") }
}

fn part_name(circuit: u32, pins: usize, code: u32) -> String {
    format!("46{pins:02}X-{circuit}-{code}LF")
}

/// Every part (made once).
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| KINDS.iter().flat_map(|&(c, n)| CODES.iter().filter_map(move |&code| make(c, n, code).ok())).collect())
}

/// One family per circuit and number of pins.
pub fn families() -> Vec<Family> {
    KINDS
        .iter()
        .map(|&(c, n)| {
            let count = if c == 101 { n - 1 } else { n / 2 };
            Family {
                maker: "Bourns".into(),
                series: format!("46{n:02}X-{c}"),
                kind: if c == 101 { format!("集合抵抗 {count} 素子 (片側共通)") } else { format!("集合抵抗 {count} 素子 (独立)") },
                size: format!("SIP-{n}"),
                default: part_name(c, n, 103),
                members: CODES.iter().map(|&code| Member { name: part_name(c, n, code), key: ohms(code), label: text(ohms(code)) }).collect(),
                drum: "1 素子の抵抗",
                drum_tip: "入っている抵抗 1 本ずつの値です (全部同じ値)。LED の電流制限なら 220〜470 Ω、プルアップなら 4.7〜10 kΩ がよく使われます。ホイール・上下のドラッグ・上下の行のクリックで回します",
                range: "10 Ω〜1 MΩ".into(),
                search: "集合抵抗 抵抗アレイ ネットワーク抵抗 SIP プルアップ LED",
            }
        })
        .collect()
}

fn make(circuit: u32, pins: usize, code: u32) -> Result<PartDef, String> {
    let name = part_name(circuit, pins, code);
    let ohm = ohms(code);
    let (tol, tol_text) = tolerance(ohm);
    let bussed = circuit == 101;
    let count = if bussed { pins - 1 } else { pins / 2 };
    // the power: 0.2 W a resistor (bussed), 0.3 W (isolated), and 0.125 W a pin for the package, at 70 °C
    let each = if bussed { 0.2 } else { 0.3 };
    let total = 0.125 * pins as f64;
    let sub: String = format!("RN_{name}").chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let mut lines = vec![format!(".subckt {sub} {}", (1..=pins).map(|p| format!("p{p}")).collect::<Vec<_>>().join(" "))];
    for k in 1..=count {
        let (a, b) = if bussed { (1, k + 1) } else { (2 * k - 1, 2 * k) };
        lines.push(format!("R{k} p{a} p{b} {}", crate::passive::eng(ohm)));
        lines.push(format!("* spread R{k} {} {} 抵抗値 (data sheet: {tol_text})", crate::fit::num::g(ohm - tol, 6), crate::fit::num::g(ohm + tol, 6)));
    }
    lines.push(format!(".ends {sub}"));
    let pin = |p: usize| {
        let (label, side) = match (bussed, p) {
            (true, 1) => ("COM".to_string(), "left"),
            (true, p) => (format!("R{}", p - 1), "right"),
            (false, p) => (format!("R{}{}", p.div_ceil(2), if p % 2 == 1 { "A" } else { "B" }), if p % 2 == 1 { "left" } else { "right" }),
        };
        json!({"number": p.to_string(), "name": label, "side": side, "kind": "passive"})
    };
    let x0 = -2.54 * (pins as f64 - 1.0) / 2.0;
    let pads: Vec<_> = (0..pins)
        .map(|k| json!({"pin": (k + 1).to_string(), "x": ((x0 + 2.54 * k as f64) * 1000.0).round() / 1000.0, "y": 0.0, "shape": if k == 0 { "rect" } else { "circle" }, "w": 1.6, "h": 1.6, "drill": 0.9, "slot": 0.0, "slot_v": false}))
        .collect();
    let how = if bussed {
        format!("ピン 1 が共通で、ピン 2〜{pins} との間に {} が 1 本ずつ入っています。LED をまとめて光らせるときや、マイコンのピンのプルアップをまとめて付けるときに。向きがあり、丸い印の側がピン 1 です", text(ohm))
    } else {
        format!("となり合う 2 本ずつ (1-2、3-4、…) の間に {} が 1 本ずつ、独立に入っています", text(ohm))
    };
    let v = json!({
        "name": name,
        "category": "抵抗",
        "description": format!("Bourns {name} 集合抵抗 {} × {count} 素子 {tol_text} ({} ピン、2.54 mm 間隔の 1 列)。{how}。1 素子 {} W、全体で {} W まで (70 ℃)。穴径とパッドは足の太さからの目安。{SOURCE} で確かめた (2026-12-30)", text(ohm), pins, crate::fit::num::g(each, 3), crate::fit::num::g(total, 3)),
        "datasheet": DATASHEET,
        "prefix": "RN",
        "value": crate::passive::eng(ohm),
        "pins": (1..=pins).map(pin).collect::<Vec<_>>(),
        "package": {"type": "explicit", "pads": pads, "holes": []},
        "footprint_name": format!("R_Array_SIP{pins}"),
        "height": 5.08,
        "body": {"shape": "rect", "w": ((2.54 * pins as f64 - 0.05) * 1000.0).round() / 1000.0, "h": 2.49, "x": 0.0, "y": 0.0, "mark": "dot", "mark_pin": "1"},
        "sim": {
            "kind": "subckt",
            "name": sub,
            "text": lines.join("\n"),
            "pins": (1..=pins).map(|p| p.to_string()).collect::<Vec<_>>(),
            "limits": [
                format!("ただの抵抗 {count} 本です。許容差 {tol_text} は、ばらつき・最悪ケースの解析でだけ入ります。温度による変化 (±100 ppm/℃、50 Ω 未満は ±250 ppm/℃) は入っていません。"),
                "電力の点検は全体の合計だけです。1 素子の上限は定格の表で確かめてください。",
            ],
            "origin": {"kind": "equivalent", "source": SOURCE},
        },
        "ratings": {
            "v_max": 100.0,
            "p_max": total,
            "t_max": 125.0,
            "derate_from": 70.0,
            "rows": [
                {"name": "抵抗値", "value": format!("{} {tol_text}", text(ohm)), "condition": format!("{count} 素子、全部同じ")},
                {"name": "1 素子の電力", "value": format!("{} W", crate::fit::num::g(each, 3)), "condition": "70 ℃まで"},
                {"name": "全体の電力", "value": format!("{} W", crate::fit::num::g(total, 3)), "condition": "70 ℃まで。125 ℃で 0"},
                {"name": "最高使用電圧", "value": "100 V", "condition": ""},
                {"name": "使える温度", "value": "−55〜125 ℃", "condition": ""},
            ],
        },
    });
    serde_json::from_value(v).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_network_has_its_resistors_and_pins() {
        assert_eq!(bundled_parts().len(), KINDS.len() * CODES.len());
        for p in bundled_parts() {
            assert!(!p.has_errors(), "{}: {:?}", p.name, p.validate());
            assert!(crate::drumfam::member(&p.name).is_some(), "{}", p.name);
        }
        let part = |n: &str| bundled_parts().iter().find(|p| p.name == n).unwrap();
        // the 9-pin bussed one: 8 resistors from pin 1; its length is 9 pins' (the drawing's 22.81 mm)
        let p = part("4609X-101-103LF");
        let t = &p.sim.as_ref().unwrap().text;
        assert!(t.contains("R1 p1 p2 10k") && t.contains("R8 p1 p9 10k") && !t.contains("R9 "), "{t}");
        assert!((p.body.as_ref().unwrap().w - 22.81).abs() < 0.01);
        assert_eq!(p.ratings.as_ref().unwrap().p_max, Some(1.125));
        let t = &part("4608X-102-331LF").sim.as_ref().unwrap().text;
        assert!(t.contains("R1 p1 p2 330") && t.contains("R4 p7 p8 330"), "{t}");
        assert!(part("4606X-101-100LF").sim.as_ref().unwrap().text.contains("* spread R1 9 11"));
    }
}
