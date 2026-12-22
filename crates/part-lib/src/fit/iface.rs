//! Interface chips from their data sheets' tables (no curves, nothing fitted): RS-485 transceivers (`rs485`), CAN transceivers (`can`)
//! and analog multiplexers (`mux`). Behavioural models: levels into the tables' loads through a resistance, the short-circuit current,
//! the thresholds, the enables, the inputs' resistances and the supply currents. No delays (RS-485's drivers have their rise time)
//! and no hysteresis. `sim-core/tests_ics.rs` measures the bundled ones against the tables.

use super::num::g;
use super::{Out, Row};
use serde::Deserialize;

const LAST_WORD: &str = "最終の確認は、メーカーの公式モデルで行ってください。";
const MADE: &str = "データシートの表の typ から作った動作モデルです (メーカーのモデルではありません)。";

fn row(item: &str, at: String, datasheet: f64, model: f64, unit: &str) -> Row {
    Row { item: item.into(), at, datasheet, model, unit: unit.into(), compare_only: false }
}

/// Every value named must be more than nothing.
fn positive(values: &[(&str, f64)]) -> Result<(), String> {
    match values.iter().find(|(_, v)| !(v.is_finite() && *v > 0.0)) {
        Some((what, _)) => Err(format!("{what}は 0 より大きい数にしてください")),
        None => Ok(()),
    }
}

/// A half-duplex RS-485 transceiver with the usual pins (R, /RE, DE, D, GND, A, B, VCC: MAX485's order).
#[derive(Clone, Debug, Deserialize)]
pub struct Rs485Spec {
    #[serde(flatten)]
    pub common: super::Common,
    /// The supply it is specified at (V) and from where it works (V).
    pub vcc: f64,
    pub on_from: f64,
    /// The logic inputs' threshold (V, midway between VIL and VIH).
    pub logic: f64,
    /// The driver's differential voltage without a load (V; none: the supply's) and into a load (Ω, V).
    #[serde(default)]
    pub vod_open: Option<f64>,
    pub vod: [f64; 2],
    /// The middle of the two outputs (V; none: half the supply), the short-circuit current (A) and the rise time (s).
    #[serde(default)]
    pub voc: Option<f64>,
    pub ios: f64,
    pub t_rise: f64,
    /// A bus pin's input resistance (Ω), and the receiver's threshold (V, A − B).
    pub rin: f64,
    pub vth: f64,
    /// R's high level (V; none: the supply's) and its output resistance (Ω).
    #[serde(default)]
    pub voh: Option<f64>,
    pub r_out: f64,
    /// The supply current (A) with the driver and the receiver on, the driver alone, the receiver alone, neither.
    pub iq: [f64; 4],
    /// What the table lacks and was assumed.
    #[serde(default)]
    pub assumed: String,
    /// What else to say of this part (a table's value the model misses).
    #[serde(default)]
    pub note: String,
}

