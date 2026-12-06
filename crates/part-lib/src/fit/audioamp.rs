//! A low-voltage audio power amplifier with its gain network inside (LM386: 4–12 V, gain 20 to 200 by pins 1 and 8, the output
//! biased at half the supply): a model built as the data sheet's schematic is, so that what is connected to the gain pins
//! (a capacitor from 1 to 8 for 200, a resistor and capacitor in series for a gain in between, an RC from 1 to 5 for a bass
//! boost) and to the bypass pin (pin 7, the supply rejection) acts as on the real part.
//!
//! The inputs' emitters follow the inputs (pin 1 on the + side; the − side's emitter is inside, 150 Ω from pin 8, and pins 1
//! and 8 have 1.35 kΩ between them). The output feeds back through 15 kΩ to pin 1; the − side's emitter takes its bias
//! through two 15 kΩ from the supply, the bypass pin at their junction. The current mirror makes the two emitter currents equal:
//! a high-gain stage moves the output until they are, so the output sits near half the supply and the gain is 1 + 2 Rf / Rg.
//! The output swings to `headroom` from either rail, through `rout`, up to `ilim`. Built from the data sheet (not fitted).

use super::Out;
use super::num::g;
use serde::Deserialize;
use std::f64::consts::PI;

#[derive(Clone, Debug, Deserialize)]
pub struct AudioAmpSpec {
    #[serde(flatten)]
    pub common: super::Common,
    pub cite: String,
    #[serde(default)]
    pub from_figures: String,
    /// The feedback resistor from the output to pin 1 (Ω), the gain resistors between pins 1 and 8 and from pin 8 to the − side (Ω).
    pub rf: f64,
    pub rg1: f64,
    pub rg2: f64,
    /// Each of the two bias resistors from the supply to the − side, the bypass pin between them (Ω).
    pub rbias: f64,
    /// The input resistance to GND (Ω) and the input bias current (A, out of the pins).
    pub rin: f64,
    pub ib: f64,
    /// The supply current with no signal (A) at `vs0` (V), and its rise per volt (A/V).
    pub iq: f64,
    pub vs0: f64,
    pub iq_slope: f64,
    /// The bandwidth (Hz, −3 dB) and the gain (dB) the data sheet gives with pins 1 and 8 open, and with a capacitor between them.
    pub bw: f64,
    pub gain_db: f64,
    pub gain_max_db: f64,
    /// The output's swing short of either rail with no load (V), its resistance (Ω) and its peak current (A).
    pub headroom: f64,
    pub rout: f64,
    pub ilim: f64,
    /// The supply rejection (dB) with the bypass capacitor `byp` (F) at 1 kHz, compared only.
    #[serde(default)]
    pub psrr: Option<[f64; 2]>,
}

/// The loop's DC gain (not in the data sheet).
const LOOP: f64 = 1e4;

/// Gain with an impedance `rg` between the inputs' emitters.
fn gain(p: &AudioAmpSpec, rg: f64) -> f64 {
    1.0 + 2.0 * p.rf / rg
}

