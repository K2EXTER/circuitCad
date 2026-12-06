//! Motor drivers: one or two H-bridges with their logic (DRV8833, TB6612FNG, L298). Built from the data sheet's typ values and
//! its truth table (not fitted): each output has a high-side and a low-side switch, turned on by the rows of the table that
//! drive it high or low (an output no row drives is off: Z, the motor coasting through the body diodes). The switches are
//! MOSFETs (an on-resistance and a body diode) or bipolar (a diode's drop and a resistance through the saturation voltage's
//! two points, no diode: the L298 needs its own outside).
//!
//! Optional: an enable that turns every switch off (nSLEEP, STBY), the supply's under-voltage lockout, and the DRV8833's current
//! chopping (when the sense pin passes the trip voltage after the blanking time, both low sides hold the winding shorted until the
//! next cycle of the fixed PWM clock).

use super::Out;
use super::num::g;
use serde::Deserialize;
use std::collections::BTreeMap;

/// One row of the truth table: the logic levels of the bridge's inputs (by role: "in1", "in2", "pwm"; a role left out is
/// either level) and what the two outputs do: "HL", "LH", "LL", "HH", "ZZ".
#[derive(Clone, Debug, Deserialize)]
pub struct LogicRow {
    pub when: BTreeMap<String, u8>,
    pub out: String,
}

/// One H-bridge: its pins (the subcircuit's pin names) by role, and the sense pin its low sides return to (GND when none).
#[derive(Clone, Debug, Deserialize)]
pub struct Bridge {
    pub name: String,
    pub out1: String,
    pub out2: String,
    pub inputs: BTreeMap<String, String>,
    #[serde(default)]
    pub sense: Option<String>,
}

/// The switches: MOSFETs (on-resistances, Ω, and the body diode's forward voltage at a current, [A, V], when the table gives
/// one: TB6612FNG's "regenerative diode" 1 V at 1 A) or bipolar ([[A, V], [A, V]] saturation voltages, the upper and the lower;
/// one point when the table gives one typ (L293D): the drop of a Darlington's two junctions, N = 2 through it). `clamp`: the
/// output clamp diodes to VM and to GND of a bipolar driver (L293D's VOK, [A, V]); without them they are left outside (L298).
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Switches {
    Mos {
        rds_hs: f64,
        rds_ls: f64,
        #[serde(default)]
        body: Option<[f64; 2]>,
    },
    Bipolar {
        hs: Vec<[f64; 2]>,
        ls: Vec<[f64; 2]>,
        #[serde(default)]
        clamp: Option<[f64; 2]>,
    },
}

/// An enable pin that turns every switch off (`active_high`: on while it is high).
#[derive(Clone, Debug, Deserialize)]
pub struct Enable {
    pub pin: String,
    pub active_high: bool,
    /// Its own threshold (V), when it differs from the inputs' (DRV8833's nSLEEP: 0.5 V and 2.5 V).
    #[serde(default)]
    pub threshold: Option<f64>,
}