pub(super) fn fit_rs485(p: &Rs485Spec) -> Result<Out, String> {
    let open = p.vod_open.unwrap_or(p.vcc);
    let [load, vod] = p.vod;
    positive(&[("電源 VCC", p.vcc), ("無負荷の差の電圧", open), ("負荷", load), ("差の電圧 VOD", vod), ("短絡電流", p.ios), ("入力の抵抗", p.rin), ("R の出力抵抗", p.r_out), ("立ち上がり時間", p.t_rise)])?;
    if vod >= open {
        return Err(format!("負荷をつないだ差の電圧 {vod} V は、無負荷の {open} V より低いはずです"));
    }
    // each output's resistance: the open voltage divided between the load and the two of them
    let ro = load * (open / vod - 1.0) / 2.0;
    let (lo, hi) = match (p.vod_open, p.voc) {
        (None, None) => ("0".to_string(), "V(vcc,gnd)".to_string()),
        (open, voc) => {
            let o = open.map_or("V(vcc,gnd)".into(), |v| g(v, 6));
            let c = voc.map_or("0.5*V(vcc,gnd)".into(), |v| g(v, 6));
            (format!("({c}-0.5*{o})"), format!("({c}+0.5*{o})"))
        }
    };
    let n = &p.common.name;
    let i = |v: &str, pin: &str| format!("limit(V(en,gnd)*(V({v},gnd)-V({pin},gnd))/{r},-{m},{m})", r = g(ro, 6), m = g(p.ios, 6));
    let [both, tx, rx, off] = p.iq;
    let voh = p.voh.map_or("V(vcc,gnd)".to_string(), |v| g(v, 6));
    let text = [
        format!(".subckt {n} r ren de d gnd a b vcc"),
        "* powered, the driver and the receiver enabled".into(),
        format!("Bpw pw gnd V=step(V(vcc,gnd)-{},0.1)", g(p.on_from, 6)),
        "Rpw pw gnd 1Meg".into(),
        format!("Bde en gnd V=V(pw,gnd)*step(V(de,gnd)-{},0.1)", g(p.logic, 6)),
        "Rde en gnd 1Meg".into(),
        format!("Bre rx gnd V=V(pw,gnd)*(1-step(V(ren,gnd)-{},0.1))", g(p.logic, 6)),
        "Rre rx gnd 1Meg".into(),
        "* the data with the driver's rise time (10 to 90 %: 2.2 time constants)".into(),
        format!("Bdi di gnd V=step(V(d,gnd)-{},0.1)", g(p.logic, 6)),
        "Rdi di ds 1k".into(),
        format!("Cdi ds gnd {}", g(p.t_rise / 2.2 / 1e3, 4)),
        "* the driver: each output pulled to its level through a resistance that gives the table's differential voltage into its load,".into(),
        "* no more than the short-circuit current".into(),
        format!("Bva va gnd V={lo}+({hi}-{lo})*V(ds,gnd)"),
        format!("Bvb vb gnd V={hi}-({hi}-{lo})*V(ds,gnd)"),
        "Rva va gnd 1Meg".into(),
        "Rvb vb gnd 1Meg".into(),
        format!("Bia gnd a I={}", i("va", "a")),
        format!("Bib gnd b I={}", i("vb", "b")),
        "* what the high side sends out comes from the supply".into(),
        "Bsu vcc gnd I=max(I(Vsa),0)".into(),
        "Vsa sx gnd DC 0".into(),
        format!("Bsx gnd sx I=max({},0)+max({},0)", i("va", "a"), i("vb", "b")),
        "* the bus inputs".into(),
        format!("Ria a gnd {}", g(p.rin, 6)),
        format!("Rib b gnd {}", g(p.rin, 6)),
        "Cia a gnd 10p".into(),
        "Cib b gnd 10p".into(),
        "* the receiver: R high while A - B is above the threshold".into(),
        format!("Bro r gnd I=V(rx,gnd)*(V(r,gnd)-{voh}*step(V(a,b)-({}),0.02))/{}", g(p.vth, 6), g(p.r_out, 6)),
        "Rro r gnd 100Meg".into(),
        "* supply current: driver on, receiver on, both, neither".into(),
        format!("Bq vcc gnd I=V(pw,gnd)*({}+{}*V(en,gnd)+{}*V(rx,gnd)+({})*V(en,gnd)*V(rx,gnd))", g(off, 6), g(tx - off, 6), g(rx - off, 6), g(both - tx - rx + off, 6)),
        "Rd d gnd 10Meg".into(),
        "Rren ren gnd 10Meg".into(),
        "Rden de gnd 10Meg".into(),
        format!(".ends {n}"),
    ]
    .join("\n");
    let mut limits = vec![format!(
        "{MADE}ドライバ: A・B の差の電圧 (無負荷 {} V、負荷 {} Ω で {} V)、短絡の電流 {} mA、立ち上がり {} ns。受信: A − B が {} V より上で R が High。バスの入力 {} kΩ、電源の電流 (送受信 {} mA、受信だけ {} mA)。",
        g(open, 3), g(load, 3), g(vod, 3), g(p.ios * 1e3, 3), g(p.t_rise * 1e9, 3), g(p.vth, 3).replace('-', "−"), g(p.rin / 1e3, 3), g(both * 1e3, 3), g(rx * 1e3, 3)
    )];
    if !p.assumed.is_empty() {
        limits.push(format!("表に代表値が無いので仮定した値: {}。", p.assumed));
    }
    if !p.note.is_empty() {
        limits.push(p.note.clone());
    }
    limits.push("ドライバの立ち上がりは 1 次の遅れで真似ています。受信の遅れ・ヒステリシス・サーマルシャットダウン・静電気の保護は入っていません。受信のしきい値は 1 つ (表の上り・下りの中ほど) です。".into());
    limits.push(LAST_WORD.into());
    Ok((text, limits, vec![row("VOD", format!("RL = {} Ω", g(load, 3)), vod, open * load / (load + 2.0 * ro), "V")], vec![]))
}

