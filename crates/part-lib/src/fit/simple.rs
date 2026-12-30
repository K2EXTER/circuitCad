//! Two-terminal parts whose model follows from a few table values, no curve to fit (Q1): an NTC thermistor (R25 and B, the
//! resistance following the simulation's temperature, as the bundled `NTC_10k_B3950`), a quartz crystal or ceramic resonator
//! (the motional R-L-C with the shunt capacitance C0, as the bundled `XTAL_12MHz_3225`) and a TVS diode (its stand-off
//! voltage, breakdown voltage at the test current and clamping voltage at the peak pulse current, a diode's breakdown) and a
//! signal or power relay with one coil and one changeover (or make) contact (the coil's resistance, its operate and release
//! voltages and times, the contact's resistance: a latch with hysteresis driving two switches, as the bundled `TQ2-L2-5V`).

use super::{LAST_WORD, Out, Row, amps, num::g, row};
use serde::Deserialize;

const VT: f64 = 0.025852;

/// An NTC thermistor.
#[derive(Clone, Debug, Deserialize)]
pub struct NtcSpec {
    #[serde(flatten)]
    pub common: super::Common,
    /// Resistance at 25 °C (Ω).
    pub r25: f64,
    /// The B constant (K) and its range as the data sheet names it ("B25/85").
    pub b: f64,
    #[serde(default)]
    pub b_range: String,
    /// The data sheet's R-T table: (°C, Ω), compared with the B equation.
    #[serde(default)]
    pub table: Vec<[f64; 2]>,
    /// The dissipation constant (mW/K), in the notes: self-heating is not in the model.
    #[serde(default)]
    pub dissipation: Option<f64>,
}

/// R(T) of the B equation.
pub fn ntc_r(r25: f64, b: f64, t_c: f64) -> f64 {
    r25 * (b * (1.0 / (t_c + 273.15) - 1.0 / 298.15)).exp()
}

/// The B constant that fits an R-T table best (least squares of ln(R / R25) against 1/T − 1/298.15 K, through R25 at 25 °C),
/// with the table's range of temperatures ("B0/100"), for a data sheet that gives the table but not B, or B for another range
/// than the one the circuit works in. None with fewer than one point away from 25 °C.
pub fn ntc_b_from_table(r25: f64, table: &[[f64; 2]]) -> Option<(f64, String)> {
    let pts: Vec<(f64, f64)> = table.iter().filter(|[t, r]| (t - 25.0).abs() > 0.5 && *r > 0.0).map(|[t, r]| (1.0 / (t + 273.15) - 1.0 / 298.15, (r / r25).ln())).collect();
    if pts.is_empty() || r25.is_nan() || r25 <= 0.0 {
        return None;
    }
    let b = pts.iter().map(|(x, y)| x * y).sum::<f64>() / pts.iter().map(|(x, _)| x * x).sum::<f64>();
    let (lo, hi) = table.iter().fold((f64::MAX, f64::MIN), |(lo, hi), [t, _]| (lo.min(*t), hi.max(*t)));
    Some((b, format!("B{}/{} (表から)", g(lo, 3), g(hi, 3))))
}

pub(super) fn fit_ntc(s: &NtcSpec) -> Result<Out, String> {
    if !(s.r25 > 0.0) || !(s.b > 0.0) {
        return Err("25 °C の抵抗と B 定数は 0 より大きい値にしてください".into());
    }
    if !(500.0..=10000.0).contains(&s.b) {
        return Err(format!("B 定数 {} K は NTC サーミスタとしては外れています (ふつう 2000〜5000 K)。単位を確かめてください", g(s.b, 4)));
    }
    let name = &s.common.name;
    let text = format!(".subckt {name} a b\n* resistance follows the circuit temperature\nBr a b I=V(a,b)/({}*exp({}*(1/(temp+273.15)-1/298.15)))\n.ends {name}", g(s.r25, 6), g(s.b, 6));
    let rows: Vec<Row> = s.table.iter().map(|[t, r]| row("R", format!("{} °C", g(*t, 4)), *r, ntc_r(s.r25, s.b, *t), "Ω")).collect();
    let range = if s.b_range.is_empty() { String::new() } else { format!(" ({})", s.b_range) };
    let mut limits = vec![
        "抵抗値はシミュレーションの温度で決まります。温度は解析タブの温度の設定・温度スイープで変わります (回路全体が同じ温度になります)。".to_string(),
        match s.dissipation {
            Some(d) => format!("自己発熱 (流す電流で温度が上がる。熱放散定数 {} mW/K) と熱の伝わりの遅れは入っていません。電流を流しすぎると実物は測定値がずれます。", g(d, 3)),
            None => "自己発熱 (流す電流で温度が上がる) と熱の伝わりの遅れは入っていません。電流を流しすぎると実物は測定値がずれます。".to_string(),
        },
        format!("B 定数{range}の式で近似しています。B を決めた範囲の外では、データシートの抵抗-温度表とずれます。"),
    ];
    limits.push(LAST_WORD.to_string());
    let mut notes = vec![];
    if let Some(w) = rows.iter().max_by(|a, b| a.error_pct().abs().total_cmp(&b.error_pct().abs())).filter(|r| r.error_pct().abs() > 5.0) {
        notes.push(format!("{} では B の式が表と {:.0} % ずれます (B 定数は 2 つの温度の間で決めた値です)", w.at, w.error_pct()));
    }
    Ok((text, limits, rows, notes))
}

