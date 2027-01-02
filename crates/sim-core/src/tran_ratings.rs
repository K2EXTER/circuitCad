//! Ratings against the peaks of a transient run: what a coil's kickback or a chattering contact does for a few microseconds and the
//! DC check (`ratings::check_ratings`) never sees. A transistor's Vce / Vds and a diode's reverse voltage against the data sheet's
//! maximum, their peak current against the rated one, an LED's reverse voltage, a small chip capacitor's voltage, and every pin of an
//! IC against its supply: the usual absolute maximum of a logic IC is −0.5 V to VCC + 0.5 V, past which the protection diodes inside
//! carry the current (latch-up, or the pin burns). Each finding says when it first happened and how many times.

use crate::circuit::{Circuit, Element};
use crate::ratings::RatingLevel;
use crate::tran::TranResult;
use sch_core::{extract, Kind, Schematic};

/// How far past its supply rails an IC pin may go (V): the absolute maximum of most logic ICs and microcontrollers.
pub const PIN_MARGIN: f64 = 0.5;

/// One part past (or near) a rating at some moment of the run.
#[derive(Clone, Debug, PartialEq)]
pub struct PeakIssue {
    pub refdes: String,
    pub level: RatingLevel,
    pub message: String,
    pub hint: String,
    /// When it first went past the limit (or reached its peak, for a caution), seconds.
    pub t: f64,
    /// When it was largest (s): what "見る" shows, and the figure in the message.
    pub t_peak: f64,
    /// How many separate times it went past the limit (a chattering contact: once per bounce).
    pub count: usize,
    /// The voltage signal to look at (`V(net)`), when there is one.
    pub signal: Option<String>,
}

/// The peak of `v` (its largest value), when it happened, and how many separate times it went above `limit` (with the first time).
fn peak_and_runs(time: &[f64], v: &[f64], limit: f64) -> (f64, f64, usize, Option<f64>) {
    let (mut peak, mut t_peak, mut runs, mut first) = (f64::NEG_INFINITY, 0.0, 0, None);
    let mut above = false;
    for (t, x) in time.iter().zip(v) {
        if *x > peak {
            (peak, t_peak) = (*x, *t);
        }
        let now = *x > limit;
        if now && !above {
            runs += 1;
            first.get_or_insert(*t);
        }
        above = now;
    }
    (peak, t_peak, runs, first)
}

/// A value for the messages: "−1150" rather than "-1.15k" next to a "V".
fn fmt(v: f64) -> String {
    if v.abs() >= 1000.0 { format!("{v:.0}") } else { crate::format_value(v) }
}

fn times(n: usize) -> String {
    if n > 1 { format!(" ({n} 回)") } else { String::new() }
}

const KICKBACK_HINT: &str = "コイル (リレー・ソレノイド・モーター) の電流を切った瞬間の逆起電力か、接点のばたつき (チャタリング) で切れるたびのはね上がりです。コイルにフライバックダイオード (カソードを + 側に) を並べるか、TVS・RC スナバで抑えます。ばたつくたびに繰り返すので、1 回なら耐えても回数で壊れます。";

/// A library part that is a diode: a diode's symbol, or an anode and a cathode among its pins.
fn is_diode_part(sym: &sch_core::CustomSymbol) -> bool {
    let glyph = if sym.glyph.is_empty() { sym.inferred_glyph() } else { sym.glyph.as_str() };
    let named = |n: &str| sym.pins.iter().any(|p| p.name.eq_ignore_ascii_case(n));
    matches!(glyph, "diode" | "zener" | "schottky" | "tvs" | "tvs_bi" | "bridge" | "photodiode" | "led") || (named("A") && named("K"))
}

/// A surge protector (TVS): above its stand-off voltage it conducts on purpose.
fn is_tvs_part(sym: &sch_core::CustomSymbol) -> bool {
    matches!(sym.glyph.as_str(), "tvs" | "tvs_bi")
}

