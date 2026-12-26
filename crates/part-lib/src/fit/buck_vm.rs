//! A non-synchronous voltage-mode buck converter with its switch inside (LM2596: 4.5–40 V in, 3 A, 150 kHz, a Darlington switch
//! and an external catch diode, internal compensation): a switching model that turns its switch on at the start of each cycle
//! and off when the clock ramp passes the error amplifier's output, so the duty cycle, the inductor's ripple current, the
//! diode's conduction (and the discontinuous mode at light load), the output ripple and the switch's saturation losses come
//! out in the transient analysis. Built from the data sheet's typ values (not fitted).
//!
//! The switch is a Darlington: its saturation voltage is a diode's drop plus a resistance through the data sheet's two points
//! (VSAT against the switch current). The ON/OFF pin turns the part off above its threshold and is pulled low inside, so an
//! open pin runs it. The compensation is not in the data sheet: a gm amplifier into a series RC (a zero at the output filter's
//! resonance), its resistor set so that the loop crosses over at `loop_point.bw` in the data sheet's design example. Without an
//! input feed-forward, the loop gain follows the input voltage, as the real part's does.

use super::Out;
use super::num::g;
use serde::Deserialize;
use std::f64::consts::PI;

/// The data sheet's design example (input, output, inductor, output capacitor and its ESR, load) and the loop's crossover
/// frequency set for it (Hz; not in the data sheet).
#[derive(Clone, Debug, Deserialize)]
pub struct VmLoop {
    pub vin: f64,
    pub vout: f64,
    pub l: f64,
    pub cout: f64,
    pub esr: f64,
    pub iload: f64,
    pub bw: f64,
}