/// A quartz crystal or a ceramic resonator.
#[derive(Clone, Debug, Deserialize)]
pub struct CrystalSpec {
    #[serde(flatten)]
    pub common: super::Common,
    /// The nominal frequency (Hz): at the load capacitance `cl` when it is given, else the series resonance.
    pub f: f64,
    /// The equivalent series resistance (Ω): the data sheet's max, usually.
    pub esr: f64,
    /// The shunt capacitance C0 (F).
    pub c0: f64,
    /// The motional capacitance C1 (F); none: a usual value for the frequency is assumed and said so.
    #[serde(default)]
    pub c1: Option<f64>,
    /// The load capacitance CL (F) the nominal frequency is for.
    #[serde(default)]
    pub cl: Option<f64>,
}

/// The motional capacitance assumed when the data sheet does not give it: about 3 fF for an SMD quartz crystal below
/// 20 MHz, rising to 6 fF above (a few makers' typical values).
fn usual_c1(f: f64) -> f64 {
    if f < 20e6 { 3e-15 } else { 6e-15 }
}

pub(super) fn fit_crystal(s: &CrystalSpec) -> Result<Out, String> {
    if !(s.f > 1e3 && s.f < 1e9) {
        return Err("周波数は 1 kHz〜1 GHz で入れてください (12 MHz なら 12M)".into());
    }
    if !(s.esr > 0.0) || !(s.c0 > 0.0 && s.c0 < 1e-9) {
        return Err("ESR は 0 より大きく、並列容量 C0 は pF の大きさ (例: 3p) で入れてください".into());
    }
    let mut notes = vec![];
    let c1 = match s.c1 {
        Some(c) if c > 0.0 && c < 1e-11 => c,
        Some(_) => return Err("等価直列容量 C1 は fF の大きさ (例: 5f) で入れてください".into()),
        None => {
            notes.push(format!("等価直列容量 C1 がデータシートに無いので、ふつうの値 {} F を使いました。発振の起動や引き込み (負荷容量による周波数のずれ) の大きさが変わります", g(usual_c1(s.f), 2)));
            usual_c1(s.f)
        }
    };
    // the nominal frequency is the load resonance with CL: the series resonance a little below it
    let fs = match s.cl {
        Some(cl) if cl > 0.0 => s.f / (1.0 + c1 / (2.0 * (s.c0 + cl))),
        _ => s.f,
    };
    let w = 2.0 * std::f64::consts::PI * fs;
    let lm = 1.0 / (w * w * c1);
    let name = &s.common.name;
    let text = format!(".subckt {name} a b\nRm a n1 {}\nLm n1 n2 {}\nCm n2 b {}\nC0 a b {}\n.ends {name}", g(s.esr, 4), g(lm, 6), g(c1, 6), g(s.c0, 4));
    // a clock crystal's coil and capacitor are gigaohms at its frequency: the solver's own leak at each node (1e-12 S) would move its
    // resonance by hundreds of ppm. The same branch at a 100 000th of the impedance, seen through a 1:1 voltage and its current / 1e5
    let text = if s.f < 1e6 {
        let k = 1e5;
        format!(
            ".subckt {name} a b\n* Rm {} ohm, Lm {} H, Cm {} F, at a 100000th of their impedance (the solver's leak at the nodes between them)\nE1 m b a b 1\nVs m n0 DC 0\nRm n0 n1 {}\nLm n1 n2 {}\nCm n2 b {}\nF1 a b Vs {}\nC0 a b {}\n.ends {name}",
            g(s.esr, 4),
            g(lm, 6),
            g(c1, 6),
            g(s.esr / k, 4),
            g(lm / k, 8),
            g(c1 * k, 6),
            g(1.0 / k, 4),
            g(s.c0, 4)
        )
    } else {
        text
    };
    let model_fs = 1.0 / (2.0 * std::f64::consts::PI * (lm * c1).sqrt());
    let mut rows = vec![row("直列共振", "Rm-Lm-Cm".into(), fs / 1e6, model_fs / 1e6, "MHz")];
    if let Some(cl) = s.cl.filter(|c| *c > 0.0) {
        let fl = model_fs * (1.0 + c1 / (2.0 * (s.c0 + cl)));
        rows.push(row("負荷共振", format!("CL = {} pF", g(cl * 1e12, 3)), s.f / 1e6, fl / 1e6, "MHz"));
    }
    let q = w * lm / s.esr;
    let limits = vec![
        format!("等価回路 (Rm = {} Ω、Lm = {}H、Cm = {}F、C0 = {}F、Q ≈ {:.0}) だけで、温度や駆動レベルによる周波数の変化は入っていません。負荷容量による引き込みは等価回路の式のとおりです。", g(s.esr, 3), crate::passive::eng(lm), crate::passive::eng(c1), crate::passive::eng(s.c0), q),
        "ESR はデータシートの最大値 (実物はふつうそれより小さい) です。".into(),
        "マイコンの中の発振回路 (反転アンプ) はないので、このモデルだけでは発振しません。AC 解析で共振を見るか、発振回路と組んで使います。".into(),
        LAST_WORD.into(),
    ];
    Ok((text, limits, rows, notes))
}

/// A TVS diode (unidirectional, or bidirectional: two in series back to back).
#[derive(Clone, Debug, Deserialize)]
pub struct TvsSpec {
    #[serde(flatten)]
    pub common: super::Common,
    /// The reverse stand-off voltage VRWM (V) and the leakage at it IR (A).
    pub vrwm: f64,
    pub ir: f64,
    /// The breakdown voltage VBR (V, the table's min or typ) at the test current IT (A).
    pub vbr: f64,
    pub it: f64,
    /// The clamping voltage VC (V) at the peak pulse current IPP (A).
    pub vc: f64,
    pub ipp: f64,
    /// The capacitance at 0 V (F).
    #[serde(default)]
    pub cj: Option<f64>,
    #[serde(default)]
    pub bidirectional: bool,
    /// Two lines in one SOT-23 (pins 1 and 2 the lines, 3 the ground), each clamped both ways: the values above are for a line
    /// above the ground, these for a line below it (SM712: 12 V and 7 V). The same for a symmetric one (a CAN protector).
    #[serde(default)]
    pub below: Option<TvsSide>,
}