/// A CAN transceiver with the usual pins (TXD, GND, VCC, RXD, pin 5, CANL, CANH, the mode pin: PCA82C250's order).
#[derive(Clone, Debug, Deserialize)]
pub struct CanSpec {
    #[serde(flatten)]
    pub common: super::Common,
    pub vcc: f64,
    pub on_from: f64,
    /// Pin 5: "vio" (the logic's supply, with the voltage it works from in `vio_on`), "vref" (half the supply out) or "nc" (no port).
    pub pin5: String,
    #[serde(default)]
    pub vio_on: f64,
    /// TXD's threshold (V; none: half the logic's supply).
    #[serde(default)]
    pub logic: Option<f64>,
    /// The bus silent (standby) with the mode pin above this share of the logic's supply.
    pub mode_above: f64,
    /// Dominant into a load (Ω): CANH and CANL (V); the short-circuit current (A).
    pub load: f64,
    pub canh: f64,
    pub canl: f64,
    pub ios: f64,
    /// Recessive: the bus's voltage (V; none: half the supply), a pin's input resistance (Ω) and capacitance (F).
    #[serde(default)]
    pub recessive: Option<f64>,
    pub rin: f64,
    pub c_bus: f64,
    /// The bus stays loaded by the resistances without a supply (else it is let go: "zero load").
    #[serde(default)]
    pub loads_unpowered: bool,
    /// The receiver's threshold (V, CANH − CANL) and RXD's output resistance (Ω).
    pub vth: f64,
    pub r_out: f64,
    /// TXD's pull-up and the mode pin's pull-down (Ω).
    pub txd_pull: f64,
    pub mode_pull: f64,
    /// The supply current (A): silent, recessive, dominant (with the bus's); of VIO recessive and dominant.
    pub iq: [f64; 3],
    #[serde(default)]
    pub iq_vio: [f64; 2],
    #[serde(default)]
    pub assumed: String,
    #[serde(default)]
    pub note: String,
}

