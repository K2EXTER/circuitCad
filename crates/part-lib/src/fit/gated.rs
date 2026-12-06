//! A gated-oscillator DC-DC controller with its switch inside (MC34063A: 3–40 V, 1.5 A, up to 100 kHz): the timing capacitor
//! on the CT pin is charged and discharged between two thresholds by the data sheet's currents; while it charges, the
//! switch is turned on if the comparator finds the feedback below the reference, and held on to the end of the charge; the
//! current-limit sense (VCC − Ipk above VIpk) charges the capacitor fast and ends the on-time early. Boost, buck and
//! inverting converters are built around the same part, so the model is only the part: every pin is brought out.
//!
//! The switch is two NPN transistors as in the data sheet's block diagram: the output switch Q1 (collector SC, emitter SE,
//! 100 Ω from its base to its emitter) and its driver Q2 (collector DC, emitter to Q1's base), the driver's base fed by
//! the latch from VCC. So the Darlington connection (DC tied to SC), the common-emitter one (DC through a resistor to VCC)
//! and the emitter follower (buck) each give their own saturation voltage. The transistors are made from the data sheet's
//! points: Q1's collector resistance and reverse gain from the common-emitter points (forced beta 20), Q1's saturation
//! current and the driver's collector resistance from the Darlington points, the drive's headroom from the emitter
//! follower's. Built from the data sheet (not fitted by a search).

use super::Out;
use super::num::g;
use serde::Deserialize;

const VT: f64 = 0.025_85;

#[derive(Clone, Debug, Deserialize)]
pub struct GatedSpec {
    #[serde(flatten)]
    pub common: super::Common,
    pub cite: String,
    /// Values not in the table (read off a figure, assumed), said in the notes.
    #[serde(default)]
    pub from_figures: String,
    /// The comparator's threshold (V, typ) and its range.
    pub vref: f64,
    #[serde(default)]
    pub vref_range: Option<[f64; 2]>,
    /// The timing capacitor's charge and discharge currents (A).
    pub ichg: f64,
    pub idis: f64,
    /// The oscillator's frequency (kHz) with `ct` (F) on the CT pin: the swing between the thresholds follows from it.
    pub fosc: f64,
    pub ct: f64,
    /// The lower threshold of the timing capacitor (V; not in the data sheet).
    pub v_low: f64,
    /// The current-limit sense voltage (VCC − Ipk, V).
    pub vipk: f64,
    /// The supply current (A).
    pub iq: f64,
    /// The switch transistor's current gain.
    pub hfe: f64,
    /// The base current the latch gives the driver (A; not in the data sheet) and the resistor from the switch's base to its emitter (Ω).
    pub idrive: f64,
    pub rbe: f64,
    /// The forced beta of the common-emitter points.
    pub forced_beta: f64,
    /// Saturation voltages [[A, V], [A, V]]: common emitter (forced beta), Darlington, emitter follower (DC and SC at VCC).
    pub ce_sat: [[f64; 2]; 2],
    pub darlington_sat: [[f64; 2]; 2],
    pub follower_sat: [[f64; 2]; 2],
    /// The driver's saturation current as a fraction of the switch's (its size; not in the data sheet).
    pub driver_size: f64,
}

/// The transistors and the drive, from the points.
#[derive(Clone, Copy, Debug)]
pub struct Parts {
    pub is1: f64,
    pub rc1: f64,
    pub br: f64,
    pub rc2: f64,
    /// The drive stops this far below VCC (V).
    pub headroom: f64,
}

/// Vce of a saturated transistor (Ebers–Moll) at a forced beta, without its collector resistance.
fn vce_int(forced: f64, bf: f64, br: f64) -> f64 {
    VT * ((1.0 + (forced + 1.0) / br) / (1.0 - forced / bf)).ln()
}

/// The driver's collector current in the Darlington connection at a switch current `i` (A), and the switch's Vbe.
fn darlington_driver(p: &GatedSpec, is1: f64, i: f64) -> (f64, f64) {
    let vbe1 = VT * (i / is1).ln();
    (i / p.hfe + vbe1 / p.rbe - p.idrive, vbe1)
}

/// The Darlington saturation voltage at `i` for the switch's IS and the driver's collector resistance.
fn darlington_at(p: &GatedSpec, br: f64, is1: f64, rc2: f64, i: f64) -> Option<f64> {
    let (ic2, vbe1) = darlington_driver(p, is1, i);
    let forced = ic2 / p.idrive;
    (forced > 0.0 && forced < p.hfe).then(|| vce_int(forced, p.hfe, br) + rc2 * ic2 + vbe1)
}