/// The other direction of a two-line TVS (`TvsSpec::below`), at the same test current.
#[derive(Clone, Debug, Deserialize)]
pub struct TvsSide {
    pub vrwm: f64,
    pub ir: f64,
    pub vbr: f64,
    pub vc: f64,
    pub ipp: f64,
}

/// The emission coefficient of the forward diode.
const IS: f64 = 1e-12;

/// The voltage of the model at a reverse current `i`: the breakdown's knee and the series resistance (plus the forward drop of the
/// other diode of a bidirectional one).
fn tvs_v(bv: f64, ibv: f64, nbv: f64, rs: f64, bi: bool, i: f64) -> f64 {
    let knee = if i > ibv { nbv * VT * (i / ibv).ln() } else { -nbv * VT * (ibv / i).ln() };
    let fwd = if bi { VT * (i / IS + 1.0).ln() + rs * i } else { 0.0 };
    bv + knee + rs * i + fwd
}

/// A two-line TVS: each line has a path for each direction, a steering diode and a breakdown diode of its own, so that both
/// clamping voltages hold. The capacitance is a capacitor from the line to the ground.
fn fit_two_lines(s: &TvsSpec, below: &TvsSide) -> Result<Out, String> {
    let name = &s.common.name;
    let one = |n: &str, d: &TvsSide| fit_tvs(&TvsSpec { common: super::Common { name: n.into(), ..s.common.clone() }, vrwm: d.vrwm, ir: d.ir, vbr: d.vbr, vc: d.vc, ipp: d.ipp, cj: None, bidirectional: true, below: None, ..s.clone() });
    let up = TvsSide { vrwm: s.vrwm, ir: s.ir, vbr: s.vbr, vc: s.vc, ipp: s.ipp };
    let (tu, _, ru, nu) = one("UP", &up)?;
    let (td, _, rd, nd) = one("DN", below)?;
    let card = |t: &str| t.lines().find(|l| l.starts_with(".model")).unwrap_or_default().to_string();
    // the steering diodes: the breakdown diode's forward curve without its breakdown
    let steer = |t: &str| {
        let c = card(t);
        let rs = c.split("RS=").nth(1).and_then(|x| x.split(' ').next()).unwrap_or("1m").to_string();
        (c, rs)
    };
    let ((cu, su), (cd, sd)) = (steer(&tu), steer(&td));
    let cap = |p: &str| s.cj.filter(|c| *c > 0.0).map_or(String::new(), |c| format!("C{p} {p} p3 {}\n", g(c, 4)));
    let mut text = format!(".subckt {name} p1 p2 p3\n* each line: above the ground through a steering diode and the UP breakdown, below it the DN one\n");
    for (k, p) in [("1", "p1"), ("2", "p2")] {
        text += &format!("DS{k}U {p} u{k} SU\nDZ{k}U p3 u{k} UP_D\nDS{k}D p3 d{k} SD\nDZ{k}D {p} d{k} DN_D\n{}", cap(p));
    }
    text += &format!("{cu}\n{cd}\n.model SU D(IS={i} N=1 RS={su})\n.model SD D(IS={i} N=1 RS={sd})\n.ends {name}", i = g(IS, 3));
    let tag = |rows: Vec<Row>, t: &str| rows.into_iter().map(|r| Row { at: format!("{t}、{}", r.at), ..r }).collect::<Vec<_>>();
    let mut rows = tag(ru, "線が GND より上");
    rows.extend(tag(rd, "線が GND より下"));
    let limits = vec![
        format!("2 本の線 (ピン 1・2) を、それぞれ GND (ピン 3) に対して上下両方で止めるモデルです: 上は {} V、下は {} V ({}) で降伏します。", g(s.vbr, 4), g(below.vbr, 4), amps(s.it)),
        "ESD・サージのパルスの耐量 (ピーク電力・エネルギー) と、温度による降伏電圧の変化は入っていません。部品が壊れるかどうかはデータシートの定格で確かめます。".into(),
        "VBR は表の最小値で、実物の降伏電圧はそれより少し高いことがあります。容量は電圧で変わらないものとしています。".into(),
        LAST_WORD.into(),
    ];
    Ok((text, limits, rows, nu.into_iter().chain(nd).collect()))
}