pub(super) fn fit_can(p: &CanSpec) -> Result<Out, String> {
    positive(&[("電源 VCC", p.vcc), ("負荷", p.load), ("CANL の電圧", p.canl), ("CANH − CANL", p.canh - p.canl), ("VCC − CANH", p.vcc - p.canh), ("短絡電流", p.ios), ("入力の抵抗", p.rin), ("RXD の出力抵抗", p.r_out), ("TXD のプルアップ", p.txd_pull), ("S のプルダウン", p.mode_pull)])?;
    let (port5, io, powered) = match p.pin5.as_str() {
        "vio" => ("vio ", "vio", format!("*step(V(vio,gnd)-{},0.1)", g(p.vio_on, 6))),
        "vref" => ("vref ", "vcc", String::new()),
        "nc" => ("", "vcc", String::new()),
        other => return Err(format!("pin5 は vio・vref・nc のどれかです (「{other}」は使えません)")),
    };
    let bus = (p.canh - p.canl) / p.load;
    let (rh, rl) = ((p.vcc - p.canh) / bus, p.canl / bus);
    let rec = p.recessive.map_or("0.5*V(vcc,gnd)".to_string(), |v| g(v, 6));
    let logic = p.logic.map_or(format!("0.5*V({io},gnd)"), |v| g(v, 6));
    let n = &p.common.name;
    let hold = |pin: &str| {
        if p.loads_unpowered { format!("(V({pin},gnd)-{rec}*V(pw,gnd))/{}", g(p.rin, 6)) } else { format!("V(pw,gnd)*(V({pin},gnd)-{rec})/{}", g(p.rin, 6)) }
    };
    let [silent, recessive, dominant] = p.iq;
    let mut l = vec![
        format!(".subckt {n} txd gnd vcc rxd {port5}canl canh s"),
        "* powered".into(),
        format!("Bpw pw gnd V=step(V(vcc,gnd)-{},0.1){powered}", g(p.on_from, 6)),
        "Rpw pw gnd 1Meg".into(),
        "* driving is on while the mode pin is low, and dominant while TXD is".into(),
        format!("Bon on gnd V=V(pw,gnd)*(1-step(V(s,gnd)-{}*V({io},gnd),0.1))", g(p.mode_above, 6)),
        "Ron on gnd 1Meg".into(),
        format!("Bdom dm gnd V=V(on,gnd)*(1-step(V(txd,gnd)-{logic},0.1))"),
        "Rdm dm gnd 1Meg".into(),
        "* the bus drivers, one way only: CANH up from VCC, CANL down to the ground, through what gives the table's levels into its load".into(),
        format!("Bch vcc canh I=V(dm,gnd)*limit(V(vcc,canh)/{},0,{})", g(rh, 6), g(p.ios, 6)),
        format!("Bcl canl gnd I=V(dm,gnd)*limit(V(canl,gnd)/{},0,{})", g(rl, 6), g(p.ios, 6)),
        "* the input resistances hold the bus while it is recessive".into(),
        format!("Bbh canh gnd I={}", hold("canh")),
        format!("Bbl canl gnd I={}", hold("canl")),
        "Rbh canh gnd 10Meg".into(),
        "Rbl canl gnd 10Meg".into(),
        format!("Cbh canh gnd {}", g(p.c_bus, 4)),
        format!("Cbl canl gnd {}", g(p.c_bus, 4)),
        "* RXD low while the bus is dominant".into(),
        format!("Brx rxd gnd I=V(pw,gnd)*(V(rxd,gnd)-V({io},gnd)*(1-step(V(canh,canl)-{},0.05)))/{}", g(p.vth, 6), g(p.r_out, 6)),
        "Rrx rxd gnd 100Meg".into(),
        "* TXD is pulled up inside, the mode pin down".into(),
        format!("Btx {io} txd I=V({io},txd)/{}", g(p.txd_pull, 6)),
        format!("Rs s gnd {}", g(p.mode_pull, 6)),
        "* supply current: silent, recessive, dominant (the bus's own current is the driver's)".into(),
        format!("Bq vcc gnd I=V(pw,gnd)*({}+{}*V(on,gnd)+{}*V(dm,gnd))", g(silent, 6), g(recessive - silent, 6), g((dominant - bus - recessive).max(0.0), 6)),
    ];
    match port5 {
        "vio " => l.push(format!("Bqio vio gnd I=V(pw,gnd)*({}+{}*V(dm,gnd))", g(p.iq_vio[0], 6), g(p.iq_vio[1] - p.iq_vio[0], 6))),
        "vref " => l.extend(["Bvr vri gnd V=0.5*V(vcc,gnd)*V(pw,gnd)".into(), "Rvr vri vref 3k".into()]),
        _ => {}
    }
    l.push(format!(".ends {n}"));
    let mut limits = vec![format!(
        "{MADE}ドミナント (TXD が Low): CANH {} V・CANL {} V (負荷 {} Ω)、短絡の電流 {} mA。レセシブ: {}。受信: CANH − CANL が {} V より上で RXD が Low。モードのピンが High で送信を止めます。電源の電流 (レセシブ {} mA、ドミナント {} mA)。",
        g(p.canh, 3), g(p.canl, 3), g(p.load, 3), g(p.ios * 1e3, 3), p.recessive.map_or("VCC/2".into(), |v| format!("{} V", g(v, 3))), g(p.vth, 3), g(recessive * 1e3, 3), g(dominant * 1e3, 3)
    )];
    if !p.assumed.is_empty() {
        limits.push(format!("表に代表値が無いので仮定した値: {}。", p.assumed));
    }
    if !p.note.is_empty() {
        limits.push(p.note.clone());
    }
    limits.push("TXD を Low のままにしたときの時間切れ (TXD dominant time-out)、遅れ、傾きの制御、受信のヒステリシス、熱による停止は入っていません。".into());
    limits.push(LAST_WORD.into());
    let (h, lo) = (p.vcc - rh * bus, rl * bus);
    let at = format!("RL = {} Ω", g(p.load, 3));
    Ok((l.join("\n"), limits, vec![row("CANH", at.clone(), p.canh, h, "V"), row("CANL", at, p.canl, lo, "V")], vec![]))
}

/// One switch of a multiplexer: its common pin, the channels in the order of the address, and the address pins (the lowest bit first).
#[derive(Clone, Debug, Deserialize)]
pub struct MuxGroup {
    pub com: u32,
    pub channels: Vec<u32>,
    pub address: Vec<u32>,
}

