//! Couplers with something other than a transistor on their output side, as `.subckt`s built from the data sheet's typ values:
//! a Darlington pair ([`PhotoDarlingtonSpec`], TLP627), a pair of MOSFETs ([`PhotoRelaySpec`], TLP241A and the other
//! photorelays) and a totem pole that drives a gate ([`OptoDriverSpec`], TLP250). The plain transistor output is `opto.rs`,
//! the triac output `triac.rs`.

use super::num::{g, nelder_mead};
use super::opto::{Assumed, Drive, vce_sat};
use super::triac::{diode_through, diode_v};
use super::{LAST_WORD, Out, Row, TempCurve, amps, row};
use serde::Deserialize;

const VT: f64 = crate::diode::VT;
const DOC: &str = "docs/models/optocouplers.md";

/// The input LED.
#[derive(Clone, Debug, Deserialize)]
pub struct Led {
    /// (IF A, VF V) at 25 °C, three or more, and where from.
    pub vf: Vec<[f64; 2]>,
    pub at: String,
    /// The terminal capacitance at 0 V (F) and the reverse voltage rating (V).
    pub cap: f64,
    pub vr: f64,
}

impl Led {
    fn check(&self) -> Result<(f64, f64, f64), String> {
        if self.vf.len() < 3 {
            return Err("LED の順方向の点を 3 つ以上読んでください".into());
        }
        let d = diode_through(&self.vf);
        if !(d.0 > 0.0 && d.1 > 0.0 && d.2 >= 0.0) {
            return Err("LED の点から計算できませんでした (電流の小さい順に、電圧が増えるように)".into());
        }
        Ok(d)
    }

    /// The LED between the pins `a` and `k` with its current in `Vsen`.
    fn lines(&self, a: &str, k: &str) -> String {
        format!("Vsen {a} an DC 0\nDled an {k} DLED")
    }

    fn card(&self, (is, n, rs): (f64, f64, f64)) -> String {
        format!(".model DLED D(IS={} N={} RS={} BV={} IBV=1e-05 CJO={} VJ=0.7 M=0.5)", g(is, 4), g(n, 4), g(rs, 4), g(self.vr, 4), g(self.cap, 4))
    }

    fn rows(&self, d: (f64, f64, f64)) -> Vec<Row> {
        self.vf.iter().map(|&[i, v]| row("VF", amps(i), v, diode_v(d, i), "V")).collect()
    }

    fn limit(&self) -> String {
        format!("入力の LED: {} を読んだ {} 点に、IS・N・RS を当てはめました。端子間容量 {}F。", self.at, self.vf.len(), crate::passive::eng(self.cap))
    }
}

fn first_limit(c: &super::Common) -> String {
    format!("データシートの代表特性から作った等価モデルです (メーカーのモデルではありません)。出典: {}。データシートとの比べは {DOC}。", c.source)
}

// ---- a Darlington output ----

#[derive(Clone, Debug, Deserialize)]
pub struct PhotoDarlingtonSpec {
    #[serde(flatten)]
    pub common: super::Common,
    pub led: Led,
    /// Output points (IF A, VCE V, IC A) out of saturation, and where from.
    pub output: Vec<[f64; 3]>,
    pub output_at: String,
    /// (IF A, CTR %) of the CTR figure, and where from.
    pub ctr_curve: Vec<[f64; 2]>,
    pub ctr_curve_at: String,
    pub ctr_note: String,
    /// The current gain of each of the two transistors (only their product with K is seen) and why.
    pub bf: Assumed,
    /// Two points of VCE(sat): (V, IF A, IC A), the smaller current first; they set the second transistor's IS and RE.
    pub vce_sat: [[f64; 3]; 2],
    /// The time constant of each of the two bases (s) and why.
    pub tau: Assumed,
    pub leaves_out: String,
}