pub(super) fn fit_tvs(s: &TvsSpec) -> Result<Out, String> {
    if let Some(b) = &s.below {
        return fit_two_lines(s, b);
    }
    if !(s.vrwm > 0.0 && s.vbr > s.vrwm && s.vc > s.vbr) {
        return Err("電圧は VRWM < VBR < VC の順になるはずです (表の値と単位を確かめてください)".into());
    }
    if !(s.it > 0.0 && s.ipp > s.it && s.ir > 0.0 && s.ir < s.it) {
        return Err("電流は IR < IT < IPP の順になるはずです (IT は mA、IPP は A の大きさ)".into());
    }
    // the knee's slope: IR at VRWM below the breakdown at IT, but no softer than leaves the series resistance a fifth of the
    // clamp's rise (a table's IR is a maximum, often far above the knee's: the clamp matters more)
    // (of a bidirectional one the other diode's forward drop is smaller at IR too, by VT for each factor of e: one less)
    let from_ir = (s.vbr - s.vrwm) / (VT * (s.it / s.ir).ln()) - if s.bidirectional { 1.0 } else { 0.0 };
    let most = 0.8 * (s.vc - s.vbr) / (VT * (s.ipp / s.it).ln());
    let nbv = from_ir.min(most).max(0.5);
    let mut notes = vec![];
    if from_ir > most {
        notes.push(format!("VRWM での漏れ電流 {} は表の最大値で、降伏の曲がりから決めるとクランプ電圧に届かないので、曲がりはクランプ電圧から決めました (モデルの漏れ電流はそれより小さくなります)", amps(s.ir)));
    }
    // a bidirectional one: the other diode's forward drop at IT comes off each breakdown
    let fwd_it = if s.bidirectional { VT * (s.it / IS + 1.0).ln() } else { 0.0 };
    let bv = s.vbr - fwd_it;
    // the series resistance: what is left of the clamping voltage at IPP
    let rest = s.vc - tvs_v(bv, s.it, nbv, 0.0, s.bidirectional, s.ipp);
    let rs = rest / (if s.bidirectional { 2.0 } else { 1.0 } * s.ipp);
    let rs = if rs > 0.0 {
        rs
    } else {
        notes.push("クランプ電圧が降伏の曲がりだけで届くので、直列抵抗は小さく (1 mΩ) しました".into());
        1e-3
    };
    let cj = s.cj.filter(|c| *c > 0.0).map_or(String::new(), |c| format!(" CJO={} VJ=0.7 M=0.33", g(c, 4)));
    let card = |n: &str| format!(".model {n} D(IS={} N=1 RS={} BV={} IBV={} NBV={}{cj})", g(IS, 3), g(rs, 4), g(bv, 5), g(s.it, 4), g(nbv, 4));
    let name = &s.common.name;
    let text = if s.bidirectional {
        format!(".subckt {name} a k\nD1 m a {name}_D\nD2 m k {name}_D\n{}\n.ends {name}", card(&format!("{name}_D")))
    } else {
        format!(".subckt {name} a k\nD1 a k {name}_D\n{}\n.ends {name}", card(&format!("{name}_D")))
    };
    let v = |i: f64| tvs_v(bv, s.it, nbv, rs, s.bidirectional, i);
    let mut rows = vec![row("VBR", format!("IT = {}", amps(s.it)), s.vbr, v(s.it), "V"), row("VC", format!("IPP = {}", amps(s.ipp)), s.vc, v(s.ipp), "V")];
    // the leakage at VRWM: the knee's current there (compared only: the knee was set by it)
    let ir_model = s.it * (-(s.vbr - s.vrwm) / (nbv * VT)).exp();
    rows.push(Row { compare_only: true, ..row("IR", format!("VRWM = {} V", g(s.vrwm, 3)), s.ir, ir_model.max(IS), "A") });
    let limits = vec![
        format!("降伏 (BV = {} V、IT = {} で VBR) と、ピーク電流でのクランプ (直列抵抗 {} Ω) を合わせたモデルです。", g(bv, 4), amps(s.it), g(rs, 3)),
        "ESD・サージのパルスの耐量 (ピーク電力・エネルギー) と、温度による降伏電圧の変化は入っていません。部品が壊れるかどうかはデータシートの定格で確かめます。".into(),
        "VBR は表の値 (多くは最小値) で、実物の降伏電圧はそれより少し高いことがあります。".into(),
        LAST_WORD.into(),
    ];
    Ok((text, limits, rows, notes))
}

/// A zener diode from its table alone (no typical curves): the zener voltage at the test current, the dynamic
/// resistance there and at the knee, the forward voltage and the leakage. The bundled zeners are made from their typical
/// curves instead (`diode::Zener`): this one is for a part whose data sheet has only the table.
#[derive(Clone, Debug, Deserialize)]
pub struct ZenerSpec {
    #[serde(flatten)]
    pub common: super::Common,
    /// The nominal zener voltage VZ (V) at the test current IZT (A).
    pub vz: f64,
    pub izt: f64,
    /// The dynamic resistance ZZT at IZT (Ω).
    pub zzt: f64,
    /// The knee's dynamic resistance ZZK (Ω) at IZK (A).
    #[serde(default)]
    pub zzk: Option<(f64, f64)>,
    /// The forward voltage VF (V) at IF (A).
    #[serde(default)]
    pub vf: Option<(f64, f64)>,
    /// The reverse leakage IR (A) at VR (V), below the knee. Compared only.
    #[serde(default)]
    pub ir: Option<(f64, f64)>,
    /// The capacitance at 0 V (F).
    #[serde(default)]
    pub cj: Option<f64>,
    /// The table's ZZT is typical (Vishay), else a maximum (onsemi, Diodes). Said in the model's notes only.
    #[serde(default)]
    pub zzt_typ: bool,
}