/// An analog multiplexer (CD4051 and kin): pins by number.
#[derive(Clone, Debug, Deserialize)]
pub struct MuxSpec {
    #[serde(flatten)]
    pub common: super::Common,
    /// The number of pins; the subcircuit's ports are 1 to it.
    pub pins: u32,
    pub vdd: u32,
    pub vss: u32,
    /// The negative end of the signals (74HC4051's VEE; none: VSS).
    #[serde(default)]
    pub vee: Option<u32>,
    /// The pin that opens every switch when high (none: always on).
    #[serde(default)]
    pub inhibit: Option<u32>,
    pub groups: Vec<MuxGroup>,
    /// Where it starts to work (V).
    pub on_from: f64,
    /// The logic's threshold: volts + a share of VDD − VSS (midway between VIL and VIH).
    pub logic: [f64; 2],
    /// The on resistance at the supply VDD − VEE: (V, Ω), one to three points.
    pub ron: Vec<[f64; 2]>,
    /// The common pin's and a channel's capacitance (F), and the quiescent current (A).
    pub c_com: f64,
    pub c_channel: f64,
    pub iq: f64,
}

/// `a + b / (v − c)` through the points: three as they are, two with c = 0, one flat.
fn ron_curve(p: &[[f64; 2]]) -> Result<(f64, f64, f64), String> {
    let mut p = p.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]));
    if p.is_empty() || p.len() > 3 || p.iter().any(|q| !(q[0] > 0.0 && q[1] > 0.0)) || p.windows(2).any(|w| w[1][0] <= w[0][0] || w[1][1] > w[0][1]) {
        return Err("オン抵抗 ron は、電源 (V) とオン抵抗 (Ω) の点を 1〜3 個、電源が高いほど小さくなるように書いてください".into());
    }
    let through = |c: f64| {
        let (u, w) = (1.0 / (p[0][0] - c), 1.0 / (p[p.len() - 1][0] - c));
        let b = (p[0][1] - p[p.len() - 1][1]) / (u - w);
        (p[0][1] - b * u, b)
    };
    Ok(match p.len() {
        1 => (p[0][1], 0.0, 0.0),
        2 => {
            let (a, b) = through(0.0);
            (a.max(0.0), b, 0.0)
        }
        _ => {
            // the middle point falls as c rises towards the lowest supply
            let mid = |c: f64| {
                let (a, b) = through(c);
                a + b / (p[1][0] - c) - p[1][1]
            };
            let (mut lo, mut hi) = (-50.0, p[0][0] - 1e-3);
            for _ in 0..80 {
                let m = (lo + hi) / 2.0;
                if mid(m) > 0.0 { lo = m } else { hi = m }
            }
            let (a, b) = through(lo);
            (a, b, lo)
        }
    })
}