/// The emitter follower's saturation voltage at `i` (V) without the drive's headroom: the two Vbe.
fn follower_vbes(p: &GatedSpec, is1: f64, i: f64) -> f64 {
    let vbe1 = VT * (i / is1).ln();
    let ic2 = i / p.hfe + vbe1 / p.rbe;
    vbe1 + VT * (ic2 / (is1 * p.driver_size)).ln()
}

pub fn parts(p: &GatedSpec) -> Result<Parts, String> {
    // common emitter: v = K + RC1 i, K from the forced beta and the reverse gain
    let [[i1, v1], [i2, v2]] = p.ce_sat;
    let rc1 = (v2 - v1) / (i2 - i1);
    let k = v1 - rc1 * i1;
    let den = (k / VT).exp() * (1.0 - p.forced_beta / p.hfe) - 1.0;
    if !(rc1 > 0.0 && den > 0.0) {
        return Err("エミッタ接地の飽和電圧の 2 点から、トランジスタの値が決まりません (電流の大きい点の電圧を大きく)".into());
    }
    let br = (p.forced_beta + 1.0) / den;
    // Darlington: RC2 from the higher point for each IS1, the lower point by bisection on ln IS1
    let [[d1, w1], [d2, w2]] = p.darlington_sat;
    let rc2_for = |is1: f64| {
        let (ic2, vbe1) = darlington_driver(p, is1, d2);
        (w2 - vbe1 - vce_int(ic2 / p.idrive, p.hfe, br)) / ic2
    };
    let miss = |ln_is: f64| {
        let is1 = ln_is.exp();
        darlington_at(p, br, is1, rc2_for(is1), d1).map(|v| v - w1)
    };
    let (mut lo, mut hi) = ((1e-17f64).ln(), (1e-8f64).ln());
    let (Some(mlo), Some(mhi)) = (miss(lo), miss(hi)) else {
        return Err("ダーリントンの飽和電圧で、中のドライバが飽和しません (idrive を大きく)".into());
    };
    if mlo.signum() == mhi.signum() {
        return Err("ダーリントンの飽和電圧の 2 点に合うトランジスタがありません".into());
    }
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        let m = miss(mid).ok_or("ダーリントンの飽和電圧で、中のドライバが飽和しません")?;
        if m.signum() == mlo.signum() {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let is1 = (0.5 * (lo + hi)).exp();
    let rc2 = rc2_for(is1);
    if rc2 < 0.0 {
        return Err("ダーリントンの飽和電圧が、トランジスタ 2 つの電圧より低くなっています".into());
    }
    let [_, [f2, u2]] = p.follower_sat;
    let headroom = u2 - follower_vbes(p, is1, f2);
    Ok(Parts { is1, rc1, br, rc2, headroom })
}

/// The swing of the timing capacitor between its thresholds (V).
pub fn swing(p: &GatedSpec) -> f64 {
    1.0 / (p.fosc * 1e3 * p.ct * (1.0 / p.ichg + 1.0 / p.idis))
}

/// The `.subckt` (pins: sc se ct gnd fb vcc ipk dc, the part's pin order 1 to 8).
pub fn gated_model(p: &GatedSpec) -> Result<String, String> {
    let n = &p.common.name;
    let q = parts(p)?;
    let (vl, vh) = (p.v_low, p.v_low + swing(p));
    let mut l = vec![format!(".subckt {n} sc se ct gnd fb vcc ipk dc")];
    l.push(format!("* supply current {} mA", g(p.iq * 1e3, 3)));
    l.push(format!("Bq vcc gnd I={}*tanh(V(vcc,gnd))", g(p.iq, 6)));
    l.push(format!(
        "* the oscillator: CT charged by {} uA and discharged by {} uA between {} V and {} V ({} kHz with {} nF)",
        g(p.ichg * 1e6, 4),
        g(p.idis * 1e6, 4),
        g(vl, 4),
        g(vh, 4),
        g(p.fosc, 4),
        g(p.ct * 1e9, 4)
    ));
    l.push(format!("Bst gnd st I=1m*(step({vl}-V(ct,gnd),0.002)*(1-V(st,gnd))-step(V(ct,gnd)-{vh},0.002)*V(st,gnd))", vl = g(vl, 6), vh = g(vh, 6)));
    l.extend(["Cst st gnd 20p".into(), "Rst st gnd 1G".into()]);
    l.push(format!("* the current limit: VCC - Ipk above {} V charges CT fast and ends the on-time", g(p.vipk, 4)));
    l.push(format!(
        "Bct gnd ct I=V(st,gnd)*({}+2m*step(V(vcc,ipk)-{},0.005))-(1-V(st,gnd))*{}",
        g(p.ichg, 6),
        g(p.vipk, 6),
        g(p.idis, 6)
    ));
    l.extend(["Rct ct gnd 1G".into(), "Ripk vcc ipk 100Meg".into()]);
    l.push("* the reference's difference from part to part (0 V; the variation analyses move it over the data sheet's range)".into());
    l.push("Vtol vt gnd DC 0".into());
    if let Some([lo, hi]) = p.vref_range {
        l.push(format!("* spread Vtol {} {} vout (data sheet: {} to {} V)", g(lo - p.vref, 6), g(hi - p.vref, 6), g(lo, 6), g(hi, 6)));
    }
    l.push(format!("* the comparator: the switch may turn on while CT charges if FB is below {} V; held on to the end of the charge", g(p.vref, 5)));
    l.push(format!("Bset set gnd V=V(st,gnd)*step({}+V(vt,gnd)-V(fb,gnd),0.002)", g(p.vref, 6)));
    l.push("Bq1 gnd q I=1m*(V(set,gnd)*(1-V(q,gnd))-(1-V(st,gnd))*V(q,gnd))".into());
    l.extend(["Cq q gnd 20p".into(), "Rq q gnd 1G".into(), "Rfb fb gnd 100Meg".into()]);
    l.push(format!(
        "* the driver's base: {} mA from VCC while the latch is set, up to {} V below VCC",
        g(p.idrive * 1e3, 3),
        g(q.headroom, 3)
    ));
    // the drive's ceiling is a diode to a level below VCC (a clamp the Newton iteration handles, unlike a kink in the source)
    let vd = VT * (p.idrive / 1e-9).ln();
    l.push(format!("Bdrv vcc b2 I={}*V(q,gnd)", g(p.idrive, 6)));
    l.push(format!("Bcl hc gnd V=V(vcc,gnd)-{}", g(q.headroom - vd, 6)));
    l.push("Dcl b2 hc DCL".into());
    l.extend(["Rb2 b2 b1 10k".into(), "Q2 dc b2 b1 QDRV".into(), "Q1 sc b1 se QSW".into(), format!("Rbe b1 se {}", g(p.rbe, 6))]);
    l.push(".model DCL D(IS=1e-09 N=1)".into());
    l.push(format!(".model QSW NPN(IS={} BF={} BR={} RC={})", g(q.is1, 4), g(p.hfe, 4), g(q.br, 4), g(q.rc1, 4)));
    l.push(format!(".model QDRV NPN(IS={} BF={} BR={} RC={})", g(q.is1 * p.driver_size, 4), g(p.hfe, 4), g(q.br, 4), g(q.rc2, 4)));
    l.push(format!(".ends {n}"));
    Ok(l.join("\n"))
}

/// The notes: what the model is made from and what it leaves out.
pub fn gated_limits(p: &GatedSpec) -> Vec<String> {
    let mut v = vec![format!(
        "{} の値から作った、実際にスイッチを入り切りする動作モデルです (比べる電圧 {} V、CT の充電 {} µA・放電 {} µA、電流制限の検出 {} V)。昇圧・降圧・反転 (負電圧) のどの回路に組んでも、デューティ、コイルの電流、出力のリップルが波形に出ます。",
        p.cite,
        g(p.vref, 4),
        g(p.ichg * 1e6, 3),
        g(p.idis * 1e6, 3),
        g(p.vipk, 3)
    )];
    if !p.from_figures.is_empty() {
        v.push(format!("表に無い値は図から: {}。", p.from_figures));
    }
    v.push(format!(
        "制御はデータシートの図のとおり、CT が充電している間に FB が {} V より低ければスイッチを入れ、充電の終わりまで入れたままにします (誤差アンプは無く、出力のリップルで入り切りします)。Ipk の電圧 (VCC − Ipk) が {} V を越えると CT を急いで充電して、その周期のオンを早く終えます。",
        g(p.vref, 4),
        g(p.vipk, 3)
    ));
    v.push("スイッチはデータシートのブロック図のとおり、出力のトランジスタ (SC・SE) とドライバ (DC) の 2 つです。DC を SC につなぐ (ダーリントン)、DC を抵抗で VCC へ (エミッタ接地)、DC と SC を VCC へ (エミッタフォロワ、降圧) のつなぎ方で、それぞれの飽和電圧になります。".into());
    v.push("扱わないもの: スイッチの切り替わりの時間と蓄積時間 (データシートの注の 2 µs)、電源電圧が低いときの止まり方、比べる電圧の入力のバイアス電流、温度による変化。".into());
    v.push(format!("時間刻みは 1 周期の 1/200 以下 ({} kHz なら {} ns) にしてください。", g(p.fosc, 3), g(1e9 / (p.fosc * 1e3) / 200.0, 3)));
    v
}

pub fn check_gated(p: &GatedSpec) -> Result<(), String> {
    for (what, v) in [
        ("比べる電圧", p.vref),
        ("充電の電流", p.ichg),
        ("放電の電流", p.idis),
        ("発振の周波数", p.fosc),
        ("CT", p.ct),
        ("電流制限の検出の電圧", p.vipk),
        ("電源電流", p.iq),
        ("hFE", p.hfe),
        ("ドライバのベースの電流", p.idrive),
        ("ベースとエミッタの間の抵抗", p.rbe),
        ("強制 β", p.forced_beta),
        ("ドライバの大きさ", p.driver_size),
    ] {
        if !(v.is_finite() && v > 0.0) {
            return Err(format!("{what}は 0 より大きい数にしてください"));
        }
    }
    for (what, pts) in [("エミッタ接地", p.ce_sat), ("ダーリントン", p.darlington_sat), ("エミッタフォロワ", p.follower_sat)] {
        let [[i1, v1], [i2, v2]] = pts;
        if !(i1 > 0.0 && i2 > i1 && v2 > v1 && v1 > 0.0) {
            return Err(format!("{what}の飽和電圧は、電流の小さい点から大きい点の順に 2 つ (電流 A, 電圧 V) を入れてください"));
        }
    }
    if let Some([lo, hi]) = p.vref_range
        && !(lo <= p.vref && p.vref <= hi)
    {
        return Err("比べる電圧の min・max の間に typ が入っていません".into());
    }
    let q = parts(p)?;
    if q.headroom < 0.0 {
        return Err("エミッタフォロワの飽和電圧が、トランジスタ 2 つの Vbe より低くなっています".into());
    }
    Ok(())
}

pub(super) fn fit_gated(p: &GatedSpec) -> Result<Out, String> {
    check_gated(p)?;
    let q = parts(p)?;
    let ce = |i: f64| vce_int(p.forced_beta, p.hfe, q.br) + q.rc1 * i;
    let mut rows: Vec<super::Row> = p.ce_sat.iter().map(|&[i, v]| super::row("VCE(sat) エミッタ接地", format!("強制 β {}・{} A", g(p.forced_beta, 3), g(i, 3)), v, ce(i), "V")).collect();
    for &[i, v] in &p.darlington_sat {
        rows.push(super::row("VCE(sat) ダーリントン", format!("{} A", g(i, 3)), v, darlington_at(p, q.br, q.is1, q.rc2, i).unwrap_or(f64::NAN), "V"));
    }
    for &[i, v] in &p.follower_sat {
        rows.push(super::row("VCE(sat) エミッタフォロワ", format!("{} A", g(i, 3)), v, follower_vbes(p, q.is1, i) + q.headroom, "V"));
    }
    let period = p.ct * swing(p) * (1.0 / p.ichg + 1.0 / p.idis);
    rows.push(super::row("発振の周波数", format!("CT = {} nF", g(p.ct * 1e9, 3)), p.fosc, 1e-3 / period, "kHz"));
    let mut notes = Vec::new();
    // the follower's drop is two junctions and the drive's headroom: set at the larger current, it rises less with the
    // current than the data sheet's curve (whose drop has resistance in it too), so a smaller current reads higher
    for r in rows.iter().filter(|r| r.item == "VCE(sat) エミッタフォロワ" && (r.model - r.datasheet).abs() >= 0.035) {
        notes.push(format!(
            "{} {}: モデルは {} V (データシート {} V)。エミッタフォロワの電圧の落ちはトランジスタ 2 つの Vbe と駆動の余りで、大きい電流の点に合わせたので、小さい電流では少し高めになります (降圧で効くのは大きい電流のほう)。",
            r.item, r.at, g(r.model, 3), g(r.datasheet, 3)
        ));
    }
    Ok((gated_model(p)?, gated_limits(p), rows, notes))
}