pub(super) fn fit_zener(s: &ZenerSpec) -> Result<Out, String> {
    if !(s.vz > 0.0 && s.izt > 0.0 && s.zzt > 0.0) {
        return Err("ツェナー電圧 VZ・試験電流 IZT・動抵抗 ZZT を、0 より大きい数で入れてください".into());
    }
    if s.zzt * s.izt >= s.vz {
        return Err("動抵抗 ZZT × 試験電流 IZT がツェナー電圧より大きくなっています。単位を確かめてください (IZT は 49m、ZZT は 7 のように)".into());
    }
    let mut notes = vec![];
    // the breakdown: V = BV + NBV·VT·ln(I / IBV) + RS·I, so the dynamic resistance is NBV·VT / I + RS
    // a knee the slope cannot reach exactly: ZZK is then a bound (the table's maximum) the model stays under
    let mut knee_bound = false;
    let (nbvt, rs) = match s.zzk {
        Some((zzk, izk)) => {
            if !(zzk > s.zzt && izk > 0.0 && izk < s.izt) {
                return Err("膝の動抵抗 ZZK は ZZT より大きく、その電流 IZK は IZT より小さいはずです (表の値と単位を確かめてください)".into());
            }
            let nbvt = (zzk - s.zzt) / (1.0 / izk - 1.0 / s.izt);
            // a series resistance that is rounding's leftover (1N4740A: 9e-16 Ω) is none: a resistance that small makes
            // the simulator's matrix singular
            let rs = Some(s.zzt - nbvt / s.izt).filter(|r| r.abs() > 1e-6 * s.zzt).unwrap_or(0.0);
            if rs >= 0.0 {
                (nbvt, rs)
            } else {
                // one slope cannot be both: the test current's ZZT (where the part is used), and the knee below the table's
                // ZZK, which is a maximum (an earlier version took the middle of the two and missed ZZT by up to +190 %)
                knee_bound = true;
                notes.push(format!(
                    "降伏の傾きが 1 つ (NBV) の形では、膝の動抵抗 ZZK と試験電流の動抵抗 ZZT を同時には合わせきれないので、ZZT{} に合わせ、ZZK (表の最大値) は超えない側にしました (モデルの膝の動抵抗 {} Ω)",
                    if s.zzt_typ { " (表の代表値)" } else { "" },
                    g(s.zzt * s.izt / izk, 3)
                ));
                (s.zzt * s.izt, 0.0)
            }
        }
        None => {
            notes.push("膝の動抵抗 ZZK が無いので、動抵抗は電流に反比例する形 (直列抵抗 0) にしました".into());
            (s.zzt * s.izt, 0.0)
        }
    };
    // the series resistance is the forward side's too: no more than leaves the junction its share of the table's VF
    let (nbvt, rs) = match s.vf {
        Some((vf, i_f)) if i_f > 0.0 && rs * i_f > vf - 0.8 * VT * (i_f / IS + 1.0).ln() => {
            let most = ((vf - 0.8 * VT * (i_f / IS + 1.0).ln()) / i_f).max(0.0);
            notes.push(format!("動抵抗から決めた直列抵抗 {} Ω では、順方向電圧 {} V ({}) を超えるので、{} Ω にしました (膝の動抵抗 ZZK が表より小さくなります)", g(rs, 3), g(vf, 3), amps(i_f), g(most, 3)));
            ((s.zzt - most) * s.izt, most)
        }
        _ => (nbvt, rs),
    };
    // the leakage at VR is a maximum too: a slope soft enough for ZZT alone let a 2 to 4.7 V zener through 1.5 to 8 times as much
    // there. The slope is then the leakage's, with the rest of ZZT in the series resistance (as far as VF leaves room)
    let (nbvt, rs) = match s.ir {
        Some((ir, vr)) if ir > 0.0 && ir < s.izt && vr < s.vz && s.izt * ((vr - (s.vz - rs * s.izt)) / nbvt).exp() > ir => {
            let l = (s.izt / ir).ln();
            let most = s.vf.map_or(f64::INFINITY, |(vf, i_f)| ((vf - 0.8 * VT * (i_f / IS + 1.0).ln()) / i_f).max(0.0));
            // rs = zzt - nbvt / izt in bv - vr = nbvt l, or the largest rs
            let free = (s.vz - s.zzt * s.izt - vr) / (l - 1.0);
            let r = s.zzt - free / s.izt;
            let (nv, r) = if l > 1.0 && free > 0.0 && r <= most { (free, r.max(0.0)) } else { ((s.vz - most.min(s.zzt) * s.izt - vr) / l, most.min(s.zzt)) };
            notes.push(format!("ZZT だけに合わせた降伏の傾きでは、漏れ電流が表の最大 {} ({} V) を超えるので、傾きを漏れ電流に合わせ、残りを直列抵抗 {} Ω にしました (ZZT は {} Ω)", amps(ir), g(vr, 3), g(r, 3), g(nv / s.izt + r, 3)));
            (nv, r)
        }
        _ => (nbvt, rs),
    };
    let bv = s.vz - rs * s.izt;
    // the forward side: the table's VF at IF with the saturation current of a silicon junction, else an ideal junction
    let n = match s.vf {
        Some((vf, i_f)) => {
            if !(vf > 0.0 && i_f > 0.0) {
                return Err("順方向電圧 VF とその電流 IF を、0 より大きい数で入れてください".into());
            }
            let n = (vf - rs * i_f) / (VT * (i_f / IS + 1.0).ln());
            if !(0.8..=3.0).contains(&n) {
                notes.push(format!("順方向電圧 {} V ({}) は、シリコンのダイオードとしては{}です。モデルの順方向は N = {} にしました", g(vf, 3), amps(i_f), if n < 0.8 { "低め" } else { "高め" }, g(n.clamp(0.8, 3.0), 3)));
            }
            n.clamp(0.8, 3.0)
        }
        None => 1.0,
    };
    let cj = s.cj.filter(|c| *c > 0.0).map_or(String::new(), |c| format!(" CJO={} VJ=0.7 M=0.33", g(c, 4)));
    let name = &s.common.name;
    let text = format!(".subckt {name} a k\nD1 a k {name}_D\n.model {name}_D D(IS={} N={} RS={} BV={} IBV={} NBV={}{cj})\n.ends {name}", g(IS, 3), g(n, 4), g(rs, 4), g(bv, 5), g(s.izt, 4), g(nbvt / VT, 4));
    let zz = |i: f64| nbvt / i + rs;
    let mut rows = vec![row("VZ", format!("IZT = {}", amps(s.izt)), s.vz, bv + rs * s.izt, "V"), row("ZZT", format!("IZT = {}", amps(s.izt)), s.zzt, zz(s.izt), "Ω")];
    if let Some((zzk, izk)) = s.zzk {
        let r = row("ZZK", format!("IZK = {}", amps(izk)), zzk, zz(izk), "Ω");
        rows.push(Row { compare_only: knee_bound && zz(izk) <= zzk, ..r });
    }
    if let Some((vf, i_f)) = s.vf {
        rows.push(row("VF", format!("IF = {}", amps(i_f)), vf, n * VT * (i_f / IS + 1.0).ln() + rs * i_f, "V"));
    }
    if let Some((ir, vr)) = s.ir {
        // below the knee: the breakdown's exponential tail (compared only: a table's IR is a maximum)
        rows.push(Row { compare_only: true, ..row("IR", format!("VR = {} V", g(vr, 3)), ir, (s.izt * ((vr - bv) / nbvt).exp()).max(IS), "A") });
    }
    for r in rows.iter().filter(|r| !r.compare_only && r.error_pct().abs() > 25.0) {
        notes.push(format!("{} が {} で {:+.0}% ずれています", r.item, r.at, r.error_pct()));
    }
    let limits = vec![
        format!("表の値だけから作ったツェナーダイオードのモデルです (VZ = {} V を IZT = {} で、降伏の傾き NBV = {}、直列抵抗 {} Ω)。", g(s.vz, 4), amps(s.izt), g(nbvt / VT, 3), g(rs, 3)),
        if s.zzt_typ {
            "動抵抗 ZZT は表の代表値 (typ)、ZZK は最大値です。膝の近く (小さい電流) では、実物はもっと電圧が安定していることがあります。代表特性のグラフがあるなら、グラフの点から作るほうが近くなります。".into()
        } else {
            "動抵抗 ZZT・ZZK は表の最大値なので、実物はもっと電圧が安定していることがあります。代表特性のグラフがあるなら、グラフの点から作るほうが近くなります。".into()
        },
        "ツェナー電圧の温度による変化 (温度係数) と、許容損失を超えたときの故障は入っていません。".into(),
        LAST_WORD.into(),
    ];
    Ok((text, limits, rows, notes))
}