pub(super) fn fit_mux(p: &MuxSpec) -> Result<Out, String> {
    let pin = |n: u32| -> Result<String, String> { if (1..=p.pins).contains(&n) { Ok(format!("p{n}")) } else { Err(format!("ピン {n} は 1〜{} にありません", p.pins)) } };
    let (vdd, vss) = (pin(p.vdd)?, pin(p.vss)?);
    let vee = pin(p.vee.unwrap_or(p.vss))?;
    let (a, b, c) = ron_curve(&p.ron)?;
    let n = &p.common.name;
    let ports: Vec<String> = (1..=p.pins).map(|k| format!("p{k}")).collect();
    let mut l = vec![
        format!(".subckt {n} {}", ports.join(" ")),
        "* the logic's threshold, and the chip enabled".into(),
        format!("Bth th {vss} V={}+{}*V({vdd},{vss})", g(p.logic[0], 6), g(p.logic[1], 6)),
        format!("Rth th {vss} 1Meg"),
        format!("Ben en {vss} V=step(V({vdd},{vss})-{},0.1){}", g(p.on_from, 6), p.inhibit.map(pin).transpose()?.map_or(String::new(), |i| format!("*(1-step(V({i},th),0.05))"))),
        format!("Ren en {vss} 1Meg"),
    ];
    let mut address: Vec<u32> = p.groups.iter().flat_map(|g| g.address.iter().copied()).collect();
    address.sort_unstable();
    address.dedup();
    for k in &address {
        l.extend([format!("Bs{k} s{k} {vss} V=step(V({},th),0.05)", pin(*k)?), format!("Rs{k} s{k} {vss} 1Meg")]);
    }
    let ron = if b > 0.0 { format!("{}+{}/max(V({vdd},{vee})-({}),0.5)", g(a, 6), g(b, 6), g(c, 6)) } else { g(a, 6) };
    l.extend(["* the on resistance, falling with the supply through the table's points".into(), format!("Bro ro {vss} V={ron}"), format!("Rro ro {vss} 1Meg")]);
    let mut k = 0;
    for m in &p.groups {
        if m.channels.is_empty() || m.channels.len() > 1 << m.address.len() {
            return Err(format!("共通のピン {} の channels は、アドレス {} 本で選べる 1〜{} 個にしてください", m.com, m.address.len(), 1u32 << m.address.len()));
        }
        let com = pin(m.com)?;
        for (i, ch) in m.channels.iter().enumerate() {
            let on: String = m.address.iter().enumerate().map(|(bit, a)| if i >> bit & 1 == 1 { format!("*V(s{a},{vss})") } else { format!("*(1-V(s{a},{vss}))") }).collect();
            let ch = pin(*ch)?;
            l.push(format!("Bsw{k} {ch} {com} I=V({ch},{com})*(V(en,{vss}){on}/V(ro,{vss})+1e-11)"));
            l.extend([format!("Ci{k} {ch} {vss} {}", g(p.c_channel, 4)), format!("Rl{k} {ch} {vss} 1e11")]);
            k += 1;
        }
        l.extend([format!("Cc{} {com} {vss} {}", m.com, g(p.c_com, 4)), format!("Rc{} {com} {vss} 1e11", m.com)]);
    }
    for k in address.iter().copied().chain(p.inhibit) {
        l.push(format!("Ri{k} p{k} {vss} 1e8"));
    }
    l.extend(["* quiescent current".into(), format!("Biq {vdd} {vss} I={}*tanh(V({vdd},{vss}))", g(p.iq, 6))]);
    if vee != vss {
        l.push(format!("Re {vee} {vss} 1e9"));
    }
    // a pin that does nothing still has to be somewhere
    let used: Vec<u32> = p.groups.iter().flat_map(|g| g.channels.iter().chain([&g.com]).copied()).chain(address).chain([p.vdd, p.vss, p.vee.unwrap_or(p.vss)]).chain(p.inhibit).collect();
    l.extend((1..=p.pins).filter(|k| !used.contains(k)).map(|k| format!("Rn{k} p{k} {vss} 1e9")));
    l.push(format!(".ends {n}"));
    let at = |v: f64| if b > 0.0 { a + b / (v - c).max(0.5) } else { a };
    let points = p.ron.iter().map(|q| format!("{} V で {} Ω", g(q[0], 3), g(q[1], 3))).collect::<Vec<_>>().join("・");
    let limits = vec![
        format!("{MADE}つながる組をアドレス{}で選び、オン抵抗は電源{} で変わります (表の {points} に合わせた)。共通の端子の容量 {} pF、電源の電流 約 {} µA。", if p.inhibit.is_some() { "と INH " } else { "" }, if p.vee.is_some() { " (VDD − VEE)" } else { "" }, g(p.c_com * 1e12, 3), g(p.iq * 1e6, 3)),
        "オン抵抗は信号の電圧で変わらないものとしています (実物は電圧で変わり、ひずみのもとになります)。切り替えの時間・電荷注入・オフの漏れの温度による増え方は入っていません。信号が電源の外に出ても、モデルはそのまま通します (実物は壊れることがあります)。".into(),
        LAST_WORD.into(),
    ];
    let rows = p.ron.iter().map(|q| row("RON", format!("VDD − VEE = {} V", g(q[0], 3)), q[1], at(q[0]), "Ω")).collect();
    Ok((l.join("\n"), limits, rows, vec![]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_on_resistance_goes_through_one_to_three_points() {
        let at = |p: &[[f64; 2]], v: f64| {
            let (a, b, c) = ron_curve(p).unwrap();
            a + b / (v - c)
        };
        let three = [[5.0, 470.0], [10.0, 180.0], [15.0, 125.0]];
        for q in three {
            assert!((at(&three, q[0]) - q[1]).abs() < 0.5, "{} at {}", at(&three, q[0]), q[0]);
        }
        assert!((at(&[[4.5, 80.0], [9.0, 60.0]], 4.5) - 80.0).abs() < 1e-6);
        assert!((at(&[[5.0, 80.0]], 12.0) - 80.0).abs() < 1e-9);
        assert!(ron_curve(&[[5.0, 80.0], [10.0, 90.0]]).is_err());
    }
}