pub fn fit_photodarlington(p: &PhotoDarlingtonSpec) -> Result<Out, String> {
    let led = p.led.check()?;
    if p.output.is_empty() || p.ctr_curve.len() < 3 {
        return Err("出力の点を 1 つ以上、CTR の点を 3 つ以上読んでください".into());
    }
    let bf = p.bf.0;
    // both collectors together: IC = IB (BF + (BF + 1) BF)
    let gain = bf + (bf + 1.0) * bf;
    let of = |x: &[f64]| Drive { k: x[0].exp(), shape: Some((x[1].exp().clamp(1e-6, 1.0), x[2].exp().clamp(1e-4, 100.0))) };
    let mut err = |x: &[f64]| {
        let d = of(x);
        let out: f64 = p.output.iter().map(|[i, _, ic]| (d.ib(*i) * gain / ic).ln().powi(2)).sum::<f64>() / p.output.len() as f64;
        let ctr: f64 = p.ctr_curve.iter().map(|[i, c]| (d.ib(*i) * gain / (i * c / 100.0)).ln().powi(2)).sum::<f64>() / p.ctr_curve.len() as f64;
        let e = out + ctr;
        if e.is_finite() { e } else { 1e9 }
    };
    let mut x = vec![(p.ctr_curve[p.ctr_curve.len() / 2][1] / 100.0 / gain * 1.5).ln(), 1e-4f64.ln(), 3e-3f64.ln()];
    for _ in 0..4 {
        x = nelder_mead(&mut err, &x, 4000, 8000, 1e-9, 1e-12).0;
    }
    let d = of(&x);
    // saturated, the pair is the first transistor's VCE(sat) (it carries the second's base current) on the second's VBE and RE
    let br = 1.0;
    let first = |[_, i_f, ic]: [f64; 3]| vce_sat(bf, br, d.ib(i_f), ic / bf);
    let [s1, s2] = p.vce_sat;
    let (v1, v2) = (s1[0] - first(s1), s2[0] - first(s2));
    let re = ((v2 - v1 - VT * (s2[2] / s1[2]).ln()) / (s2[2] - s1[2])).max(0.0);
    let is2 = s1[2] / ((v1 - re * s1[2]) / VT).exp();
    if !(is2.is_finite() && is2 > 0.0) {
        return Err("飽和の点から計算できませんでした (IF が小さすぎて飽和していないかもしれません)".into());
    }
    let sat = |s: [f64; 3]| first(s) + VT * (s[2] / is2).ln() + re * s[2];
    let tf = p.tau.0 / bf;
    let (i1, i2) = d.shape.unwrap();
    let name = &p.common.name;
    let i = "max(I(Vsen),0)";
    let text = format!(
        ".subckt {name} a k e c\n* input LED; the first transistor's base gets K x I / (1 + I1/I + I/I2) of the LED current I, the second one is its emitter follower\n{}\nBb e b I={}*{i}*{i}/({i}+{}+{i}*{i}/{})\nQ1 c b m QP1\nQ2 c m x QP2\nRe x e {}\n{}\n.model QP1 NPN(IS=1e-14 BF={bf} BR={br} TF={})\n.model QP2 NPN(IS={} BF={bf} BR={br} TF={})\n.ends {name}",
        p.led.lines("a", "k"),
        g(d.k, 4),
        g(i1, 4),
        g(i2, 4),
        g(re.max(1e-3), 4),
        p.led.card(led),
        g(tf, 4),
        g(is2, 4),
        g(tf, 4),
    );
    let mut rows = p.led.rows(led);
    rows.extend(p.output.iter().map(|[i_f, vce, ic]| row("IC", format!("IF = {}、VCE = {} V", amps(*i_f), g(*vce, 4)), *ic, d.ib(*i_f) * gain, "A")));
    rows.extend(p.ctr_curve.iter().map(|[i_f, c]| row("CTR", format!("IF = {} ({})", amps(*i_f), p.ctr_curve_at), *c, d.ib(*i_f) * gain / i_f * 100.0, "%")));
    rows.extend(p.vce_sat.iter().map(|&s| row("VCE(sat)", format!("IF = {}、IC = {}", amps(s[1]), amps(s[2])), s[0], sat(s), "V")));
    let ctr = |i: f64| d.ib(i) * gain / i * 100.0;
    let limits = vec![
        first_limit(&p.common),
        p.led.limit(),
        format!(
            "出力: LED の電流に応じた電流を、2 段のトランジスタ (ダーリントン) のベースに流します。{} と {} に合わせ、CTR は 0.25mA で約 {:.0}%、1mA で約 {:.0}%、5mA で約 {:.0}%。1 段の hFE は外から見えないので {} と置きました ({})。CTR の個体差: {}。",
            p.ctr_curve_at, p.output_at, ctr(0.25e-3), ctr(1e-3), ctr(5e-3), g(bf, 4), p.bf.1, p.ctr_note
        ),
        "コレクタの電圧による電流の増え方は入れていません (図が 2 V までしか無く、延ばすと高い電圧で大きくなりすぎるため)。".into(),
        format!(
            "飽和: 2 段目のベース-エミッタの電圧が残るので、VCE(sat) は普通のフォトカプラ (0.1〜0.2 V) より高い {} V ({}) と {} V ({}) です。ロジックの Low にするときは注意してください。",
            g(s1[0], 3), amps(s1[2]), g(s2[0], 3), amps(s2[2])
        ),
        format!("応答: 1 段ごとの時定数を {} µs と置きました ({})。普通のフォトカプラより 10 倍以上遅い部品です。", g(p.tau.0 * 1e6, 3), p.tau.1),
        format!("扱わないもの: {}。入力と出力の絶縁は、回路図では GND を分けることで表します。", p.leaves_out),
        LAST_WORD.into(),
    ];
    let mut notes = vec![];
    for r in rows.iter().filter(|r| r.unit != "V" && r.error_pct().abs() > 15.0) {
        notes.push(format!("{} が {} で {:+.1}% ずれています。CTR の形を 1 つの式で表すので、ここまでは合わせきれません", r.item, r.at, r.error_pct()));
    }
    Ok((text, limits, rows, notes))
}