/// How long the pulse around the highest power lasts, between its half-power points (s): a data sheet's "10/1000 µs" is 1 ms.
fn half_width(t: &[f64], p: &[f64]) -> f64 {
    let Some(top) = (0..p.len()).max_by(|&a, &b| p[a].total_cmp(&p[b])) else { return 0.0 };
    let half = p[top] / 2.0;
    let from = (0..top).rev().find(|&k| p[k] < half).unwrap_or(0);
    let to = (top..p.len()).find(|&k| p[k] < half).unwrap_or(p.len() - 1);
    t[to] - t[from]
}

/// The peak pulse power of a TVS (W, 10/1000 µs), from its ratings table.
fn pulse_rating(r: &sch_core::PartRatings) -> Option<f64> {
    let row = r.rows.iter().find(|q| q.name.contains("ピークパルス電力") && q.condition.contains("10/1000"))?;
    row.value.trim().strip_suffix('W')?.trim().parse().ok()
}

/// What a TVS of `rated` W (10/1000 µs) takes in a pulse of this width: the data sheets' curves of peak power against pulse
/// time fall with the square root of the time (from 1 µs on).
fn tvs_pulse_power(rated: f64, width: f64) -> f64 {
    rated * (1e-3 / width.max(1e-6)).sqrt()
}

/// A power that is still flowing at the end of a run, and where it takes the junction if it goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LastingHeat {
    /// The mean power over the last tenth of the run (W).
    pub power: f64,
    /// Junction to surroundings (°C/W): the sum of the thermal stages.
    pub theta: f64,
    /// The junction temperature it settles at (°C).
    pub tj: f64,
}

/// The words of the finding about a loss that goes on at the end of the run (`lasting_heat`): it is judged on a whole run only.
pub const LASTING: &str = "このまま続けば";

/// The power `p` keeps flowing at the end of the run: the last tenth takes in at least 50 mW on average and its two halves agree within
/// 20 % (a steady loss, not the tail of a pulse), and the run is too short for the junction to have settled (the temperature it would
/// reach is 10 °C above where the run's last moment has it). `None` otherwise.
pub fn lasting_heat(time: &[f64], p: &[f64], stages: &[[f64; 2]], ambient: f64) -> Option<LastingHeat> {
    let n = time.len().min(p.len());
    if n < 10 || stages.is_empty() {
        return None;
    }
    let (t0, t1) = (time[0], time[n - 1]);
    let span = t1 - t0;
    let mean = |a: f64, b: f64| crate::tran_power::window(&time[..n], &p[..n], a, b).map(|w| w.mean);
    let last = mean(t1 - 0.1 * span, t1)?;
    let (h1, h2) = (mean(t1 - 0.1 * span, t1 - 0.05 * span)?, mean(t1 - 0.05 * span, t1)?);
    if last < 0.05 || (h1 - h2).abs() > 0.2 * last {
        return None;
    }
    let theta: f64 = stages.iter().map(|s| s[0]).sum();
    let tj = ambient + last * theta;
    let now = crate::tran_power::junction_temperature(&time[..n], &p[..n], stages, ambient).last().copied().unwrap_or(ambient);
    (tj > now + 10.0).then_some(LastingHeat { power: last, theta, tj })
}