/// A relay with one coil that falls back: `poles` changeover (COM, NO, NC) or make contacts (COM, NO).
#[derive(Clone, Debug, Deserialize)]
pub struct RelaySpec {
    #[serde(flatten)]
    pub common: super::Common,
    /// The rated coil voltage (V) and the coil's resistance (Ω).
    pub coil_v: f64,
    pub coil_r: f64,
    /// The must-operate (pick-up) voltage (V, the table's max) and the must-release (drop-out) voltage (V, the table's min).
    pub operate_v: f64,
    pub release_v: f64,
    /// The contact's resistance when closed (Ω, the table's initial max; none: 100 mΩ, said so).
    #[serde(default)]
    pub contact_r: Option<f64>,
    /// The operate and release times (s, the table's max; none: 0).
    #[serde(default)]
    pub operate_t: Option<f64>,
    #[serde(default)]
    pub release_t: Option<f64>,
    /// The coil's inductance (H): seldom in the table; with it the coil's current rises slowly and the coil kicks back when cut.
    #[serde(default)]
    pub coil_l: Option<f64>,
    /// A make contact only (1 Form A: COM and NO); else a changeover (1 Form C).
    #[serde(default)]
    pub make_only: bool,
    /// The number of contacts that move together (0 and 1: one).
    #[serde(default)]
    pub poles: usize,
    /// The coil works one way round only (a relay with a magnet, whose data sheet marks + and −).
    #[serde(default)]
    pub polar: bool,
}

/// The contacts' model: closed by the latch's 1 V level, open below.
const RELAY_ROFF: f64 = 1e9;