/// The fixed-frequency current chopping (DRV8833): trip voltage (V) on the sense pin, PWM frequency (Hz), blanking time (s).
#[derive(Clone, Debug, Deserialize)]
pub struct Chop {
    pub vtrip: f64,
    pub fpwm: f64,
    pub blank: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct HBridgeSpec {
    #[serde(flatten)]
    pub common: super::Common,
    pub cite: String,
    #[serde(default)]
    pub from_figures: String,
    /// The subcircuit's pins in the part's order (lowercase names). A name given twice or more is one node with several pins
    /// (TB6612FNG's two AO1 pins, three VM pins): the later ones are tied to the first inside.
    pub pins: Vec<String>,
    /// The motor supply and ground pins.
    pub vm: String,
    pub gnd: String,
    /// The logic supply pin (TB6612FNG's VCC, L298's VSS) and its current (A); none: the logic runs from VM.
    #[serde(default)]
    pub vcc: Option<String>,
    #[serde(default)]
    pub i_vcc: f64,
    /// VM's current while running (A, the bridges idle) and while disabled (A).
    pub iq: f64,
    pub i_off: f64,
    /// VM's under-voltage lockout, rising and falling (V); none: none.
    #[serde(default)]
    pub uvlo: Option<[f64; 2]>,
    /// The logic inputs' threshold (V, the middle of VIL max and VIH min) and their pull-down (Ω; none: none).
    pub threshold: f64,
    #[serde(default)]
    pub pulldown: Option<f64>,
    #[serde(default)]
    pub enable: Option<Enable>,
    /// The enable pin's own pull-down (Ω), when it differs from the inputs'.
    #[serde(default)]
    pub enable_pulldown: Option<f64>,
    pub bridges: Vec<Bridge>,
    pub logic: Vec<LogicRow>,
    pub switches: Switches,
    #[serde(default)]
    pub chop: Option<Chop>,
}

/// A diode's IS (N = 1) and a series resistance through two points of a saturation voltage.
fn diode_through(points: [[f64; 2]; 2]) -> (f64, f64) {
    let [[i1, v1], [i2, v2]] = points;
    let vt = 0.025_85;
    let r = ((v2 - v1) - vt * (i2 / i1).ln()) / (i2 - i1);
    (i1 / ((v1 - r * i1) / vt).exp(), r)
}

/// A saturation voltage's diode (IS, N, RS): through two points with N = 1, or through one with N = 2 and no resistance.
fn sat_diode(points: &[[f64; 2]]) -> (f64, f64, f64) {
    match points {
        [a, b] => {
            let (is, r) = diode_through([*a, *b]);
            (is, 1.0, r)
        }
        [[i, v], ..] => (i / (v / (2.0 * 0.025_85)).exp(), 2.0, 0.0),
        [] => (1e-14, 1.0, 0.0),
    }
}

/// The saturation voltage of `sat_diode` at `i`.
fn sat_at((is, n, r): (f64, f64, f64), i: f64) -> f64 {
    n * 0.025_85 * (i / is).ln() + r * i
}

/// The condition of one row on bridge `b`: the product of its inputs' levels.
fn row_condition(b: &Bridge, row: &LogicRow) -> String {
    let parts: Vec<String> = row
        .when
        .iter()
        .map(|(role, level)| {
            let pin = &b.inputs[role];
            if *level == 1 { format!("V(l_{pin})") } else { format!("(1-V(l_{pin}))") }
        })
        .collect();
    if parts.is_empty() { "1".into() } else { parts.join("*") }
}

/// The sum of the conditions of the rows that drive output `k` (0 or 1) to `level` ('H' or 'L').
fn drive(b: &Bridge, rows: &[LogicRow], k: usize, level: char) -> String {
    let terms: Vec<String> = rows.iter().filter(|r| r.out.chars().nth(k) == Some(level)).map(|r| row_condition(b, r)).collect();
    if terms.is_empty() { "0".into() } else { terms.join("+") }
}

/// The body diode's IS (N 1.2, RS 0.05 Ω) through its forward voltage `v` at `i`; the generic one without.
fn body_is(body: Option<[f64; 2]>) -> f64 {
    body.map_or(1e-12, |[i, v]| i / ((v - 0.05 * i) / (1.2 * 0.025_85)).exp())
}

/// The subcircuit's port names: each pin's name, a repeated one numbered ("ao1", "ao1_2"), and the ties of the repeats to the
/// first.
fn ports(pins: &[String]) -> (Vec<String>, Vec<String>) {
    let (mut names, mut ties) = (vec![], vec![]);
    for (i, pin) in pins.iter().enumerate() {
        let k = pins[..i].iter().filter(|q| *q == pin).count();
        if k == 0 {
            names.push(pin.clone());
        } else {
            let port = format!("{pin}_{}", k + 1);
            ties.push(format!("Rtie_{port} {port} {pin} 1m"));
            names.push(port);
        }
    }
    (names, ties)
}

/// The `.subckt`.
pub fn hbridge_model(p: &HBridgeSpec) -> String {
    let n = &p.common.name;
    let (vm, gnd) = (&p.vm, &p.gnd);
    let (names, ties) = ports(&p.pins);
    let mut l = vec![format!(".subckt {n} {}", names.join(" "))];
    if !ties.is_empty() {
        l.push("* pins of the same name: one node".into());
        l.extend(ties);
    }
    // the enable of everything: UVLO and the enable pin
    let mut on = vec![];
    if let Some([r, f]) = p.uvlo {
        l.push(format!("* {vm} under-voltage lockout ({} V rising, {} V falling)", g(r, 4), g(f, 4)));
        l.push(format!(
            "Buv uv {gnd} V=step(V({vm},{gnd})-{r},0.02)+(1-step(V({vm},{gnd})-{r},0.02))*step(V({vm},{gnd})-{f},0.02)*V(uvd,{gnd})",
            r = g(r, 6),
            f = g(f, 6)
        ));
        l.extend([format!("Ruv uv uvd 1k"), format!("Cuv uvd {gnd} 10p")]);
        on.push(format!("V(uv,{gnd})"));
    }
    // the logic levels of the inputs (and the enable): 0 or 1 about the threshold
    let mut inputs: Vec<&String> = p.bridges.iter().flat_map(|b| b.inputs.values()).collect();
    inputs.sort();
    inputs.dedup();
    l.push(format!("* the logic inputs: high above {} V{}", g(p.threshold, 4), p.pulldown.map(|r| format!(", pulled down inside through {}", super::reference::ohm_text(r))).unwrap_or_default()));
    for pin in &inputs {
        l.push(format!("Bl_{pin} l_{pin} {gnd} V=step(V({pin},{gnd})-{},0.05)", g(p.threshold, 6)));
        l.push(format!("R{pin} {pin} {gnd} {}", g(p.pulldown.unwrap_or(1e9), 6)));
    }
    if let Some(e) = &p.enable {
        let pd = p.enable_pulldown.or(p.pulldown).unwrap_or(1e9);
        l.push(format!("* {}: every switch off while it is {}", e.pin, if e.active_high { "low" } else { "high" }));
        l.push(format!("R{pin} {pin} {gnd} {}", g(pd, 6), pin = e.pin));
        let lv = format!("step(V({},{gnd})-{},0.05)", e.pin, g(e.threshold.unwrap_or(p.threshold), 6));
        on.push(if e.active_high { lv } else { format!("(1-{lv})") });
    }
    l.push(format!("Bon on {gnd} V={}", if on.is_empty() { "1".to_string() } else { on.join("*") }));
    l.push(format!("* supply current: {} mA running, {} uA disabled", g(p.iq * 1e3, 3), g(p.i_off * 1e6, 3)));
    l.push(format!("Bq {vm} {gnd} I=({}+{}*V(on,{gnd}))*tanh(V({vm},{gnd}))", g(p.i_off, 6), g(p.iq - p.i_off, 6)));
    if let Some(vcc) = &p.vcc {
        l.push(format!("* the logic supply {vcc}: {} mA", g(p.i_vcc * 1e3, 3)));
        l.push(format!("Bqc {vcc} {gnd} I={}*tanh(V({vcc},{gnd}))", g(p.i_vcc, 6)));
    }
    if let Some(c) = &p.chop {
        l.push(format!(
            "* current chopping: a {} kHz clock; past the blanking {} us, the sense pin above {} V holds both low sides on until the next cycle",
            g(c.fpwm / 1e3, 4),
            g(c.blank * 1e6, 4),
            g(c.vtrip, 4)
        ));
        l.push(format!("Bck ck {gnd} V=time*{f}-floor(time*{f})", f = g(c.fpwm, 6)));
    }
    for b in &p.bridges {
        let x = &b.name;
        let ret = b.sense.clone().unwrap_or_else(|| gnd.clone());
        l.push(format!("* bridge {x}: {} and {}{}", b.out1, b.out2, b.sense.as_ref().map(|s| format!(", low sides to {s}")).unwrap_or_default()));
        for (k, out) in [&b.out1, &b.out2].into_iter().enumerate() {
            l.push(format!("Bh{x}{k} h{x}{k} {gnd} V=V(on,{gnd})*min({},1)", drive(b, &p.logic, k, 'H')));
            l.push(format!("Bw{x}{k} w{x}{k} {gnd} V=V(on,{gnd})*min({},1)", drive(b, &p.logic, k, 'L')));
            let _ = out;
        }
        let (hs, ls): ([String; 2], [String; 2]) = match &p.chop {
            Some(c) => {
                let s = b.sense.as_ref().expect("chopping needs a sense pin");
                l.push(format!(
                    "Bcs{x} cs{x} {gnd} V=step(V({s},{gnd})-{},0.005)*step(V(ck,{gnd})-{},0.002)*min(V(h{x}0,{gnd})+V(h{x}1,{gnd}),1)",
                    g(c.vtrip, 6),
                    g(c.blank * c.fpwm, 6)
                ));
                l.push(format!("Bcr{x} cr{x} {gnd} V=1-step(V(ck,{gnd})-0.01,0.002)"));
                l.push(format!("Bc{x} {gnd} c{x} I=1m*(V(cs{x},{gnd})*(1-V(c{x},{gnd}))-V(cr{x},{gnd})*V(c{x},{gnd}))"));
                l.extend([format!("Cc{x} c{x} {gnd} 20p"), format!("Rc{x} c{x} {gnd} 1G")]);
                let hs = [0, 1].map(|k| format!("V(h{x}{k},{gnd})*(1-V(c{x},{gnd}))"));
                let ls = [0, 1].map(|k| format!("max(V(w{x}{k},{gnd}),V(c{x},{gnd}))"));
                (hs, ls)
            }
            None => ([0, 1].map(|k| format!("V(h{x}{k},{gnd})")), [0, 1].map(|k| format!("V(w{x}{k},{gnd})"))),
        };
        for (k, out) in [&b.out1, &b.out2].into_iter().enumerate() {
            l.push(format!("Bgh{x}{k} gh{x}{k} {gnd} V={}", hs[k]));
            l.push(format!("Bgl{x}{k} gl{x}{k} {gnd} V={}", ls[k]));
            match &p.switches {
                Switches::Mos { .. } => {
                    l.push(format!("Sh{x}{k} {vm} {out} gh{x}{k} {gnd} SWHS"));
                    l.push(format!("Sl{x}{k} {out} {ret} gl{x}{k} {gnd} SWLS"));
                    l.push(format!("Dh{x}{k} {out} {vm} DBODY"));
                    l.push(format!("Dl{x}{k} {ret} {out} DBODY"));
                }
                Switches::Bipolar { clamp, .. } => {
                    l.push(format!("Dh{x}{k} {vm} ha{x}{k} DSATH"));
                    l.push(format!("Sh{x}{k} ha{x}{k} {out} gh{x}{k} {gnd} SWB"));
                    l.push(format!("Sl{x}{k} {out} la{x}{k} gl{x}{k} {gnd} SWB"));
                    l.push(format!("Dl{x}{k} la{x}{k} {ret} DSATL"));
                    if clamp.is_some() {
                        l.push(format!("Dch{x}{k} {out} {vm} DCLAMP"));
                        l.push(format!("Dcl{x}{k} {ret} {out} DCLAMP"));
                    }
                }
            }
        }
    }
    // pins the model does not use (charge pump, internal supply, fault flag): held by a high resistance
    let used: Vec<&String> = p.bridges.iter().flat_map(|b| [&b.out1, &b.out2].into_iter().chain(b.inputs.values()).chain(b.sense.iter())).chain([&p.vm, &p.gnd]).chain(p.vcc.iter()).chain(p.enable.iter().map(|e| &e.pin)).collect();
    let mut unused: Vec<&String> = p.pins.iter().filter(|q| !used.contains(q)).collect();
    unused.dedup();
    for pin in unused {
        l.push(format!("Rnc_{pin} {pin} {gnd} 1G"));
    }
    match &p.switches {
        Switches::Mos { rds_hs, rds_ls, body } => l.extend([
            format!(".model SWHS SW(RON={} ROFF=1e10 VT=0.5 VW=0.1)", g(*rds_hs, 6)),
            format!(".model SWLS SW(RON={} ROFF=1e10 VT=0.5 VW=0.1)", g(*rds_ls, 6)),
            format!(".model DBODY D(IS={} N=1.2 RS=0.05)", g(body_is(*body), 4)),
        ]),
        Switches::Bipolar { hs, ls, clamp } => {
            let ((ih, nh, rh), (il, nl, rl)) = (sat_diode(hs), sat_diode(ls));
            l.extend([
                ".model SWB SW(RON=0.001 ROFF=1e10 VT=0.5 VW=0.1)".into(),
                format!(".model DSATH D(IS={} N={} RS={})", g(ih, 4), g(nh, 3), g(rh, 6)),
                format!(".model DSATL D(IS={} N={} RS={})", g(il, 4), g(nl, 3), g(rl, 6)),
            ]);
            if clamp.is_some() {
                l.push(format!(".model DCLAMP D(IS={} N=1.2 RS=0.05)", g(body_is(*clamp), 4)));
            }
        }
    }
    l.push(format!(".ends {n}"));
    l.join("\n")
}

/// The notes: what the model is made from and what it leaves out.
pub fn hbridge_limits(p: &HBridgeSpec) -> Vec<String> {
    let sw = match &p.switches {
        Switches::Mos { rds_hs, rds_ls, body } => format!(
            "スイッチは MOSFET (オン抵抗 上 {}・下 {}) とボディダイオード{}",
            super::reference::ohm_text(*rds_hs),
            super::reference::ohm_text(*rds_ls),
            body.map(|[i, v]| format!(" ({} A で {} V)", g(i, 3), g(v, 3))).unwrap_or_default()
        ),
        Switches::Bipolar { hs, ls, clamp } => {
            let pts = |s: &[[f64; 2]]| s.iter().map(|[i, v]| format!("{} V ({} A)", g(*v, 3), g(*i, 3))).collect::<Vec<_>>().join("・");
            let one = if hs.len() == 1 || ls.len() == 1 { "。表の typ が 1 点だけの側は、ダーリントンの接合 2 つ分の落ち方 (電流が 10 分の 1 で約 0.12 V 下がる) と仮定しました" } else { "" };
            let diodes = match clamp {
                Some([i, v]) => format!("。出力から電源と GND へのクランプダイオードが中にあります ({} A で {} V)", g(*i, 3), g(*v, 3)),
                None => "。中にダイオードは無いので、モーターの両端から電源と GND へ外にダイオードを付けてください (無いと、切った瞬間に電圧が大きく跳ねます)".into(),
            };
            format!("スイッチはバイポーラ (飽和電圧 上 {}、下 {}){one}{diodes}", pts(hs), pts(ls))
        }
    };
    let mut v = vec![format!(
        "{} の表の typ と真理値表から作った動作モデルです。入力の論理 (しきい値 {} V) で、出力ごとに上か下のスイッチを入れます (どの行にも無い組み合わせは両方とも切って Z)。{sw}。",
        p.cite,
        g(p.threshold, 3)
    )];
    if !p.from_figures.is_empty() {
        v.push(format!("表に無い値: {}。", p.from_figures));
    }
    let mut parts = vec![];
    if let Some(e) = &p.enable {
        parts.push(format!("{} が{}の間はすべてのスイッチを切ります (しきい値 {} V)", e.pin.to_uppercase(), if e.active_high { "Low" } else { "High" }, g(e.threshold.unwrap_or(p.threshold), 3)));
    }
    if let Some([r, f]) = p.uvlo {
        parts.push(format!("電源 {} が {} V より下では止まります (戻るのは {} V)", p.vm.to_uppercase(), g(f, 3), g(r, 3)));
    }
    if let Some(c) = &p.chop {
        parts.push(format!(
            "電流のチョッピング: センスのピンが {} V を越えると、次の {} kHz の周期まで両方の下側を入れてコイルの電流を回します (ブランキング {} µs)",
            g(c.vtrip, 3),
            g(c.fpwm / 1e3, 3),
            g(c.blank * 1e6, 3)
        ));
    }
    if !parts.is_empty() {
        v.push(format!("{}。", parts.join("。")));
    }
    v.push("扱わないもの: 入力から出力までの遅れとデッドタイム、切り替わりの時間と切り替え損失、過電流・過熱の保護 (電流は制限されません)、FAULT の出力、チャージポンプ、温度による変化。".into());
    v
}

pub fn check_hbridge(p: &HBridgeSpec) -> Result<(), String> {
    if p.bridges.is_empty() {
        return Err("ブリッジを 1 つ以上入れてください".into());
    }
    for b in &p.bridges {
        for pin in [&b.out1, &b.out2].into_iter().chain(b.inputs.values()).chain(b.sense.iter()) {
            if !p.pins.contains(pin) {
                return Err(format!("ブリッジ {} のピン {pin} がピンの並びにありません", b.name));
            }
        }
        for r in &p.logic {
            if r.out.len() != 2 || !r.out.chars().all(|c| "HLZ".contains(c)) {
                return Err(format!("真理値表の出力「{}」は H・L・Z の 2 文字にしてください", r.out));
            }
            if let Some(role) = r.when.keys().find(|k| !b.inputs.contains_key(*k)) {
                return Err(format!("真理値表の入力「{role}」がブリッジ {} にありません", b.name));
            }
        }
    }
    if p.chop.is_some() && p.bridges.iter().any(|b| b.sense.is_none()) {
        return Err("電流のチョッピングには、ブリッジごとのセンスのピンが要ります".into());
    }
    for pin in [&p.vm, &p.gnd].into_iter().chain(p.vcc.iter()).chain(p.enable.iter().map(|e| &e.pin)) {
        if !p.pins.contains(pin) {
            return Err(format!("ピン {pin} がピンの並びにありません"));
        }
    }
    match &p.switches {
        Switches::Mos { rds_hs, rds_ls, .. } if !(*rds_hs > 0.0 && *rds_ls > 0.0) => return Err("オン抵抗は 0 より大きい数にしてください".into()),
        Switches::Mos { body: Some([i, v]), .. } if !(*i > 0.0 && *v > 0.05 * i) => return Err("ボディダイオードの順電圧は、電流と電圧を 0 より大きく入れてください".into()),
        Switches::Bipolar { hs, ls, clamp } => {
            for s in [hs, ls] {
                let ok = match s.as_slice() {
                    [[i, v]] => *i > 0.0 && *v > 0.0,
                    [a, b] => a[0] > 0.0 && b[0] > a[0] && b[1] > a[1] && diode_through([*a, *b]).1 >= 0.0,
                    _ => false,
                };
                if !ok {
                    return Err("飽和電圧は、1 点か、電流の小さい点から大きい点の順に 2 つ、電圧が増えるように入れてください".into());
                }
            }
            if let Some([i, v]) = clamp
                && !(*i > 0.0 && *v > 0.05 * i)
            {
                return Err("クランプダイオードの順電圧は、電流と電圧を 0 より大きく入れてください".into());
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn fit_hbridge(p: &HBridgeSpec) -> Result<Out, String> {
    check_hbridge(p)?;
    let mut rows = vec![];
    if let Switches::Mos { body: Some([i, v]), .. } = &p.switches {
        rows.push(super::row("ボディダイオードの順電圧", format!("{} A", g(*i, 3)), *v, 1.2 * 0.025_85 * (i / body_is(Some([*i, *v]))).ln() + 0.05 * i, "V"));
    }
    if let Switches::Bipolar { hs, ls, clamp } = &p.switches {
        for (name, pts) in [("上側の飽和電圧", hs), ("下側の飽和電圧", ls)] {
            let d = sat_diode(pts);
            for [i, v] in pts {
                rows.push(super::row(name, format!("{} A", g(*i, 3)), *v, sat_at(d, *i), "V"));
            }
        }
        if let Some([i, v]) = clamp {
            rows.push(super::row("クランプダイオードの順電圧", format!("{} A", g(*i, 3)), *v, 1.2 * 0.025_85 * (i / body_is(Some([*i, *v]))).ln() + 0.05 * i, "V"));
        }
    }
    Ok((hbridge_model(p), hbridge_limits(p), rows, vec![]))
}