// ---- a MOSFET output (photorelay) ----

#[derive(Clone, Debug, Deserialize)]
pub struct PhotoRelaySpec {
    #[serde(flatten)]
    pub common: super::Common,
    pub led: Led,
    /// The LED current (A) that closes it, and the one it opens below, with why.
    pub ift: f64,
    pub ifc: Assumed,
    /// The on resistance (Ohm) at 25 °C and how it moves with the temperature (a fraction of the 25 °C value).
    pub ron: f64,
    #[serde(default)]
    pub ron_temp: Option<TempCurve>,
    /// (IF A, s): the turn-on and turn-off times, in the order of IF, and where from.
    pub t_on: Vec<[f64; 2]>,
    pub t_off: Vec<[f64; 2]>,
    pub times_at: String,
    /// (V, A) the leakage when open; the capacitance across the open contacts (F, 0 when not given).
    pub leak: [f64; 2],
    #[serde(default)]
    pub coff: f64,
    /// One MOSFET only: its body diode conducts from the source (pin 3) to the drain (pin 4), so it opens DC only.
    #[serde(default)]
    pub dc_only: bool,
    pub voff: f64,
    pub leaves_out: String,
}

/// t = T10 (IF / 10 mA)^-b through the points (one point: the time does not move with IF).
fn time_law(p: &[[f64; 2]]) -> (f64, f64) {
    let n = p.len() as f64;
    let (x, y): (Vec<f64>, Vec<f64>) = p.iter().map(|[i, t]| ((i / 0.01).ln(), t.ln())).unzip();
    let (mx, my) = (x.iter().sum::<f64>() / n, y.iter().sum::<f64>() / n);
    let sxx: f64 = x.iter().map(|x| (x - mx).powi(2)).sum();
    let b = if sxx > 1e-9 { -x.iter().zip(&y).map(|(x, y)| (x - mx) * (y - my)).sum::<f64>() / sxx } else { 0.0 };
    ((my + b * mx).exp(), b)
}