pub(super) fn fit_relay(s: &RelaySpec) -> Result<Out, String> {
    if !(s.coil_v > 0.0 && s.coil_r > 0.0) {
        return Err("コイルの定格電圧と抵抗は 0 より大きい値にしてください".into());
    }
    if !(s.release_v > 0.0 && s.release_v < s.operate_v) {
        return Err("復帰電圧 (これより下がると離れる) は 0 より大きく、動作電圧 (これを超えると動く) より小さいはずです".into());
    }
    if s.operate_v > s.coil_v * 1.001 {
        return Err(format!("動作電圧 {} V が定格電圧 {} V を超えています (ふつう定格の 70〜80 %)。% で書かれた値は定格電圧を掛けて V にしてください", g(s.operate_v, 3), g(s.coil_v, 3)));
    }
    let mut notes = vec![];
    let ron = match s.contact_r {
        Some(r) if r > 0.0 && r < 10.0 => r,
        Some(_) => return Err("接点の抵抗は Ω で入れてください (100 mΩ なら 100m)".into()),
        None => {
            notes.push("接点の抵抗が無いので 100 mΩ にしました (信号用・電力用のリレーの初期の最大値によくある値)".to_string());
            0.1
        }
    };
    let (top, trel) = (s.operate_t.unwrap_or(0.0).max(0.0), s.release_t.unwrap_or(0.0).max(0.0));
    let name = &s.common.name;
    let mut pins = String::from("a b");
    for k in 1..=s.poles.max(1) {
        let n = if k == 1 { String::new() } else { k.to_string() };
        pins += &if s.make_only { format!(" com{n} no{n}") } else { format!(" com{n} no{n} nc{n}") };
    }
    // the latch sees the coil's current times its resistance: with an inductance that is the voltage across the resistor
    let (coil, sense) = match s.coil_l.filter(|l| *l > 0.0) {
        Some(l) => (format!("Rc a n {}\nLc n b {}", g(s.coil_r, 5), g(l, 4)), if s.polar { "V(a,n)" } else { "abs(V(a,n))" }),
        None => (format!("Rc a b {}", g(s.coil_r, 5)), if s.polar { "V(a,b)" } else { "abs(V(a,b))" }),
    };
    let (op, rel) = (g(s.operate_v, 5), g(s.release_v, 5));
    let delays = format!("{}{}", if top > 0.0 { format!(" tplh={}", g(top, 4)) } else { String::new() }, if trel > 0.0 { format!(" tphl={}", g(trel, 4)) } else { String::new() });
    let way = if s.polar { "+ on a" } else { "either polarity" };
    let mut nc = if s.make_only { String::new() } else { "Snc com nc qb 0 SWC\n".to_string() };
    for k in 2..=s.poles {
        nc += &format!("Sno{k} com{k} no{k} q 0 SWC\n");
        if !s.make_only {
            nc += &format!("Snc{k} com{k} nc{k} qb 0 SWC\n");
        }
    }
    let text = format!(
        ".subckt {name} {pins}\n* the coil ({way})\n{coil}\n* operates above {op} V on the coil, releases below {rel} V: a latch with that hysteresis (1 V levels, threshold 0.75)\n\
         Bs s 0 V=0.75+({sense}-{op})/{op}\nBr r 0 V=0.75+({rel}-{sense})/{op}\nVh hi 0 1\nYlat srlatch q qb 0 hi 60 0.75 0 0 0{delays} s r hi 0 0\n\
         * the contacts: closed {} ohm, open {} ohm\nSno com no q 0 SWC\n{nc}.model SWC SW(RON={} ROFF={} VT=0.5 VW=0.1)\n.ends {name}",
        g(ron, 4),
        g(RELAY_ROFF, 2),
        g(ron, 4),
        g(RELAY_ROFF, 2)
    );
    let i = s.coil_v / s.coil_r;
    let rows = vec![
        row("コイルの電流", format!("{} V", g(s.coil_v, 3)), i * 1e3, i * 1e3, "mA"),
        Row { compare_only: true, ..row("コイルの電力", format!("{} V", g(s.coil_v, 3)), s.coil_v * i * 1e3, s.coil_v * i * 1e3, "mW") },
    ];
    let contacts = if s.make_only { "COM–NO (メーク接点)" } else { "COM–NO と COM–NC (切り替え接点)" };
    let mut limits = vec![
        format!(
            "コイル {} Ω (定格 {} V で {} mA)。コイルの電圧が {} V (動作電圧) を超えると {contacts} が切り替わり、{} V (復帰電圧) より下がると戻ります。その間は前の状態のままです。閉じた接点は {} Ω、開いた接点は 1000 MΩ。",
            g(s.coil_r, 4),
            g(s.coil_v, 3),
            g(i * 1e3, 3),
            op,
            rel,
            g(ron, 3)
        ),
        if top > 0.0 || trel > 0.0 {
            format!("接点が動くのは、コイルの電圧が動作・復帰電圧に届いてから {} ms・{} ms あと (表の最大値) です。", g(top * 1e3, 3), g(trel * 1e3, 3))
        } else {
            "動作時間・復帰時間は入っていません (接点はすぐ動きます)。".into()
        },
        "動作・復帰電圧は表の最大・最小 (保証の値) で、実物はその間のどこかで動きます。".into(),
    ];
    if s.poles > 1 {
        limits.push(format!("{} 回路の接点は、いっしょに動きます。", s.poles));
    }
    if s.polar {
        limits.push("コイルには向きがあります (+ と − を逆にすると動きません)。".into());
    }
    if s.coil_l.is_none_or(|l| l <= 0.0) {
        limits.push("コイルのインダクタンスが無いので、切ったときの逆起電力は出ません。トランジスタで駆動するときの保護のダイオードは、このモデルで要らないように見えても付けます。".into());
    }
    limits.push("扱わないもの: 接点のはね、コイルの抵抗の温度変化、接点の定格 (電流・電圧) を超えたときの溶着。".into());
    limits.push(LAST_WORD.into());
    Ok((text, limits, rows, notes))
}

#[cfg(test)]
mod tests {
    use super::super::{Common, Spec, fit};
    use super::*;

    fn common(name: &str) -> Common {
        Common { part: name.into(), name: name.into(), source: "test".into(), url: String::new(), description: String::new(), read: String::new(), remarks: vec![] }
    }

    /// The bundled 10 kΩ B3950 thermistor's model, from its two numbers; a table point the B equation misses is said.
    #[test]
    fn an_ntc_is_the_bundled_one() {
        let s = NtcSpec { common: common("NTC_10k_B3950"), r25: 10e3, b: 3950.0, b_range: "B25/50".into(), table: vec![[25.0, 10e3], [100.0, 680.0]], dissipation: Some(2.0) };
        let f = fit(&Spec::Ntc(s.clone())).unwrap();
        assert!(f.text.contains("Br a b I=V(a,b)/(10000*exp(3950*(1/(temp+273.15)-1/298.15)))"), "{}", f.text);
        assert!((f.rows[0].model - 10e3).abs() < 1e-6);
        assert!((f.rows[1].model - 680.0).abs() / 680.0 < 0.05, "{:?}", f.rows[1]);
        assert!(f.limits.iter().any(|l| l.contains("2 mW/K")));
        assert!(fit(&Spec::Ntc(NtcSpec { b: 39.5, ..s })).is_err(), "B in the wrong unit");
    }

    /// B from an R-T table: the bundled thermistor's 0, 50 and 100 °C points (B25/50 3950) give a B near 3950; no point away
    /// from 25 °C gives none.
    #[test]
    fn b_from_a_table() {
        let table = [[0.0, ntc_r(10e3, 3950.0, 0.0)], [25.0, 10e3], [50.0, ntc_r(10e3, 3950.0, 50.0)], [100.0, ntc_r(10e3, 3950.0, 100.0)]];
        let (b, range) = ntc_b_from_table(10e3, &table).unwrap();
        assert!((b - 3950.0).abs() < 1e-6 && range.starts_with("B0/100"), "{b} {range}");
        assert!(ntc_b_from_table(10e3, &[[25.0, 10e3]]).is_none());
    }