/// The `.subckt` (pins: g1 inm inp gnd out vs byp g8, the part's pin order 1 to 8).
pub fn audioamp_model(p: &AudioAmpSpec) -> String {
    let n = &p.common.name;
    // the stage's transresistance: R and C of its node, a pole where the loop (1/Rf of feedback) crosses 1 at `bw`
    let (r, gm) = (1e6, LOOP * p.rf / 1e6);
    let fp = p.bw / LOOP;
    let c = 1.0 / (2.0 * PI * fp * r);
    let mut l = vec![format!(".subckt {n} g1 inm inp gnd out vs byp g8")];
    l.push(format!(
        "* inputs: {} to GND, {} nA out of each pin",
        super::reference::ohm_text(p.rin),
        g(p.ib * 1e9, 3)
    ));
    l.extend([
        format!("Rinp inp gnd {}", g(p.rin, 6)),
        format!("Rinm inm gnd {}", g(p.rin, 6)),
        format!("Bibp gnd inp I={}", g(p.ib, 6)),
        format!("Bibm gnd inm I={}", g(p.ib, 6)),
    ]);
    l.push(format!(
        "* the inputs' emitters follow the inputs: pin 1 (+ side) and e2 (- side), {} between pins 1 and 8 and {} from pin 8 to e2",
        super::reference::ohm_text(p.rg1),
        super::reference::ohm_text(p.rg2)
    ));
    l.extend([
        "Bf1 f1 gnd V=V(inp,gnd)".into(),
        "Vs1 g1 f1 DC 0".into(),
        "Bf2 f2 gnd V=V(inm,gnd)".into(),
        "Vs2 e2 f2 DC 0".into(),
        format!("Rg1 g1 g8 {}", g(p.rg1, 6)),
        format!("Rg2 g8 e2 {}", g(p.rg2, 6)),
    ]);
    l.push(format!("* feedback {} from the output to pin 1; the - side's bias {} + {} from the supply, the bypass pin between", super::reference::ohm_text(p.rf), super::reference::ohm_text(p.rbias), super::reference::ohm_text(p.rbias)));
    l.extend([format!("Rf out g1 {}", g(p.rf, 6)), format!("Rb1 vs byp {}", g(p.rbias, 6)), format!("Rb2 byp e2 {}", g(p.rbias, 6))]);
    l.push(format!("* the mirror: a stage moves the output until the two emitter currents are equal (loop gain {} at DC, {} kHz bandwidth)", g(LOOP, 3), g(p.bw / 1e3, 4)));
    l.extend([
        format!("Bgm gnd oi I={}*(I(Vs2)-I(Vs1))", g(gm, 6)),
        format!("Roi oi gnd {}", g(r, 6)),
        format!("Coi oi gnd {}", g(c, 6)),
    ]);
    l.push(format!(
        "* the output: {} V short of either rail, {} in series, {} A at most",
        g(p.headroom, 3),
        super::reference::ohm_text(p.rout),
        g(p.ilim, 3)
    ));
    l.push(format!("Bo ox gnd V=limit(V(oi,gnd),{h},V(vs,gnd)-{h})", h = g(p.headroom, 6)));
    l.push(format!("Bout ox out I=limit(V(ox,out)/{},-{i},{i})", g(p.rout, 6), i = g(p.ilim, 6)));
    l.push("* the output's current when it sources comes from the supply".into());
    l.push(format!("Bsrc vs gnd I=max(limit(V(ox,out)/{},-{i},{i}),0)", g(p.rout, 6), i = g(p.ilim, 6)));
    l.push(format!("* supply current {} mA at {} V, {} mA more each volt", g(p.iq * 1e3, 3), g(p.vs0, 3), g(p.iq_slope * 1e3, 3)));
    // less what the bias divider and the feedback resistor already draw (the supply over 2 Rb, half of it over Rf)
    let inside = 1.0 / (2.0 * p.rbias) + 0.5 / p.rf;
    l.push(format!("Bq vs gnd I=({}+{}*V(vs,gnd))*tanh(V(vs,gnd))", g(p.iq - p.iq_slope * p.vs0, 6), g(p.iq_slope - inside, 6)));
    l.push(format!(".ends {n}"));
    l.join("\n")
}