pub fn check_peaks(sch: &Schematic, c: &Circuit, tr: &TranResult) -> Vec<PeakIssue> {
    let flat = sch.flat();
    let n = tr.time.len();
    if n < 2 {
        return vec![];
    }
    let zeros = vec![0.0; n];
    let node_v = |i: usize| -> Option<&[f64]> {
        if i == 0 {
            return Some(&zeros);
        }
        tr.signal(&format!("V({})", c.names.get(i)?)).map(|s| s.values.as_slice())
    };
    let nets = extract(&flat);
    let net_of = |r: &str, pin: &str| nets.iter().find(|n| n.pins.iter().any(|p| p.refdes == r && p.pin == pin)).map(|n| n.name.clone());
    // the voltage to look at for node `i`: its own, or for a node inside a part's model (`Q1.di`) the part's pin net that swings
    // the most (the drain the kickback lands on)
    let signal_of = |i: usize| -> Option<String> {
        let name = c.names.get(i).filter(|_| i != 0)?;
        let Some((part, _)) = name.split_once('.') else { return Some(format!("V({name})")) };
        nets.iter()
            .filter(|n| n.name != "GND" && n.pins.iter().any(|p| p.refdes == part))
            .filter_map(|n| tr.signal(&format!("V({})", n.name)).map(|s| (s.values.iter().fold(0.0f64, |m, x| m.max(x.abs())), s.name.clone())))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| x.1)
    };
    let diff = |a: &[f64], b: &[f64]| -> Vec<f64> { a.iter().zip(b).map(|(x, y)| x - y).collect() };
    let element = |name: &str| c.elements.iter().find(|e| e.name() == name);
    let mut out = vec![];
    // `first`: when it first went past the limit; the message says when that was and when it was largest, if they differ
    let mut push = |refdes: &str, level, mut message: String, hint: &str, first: Option<f64>, t_peak: f64, count: usize, signal: Option<String>| {
        let t = first.unwrap_or(t_peak);
        if count > 1 && (t_peak - t).abs() > 1e-12 {
            message += &format!("。最初は {}s、いちばん大きいのは {}s", crate::format_value(t), crate::format_value(t_peak));
        } else {
            message += &format!("。{}s", crate::format_value(t_peak));
        }
        out.push(PeakIssue { refdes: refdes.to_string(), level, message, hint: hint.to_string(), t, t_peak, count, signal });
    };

    // the voltage and the current at once, against the data sheet's safe operating area
    for p in crate::soa::soa_check(sch, c, tr, crate::T_NOM_C).parts {
        if let (Some(level), Some(w)) = (p.level(), p.worst) {
            push(&p.refdes, level, p.message(), crate::soa::SOA_HINT, (level == RatingLevel::Over).then_some(w.from), w.at, 1, None);
        }
    }
    for comp in &flat.components {
        let r = comp.refdes.as_str();
        let ratings = comp.custom.as_ref().and_then(|s| s.ratings.as_ref());
        // a TVS conducting above its stand-off voltage does its work; what can break it is the surge's power
        let tvs = comp.custom.as_ref().is_some_and(is_tvs_part);
        if tvs
            && let Some(rated) = ratings.and_then(pulse_rating)
            && let Some(p) = crate::tran_power::part_power(c, tr, r)
        {
            let width = half_width(&tr.time, &p);
            let limit = tvs_pulse_power(rated, width);
            let (peak, t_peak, runs, first) = peak_and_runs(&tr.time, &p, limit);
            if peak > limit {
                let message = format!("{r} が一瞬 {} W のサージを受け止めています (幅 約 {} ms)。この幅で受け止められる約 {} W を超えています (定格は 10/1000 µs で {} W)", fmt(peak.round()), fmt(width * 1e3), fmt(limit.round()), fmt(rated));
                push(r, RatingLevel::Over, message, "サージの電力が TVS の定格を超えると、TVS が壊れます (ふつうは短絡します)。電力の大きい TVS (600 W → 1500 W) にするか、手前に抵抗やヒューズを入れて電流を減らします。短いサージほど大きな電力に耐えるので、データシートの「ピークパルス電力 - パルス幅」の図でも確かめてください。", first, t_peak, runs, None);
            }
        }
        // a transistor's or a diode's voltage and current against the data sheet
        if let Some(rt) = ratings {
            let mut names = crate::ratings::main_element_names(r).to_vec();
            // a diode part's model (a zener's, a TVS's) has its junction as D1; a regulator's or an op amp's D1 is a helper inside
            // the model (a clamp between behavioural nodes) whose voltage is no voltage on the board
            if comp.custom.as_ref().is_some_and(is_diode_part) {
                names.push(format!("{r}.D1"));
            }
            if let Some(e) = names.iter().find_map(|n| element(n)) {
                let pair = |x: usize, y: usize| Some((node_v(x)?, node_v(y)?));
                let across: Option<(Vec<f64>, &str, usize)> = match e {
                    Element::Mosfet { d, s, .. } => pair(*d, *s).map(|(a, b)| (diff(a, b).iter().map(|x| x.abs()).collect(), "Vds", *d)),
                    Element::Bjt { c: col, e: emi, .. } => pair(*col, *emi).map(|(a, b)| (diff(a, b).iter().map(|x| x.abs()).collect(), "Vce", *col)),
                    Element::Diode { a, k, .. } => pair(*k, *a).map(|(vk, va)| (diff(vk, va), "逆電圧", *k)),
                    _ => None,
                };
                if let (Some((v, what, node)), Some(vmax)) = (across, rt.v_max.filter(|m| *m > 0.0 && !tvs)) {
                    let (peak, t_peak, runs, first) = peak_and_runs(&tr.time, &v, vmax);
                    if peak > vmax {
                        push(r, RatingLevel::Over, format!("{r} の {what} が一瞬 {} V になり、最大定格 {} V を超えています{}", fmt(peak), fmt(vmax), times(runs)), KICKBACK_HINT, first, t_peak, runs, signal_of(node));
                    } else if peak > 0.8 * vmax {
                        push(r, RatingLevel::Caution, format!("{r} の {what} が一瞬 {} V になり、最大定格 {} V の {:.0}% です (余裕が少ないです)", fmt(peak), fmt(vmax), peak / vmax * 100.0), "電圧には、最大定格の 8 割以下に収まるように余裕をとります。はね上がりを抑える (フライバックダイオード・TVS・スナバ) か、耐圧の大きい部品を選びます。", None, t_peak, 1, signal_of(node));
                    }
                }
                if let (Some(sig), Some(imax)) = (tr.signal(&format!("I({})", e.name())), rt.i_max.filter(|m| *m > 0.0)) {
                    let i: Vec<f64> = sig.values.iter().map(|x| x.abs()).collect();
                    let (peak, t_peak, runs, first) = peak_and_runs(&tr.time, &i, imax);
                    if peak > 4.0 * imax {
                        push(r, RatingLevel::Over, format!("{r} の電流が一瞬 {}A になり、定格 {}A の {:.0} 倍です{}", fmt(peak), fmt(imax), peak / imax, times(runs)), "定格の電流は流し続けられる値です。一瞬だけなら、データシートのパルスの定格 (IDM・IFSM など) まで流せます。それも超えるなら、電流を制限する抵抗を入れるか、大きい部品にします。", first, t_peak, runs, None);
                    } else if peak > imax {
                        push(r, RatingLevel::Caution, format!("{r} の電流が一瞬 {}A になり、定格 {}A を超えます{}", fmt(peak), fmt(imax), times(runs)), "定格の電流は流し続けられる値です。一瞬だけなら、データシートのパルスの定格 (IDM・IFSM など) と、その長さで確かめます。", first, t_peak, runs, None);
                    }
                }
            }
        }
        // a transistor's heat: what it takes in at each moment, through its thermal impedance to the junction
        if let Some(e) = crate::ratings::main_element_names(r).iter().find_map(|n| element(n))
            && let Element::Mosfet { d: node, .. } | Element::Bjt { c: node, .. } = e
            && let Some(p) = crate::tran_power::part_power(c, tr, r)
        {
            let jc = crate::theta_jc(comp);
            let zth = ratings.map(|x| x.zth.as_slice()).unwrap_or(&[]);
            let (stages, source) = crate::tran_power::package_thermal(&comp.footprint_name(), crate::own_theta(comp), (!jc.1).then_some(jc.0), zth);
            let tj = crate::tran_power::junction_temperature(&tr.time, &p, &stages, crate::T_NOM_C);
            let t_max = ratings.and_then(|x| x.t_max).filter(|t| *t > 0.0).unwrap_or(150.0);
            let (peak, t_peak, runs, first) = peak_and_runs(&tr.time, &tj, t_max);
            let rise = peak - tj[0];
            if peak > t_max - 25.0 && rise > 30.0 {
                let p_peak = p.iter().copied().fold(0.0, f64::max);
                let energy = crate::tran_power::window(&tr.time, &p, tr.time[0], tr.time[n - 1]).map_or(0.0, |w| w.integral);
                let how = match source {
                    crate::tran_power::ThermalSource::DataSheet => "データシートの過渡熱抵抗から".to_string(),
                    crate::tran_power::ThermalSource::Package => format!("形 ({}) の目安から", comp.footprint_name()),
                };
                let over = peak > t_max;
                push(
                    r,
                    if over { RatingLevel::Over } else { RatingLevel::Caution },
                    format!("{r} の損失が一瞬 {} W になり (この間の熱 {} J)、接合部が {} °C まで上がる見込みです ({how}。最大 {} °C){}", fmt(p_peak), crate::format_value(energy), fmt(peak.round()), fmt(t_max), times(runs)),
                    "トランジスタに電圧がかかったまま大きな電流が流れています (上下の同時オン・半オン・短絡・コイルを切る瞬間)。短い時間なら耐えられる量をデータシートの安全動作領域 (SOA) の図で確かめ、同時オンを防ぐ・電流を制限する・大きい部品にする、のどれかで減らします。熱の伝わり方が形の目安のときは、データシートの過渡熱抵抗 (Zth) を部品に入れると正確になります。",
                    if over { first } else { None },
                    t_peak,
                    runs.max(1),
                    signal_of(*node),
                );
            } else if let Some(steady) = lasting_heat(&tr.time, &p, &stages, crate::T_NOM_C)
                && steady.tj > t_max - 25.0
            {
                // the run ends with the part still taking in power: what the junction reaches if that goes on (the slow stages of the
                // package and the board have not caught up within the run)
                let over = steady.tj > t_max;
                push(
                    r,
                    if over { RatingLevel::Over } else { RatingLevel::Caution },
                    format!(
                        "{r} が終わりの所でも {} W を出し続けています。このまま続けば、接合部は約 {} °C になる見込みです (熱抵抗 {} °C/W。今の計算の終わりでは {} °C。最大 {} °C)",
                        fmt(steady.power),
                        fmt(steady.tj.round()),
                        fmt(steady.theta.round()),
                        fmt(tj.last().copied().unwrap_or(crate::T_NOM_C).round()),
                        fmt(t_max)
                    ),
                    "計算の時間が短く、温まりきる前に終わっていますが、損失が止まらなければ壊れます。半分オン (ゲートが少しだけ上がっている・ゲートへの漏れ) か、電流を流し続けるつもりの部品なら放熱 (銅の面積・ヒートシンク) と部品の大きさを見直します。",
                    over.then(|| tr.time[n - 1]),
                    tr.time[n - 1],
                    1,
                    signal_of(*node),
                );
            }
        }
        match comp.kind {
            Kind::Led => {
                if let Some(Element::Diode { a, k, .. }) = element(r)
                    && let (Some(vk), Some(va)) = (node_v(*k), node_v(*a))
                {
                    let (peak, t_peak, runs, first) = peak_and_runs(&tr.time, &diff(vk, va), 5.0);
                    if peak > 5.0 {
                        push(r, RatingLevel::Over, format!("{r} (LED) に逆向きに一瞬 {} V かかります。LED の逆耐圧は 5 V 程度です{}", fmt(peak), times(runs)), "LED に逆向きの保護ダイオードを並べるか、はね上がりの元 (コイルを切る所) を抑えます。", first, t_peak, runs, signal_of(*k));
                    }
                }
            }
            Kind::Capacitor if comp.footprint_name().to_ascii_uppercase().starts_with("C_0") => {
                if let Some(Element::Capacitor { a, b, .. }) = element(r)
                    && let (Some(va), Some(vb)) = (node_v(*a), node_v(*b))
                {
                    let v: Vec<f64> = diff(va, vb).iter().map(|x| x.abs()).collect();
                    let (peak, t_peak, runs, first) = peak_and_runs(&tr.time, &v, 25.0);
                    if peak > 16.0 {
                        let over = peak > 25.0;
                        push(r, if over { RatingLevel::Over } else { RatingLevel::Caution }, format!("{r} に一瞬 {} V かかります。小さいチップコンデンサの耐圧は 16〜50 V 程度が多いです{}", fmt(peak), times(runs)), "かかる電圧の 2 倍ほどの耐圧がある品を選ぶか、はね上がりを抑えます。", first.filter(|_| over), t_peak, runs.max(1), signal_of(*a));
                    }
                }
            }
            _ => {}
        }
    }

    // every pin of an IC against its supply rails at the same moment
    let wave_of = |net: &str| -> Option<(Vec<f64>, Option<String>)> {
        let i = c.find_node(net)?;
        node_v(i).map(|v| (v.to_vec(), signal_of(i)))
    };
    for comp in flat.components.iter().filter(|x| x.kind == Kind::Custom) {
        let Some(sym) = &comp.custom else { continue };
        let element = sym.sim.as_ref().map(|m| m.element.to_ascii_uppercase()).unwrap_or_default();
        if matches!(element.as_str(), "Q" | "M" | "J" | "D") {
            continue;
        }
        let (mut vcc, mut gnd, mut others) = (vec![], vec![], vec![]);
        for p in &sym.pins {
            let Some(net) = net_of(&comp.refdes, &p.number) else { continue };
            let Some((v, sig)) = wave_of(&net) else { continue };
            match crate::misuse::supply_pin(p) {
                Some(true) => vcc.push(v),
                Some(false) => gnd.push(v),
                None if p.kind != Some(sch_core::PinKind::Nc) && p.kind != Some(sch_core::PinKind::Passive) => others.push((p.name.clone(), v, sig)),
                None => {}
            }
        }
        if vcc.is_empty() || gnd.is_empty() {
            continue;
        }
        // the rails at each moment: the highest supply pin, the lowest ground pin
        let hi: Vec<f64> = (0..n).map(|k| vcc.iter().map(|v| v[k]).fold(f64::NEG_INFINITY, f64::max)).collect();
        let lo: Vec<f64> = (0..n).map(|k| gnd.iter().map(|v| v[k]).fold(f64::INFINITY, f64::min)).collect();
        // each pin past a rail: how far, its voltage then, when, how many times, which way
        struct PastRail {
            excess: f64,
            pin: String,
            v: f64,
            t_peak: f64,
            runs: usize,
            first: Option<f64>,
            sig: Option<String>,
            up: bool,
        }
        let mut worst: Vec<PastRail> = vec![];
        for (pin, v, sig) in &others {
            let above: Vec<f64> = (0..n).map(|k| v[k] - hi[k]).collect();
            let below: Vec<f64> = (0..n).map(|k| lo[k] - v[k]).collect();
            for (excess, up) in [(above, true), (below, false)] {
                let (peak, t_peak, runs, first) = peak_and_runs(&tr.time, &excess, PIN_MARGIN);
                if peak > PIN_MARGIN {
                    let k = tr.time.iter().position(|t| *t == t_peak).unwrap_or(0);
                    worst.push(PastRail { excess: peak, pin: pin.clone(), v: v[k], t_peak, runs, first, sig: sig.clone(), up });
                }
            }
        }
        worst.sort_by(|a, b| b.excess.total_cmp(&a.excess));
        let pins = worst.len();
        if let Some(PastRail { excess, pin, v, t_peak, runs, first, sig, up }) = worst.into_iter().next() {
            let more = if pins > 1 { format!(" (ほかに {} 本)", pins - 1) } else { String::new() };
            let side = if up { format!("電源より {} V 高い", fmt(excess)) } else { format!("GND より {} V 低い", fmt(excess)) };
            push(
                &comp.refdes,
                RatingLevel::Over,
                format!("{} の {pin} ピンが一瞬 {} V ({side}) になります。多くの IC のピンは GND − 0.5 V 〜 電源 + 0.5 V までです{}{more}", comp.refdes, fmt(v), times(runs)),
                &format!("ピンの中の保護ダイオードに電流が流れ込み、IC が壊れる・ラッチアップする・誤動作する原因です。はね上がりの元 (コイルを切る所) にフライバックダイオードを入れ、ピンの前に直列の抵抗 (1〜10 kΩ) と、電源・GND へのクランプのダイオードか TVS を入れます。保護ダイオードに流せる電流はデータシートの「入力クランプ電流」(74HC で ±20 mA) です。{}", if up { "" } else { "マイナスの電圧は、コイルの電流を切ったときの逆起電力によく出ます。" }),
                first,
                t_peak,
                runs,
                sig,
            );
        }
    }
    out.sort_by(|a, b| b.level.cmp(&a.level).then(a.t.total_cmp(&b.t)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loss_that_goes_on_past_the_run_is_carried_to_where_it_settles() {
        // 5 W from 10 ms on, through stages of 1 + 10 + 100 °C/W: settles at 25 + 555 °C, far above where 1 s leaves it (a loss that is
        // there from the start is already at its steady temperature: the run starts from the operating point)
        let time: Vec<f64> = (0..=1000).map(|k| k as f64 * 1e-3).collect();
        let stages = [[1.0, 0.01], [10.0, 1.0], [100.0, 30.0]];
        let on: Vec<f64> = time.iter().map(|t| if *t < 0.01 { 0.0 } else { 5.0 }).collect();
        let h = lasting_heat(&time, &on, &stages, 25.0).unwrap();
        assert!((h.tj - 580.0).abs() < 1.0 && (h.theta - 111.0).abs() < 1e-9, "{h:?}");
        // a pulse that has ended, a tiny loss, and a loss the run has already settled are not carried on
        let pulse: Vec<f64> = time.iter().map(|t| if *t < 0.5 { 5.0 } else { 0.0 }).collect();
        assert!(lasting_heat(&time, &pulse, &stages, 25.0).is_none());
        assert!(lasting_heat(&time, &vec![0.01; time.len()], &stages, 25.0).is_none());
        assert!(lasting_heat(&time, &on, &[[1.0, 1e-3]], 25.0).is_none());
    }

    #[test]
    fn peaks_and_runs_count_each_time_past_the_limit() {
        let t = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let v = [0.0, 5.0, 0.0, 7.0, 6.0, 0.0, 1.0];
        let (peak, t_peak, runs, first) = peak_and_runs(&t, &v, 4.0);
        assert_eq!((peak, t_peak, runs, first), (7.0, 3.0, 2, Some(1.0)));
        assert_eq!(peak_and_runs(&t, &v, 10.0).2, 0);
    }

    #[test]
    fn only_a_diode_parts_d1_is_its_junction() {
        // a regulator's or an op amp's model has a helper D1 between behavioural nodes: an ADP7142 behind a DC-DC module's ripple
        // read "U1 の 逆電圧 が一瞬 3859 V" against its 40 V input rating
        let mut diodes = vec![];
        for d in part_lib::load_dir(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../part-lib/examples")).0 {
            let has_d1 = d.sim.as_ref().is_some_and(|m| m.text.lines().any(|l| l.split_whitespace().next() == Some("D1")));
            if !has_d1 {
                continue;
            }
            let diode = is_diode_part(&d.symbol());
            let expected = matches!(d.category.as_str(), "ツェナー" | "ダイオード" | "整流ダイオード" | "保護");
            assert_eq!(diode, expected, "{} ({})", d.name, d.category);
            diodes.push(diode);
        }
        assert!(diodes.iter().filter(|x| **x).count() >= 15 && diodes.iter().filter(|x| !**x).count() >= 40, "{diodes:?}");
    }

    fn run(s: &Schematic, tstop: f64) -> Vec<PeakIssue> {
        let c = crate::from_schematic(s).unwrap();
        let tr = crate::transient(&c, &crate::TranSettings { tstop, tstep: crate::auto_tstep(tstop), uic: false }).unwrap();
        check_peaks(s, &c, &tr)
    }

    #[test]
    fn a_tvs_is_judged_by_the_surges_power() {
        // the same 24 V line surge into 600 W and 1500 W: both clamp above their 26 V stand-off voltage, only the small one is too small
        let s: Schematic = serde_json::from_str(include_str!("../../../docs/examples/surge_tvs_600w_1500w.schjson")).unwrap();
        let found = run(&s, 5e-3);
        assert!(found.iter().all(|i| !i.message.contains("逆電圧")), "{found:#?}");
        assert!(found.iter().any(|i| i.refdes == "D1" && i.level == RatingLevel::Over && i.message.contains("600 W")), "{found:#?}");
        assert!(found.iter().all(|i| i.refdes != "D2"), "{found:#?}");
        // a pulse of 10 µs: ten times the power of 1 ms (Bourns SMBJ, figure 1: 6 kW or so)
        assert!((tvs_pulse_power(600.0, 10e-6) - 6000.0).abs() < 1.0);
        assert!((half_width(&[0.0, 1.0, 2.0, 3.0, 4.0], &[0.0, 9.0, 10.0, 6.0, 1.0]) - 4.0).abs() < 1e-9);
    }

    #[test]
    fn a_coil_switched_off_without_a_diode_breaks_the_mosfet() {
        // 12 V, a 100 mH coil, a 2N7000 (60 V) switching it off at 4 ms: the drain flies far above 60 V
        let s: Schematic = serde_json::from_str(include_str!("../../../docs/examples/flyback_coil.schjson")).unwrap();
        let found = run(&s, 8e-3);
        let q = found.iter().find(|i| i.refdes == "Q1" && i.message.contains("Vds")).unwrap_or_else(|| panic!("{found:#?}"));
        assert_eq!(q.level, RatingLevel::Over);
        assert!(q.t > 3.9e-3 && q.t < 4.5e-3, "{q:?}");
        assert_eq!(q.signal.as_deref(), Some("V(DRAIN)"));
    }

    #[test]
    fn a_chattering_contact_kicks_an_ic_input_until_a_diode_is_added() {
        // the sample: a bouncing contact switches a 100 mH coil; a 74HC04 reads it through 15 k / 10 k
        let mut s: Schematic = serde_json::from_str(include_str!("../../../docs/examples/chatter_kickback.schjson")).unwrap();
        let found = run(&s, 10e-3);
        let u = found.iter().find(|i| i.refdes == "U1").unwrap_or_else(|| panic!("{found:#?}"));
        assert_eq!(u.level, RatingLevel::Over);
        assert!(u.message.contains("1A") && u.message.contains("GND より"), "{u:?}");
        assert_eq!(u.signal.as_deref(), Some("V(IN)"));
        // the contact opens 4 times while it bounces shut, and once more (then bounces) when it is let go
        assert!(u.count >= 5, "{u:?}");
        assert!(u.t > 1e-3 && u.t < 2e-3, "the first kick is in the first bounce: {u:?}");
        assert!(u.t_peak > 6e-3 && u.t_peak < 6.1e-3, "the largest is when it is let go, with the full current: {u:?}");
        assert!(u.message.contains("最初は"), "{u:?}");
        // a diode across the coil (cathode on COIL) holds COIL at about −0.8 V: IN stays above GND − 0.5 V
        let d = s.add(Kind::Diode, (200, 0), 0);
        s.components[d].value = "1N4007".into();
        let pins = s.components[d].pins();
        for (pin, net) in [("A", "GND"), ("K", "COIL")] {
            let (_, pt) = pins.iter().find(|(n, _)| n == pin).unwrap().clone();
            let end = (pt.0, pt.1 + 3);
            s.wires.push(sch_core::Wire { a: pt, b: end });
            s.labels.push(sch_core::Label { pos: end, text: net.into() });
        }
        let found = run(&s, 10e-3);
        assert!(found.iter().all(|i| i.refdes != "U1"), "{found:#?}");
    }
}
