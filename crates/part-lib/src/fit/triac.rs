//! Triacs, thyristors (SCRs: `scr`, one direction) and phototriac couplers (BT136, BT151, MOC3021): a switch between MT2 and MT1 in series with two antiparallel diodes (the
//! on-state voltage through the data sheet's points), turned on by the gate current past IGT in its quadrant (or by the LED's
//! current past IFT) and held on while the current stays above IH (and, until it has once passed IL, above IL). Built from the
//! data sheet's typ values (not fitted, but the on-state and the LED's diodes go through their points).
//!
//! Left out: breakover past VDRM, dV/dt and commutation turn-on, the gate's delay and the switching times, the temperature.

use super::Out;
use super::num::g;
use serde::Deserialize;

/// The gate: the pin, IGT in the four quadrants (A: T2+ G+, T2+ G−, T2− G−, T2− G+; 0 = it does not trigger there) and VGT (V).
#[derive(Clone, Debug, Deserialize)]
pub struct Gate {
    pub pin: String,
    pub igt: [f64; 4],
    pub vgt: f64,
}

/// The coupler's LED: its pins, its forward voltage's points ([A, V]) and the current that triggers the triac (A).
#[derive(Clone, Debug, Deserialize)]
pub struct Led {
    pub anode: String,
    pub cathode: String,
    pub vf: Vec<[f64; 2]>,
    pub ift: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TriacSpec {
    #[serde(flatten)]
    pub common: super::Common,
    pub cite: String,
    /// What the values are, when they are not all the table's typ ("表の max").
    #[serde(default)]
    pub basis: Option<String>,
    /// A thyristor (SCR): it conducts from `mt2` (the anode) to `mt1` (the cathode) only, and only a current into the gate triggers it
    /// (`igt`'s first value).
    #[serde(default)]
    pub scr: bool,
    #[serde(default)]
    pub from_figures: String,
    /// The subcircuit's pins in the part's order (lowercase names; a pin the model does not use is held by 1 GΩ).
    pub pins: Vec<String>,
    pub mt1: String,
    pub mt2: String,
    /// The on-state voltage's points ([A, V]; two: a diode with N = 1 and a resistance, three or more: N too).
    pub on_state: Vec<[f64; 2]>,
    /// Holding current (A) and latching current (A; none: the holding current).
    pub ih: f64,
    #[serde(default)]
    pub il: Option<f64>,
    #[serde(default)]
    pub gate: Option<Gate>,
    #[serde(default)]
    pub led: Option<Led>,
    /// The off-state current: [V, A] (none: 1 GΩ).
    #[serde(default)]
    pub idrm: Option<[f64; 2]>,
    /// The repetitive peak off-state voltage (V), for the notes.
    pub vdrm: f64,
    /// A zero-cross type: the voltage (V) across it above which it does not trigger.
    #[serde(default)]
    pub vih: Option<f64>,
}

const VT: f64 = 0.025_85;

/// A diode through points: IS, N and RS. Two points: N = 1; three or more: the least squares of V = a·ln I + b + RS·I.
pub(crate) fn diode_through(points: &[[f64; 2]]) -> (f64, f64, f64) {
    if points.len() == 2 {
        let [[i1, v1], [i2, v2]] = [points[0], points[1]];
        let r = ((v2 - v1) - VT * (i2 / i1).ln()) / (i2 - i1);
        return (i1 / ((v1 - r * i1) / VT).exp(), 1.0, r);
    }
    // normal equations of [ln I, 1, I] · [a, b, r] = V
    let rows: Vec<[f64; 4]> = points.iter().map(|&[i, v]| [i.ln(), 1.0, i, v]).collect();
    let mut m = [[0.0; 4]; 3];
    for r in &rows {
        for (j, mj) in m.iter_mut().enumerate() {
            for k in 0..4 {
                mj[k] += r[j] * r[k];
            }
        }
    }
    for c in 0..3 {
        let p = (c..3).max_by(|&a, &b| m[a][c].abs().total_cmp(&m[b][c].abs())).unwrap();
        m.swap(c, p);
        for r in 0..3 {
            if r != c {
                let f = m[r][c] / m[c][c];
                for k in 0..4 {
                    m[r][k] -= f * m[c][k];
                }
            }
        }
    }
    let (a, b, r) = (m[0][3] / m[0][0], m[1][3] / m[1][1], m[2][3] / m[2][2]);
    ((-b / a).exp(), a / VT, r)
}

/// The diode's voltage at `i`.
pub(super) fn diode_v((is, n, rs): (f64, f64, f64), i: f64) -> f64 {
    n * VT * (i / is).ln() + rs * i
}

/// The `.subckt`.
pub fn triac_model(p: &TriacSpec) -> String {
    let n = &p.common.name;
    let (m1, m2) = (&p.mt1, &p.mt2);
    let mut l = vec![format!(".subckt {n} {}", p.pins.join(" "))];
    let roff = p.idrm.map_or(1e9, |[v, i]| v / i);
    let il = p.il.unwrap_or(p.ih);
    l.push(format!("* main terminals: a switch (off: {} ohm) and the on-state {}", g(roff, 3), if p.scr { "diode, anode to cathode" } else { "diodes both ways" }));
    l.push(format!("Vt {m2} ta DC 0"));
    l.push(format!("St ta tb s {m1} SWT"));
    l.push(format!("Dp tb {m1} DON"));
    if !p.scr {
        l.push(format!("Dn {m1} tb DON"));
    }
    // what triggers it
    let trig = if let Some(gt) = &p.gate {
        if p.scr {
            l.push(format!("* the gate: {} V at IGT; triggers past IGT {} mA with the anode positive", g(gt.vgt, 3), g(gt.igt[0] * 1e3, 3)));
        } else {
            l.push(format!(
                "* the gate: {} V at IGT; triggers past IGT in its quadrant ({} mA in T2+ G+, T2+ G-, T2- G-, T2- G+)",
                g(gt.vgt, 3),
                gt.igt.map(|i| if i > 0.0 { g(i * 1e3, 3) } else { "-".into() }).join(", ")
            ));
        }
        l.push(format!("Vg {} gx DC 0", gt.pin));
        l.push(format!("Dg1 gx {m1} DG"));
        if !p.scr {
            l.push(format!("Dg2 {m1} gx DG"));
        }
        let q = |k: usize, sign: &str| {
            let i = gt.igt[k];
            (i > 0.0).then(|| format!("step({sign}I(Vg)-{},{})", g(i, 6), g(0.05 * i, 6)))
        };
        let pos: Vec<String> = [q(0, ""), q(1, "-")].into_iter().flatten().collect();
        let neg: Vec<String> = [q(2, "-"), q(3, "")].into_iter().flatten().collect();
        let side = |v: Vec<String>, s: &str| if v.is_empty() { None } else { Some(format!("step({s}V({m2},{m1}),0.1)*({})", v.join("+"))) };
        let terms: Vec<String> = [side(pos, ""), side(neg, "-")].into_iter().flatten().collect();
        format!("min({},1)", if terms.is_empty() { "0".into() } else { terms.join("+") })
    } else if let Some(led) = &p.led {
        l.push(format!("* the LED: triggers past {} mA", g(led.ift * 1e3, 3)));
        l.push(format!("Vled {} la DC 0", led.anode));
        l.push(format!("Dled la {} DLED", led.cathode));
        format!("step(I(Vled)-{},{})", g(led.ift, 6), g(0.05 * led.ift, 6))
    } else {
        "0".into()
    };
    let trig = match p.vih {
        Some(v) => {
            l.push(format!("* zero-cross: it only triggers while the voltage across it is below {} V", g(v, 3)));
            format!("({trig})*step({}-abs(V({m2},{m1})),{})", g(v, 4), g(0.05 * v, 4))
        }
        None => trig,
    };
    l.push(format!("Btr tr {m1} V={trig}"));
    l.push(format!(
        "* on while triggered; off when the current falls below IH {} mA (below IL {} mA until it has once passed IL)",
        g(p.ih * 1e3, 3),
        g(il * 1e3, 3)
    ));
    l.push(format!(
        "Brs rs {m1} V=min(step({ih}-abs(I(Vt)),{wh})+(1-V(lt,{m1}))*step({il}-abs(I(Vt)),{wl}),1)",
        ih = g(p.ih, 6),
        wh = g(0.1 * p.ih, 6),
        il = g(il, 6),
        wl = g(0.1 * il, 6)
    ));
    // set by the trigger, and by its own current once that has passed IL and while it stays above IH: without the second the state leaked
    // away over 1 G and 20 pF (20 ms) on DC, and a trigger that went with the voltage it had just pulled down left it half on
    l.push(format!("Bs {m1} s I=1m*(min(V(tr,{m1})+V(lt,{m1})*(1-V(rs,{m1})),1)*(1-V(s,{m1}))-(1-V(tr,{m1}))*V(rs,{m1})*V(s,{m1}))"));
    l.extend([format!("Cs s {m1} 20p"), format!("Rs s {m1} 1G")]);
    l.push(format!("Bl {m1} lt I=1m*(V(s,{m1})*step(abs(I(Vt))-{il},{wl})*(1-V(lt,{m1}))-(1-V(s,{m1}))*V(lt,{m1}))", il = g(il, 6), wl = g(0.1 * il, 6)));
    l.extend([format!("Cl lt {m1} 20p"), format!("Rl lt {m1} 1G")]);
    let mut used = vec![m1, m2];
    if let Some(gt) = &p.gate {
        used.push(&gt.pin);
    }
    if let Some(led) = &p.led {
        used.extend([&led.anode, &led.cathode]);
    }
    for pin in p.pins.iter().filter(|q| !used.contains(q)) {
        l.push(format!("Rnc_{pin} {pin} {m1} 1G"));
    }
    let (is, nn, rs) = diode_through(&p.on_state);
    l.push(format!(".model SWT SW(RON=0.001 ROFF={} VT=0.5 VW=0.1)", g(roff, 4)));
    l.push(format!(".model DON D(IS={} N={} RS={})", g(is, 4), g(nn, 4), g(rs, 6)));
    if let Some(gt) = &p.gate {
        let igt = gt.igt.iter().cloned().find(|&i| i > 0.0).unwrap_or(1e-3);
        l.push(format!(".model DG D(IS={} N=1)", g(igt / (gt.vgt / VT).exp(), 4)));
    }
    if let Some(led) = &p.led {
        let (is, nn, rs) = diode_through(&led.vf);
        l.push(format!(".model DLED D(IS={} N={} RS={})", g(is, 4), g(nn, 4), g(rs, 6)));
    }
    l.push(format!(".ends {n}"));
    l.join("\n")
}

pub fn triac_limits(p: &TriacSpec) -> Vec<String> {
    let on = p.on_state.iter().map(|[i, v]| format!("{} V ({} A)", g(*v, 3), g(*i, 3))).collect::<Vec<_>>().join("・");
    let what = if p.led.is_some() { "フォトトライアック" } else if p.scr { "サイリスタ" } else { "トライアック" };
    let between = if p.scr { "アノード A とカソード K の間はスイッチと、A から K の向きのダイオード (逆向きには流れない)" } else { "MT2 と MT1 の間はスイッチと両向きのダイオード" };
    let mut v = vec![format!(
        "{} の{}から作った{what}の動作モデルです。{between}で、オンの電圧は {on} を通ります。",
        p.cite,
        p.basis.as_deref().unwrap_or("表の typ ")
    )];
    if !p.from_figures.is_empty() {
        v.push(format!("表に無い値: {}。", p.from_figures));
    }
    if let (Some(gt), true) = (&p.gate, p.scr) {
        v.push(format!("アノードがカソードより高いときに、ゲートへ IGT {} mA より多く流し込むと点きます。ゲートとカソードの間は 1 つのダイオード (IGT で {} V)。", g(gt.igt[0] * 1e3, 3), g(gt.vgt, 3)));
    } else if let Some(gt) = &p.gate {
        let q = ["T2+ G+", "T2+ G−", "T2− G−", "T2− G+"];
        let list: Vec<String> = q.iter().zip(gt.igt).map(|(q, i)| if i > 0.0 { format!("{q} {} mA", g(i * 1e3, 3)) } else { format!("{q} は点かない") }).collect();
        v.push(format!("ゲートの電流が象限ごとの IGT ({}) を越えると点きます。ゲートは MT1 との間の両向きのダイオード (IGT で {} V)。", list.join("・"), g(gt.vgt, 3)));
    }
    if let Some(led) = &p.led {
        v.push(format!("LED の電流が {} mA を越えると点きます。", g(led.ift * 1e3, 3)));
    }
    if let Some(vih) = p.vih {
        v.push(format!("ゼロクロス型: 主端子の間の電圧が {} V (表のインヒビット電圧 VIH の max。typ は無い) より小さいときだけ点きます。交流の途中で LED を点けると、次のゼロの近くまで待ってから点きます。位相制御 (調光) には使えません。", g(vih, 3)));
    }
    let il = p.il.unwrap_or(p.ih);
    v.push(format!(
        "点いたあとは、トリガーを外しても電流が保持電流 IH {} mA より大きい間はオンのまま ({}ところで消えます)。点いてすぐは、電流が一度ラッチング電流 IL {} mA を越えるまで、トリガーを外すと消えます。",
        g(p.ih * 1e3, 3),
        if p.scr { "直流では電源を切るまで、交流では逆向きになる" } else { "交流ではゼロを横切る" },
        g(il * 1e3, 3)
    ));
    v.push(format!(
        "扱わないもの: 耐圧 {} V を越えたときのブレークオーバー、dV/dt や転流での誤点弧、点くまでの遅れと切り替わりの時間、温度による変化。誘導性の負荷にはスナバ (抵抗とコンデンサ) を付けてください。",
        g(p.vdrm, 4)
    ));
    v
}

pub fn check_triac(p: &TriacSpec) -> Result<(), String> {
    if p.on_state.len() < 2 {
        return Err("オンの電圧の点を 2 つ以上入れてください".into());
    }
    if diode_through(&p.on_state).2 < 0.0 || p.on_state.windows(2).any(|w| !(w[1][0] > w[0][0] && w[1][1] > w[0][1])) {
        return Err("オンの電圧の点は、電流の小さい順に、電圧が増えるように入れてください".into());
    }
    if p.gate.is_some() == p.led.is_some() {
        return Err("ゲート (gate) か LED (led) のどちらか 1 つを入れてください".into());
    }
    if p.scr && p.gate.as_ref().is_none_or(|gt| gt.igt[0] <= 0.0 || gt.igt[1..].iter().any(|&i| i > 0.0)) {
        return Err("サイリスタ (scr) は、ゲートの IGT の 1 つめだけに値を入れてください (残りは 0)".into());
    }
    if !(p.ih > 0.0) {
        return Err("保持電流 IH は 0 より大きくしてください".into());
    }
    let mut need = vec![&p.mt1, &p.mt2];
    if let Some(gt) = &p.gate {
        need.push(&gt.pin);
    }
    if let Some(led) = &p.led {
        need.extend([&led.anode, &led.cathode]);
        if led.vf.len() < 2 {
            return Err("LED の順電圧の点を 2 つ以上入れてください".into());
        }
    }
    for pin in need {
        if !p.pins.contains(pin) {
            return Err(format!("ピン {pin} がピンの並びにありません"));
        }
    }
    Ok(())
}

pub(super) fn fit_triac(p: &TriacSpec) -> Result<Out, String> {
    check_triac(p)?;
    let on = diode_through(&p.on_state);
    let mut rows: Vec<super::Row> = p.on_state.iter().map(|&[i, v]| super::row("オンの電圧 VT", super::amps(i), v, diode_v(on, i), "V")).collect();
    if let Some(led) = &p.led {
        let d = diode_through(&led.vf);
        rows.extend(led.vf.iter().map(|&[i, v]| super::row("LED の順電圧 VF", super::amps(i), v, diode_v(d, i), "V")));
    }
    Ok((triac_model(p), triac_limits(p), rows, vec![]))
}