pub fn audioamp_limits(p: &AudioAmpSpec) -> Vec<String> {
    let mut v = vec![format!(
        "{} の値から、データシートの中の回路と同じ形で作った動作モデルです (ゲイン {} 倍・ピン 1 と 8 の間にコンデンサで {} 倍、帯域 {} kHz、出力は電源の半分のあたり)。ピン 1・8 の間のコンデンサや抵抗、ピン 1 と 5 の間の RC (低音を持ち上げる)、ピン 7 のバイパスのコンデンサ (電源のノイズを除く) が、実物と同じように効きます。",
        p.cite,
        g(gain(p, p.rg1 + p.rg2), 3),
        g(gain(p, p.rg2), 3),
        g(p.bw / 1e3, 3)
    )];
    if !p.from_figures.is_empty() {
        v.push(format!("表に無い値は図から: {}。", p.from_figures));
    }
    v.push(format!(
        "中の抵抗はデータシートの値 (帰還 {}、ピン 1・8 の間 {}、ピン 8 の先 {}) で、ゲインは 1 + 2 × 帰還 ÷ (ピン 1 からの抵抗) です。表の 26 dB (20 倍) より少し大きい {} 倍になります。",
        super::reference::ohm_text(p.rf),
        super::reference::ohm_text(p.rg1),
        super::reference::ohm_text(p.rg2),
        g(gain(p, p.rg1 + p.rg2), 3)
    ));
    v.push(format!(
        "出力は電源とGNDから {} V 手前まで振れ、{} を通り、{} A で頭打ちになります (データシートの図の出力の振れから)。",
        g(p.headroom, 3),
        super::reference::ohm_text(p.rout),
        g(p.ilim, 3)
    ));
    v.push("扱わないもの: ひずみ (クロスオーバー)、入力のオフセット、雑音、発熱による保護、温度による変化。ゲイン 9 倍より下では実物は発振しやすいですが、このモデルは発振しません。".into());
    v
}

pub fn check_audioamp(p: &AudioAmpSpec) -> Result<(), String> {
    for (what, v) in [
        ("帰還の抵抗", p.rf),
        ("ピン 1・8 の間の抵抗", p.rg1),
        ("ピン 8 の先の抵抗", p.rg2),
        ("バイアスの抵抗", p.rbias),
        ("入力の抵抗", p.rin),
        ("電源電流", p.iq),
        ("電源電流の電圧", p.vs0),
        ("帯域", p.bw),
        ("出力の振れの余り", p.headroom),
        ("出力の抵抗", p.rout),
        ("出力の電流の上限", p.ilim),
    ] {
        if !(v.is_finite() && v > 0.0) {
            return Err(format!("{what}は 0 より大きい数にしてください"));
        }
    }
    if !(p.ib.is_finite() && p.ib >= 0.0 && p.iq_slope.is_finite()) {
        return Err("入力のバイアス電流と電源電流の傾きは数にしてください".into());
    }
    Ok(())
}

pub(super) fn fit_audioamp(p: &AudioAmpSpec) -> Result<Out, String> {
    check_audioamp(p)?;
    let db = |x: f64| 20.0 * x.log10();
    let mut rows = vec![
        super::row("AV", "ピン 1・8 を開放".into(), p.gain_db, db(gain(p, p.rg1 + p.rg2)), "dB"),
        super::row("AV", "ピン 1・8 の間にコンデンサ".into(), p.gain_max_db, db(gain(p, p.rg2)), "dB"),
        super::row("IQ", format!("VS = {} V", g(p.vs0, 3)), p.iq * 1e3, p.iq * 1e3, "mA"),
        super::row("RIN", String::new(), p.rin / 1e3, p.rin / 1e3, "kΩ"),
    ];
    if let Some([db_ds, c]) = p.psrr {
        // the bypass node against the supply at 1 kHz: Rb1 to the supply, Rb2 (to the - side's emitter, still) beside the capacitor
        let x = 2.0 * PI * 1e3 * p.rbias * c;
        // Z = Rb2 / (1 + jx); k = |Z| / |Rb1 + Z| = 1 / |2 + jx|
        let k = 1.0 / (4.0 + x * x).sqrt();
        // the mirror's balance moves the output Rf / Rb2 of the bypass node's ripple
        let model = -db(k * p.rf / p.rbias);
        rows.push(super::Row { compare_only: true, ..super::row("PSRR", format!("1 kHz、バイパス {} µF", g(c * 1e6, 3)), db_ds, model, "dB") });
    }
    Ok((audioamp_model(p), audioamp_limits(p), rows, vec![]))
}