pub fn fit_photorelay(p: &PhotoRelaySpec) -> Result<Out, String> {
    let led = p.led.check()?;
    if p.t_on.is_empty() || p.t_off.is_empty() || !(p.ron > 0.0 && p.ift > p.ifc.0 && p.ifc.0 > 0.0) {
        return Err("オン抵抗とオン・オフの時間を入れ、IFC は IFT より小さくしてください".into());
    }
    if let Some(t) = &p.ron_temp {
        t.check()?;
    }
    let ((ton, bon), (toff, boff)) = (time_law(&p.t_on), time_law(&p.t_off));
    let name = &p.common.name;
    // the gate's charge as a number from 0 to 1: it goes to 1 while the LED lights it, back to 0 when it does not, and the
    // contacts move at a half, so a full swing takes ln 2 of its time constant
    let rate = |t: f64, b: f64| match b {
        0.0 => g(std::f64::consts::LN_2 / t, 5),
        _ => format!("{}*pow(max(I(Vsen),1u)/0.01,{})", g(std::f64::consts::LN_2 / t, 5), g(b, 4)),
    };
    // the curve is written around the model's own temperature (27 °C): the resistance there, so that 25 °C gives the table's
    let base = p.ron * p.ron_temp.as_ref().map_or(1.0, |t| 1.0 + t.at(super::T_MODEL) - t.at(25.0));
    let temp = p.ron_temp.as_ref().map_or(String::new(), |t| format!("*(1+{})", t.expr()));
    let (d1, d2) = if p.dc_only { ("s", "d") } else { ("d1", "d2") };
    let mut l = vec![
        format!(".subckt {name} a k {d1} {d2}"),
        p.led.lines("a", "k"),
        format!("* the MOSFETs' gate (0 to 1): charged above {} mA of LED current, discharged below {} mA", g(p.ift * 1e3, 3), g(p.ifc.0 * 1e3, 3)),
        format!(
            "Bg 0 g I=1u*(step(I(Vsen)-{ift},{w})*{on}*(1-V(g))-step({ifc}-I(Vsen),{wc})*{off}*V(g))",
            ift = g(p.ift, 6),
            w = g(0.02 * p.ift, 6),
            on = rate(ton, bon),
            ifc = g(p.ifc.0, 6),
            wc = g(0.02 * p.ifc.0, 6),
            // the LED is off by then: the time does not depend on the current any more
            off = rate(toff, 0.0)
        ),
        "Cg g 0 1u".into(),
        "Rg g 0 1G".into(),
        format!("Bsw {d2} {d1} I=V({d2},{d1})*(step(V(g)-0.5,0.02)/({}{temp})+{})", g(base, 5), g(p.leak[1] / p.leak[0], 4)),
    ];
    if p.coff > 0.0 {
        l.push(format!("Coff {d2} {d1} {}", g(p.coff, 4)));
    }
    if p.dc_only {
        l.push(format!("Dbody {d1} {d2} DBODY"));
    }
    l.push(p.led.card(led));
    if p.dc_only {
        l.push(".model DBODY D(IS=1e-12 N=1 RS=0.1)".into());
    }
    l.push(format!(".ends {name}"));
    let mut rows = p.led.rows(led);
    rows.push(row("RON", "25 °C".into(), p.ron, p.ron, "Ω"));
    if let Some(t) = &p.ron_temp {
        rows.extend(t.points.iter().map(|&[c, y]| row("RON", format!("{} °C", g(c, 4)), p.ron * (1.0 + y), base * (1.0 + t.at(c) - t.at(super::T_MODEL)), "Ω")));
    }
    rows.extend(p.t_on.iter().map(|&[i, t]| row("tON", format!("IF = {}", amps(i)), t, ton * (i / 0.01).powf(-bon), "s")));
    rows.extend(p.t_off.iter().map(|&[i, t]| {
        let mut r = row("tOFF", format!("IF = {}", amps(i)), t, toff, "s");
        r.compare_only = boff.abs() > 0.02;
        r
    }));
    let limits = vec![
        first_limit(&p.common),
        p.led.limit(),
        format!("LED の電流が {} mA (表の IFT の typ) を越えるとオンに、{} mA を下回るとオフに向かいます ({})。個体差があるので、設計は推奨の電流で点けてください。", g(p.ift * 1e3, 3), g(p.ifc.0 * 1e3, 3), p.ifc.1),
        format!(
            "オン抵抗 {} mΩ (25 °C){}。オフのときの漏れは {} V で {}A{}。",
            g(p.ron * 1e3, 4),
            p.ron_temp.as_ref().map_or("、温度では変わりません".to_string(), |t| format!("、温度で変わります ({}。{})", t.span(), t.from)),
            g(p.leak[0], 4),
            crate::passive::eng(p.leak[1]),
            if p.coff > 0.0 { format!("、端子間の容量は {}F", crate::passive::eng(p.coff)) } else { "、端子間の容量はデータシートに無いので入れていません".into() }
        ),
        format!("オンになるまで約 {} ms (IF = 10 mA。LED の電流が小さいほど遅い)、オフになるまで約 {} ms ({})。中の太陽電池でゲートをゆっくり充電するので、PWM のような速い入り切りには使えません。", g(ton * 1e3, 3), g(toff * 1e3, 3), p.times_at),
        if p.dc_only {
            "出力は MOSFET 1 つです。ソース (ピン 3) からドレイン (ピン 4) へは寄生ダイオードで流れてしまうので、直流だけに使い、ドレインを + 側につなぎます。".into()
        } else {
            "出力は向かい合わせの MOSFET 2 つで、交流も直流も (どちら向きにも) 入り切りできます。".into()
        },
        format!("扱わないもの: 耐圧 {} V を越えたときの破壊、{}。入力と出力の絶縁は、回路図では GND を分けることで表します。", g(p.voff, 4), p.leaves_out),
        LAST_WORD.into(),
    ];
    Ok((l.join("\n"), limits, rows, vec![]))
}