/// The ON/OFF pin: off above `threshold` (V); `pull` the resistance (Ω) that pulls it low inside (the pin's input current).
#[derive(Clone, Debug, Deserialize)]
pub struct OnOff {
    pub threshold: f64,
    pub pull: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BuckVmSpec {
    #[serde(flatten)]
    pub common: super::Common,
    pub cite: String,
    /// Values not in the table (read off a figure, assumed), said in the notes.
    #[serde(default)]
    pub from_figures: String,
    pub vref: f64,
    #[serde(default)]
    pub vref_range: Option<[f64; 2]>,
    /// Supply current while running (A, the switch off) and while turned off by ON/OFF (A).
    pub iq: f64,
    pub i_stby: f64,
    /// The input below which the part does not switch (V; the data sheet's minimum supply).
    pub vin_min: f64,
    pub on_off: OnOff,
    /// The switch's saturation voltage at two currents: [[A, V], [A, V]].
    pub vsat: [[f64; 2]; 2],
    /// The switch's peak current limit (A, cycle by cycle).
    pub icl: f64,
    /// The switching frequency (kHz).
    pub fsw: f64,
    /// The error amplifier's transconductance (A/V) and the clock ramp's height (V): not in the data sheet, they set the scale.
    pub gm: f64,
    pub vramp: f64,
    pub loop_point: VmLoop,
    /// The switching losses: each cycle takes VIN times the switch's mean current while on times this time (s), set so that the
    /// efficiency comes out as the data sheet's curves show it.
    #[serde(default)]
    pub t_sw: f64,
}

/// (re, im)
#[derive(Clone, Copy)]
struct C(f64, f64);

impl C {
    fn add(self, o: C) -> C {
        C(self.0 + o.0, self.1 + o.1)
    }
    fn mul(self, o: C) -> C {
        C(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    fn div(self, o: C) -> C {
        let d = o.0 * o.0 + o.1 * o.1;
        C((self.0 * o.0 + self.1 * o.1) / d, (self.1 * o.0 - self.0 * o.1) / d)
    }
    fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
    fn arg(self) -> f64 {
        self.1.atan2(self.0)
    }
}

/// The output filter's resonance (Hz).
fn f0(l: &VmLoop) -> f64 {
    1.0 / (2.0 * PI * (l.l * l.cout).sqrt())
}

/// The loop gain at `f` without the compensation's resistor (the gain is proportional to it): the modulator (Vin over the
/// ramp), the LC filter with the capacitor's ESR and the load, the divider (Vref / Vout), and gm into (1 + fz / jf).
fn loop_per_ohm(p: &BuckVmSpec, f: f64) -> C {
    let l = &p.loop_point;
    let w = 2.0 * PI * f;
    let zc = C(l.esr, -1.0 / (w * l.cout));
    let rl = C(l.vout / l.iload, 0.0);
    let zout = zc.mul(rl).div(zc.add(rl));
    let h = zout.div(C(0.0, w * l.l).add(zout));
    let comp = C(1.0, -f0(l) / f);
    h.mul(comp).mul(C(p.gm * (p.vref / l.vout) * (l.vin / p.vramp), 0.0))
}

/// The compensation's series Rc (Ω) and Cc (F): the zero at the filter's resonance, Rc for the crossover at `loop_point.bw`,
/// and the phase margin there (degrees).
pub fn compensation(p: &BuckVmSpec) -> (f64, f64, f64) {
    let t = loop_per_ohm(p, p.loop_point.bw);
    let rc = 1.0 / t.abs();
    let cc = 1.0 / (2.0 * PI * f0(&p.loop_point) * rc);
    (rc, cc, 180.0 + t.arg().to_degrees())
}

/// The switch's saturation: a diode's drop (IS, at N = 1) and a resistance through the two points.
fn saturation(p: &BuckVmSpec) -> (f64, f64) {
    let [[i1, v1], [i2, v2]] = p.vsat;
    // v = VT ln(i / IS) + R i at both points: R from the difference, IS from the first
    let vt = 0.025_85;
    let r = ((v2 - v1) - vt * (i2 / i1).ln()) / (i2 - i1);
    let is = i1 / ((v1 - r * i1) / vt).exp();
    (is, r)
}

/// The `.subckt` (pins: vin out gnd fb onoff).
pub fn buck_vm_model(p: &BuckVmSpec) -> String {
    let n = &p.common.name;
    let (rc, cc, _) = compensation(p);
    let (is, rsat) = saturation(p);
    let o = &p.on_off;
    let mut l = vec![format!(".subckt {n} vin out gnd fb onoff")];
    l.push(format!(
        "* ON/OFF: on below {} V; pulled low inside through {} (an open pin runs the part); no switching below {} V in",
        g(o.threshold, 4),
        super::reference::ohm_text(o.pull),
        g(p.vin_min, 4)
    ));
    l.push(format!("Ronf onoff gnd {}", g(o.pull, 6)));
    l.push(format!("Bon on gnd V=step({}-V(onoff,gnd),0.02)*step(V(vin,gnd)-{},0.05)", g(o.threshold, 6), g(p.vin_min, 6)));
    l.push(format!("* supply current: {} mA running, {} uA turned off (the switch's base drive is not counted)", g(p.iq * 1e3, 3), g(p.i_stby * 1e6, 3)));
    l.push(format!("Bq vin gnd I=({}+{}*V(on,gnd))*tanh(V(vin,gnd))", g(p.i_stby, 6), g(p.iq - p.i_stby, 6)));
    l.push(format!("* the clock: a ramp from 0 to {} V over each cycle of {} kHz", g(p.vramp, 4), g(p.fsw, 4)));
    l.push(format!("Br r gnd V=time*{f}-floor(time*{f})", f = g(p.fsw * 1e3, 6)));
    l.push("* the reference's difference from part to part (0 V; the variation analyses move it over the data sheet's range)".into());
    l.push("Vtol vt gnd DC 0".into());
    if let Some([lo, hi]) = p.vref_range {
        l.push(format!("* spread Vtol {} {} vout (data sheet: FB {} to {} V)", g(lo - p.vref, 6), g(hi - p.vref, 6), g(lo, 6), g(hi, 6)));
    }
    l.push(format!("Bref ref gnd V={}+V(vt,gnd)", g(p.vref, 6)));
    let lp = &p.loop_point;
    l.push(format!(
        "* error amplifier: {} uA/V into COMP and the internal compensation {} + {} (set for a crossover at {} kHz with {} V to {} V, {} uH, {} uF, ESR {})",
        g(p.gm * 1e6, 4),
        super::reference::ohm_text(rc),
        cap_text(cc),
        g(lp.bw / 1e3, 3),
        g(lp.vin, 4),
        g(lp.vout, 4),
        g(lp.l * 1e6, 4),
        g(lp.cout * 1e6, 4),
        super::reference::ohm_text(lp.esr)
    ));
    l.push(format!("Bea gnd comp I=limit({}*(V(ref,gnd)-V(fb,gnd)),-200u,200u)", g(p.gm, 6)));
    l.extend([format!("Rc comp cz {}", g(rc, 6)), format!("Cc cz gnd {}", g(cc, 6)), "Rcl comp gnd 100Meg".into()]);
    l.push(format!("Bcl comp gnd I=10*(max(V(comp,gnd)-{},0)+min(V(comp,gnd),0))+(1-V(on,gnd))*V(comp,gnd)*1m", g(1.1 * p.vramp, 6)));
    l.push("Rfb fb gnd 100Meg".into());
    l.push(format!(
        "* the switch: set at the start of each cycle, reset when the ramp passes COMP (100 % duty when COMP is above the ramp) or its current reaches the limit {} A",
        g(p.icl, 4)
    ));
    l.push("Bset set gnd V=(1-step(V(r,gnd)-0.02,0.002))*V(on,gnd)".into());
    l.push(format!(
        "Brst rst gnd V=max(step({}*V(r,gnd)-V(comp,gnd),0.005)*step(V(r,gnd)-0.02,0.002),max(step(I(Vsw)-{},0.05),1-V(on,gnd)))",
        g(p.vramp, 6),
        g(p.icl, 6)
    ));
    l.push(super::buck::LATCH.into());
    l.extend(["Cq q gnd 20p".into(), "Rq q gnd 1G".into()]);
    if p.t_sw > 0.0 {
        l.push(format!("* switching losses, taken from VIN: {} ns times the switch's current (V(ih): its mean while on) a cycle, none at 100 % duty; set from the data sheet's efficiency", g(p.t_sw * 1e9, 3)));
        l.extend(super::buck::mean_on_current("Vsw", p.fsw));
        l.push(format!("Bsl vin gnd I={}*V(ih,gnd)*V(on,gnd)*(1-step(V(comp,gnd)-{},0.02))", g(p.t_sw * p.fsw * 1e3, 6), g(p.vramp, 6)));
    }
    let [[i1, v1], [i2, v2]] = p.vsat;
    l.push(format!(
        "* the Darlington switch: a diode's drop and {} in series ({} V at {} A, {} V at {} A); the catch diode is outside",
        super::reference::ohm_text(rsat),
        g(v1, 4),
        g(i1, 4),
        g(v2, 4),
        g(i2, 4)
    ));
    l.extend([
        "Vsw vin swa DC 0".into(),
        "Dsat swa swb DSAT".into(),
        "Ssw swb out q gnd SWQ".into(),
        format!(".model DSAT D(IS={} N=1 RS={})", g(is, 4), g(rsat, 6)),
        ".model SWQ SW(RON=0.001 ROFF=1e8 VT=0.5 VW=0.1)".into(),
        format!(".ends {n}"),
    ]);
    l.join("\n")
}

fn cap_text(c: f64) -> String {
    if c >= 1e-9 { format!("{} nF", g(c * 1e9, 3)) } else { format!("{} pF", g(c * 1e12, 3)) }
}

/// The notes: what the model is made from and what it leaves out.
pub fn buck_vm_limits(p: &BuckVmSpec) -> Vec<String> {
    let (rc, cc, pm) = compensation(p);
    let lp = &p.loop_point;
    let [[i1, v1], [i2, v2]] = p.vsat;
    let mut v = vec![format!(
        "{} の表の typ から作った、実際にスイッチを入り切りする動作モデルです (基準電圧 {} V、{} kHz、スイッチの飽和電圧 {} V ({} A)・{} V ({} A)、電流制限 {} A)。デューティ比、コイルのリップル電流、外のダイオードの導通 (軽い負荷では電流の途切れる不連続モード)、出力のリップル、スイッチの導通損失が波形に出ます。",
        p.cite,
        g(p.vref, 4),
        g(p.fsw, 4),
        g(v1, 3),
        g(i1, 3),
        g(v2, 3),
        g(i2, 3),
        g(p.icl, 3)
    )];
    if !p.from_figures.is_empty() {
        v.push(format!("表に無い値は図から: {}。", p.from_figures));
    }
    v.push(format!(
        "制御は電圧モード (時計ののこぎり波と誤差アンプの出力を比べる) です。内部の補償はデータシートに無いので、誤差アンプ {:.0} µA/V・{} と {} (零点は出力の LC の共振 {} kHz)・のこぎり波 {} V と仮に置き、データシートの設計例 ({} V から {} V・{} A、{} µH・{} µF・ESR {}) で帯域 {} kHz (位相余裕 {:.0} 度) になるようにしました。入力電圧で帯域が変わり (入力に比例)、ESR の小さいセラミックの出力コンデンサでは位相が足りず発振しやすいのは、実物の電圧モードと同じです。",
        p.gm * 1e6,
        super::reference::ohm_text(rc),
        cap_text(cc),
        g(f0(lp) / 1e3, 3),
        g(p.vramp, 3),
        g(lp.vin, 3),
        g(lp.vout, 3),
        g(lp.iload, 3),
        g(lp.l * 1e6, 3),
        g(lp.cout * 1e6, 3),
        super::reference::ohm_text(lp.esr),
        g(lp.bw / 1e3, 3),
        pm
    ));
    v.push(format!(
        "ON/OFF ピンが {} V より高いと止まり ({} µA)、開放か GND で動きます。ソフトスタートは無いので、電源を入れた直後はデューティ 100 % でコイルの電流が電流制限まで上がり、出力が少し行き過ぎます (実物も同じ)。",
        g(p.on_off.threshold, 3),
        g(p.i_stby * 1e6, 3)
    ));
    if p.t_sw > 0.0 {
        v.push(format!("切り替わりの損失は、1 周期ごとに 入力電圧 × {} ns × スイッチの電流 を VIN から取る形で入れてあります。データシートの効率のグラフに合うように決めた値で、波形の縁の形は、これには合わせていません。", g(p.t_sw * 1e9, 3)));
    }
    v.push("扱わないもの: スイッチの切り替わりの時間、ベースを動かす電流、電流制限が続いたときに周波数を下げる 2 段めの保護、過熱保護、温度による変化。キャッチダイオード (ショットキー) は外に付けてください (無いとスイッチが切れた瞬間に OUTPUT が大きく負に振れます)。".into());
    v.push(format!(
        "時間刻みは 1 周期の 1/50 以下 ({} kHz なら {} ns) にしてください。粗いと、スイッチの切り替わりの位置がずれて出力の平均がずれます。",
        g(p.fsw, 4),
        g(1e9 / (p.fsw * 1e3) / 50.0, 3)
    ));
    v
}

/// Values the template cannot use, with what to fix.
pub fn check_buck_vm(p: &BuckVmSpec) -> Result<(), String> {
    let lp = &p.loop_point;
    for (what, v) in [
        ("基準電圧", p.vref),
        ("動作中の電流", p.iq),
        ("電流制限", p.icl),
        ("周波数", p.fsw),
        ("誤差アンプの gm", p.gm),
        ("のこぎり波の高さ", p.vramp),
        ("ON/OFF のしきい値", p.on_off.threshold),
        ("ON/OFF の引き下げの抵抗", p.on_off.pull),
        ("設計例の入力電圧", lp.vin),
        ("設計例の出力電圧", lp.vout),
        ("設計例のコイル", lp.l),
        ("設計例の出力容量", lp.cout),
        ("設計例の ESR", lp.esr),
        ("設計例の負荷", lp.iload),
        ("帯域", lp.bw),
    ] {
        if !(v.is_finite() && v > 0.0) {
            return Err(format!("{what}は 0 より大きい数にしてください"));
        }
    }
    let [[i1, v1], [i2, v2]] = p.vsat;
    if !(i1 > 0.0 && i2 > i1 && v2 > v1 && v1 > 0.0) {
        return Err("飽和電圧は、電流の小さい点から大きい点の順に 2 つ (電流 A, 電圧 V) を入れてください".into());
    }
    if !(p.t_sw >= 0.0) {
        return Err("切り替わりの損失の時間は 0 以上にしてください".into());
    }
    if saturation(p).1 < 0.0 {
        return Err("飽和電圧の 2 点の傾きが、ダイオードの電圧の伸びより小さくなっています。2 点を離して読んでください".into());
    }
    if lp.bw * 3.0 > p.fsw * 1e3 {
        return Err("帯域はスイッチング周波数の 1/3 より低くしてください".into());
    }
    if let Some([lo, hi]) = p.vref_range
        && !(lo <= p.vref && p.vref <= hi)
    {
        return Err("基準電圧の min・max の間に typ が入っていません".into());
    }
    Ok(())
}

pub(super) fn fit_buck_vm(p: &BuckVmSpec) -> Result<Out, String> {
    check_buck_vm(p)?;
    // the switch's saturation at the two points, as the model's diode and resistor give it
    let (is, r) = saturation(p);
    let rows = p.vsat.iter().map(|&[i, v]| super::row("VSAT", format!("スイッチの電流 {} A", g(i, 3)), v, 0.025_85 * (i / is).ln() + r * i, "V")).collect();
    Ok((buck_vm_model(p), buck_vm_limits(p), rows, vec![]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lm2596() -> BuckVmSpec {
        serde_json::from_str(include_str!("../../fits/LM2596S-ADJ_TO-263-5.fit.json")).unwrap()
    }

    #[test]
    fn the_compensation_crosses_over_where_it_was_asked_to() {
        let p = lm2596();
        let (rc, _, pm) = compensation(&p);
        let t = loop_per_ohm(&p, p.loop_point.bw);
        assert!((t.abs() * rc - 1.0).abs() < 1e-9);
        assert!(pm > 30.0, "phase margin {pm}");
    }

    #[test]
    fn the_saturation_passes_through_both_points() {
        let p = lm2596();
        let (is, r) = saturation(&p);
        for [i, v] in p.vsat {
            assert!((0.025_85 * (i / is).ln() + r * i - v).abs() < 1e-9);
        }
    }
}