    /// The bundled 12 MHz crystal (40 Ω, 10 fF, 3 pF): Lm 17.59 mH; with a load capacitance the series resonance moves below the
    /// nominal frequency and the load resonance lands on it.
    #[test]
    fn a_crystal_is_the_bundled_one() {
        let s = CrystalSpec { common: common("XTAL12M"), f: 12e6, esr: 40.0, c0: 3e-12, c1: Some(10e-15), cl: None };
        let f = fit(&Spec::Crystal(s.clone())).unwrap();
        assert!(f.text.contains("Lm n1 n2 0.0175") && f.text.contains("Cm n2 b 1e-14") && f.text.contains("C0 a b 3e-12"), "{}", f.text);
        let f = fit(&Spec::Crystal(CrystalSpec { cl: Some(18e-12), c1: None, ..s })).unwrap();
        assert!(f.rows[0].datasheet < 12.0 && (f.rows[1].model - 12.0).abs() < 1e-6, "{:?}", f.rows);
        assert!(f.notes.iter().any(|n| n.contains("C1")));
    }

    /// SMBJ5.0A (Littelfuse: VRWM 5.0 V, IR 800 µA, VBR 6.40 V at 10 mA, VC 9.2 V at 65.2 A): the model's VBR and VC land on
    /// the table's; the bidirectional one too, with the other diode's drop.
    #[test]
    fn a_tvs_clamps_where_the_table_says() {
        let s = TvsSpec { common: common("SMBJ5_0A"), vrwm: 5.0, ir: 800e-6, vbr: 6.4, it: 10e-3, vc: 9.2, ipp: 65.2, cj: Some(3e-9), bidirectional: false, below: None };
        for bi in [false, true] {
            let f = fit(&Spec::Tvs(TvsSpec { bidirectional: bi, ..s.clone() })).unwrap();
            for r in f.rows.iter().filter(|r| !r.compare_only) {
                assert!(r.error_pct().abs() < 1.0, "{bi}: {r:?}\n{}", f.text);
            }
            assert_eq!(f.text.lines().filter(|l| l.starts_with('D')).count(), if bi { 2 } else { 1 }, "{}", f.text);
        }
        assert!(fit(&Spec::Tvs(TvsSpec { vc: 6.0, ..s })).is_err());
    }

    /// 1N4733A's table (5.1 V at 49 mA, ZZT 7 Ω, ZZK 550 Ω at 1 mA, VF 1.2 V at 200 mA, IR 10 µA at 1 V): the zener
    /// voltage is the table's; one slope cannot hold both dynamic resistances, so it holds ZZT and stays under ZZK (a
    /// maximum), and a note says so. A part whose two resistances one slope can hold (with a series resistance) gets both.
    #[test]
    fn a_zener_from_its_table_holds_the_voltage_and_says_what_it_cannot() {
        let s = ZenerSpec { common: common("Z5V1"), vz: 5.1, izt: 49e-3, zzt: 7.0, zzk: Some((550.0, 1e-3)), vf: Some((1.2, 0.2)), ir: Some((10e-6, 1.0)), cj: None, zzt_typ: false };
        let f = fit(&Spec::Zener(s.clone())).unwrap();
        assert_eq!(f.rows.len(), 5);
        assert!(f.rows[0].error_pct().abs() < 0.1 && f.rows[3].error_pct().abs() < 1.0, "{:?}", f.rows);
        assert!(f.rows[1].error_pct().abs() < 1.0, "{:?}", f.rows);
        assert!(f.rows[2].compare_only && f.rows[2].model < 550.0 && f.rows[2].model > 300.0, "{:?}", f.rows);
        assert!(f.notes.iter().any(|n| n.contains("超えない側")), "{:?}", f.notes);
        assert!(f.text.starts_with(".subckt Z5V1 a k") && f.text.contains("BV=5.1 "), "{}", f.text);
        // ZZT 20 Ω at 5 mA, ZZK 60 Ω at 1 mA: NBV·VT = 50 mV, RS = 10 Ω
        let small = ZenerSpec { izt: 5e-3, zzt: 20.0, zzk: Some((60.0, 1e-3)), vf: Some((0.9, 10e-3)), ..s.clone() };
        let f = fit(&Spec::Zener(small.clone())).unwrap();
        assert!(f.rows.iter().filter(|r| !r.compare_only).all(|r| r.error_pct().abs() < 1.0), "{:?}", f.rows);
        assert!(f.text.contains("RS=10 "), "{}", f.text);
        // a forward voltage that this series resistance would pass: the forward voltage wins, and a note says so
        let f = fit(&Spec::Zener(ZenerSpec { vf: Some((1.2, 0.2)), ..small })).unwrap();
        assert!(f.rows[0].error_pct().abs() < 0.1 && f.rows[1].error_pct().abs() < 1.0 && f.rows[3].error_pct().abs() < 1.0, "{:?}", f.rows);
        assert!(f.notes.iter().any(|n| n.contains("順方向電圧")), "{:?}", f.notes);
        // without the knee and the forward voltage it still makes one, and says what it took
        let f = fit(&Spec::Zener(ZenerSpec { zzk: None, vf: None, ir: None, ..s.clone() })).unwrap();
        assert_eq!(f.rows.len(), 2);
        assert!(f.notes.iter().any(|n| n.contains("ZZK")));
        assert!(fit(&Spec::Zener(ZenerSpec { izt: 49.0, ..s.clone() })).unwrap_err().contains("単位"));
        assert!(fit(&Spec::Zener(ZenerSpec { zzk: Some((5.0, 1e-3)), ..s })).is_err());
    }
}