// ---- a gate driver ----

/// One of the output's two switches: the voltage left across it is `v0 + R I`, and its current bends towards `imax`.
#[derive(Clone, Debug, Deserialize)]
pub struct DriverLeg {
    /// (A, V) at the light load of the table's VOH or VOL.
    pub light: [f64; 2],
    /// (A, V) at the peak currents of the table, one or two, the smaller first.
    pub peak: Vec<[f64; 2]>,
    /// The most it gives (A) when only one peak point is there, assumed.
    #[serde(default)]
    pub imax: f64,
}

struct Leg {
    v0: f64,
    r: f64,
    imax: f64,
}

impl DriverLeg {
    fn solve(&self) -> Result<Leg, String> {
        let bad = || "出力の点から計算できませんでした (電流の大きい方が電圧も大きいはずです)".to_string();
        let ([i0, d0], [i1, d1]) = (self.light, *self.peak.first().ok_or_else(bad)?);
        let sq = |x: f64| 1.0 / (x * x);
        let mut leg = Leg { v0: 0.0, r: 0.0, imax: self.imax };
        for _ in 0..50 {
            let (x1, x2) = (d1 - leg.v0, self.peak.get(1).map(|p| (p[0], p[1] - leg.v0)));
            let (r2, q) = match x2 {
                Some((i2, x2)) => {
                    let r2 = (sq(i1) - sq(i2)) / (sq(x1) - sq(x2));
                    (r2, sq(i1) - r2 * sq(x1))
                }
                None => ((sq(i1) - sq(self.imax)) / sq(x1), sq(self.imax)),
            };
            if !(r2 > 0.0 && q > 0.0) {
                return Err(bad());
            }
            leg = Leg { v0: (d0 - r2.sqrt() * i0).max(0.0), r: r2.sqrt(), imax: 1.0 / q.sqrt() };
        }
        Ok(leg)
    }
}

impl Leg {
    fn current(&self, v: f64) -> f64 {
        let y = (v - self.v0).max(0.0) / self.r;
        y / (1.0 + (y / self.imax).powi(2)).sqrt()
    }

    fn expr(&self, v: &str) -> String {
        let y = format!("max({v}-{},0)/{}", g(self.v0, 4), g(self.r, 4));
        format!("{y}/sqrt(1+pow({y}/{},2))", g(self.imax, 4))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct OptoDriverSpec {
    #[serde(flatten)]
    pub common: super::Common,
    pub led: Led,
    /// The subckt's pins in the order of the package's; `a`, `k`, `vcc`, `gnd`, `vo` do something, `vo2` is a second output pin,
    /// the others are not connected.
    pub pins: Vec<String>,
    /// The LED current (A) that turns the output high, typ.
    pub iflh: f64,
    /// It goes low below this fraction of `iflh`, and why.
    pub hysteresis: Assumed,
    /// The delays (s) low to high and high to low, and where from.
    pub t_plh: f64,
    pub t_phl: f64,
    pub times_at: String,
    /// The time the output's switches take to change over (s), and why.
    pub t_edge: Assumed,
    pub high: DriverLeg,
    pub low: DriverLeg,
    pub output_at: String,
    /// The supply current (A) with the output high and low.
    pub icc: [f64; 2],
    /// The supply voltages (V) it wakes at and stops at.
    #[serde(default)]
    pub uvlo: Option<[f64; 2]>,
    pub vcc_max: f64,
    pub leaves_out: String,
}

pub fn fit_optodriver(p: &OptoDriverSpec) -> Result<Out, String> {
    let led = p.led.check()?;
    for need in ["a", "k", "vcc", "gnd", "vo"] {
        if !p.pins.iter().any(|q| q == need) {
            return Err(format!("ピン {need} がピンの並びにありません"));
        }
    }
    if !(p.iflh > 0.0 && p.t_plh > 0.0 && p.t_phl > 0.0 && p.hysteresis.0 > 0.0 && p.hysteresis.0 < 1.0) {
        return Err("IFLH と伝達遅延は 0 より大きく、戻る電流の割合は 0〜1 で入れてください".into());
    }
    let (h, lo) = (p.high.solve()?, p.low.solve()?);
    let name = &p.common.name;
    let ln2 = std::f64::consts::LN_2;
    // the internal signal passes a half with the slope 0.5 ln2 / delay: the window that takes t_edge to cross
    let w = (0.25 * ln2 * p.t_edge.0 / p.t_plh.max(p.t_phl)).clamp(0.01, 0.2);
    let mut l = vec![format!(".subckt {name} {}", p.pins.join(" ")), p.led.lines("a", "k")];
    let en = if let Some([up, down]) = p.uvlo {
        l.push(format!("* the supply: awake above {} V, asleep below {} V", g(up, 4), g(down, 4)));
        l.push(format!("Ben e0 0 V=step(V(vcc,gnd)-{}+{}*V(en),0.02)", g(up, 5), g(up - down, 4)));
        l.push("Ren e0 en 1k".into());
        l.push("Cen en 0 100p".into());
        "*V(en)"
    } else {
        ""
    };
    l.push(format!("* the light (0 or 1) and, after the delays of {} and {} us, the output's side", g(p.t_plh * 1e6, 3), g(p.t_phl * 1e6, 3)));
    l.push(format!("Bon on 0 V=step(I(Vsen)-{}*(1-{}*V(s)),{}){en}", g(p.iflh, 5), g(1.0 - p.hysteresis.0, 4), g(0.02 * p.iflh, 4)));
    l.push(format!("Bs 0 s I=1n*(V(on)*{}*(1-V(s))-(1-V(on))*{}*V(s))", g(ln2 / p.t_plh, 5), g(ln2 / p.t_phl, 5)));
    l.push("Cs s 0 1n".into());
    l.push("Rs s 0 1G".into());
    l.push(format!("Bx x 0 V=step(V(s)-0.5,{})", g(w, 3)));
    l.push("* the totem pole: the voltage left across each switch, and the current it bends towards".into());
    l.push(format!("Bh vcc vo I=V(x)*({}+V(vcc,vo)*10u)", h.expr("V(vcc,vo)")));
    l.push(format!("Bl vo gnd I=(1-V(x))*({}+V(vo,gnd)*10u)", lo.expr("V(vo,gnd)")));
    l.push("Dh vo vcc DCL".into());
    l.push("Dl gnd vo DCL".into());
    l.push(format!("Bcc vcc gnd I=limit(V(vcc,gnd)/5,0,1)*({}+{}*V(x))", g(p.icc[1], 4), g(p.icc[0] - p.icc[1], 4)));
    for pin in &p.pins {
        match pin.as_str() {
            "a" | "k" | "vcc" | "gnd" | "vo" => {}
            "vo2" => l.push("Rvo2 vo2 vo 1m".into()),
            _ => l.push(format!("Rnc_{pin} {pin} gnd 1G")),
        }
    }
    l.push(p.led.card(led));
    l.push(".model DCL D(IS=1e-12 N=1 RS=0.1)".into());
    l.push(format!(".ends {name}"));
    let mut rows = p.led.rows(led);
    for (item, leg, spec) in [("出力の電流 (High、VCC から)", &h, &p.high), ("出力の電流 (Low、GND へ)", &lo, &p.low)] {
        rows.extend(std::iter::once(&spec.light).chain(&spec.peak).map(|&[i, v]| row(item, format!("{} V の差", g(v, 4)), i, leg.current(v), "A")));
    }
    let mut limits = vec![
        first_limit(&p.common),
        p.led.limit(),
        format!("LED の電流が {} mA (表の IFLH の typ) を越えると出力が High、その {:.0}% を下回ると Low になります ({})。IFLH の max は大きいので、設計は推奨の電流で点けてください。", g(p.iflh * 1e3, 3), p.hysteresis.0 * 100.0, p.hysteresis.1),
        format!("伝達遅延は Low→High {} µs、High→Low {} µs ({})。出力の切り替わりは約 {} ns ({})。", g(p.t_plh * 1e6, 3), g(p.t_phl * 1e6, 3), p.times_at, g(p.t_edge.0 * 1e9, 3), p.t_edge.1),
        format!(
            "出力: High は VCC より {} V + {} Ω × 電流だけ低く、Low は GND より {} V + {} Ω × 電流だけ高くなり、電流は約 {} A (High)・{} A (Low) で頭打ちです ({})。MOSFET のゲートの充電の速さはここで決まります。ピーク電流の定格はこれより小さいので、ゲート抵抗で抑えてください。",
            g(h.v0, 3), g(h.r, 3), g(lo.v0, 3), g(lo.r, 3), g(h.imax, 3), g(lo.imax, 3), p.output_at
        ),
        format!("電源電流: 出力 High で {} mA、Low で {} mA。{}", g(p.icc[0] * 1e3, 3), g(p.icc[1] * 1e3, 3), match p.uvlo {
            Some([up, down]) => format!("電源が {} V を越えるまで、また {} V を下回ると、LED に関係なく出力は Low です (UVLO)。", g(up, 4), g(down, 4)),
            None => "低電圧で止める機能 (UVLO) はありません。電源が低くても出力は動くので、MOSFET が半分だけオンにならないよう電源の電圧に注意してください。".into(),
        }),
    ];
    limits.push(format!("扱わないもの: 電源 {} V を越えたときの破壊、{}。入力と出力の絶縁は、回路図では GND を分けることで表します。", g(p.vcc_max, 4), p.leaves_out));
    limits.push(LAST_WORD.into());
    Ok((l.join("\n"), limits, rows, vec![]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two unknowns of a time law, and a leg through its three points.
    #[test]
    fn the_laws_pass_through_their_points() {
        let (t, b) = time_law(&[[0.005, 4e-3], [0.02, 1e-3]]);
        assert!((b - 1.0).abs() < 1e-9 && (t - 2e-3).abs() < 1e-9, "{t} {b}");
        assert_eq!(time_law(&[[0.01, 1e-3]]).1, 0.0);
        let leg = DriverLeg { light: [0.0685, 1.3], peak: vec![[2.2, 3.5], [3.4, 7.0]], imax: 0.0 }.solve().unwrap();
        for (i, v) in [(0.0685, 1.3), (2.2, 3.5), (3.4, 7.0)] {
            assert!((leg.current(v) / i - 1.0).abs() < 0.01, "{v} V: {}", leg.current(v));
        }
        assert!(DriverLeg { light: [0.07, 1.0], peak: vec![[3.0, 3.0], [2.0, 7.0]], imax: 0.0 }.solve().is_err());
    }
}
