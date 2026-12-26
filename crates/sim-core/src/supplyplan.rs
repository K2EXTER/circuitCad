//! The verification plan of a supply (AA1): one run through what a converter has to stand, at each input voltage: the start with the full
//! load, the output, ripple and efficiency from a tenth to all of the load, the load stepping up and down, the input jumping, the output
//! shorted and freed again. The answers are kept as measured (`PlanRun`); `table` judges them against the limits, so a limit can be moved
//! without solving again.
//!
//! Each input voltage is one transient run that goes on from test to test (`settle::Follower`), so the start-up is solved once.

use crate::circuit::{Circuit, Element};
use crate::dc::SimError;
use crate::settle::{with_source, Follower, Seen, SettleReading, SettleSettings};
use crate::tran::TranWatch;
use crate::waveform::Waveform;
use std::sync::Arc;

/// The resistor added across the output for the short: this when shorted, `OPEN` before and after.
const SHORT: f64 = 0.02;
const OPEN: f64 = 1e9;
const SHORT_NAME: &str = "RSHORT.plan";
/// The edge of the input's jump (s).
const LINE_EDGE: f64 = 10e-6;

#[derive(Clone, Debug)]
pub struct PlanSettings {
    pub base: SettleSettings,
    /// The input source and its voltages (lowest, usual, highest).
    pub input: String,
    pub volts: Vec<f64>,
    /// The full load (A); none: what the load draws as drawn.
    pub full: Option<f64>,
    /// Short the output too, for `short_for` seconds of simulated time.
    pub short: bool,
    pub short_for: f64,
}

/// What the results are held against. Percentages are of the nominal output.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanLimits {
    /// The nominal output (V); none: as measured with the full load at the middle input voltage.
    pub nominal: Option<f64>,
    pub volts_pct: f64,
    pub ripple_pct: f64,
    /// The efficiency with the full load, at least (%).
    pub efficiency_pct: Option<f64>,
    pub overshoot_pct: f64,
    /// The dip and the bump when the load steps, and when the input jumps.
    pub step_pct: f64,
    /// Back within 1 % after a step (s).
    pub recovery: f64,
}

impl Default for PlanLimits {
    fn default() -> Self {
        Self { nominal: None, volts_pct: 3.0, ripple_pct: 1.0, efficiency_pct: None, overshoot_pct: 5.0, step_pct: 5.0, recovery: 500e-6 }
    }
}

/// How the output moved after something changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Move {
    pub before: f64,
    pub after: f64,
    /// The lowest and highest value on the way.
    pub low: f64,
    pub high: f64,
    /// Until it stays near `after`: within 1 % of it, or its ripple when that is more.
    pub recovery: f64,
    pub settled: bool,
    /// The largest coil current (A).
    pub coil: f64,
    pub wave: Seen,
}

/// Everything measured at one input voltage. `errors`: the tests that could not be solved, and why.
#[derive(Clone, Debug, Default)]
pub struct PlanRun {
    pub vin: f64,
    pub start: Option<Move>,
    /// (the load's current, the reading), lightest first.
    pub loads: Vec<(f64, SettleReading)>,
    /// The load from a tenth to all, and back.
    pub load_up: Option<Move>,
    pub load_down: Option<Move>,
    /// The input to the highest voltage and back (at the lowest input only).
    pub line_up: Option<Move>,
    pub line_down: Option<Move>,
    /// While shorted, and after the short is gone.
    pub shorted: Option<Move>,
    pub freed: Option<Move>,
    pub errors: Vec<(PlanTest, String)>,
}

#[derive(Clone, Debug)]
pub struct PlanReport {
    pub load: String,
    pub net: String,
    pub full: f64,
    pub runs: Vec<PlanRun>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanTest {
    StartTime,
    Overshoot,
    Volts,
    Ripple,
    Efficiency,
    LoadUp,
    LoadDown,
    Recovery,
    LineUp,
    LineDown,
    ShortCoil,
    ShortBack,
}

/// (test, key, label, help)
const TESTS: [(PlanTest, &str, &str, &str); 12] = [
    (PlanTest::StartTime, "start_time", "起動の時間", "電源を入れてから、出力が落ち着いた電圧の 1% (リップルのほうが大きければリップル) 以内に入って出なくなるまで。参考の値です"),
    (PlanTest::Overshoot, "overshoot", "起動の行き過ぎ", "起動で出力がいちばん高くなった所の、決めた電圧からの超え。大きいと、つないだ IC の最大定格を超えます"),
    (PlanTest::Volts, "volts", "出力のずれ", "全負荷・半分・1/10 の負荷のうち、出力の平均がいちばんずれた所"),
    (PlanTest::Ripple, "ripple", "リップル", "3 つの負荷のうち、出力の揺れ (山から谷まで) がいちばん大きい所。コンデンサの ESR や容量で決まります"),
    (PlanTest::Efficiency, "efficiency", "効率 (全負荷)", "全負荷のときの 出力の電力 ÷ 入力の電力。下限を書いたときだけ合否を出します"),
    (PlanTest::LoadUp, "load_up", "負荷の急増", "負荷の電流が 1/10 から全部へ一瞬で増えたときの、出力の落ち込み。出力のコンデンサが足りないと大きくなります"),
    (PlanTest::LoadDown, "load_down", "負荷の急減", "負荷の電流が全部から 1/10 へ一瞬で減ったときの、出力の跳ね上がり。コイルに残った電気が行き場を失って上がります"),
    (PlanTest::Recovery, "recovery", "戻る時間", "負荷が変わってから、落ち着いた電圧の 1% (リップルのほうが大きければリップル) 以内に戻るまで。急増と急減の長いほう"),
    (PlanTest::LineUp, "line_up", "入力の急上昇", "入力がいちばん低い電圧からいちばん高い電圧へ 10µs で上がったときの、出力の跳ね上がり (全負荷)"),
    (PlanTest::LineDown, "line_down", "入力の急低下", "入力がいちばん高い電圧からいちばん低い電圧へ 10µs で下がったときの、出力の落ち込み (全負荷)"),
    (PlanTest::ShortCoil, "short_coil", "短絡のコイル電流", "出力を 20mΩ で短絡している間の、コイルの電流のいちばん大きい値。コイルの飽和電流と比べてください。参考の値です: 実物の IC が持つ「止まって再起動」や「周波数を下げる」保護は、モデルに入っていないことがあります"),
    (PlanTest::ShortBack, "short_back", "短絡後の出力", "短絡を外して落ち着いたあとの、出力のずれ。参考の値です: 実物の保護の動き方は、IC のデータシートで確かめてください"),
];

impl PlanTest {
    pub fn all() -> impl Iterator<Item = PlanTest> {
        TESTS.iter().map(|t| t.0)
    }
    fn row(self) -> &'static (PlanTest, &'static str, &'static str, &'static str) {
        TESTS.iter().find(|t| t.0 == self).expect("every test is in the table")
    }
    pub fn key(self) -> &'static str {
        self.row().1
    }
    pub fn label(self) -> &'static str {
        self.row().2
    }
    pub fn help(self) -> &'static str {
        self.row().3
    }
}

/// One cell of the table: the value, its unit, whether it passes (none: for reference), and where it was the worst.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanCell {
    pub value: f64,
    pub unit: &'static str,
    pub pass: Option<bool>,
    pub at: String,
}

#[derive(Clone, Debug)]
pub struct PlanRow {
    pub test: PlanTest,
    /// The limit in words; empty: none.
    pub limit: String,
    /// A cell per input voltage; none: not tested there, or not solved (`PlanRun::errors`).
    pub cells: Vec<Option<PlanCell>>,
}

/// Reads how the output moved in `w`, between the values before and after it.
fn read_move(mut w: Seen, before: f64, after: f64, ripple: f64, settled: bool) -> Move {
    let band = (0.01 * after.abs()).max(1.05 * ripple);
    let t0 = w.t.first().copied().unwrap_or(0.0);
    let last_out = w.t.iter().zip(&w.v).rev().find(|(_, v)| (**v - after).abs() > band).map_or(t0, |(t, _)| *t);
    let (low, high) = w.v.iter().fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
    let coil = w.coil.iter().copied().fold(0.0, f64::max);
    w.t.iter_mut().for_each(|t| *t -= t0);
    Move { before, after, low, high, recovery: last_out - t0, settled, coil, wave: thin(w) }
}

/// The lowest and highest point of each of a thousand stretches: enough to draw.
fn thin(w: Seen) -> Seen {
    const BINS: usize = 1000;
    let n = w.t.len();
    if n <= 4 * BINS || w.v.len() != n || w.coil.len() != n {
        return w;
    }
    let end = w.t[n - 1];
    let mut out = Seen::default();
    let mut i = 0;
    for b in 1..=BINS {
        let stop = if b == BINS { n } else { w.t.partition_point(|t| *t < end * b as f64 / BINS as f64) };
        if stop <= i {
            continue;
        }
        let low = (i..stop).min_by(|a, b| w.v[*a].total_cmp(&w.v[*b])).unwrap_or(i);
        let high = (i..stop).max_by(|a, b| w.v[*a].total_cmp(&w.v[*b])).unwrap_or(i);
        let coil = w.coil[i..stop].iter().copied().fold(0.0, f64::max);
        for k in [low.min(high), low.max(high)] {
            out.t.push(w.t[k]);
            out.v.push(w.v[k]);
            out.coil.push(coil);
        }
        i = stop;
    }
    out
}

/// The output of `r` on part `load`: (volts, ripple).
fn output(r: &SettleReading, load: &str) -> (f64, f64) {
    r.loads.iter().find(|l| l.part == load).map_or((0.0, 0.0), |l| (l.volts, l.ripple))
}

/// Runs the tests at each input voltage, in parallel. `watch` stops them all.
pub fn supply_plan(c: &Circuit, s: &PlanSettings, watch: Option<Arc<TranWatch>>) -> Result<PlanReport, SimError> {
    let invalid = |m: &str| SimError::Invalid(m.into());
    if s.volts.is_empty() || s.volts.iter().any(|v| !(v.is_finite() && *v > 0.0)) {
        return Err(invalid("入力の電圧を、0 より大きい数で 1 つ以上入れてください"));
    }
    if s.full.is_some_and(|a| !(a.is_finite() && a > 0.0)) {
        return Err(invalid("全負荷の電流は、0 より大きい数で入れてください"));
    }
    // (a wrong source is said before anything is solved)
    with_source(c, &s.input, s.volts[0])?;
    let lowest = s.volts.iter().copied().fold(f64::INFINITY, f64::min);
    let highest = s.volts.iter().copied().fold(0.0, f64::max);
    let (load, net) = find_load(c, s, watch.clone())?;
    let mut c = c.clone();
    let node = c.names.iter().position(|n| *n == net).ok_or_else(|| invalid("負荷のネットが見つかりません"))?;
    c.add(Element::Resistor { name: SHORT_NAME.into(), a: node, b: 0, r: OPEN });
    let plan = Plan { s, base: SettleSettings { loads: vec![load.clone()], ..s.base.clone() }, load: &load, net: &net };
    let runs = crate::par_map(&s.volts, |&vin| plan.run_at(&with_source(&c, &s.input, vin)?, vin, (vin == lowest && highest > lowest).then_some(highest), watch.clone()));
    let mut out = PlanReport { load: load.clone(), net: net.clone(), full: 0.0, runs: vec![] };
    for r in runs {
        let (run, full) = r?;
        out.full = out.full.max(full);
        out.runs.push(run);
    }
    Ok(out)
}

/// The load part and the net it hangs on: as named, else the one current source to ground, else the largest load of a settled run.
fn find_load(c: &Circuit, s: &PlanSettings, watch: Option<Arc<TranWatch>>) -> Result<(String, String), SimError> {
    let candidates = crate::settle::load_candidates(c);
    let source = |n: &str| c.elements.iter().any(|e| e.name() == n && matches!(e, Element::ISource { .. }));
    let sources: Vec<&String> = candidates.iter().filter(|n| source(n)).collect();
    let part = match (s.base.loads.first(), sources.as_slice()) {
        (Some(l), _) => candidates.iter().find(|c| c.eq_ignore_ascii_case(l)).ok_or_else(|| SimError::Invalid(format!("負荷の {l} は、GND との間の抵抗か電流源ではありません")))?.clone(),
        (None, [one]) => one.to_string(),
        _ => {
            let mut f = Follower::new(c, &s.base, watch)?;
            let (r, _) = f.settle()?;
            f.movable(&r)?.part
        }
    };
    let net = c.elements.iter().find(|e| e.name() == part).and_then(|e| match e {
        Element::Resistor { a, b, .. } | Element::ISource { from: a, to: b, .. } => Some(c.names[a + b].clone()),
        _ => None,
    });
    net.map(|n| (part, n)).ok_or_else(|| SimError::Invalid("負荷のネットが見つかりません".into()))
}

struct Plan<'a> {
    s: &'a PlanSettings,
    base: SettleSettings,
    load: &'a str,
    net: &'a str,
}

/// Where a run stands between two tests: the output voltage, the full load, and whether the load is at it.
struct State {
    volts: f64,
    full: f64,
    first: Option<SettleReading>,
}

impl Plan<'_> {
    fn run_at(&self, c: &Circuit, vin: f64, line_to: Option<f64>, watch: Option<Arc<TranWatch>>) -> Result<(PlanRun, f64), SimError> {
        let mut out = PlanRun { vin, ..Default::default() };
        let mut f = Follower::new(c, &self.base, watch)?;
        // a current source starts with the full load; a resistor's value is known only once there is a voltage
        if let Some(full) = self.s.full
            && c.elements.iter().any(|e| e.name() == self.load && matches!(e, Element::ISource { .. }))
        {
            f.set_load(self.load, 0.0, full);
        }
        let (start, first) = self.moved(&mut f, 0.0, |_| ())?;
        let drawn = first.loads.iter().find(|l| l.part == self.load).map_or(0.0, |l| l.amps.abs());
        let full = self.s.full.unwrap_or(drawn);
        let volts = start.after;
        if !(full > 0.0) || volts.abs() < 1e-3 * vin {
            return Err(SimError::Invalid(format!("入力 {} V で、出力 {} に電圧が出ません", crate::format_value(vin), self.net)));
        }
        out.start = Some(start);
        let mut at = State { volts, full, first: ((drawn / full - 1.0).abs() < 0.01).then_some(first) };
        let tests = [PlanTest::Volts, PlanTest::LoadUp, PlanTest::LoadDown, PlanTest::LineUp, PlanTest::ShortCoil];
        for t in tests {
            match self.test(&mut f, &mut out, &mut at, t, line_to) {
                Ok(()) => {}
                Err(SimError::Invalid(m)) if m == crate::TRAN_STOPPED => return Err(SimError::Invalid(m)),
                // the run cannot go on from there: the rest is not tested
                Err(e) => {
                    out.errors.push((t, e.to_string()));
                    break;
                }
            }
        }
        Ok((out, full))
    }

    /// Changes something and follows the output until it stands still.
    fn moved(&self, f: &mut Follower, before: f64, change: impl FnOnce(&mut Follower)) -> Result<(Move, SettleReading), SimError> {
        f.seen = Some((format!("V({})", self.net), Seen::default()));
        change(f);
        let r = f.settle();
        let seen = f.seen.take().unwrap_or_default().1;
        let (r, _) = r?;
        let (v, ripple) = output(&r, self.load);
        Ok((read_move(seen, before, v, ripple, r.settled), r))
    }

    fn test(&self, f: &mut Follower, out: &mut PlanRun, at: &mut State, test: PlanTest, line_to: Option<f64>) -> Result<(), SimError> {
        let load = self.load;
        let tenth = 0.1 * at.full;
        match test {
            PlanTest::Volts => {
                for amps in [at.full, 0.5 * at.full, tenth] {
                    let r = match at.first.take() {
                        Some(r) => r,
                        None => f.settle_at(load, at.volts, amps)?.0,
                    };
                    at.volts = output(&r, load).0;
                    out.loads.insert(0, (amps, r));
                }
            }
            PlanTest::LoadUp => {
                let (m, _) = self.moved(f, at.volts, |f| {
                    f.set_load(load, at.volts, at.full);
                })?;
                at.volts = m.after;
                out.load_up = Some(m);
            }
            PlanTest::LoadDown => {
                let (m, _) = self.moved(f, at.volts, |f| {
                    f.set_load(load, at.volts, tenth);
                })?;
                at.volts = m.after;
                out.load_down = Some(m);
                // what follows is done with the full load
                at.volts = output(&f.settle_at(load, at.volts, at.full)?.0, load).0;
            }
            PlanTest::LineUp => {
                let Some(high) = line_to else { return Ok(()) };
                for (from, to, up) in [(out.vin, high, true), (high, out.vin, false)] {
                    let (m, _) = self.moved(f, at.volts, |f| {
                        let t = f.run.time();
                        f.run.set_source(&self.s.input, Waveform::Pwl(vec![(t, from), (t + LINE_EDGE, to)]));
                    })?;
                    at.volts = m.after;
                    *(if up { &mut out.line_up } else { &mut out.line_down }) = Some(m);
                }
            }
            _ => {
                if !self.s.short {
                    return Ok(());
                }
                f.seen = Some((format!("V({})", self.net), Seen::default()));
                f.run.set_resistance(SHORT_NAME, SHORT);
                let r = f.advance(self.s.short_for);
                let seen = f.seen.take().unwrap_or_default().1;
                r?;
                let end = seen.v.last().copied().unwrap_or(0.0);
                out.shorted = Some(read_move(seen, at.volts, end, 0.0, true));
                let (m, _) = self.moved(f, end, |f| {
                    f.run.set_resistance(SHORT_NAME, OPEN);
                })?;
                out.freed = Some(m);
            }
        }
        Ok(())
    }
}

impl PlanReport {
    /// The nominal output: the limit's, else the output with the full load at the middle input voltage.
    pub fn nominal(&self, l: &PlanLimits) -> f64 {
        l.nominal.unwrap_or_else(|| {
            let mut by: Vec<&PlanRun> = self.runs.iter().collect();
            by.sort_by(|a, b| a.vin.total_cmp(&b.vin));
            by.get(by.len() / 2).and_then(|r| r.start.as_ref()).map_or(0.0, |m| m.after)
        })
    }

    /// The table: a row per test, a cell per input voltage, judged against the limits.
    pub fn table(&self, l: &PlanLimits) -> Vec<PlanRow> {
        let shorted = self.runs.iter().any(|r| r.shorted.is_some());
        let line = self.runs.iter().any(|r| r.line_up.is_some());
        PlanTest::all()
            .filter(|t| match t {
                PlanTest::ShortCoil | PlanTest::ShortBack => shorted,
                PlanTest::LineUp | PlanTest::LineDown => line,
                _ => true,
            })
            .map(|test| PlanRow { test, limit: limit_text(test, l), cells: self.runs.iter().map(|r| self.cell(r, test, l)).collect() })
            .collect()
    }

    fn cell(&self, r: &PlanRun, test: PlanTest, l: &PlanLimits) -> Option<PlanCell> {
        let nominal = self.nominal(l);
        // (a negative supply: beyond its output is away from 0 too)
        let (size, sign) = (nominal.abs().max(1e-9), if nominal < 0.0 { -1.0 } else { 1.0 });
        let pct = |v: f64| 100.0 * v / size;
        let amps = |a: f64| format!("{}A のとき", crate::format_value((a * 1e4).round() / 1e4));
        let cell = |value: f64, unit, pass, at: String| Some(PlanCell { value, unit, pass, at });
        // the farthest from 0 and the nearest to it
        let far = |m: &Move| if sign > 0.0 { m.high } else { m.low };
        let near = |m: &Move| if sign > 0.0 { m.low } else { m.high };
        let ends = |m: &Move| (sign * m.before, sign * m.after);
        let bump = |m: &Move| {
            let v = pct(sign * far(m) - ends(m).0.max(ends(m).1)).max(0.0);
            cell(v, "%", Some(v <= l.step_pct), format!("いちばん高い所 {:.3} V", far(m)))
        };
        let dip = |m: &Move| {
            let v = pct(ends(m).0.min(ends(m).1) - sign * near(m)).max(0.0);
            cell(v, "%", Some(v <= l.step_pct), format!("いちばん低い所 {:.3} V", near(m)))
        };
        match test {
            PlanTest::StartTime => {
                let m = r.start.as_ref()?;
                cell(m.recovery, "s", (!m.settled).then_some(false), if m.settled { String::new() } else { "落ち着きません".into() })
            }
            PlanTest::Overshoot => {
                let m = r.start.as_ref()?;
                let v = pct(sign * (far(m) - nominal)).max(0.0);
                cell(v, "%", Some(v <= l.overshoot_pct), format!("いちばん高い所 {:.3} V", far(m)))
            }
            PlanTest::Volts => {
                let off = r.loads.iter().map(|(a, x)| (*a, pct(sign * (output(x, &self.load).0 - nominal))));
                let (a, v) = off.max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
                cell(v, "%", Some(v.abs() <= l.volts_pct), amps(a))
            }
            PlanTest::Ripple => {
                let (a, v) = r.loads.iter().map(|(a, x)| (*a, output(x, &self.load).1)).max_by(|a, b| a.1.total_cmp(&b.1))?;
                cell(pct(v), "%", Some(pct(v) <= l.ripple_pct), format!("{} {:.1} mVpp", amps(a), 1e3 * v))
            }
            PlanTest::Efficiency => {
                let (a, x) = r.loads.last()?;
                let e = 100.0 * x.efficiency?;
                cell(e, "%", l.efficiency_pct.map(|m| e >= m), amps(*a))
            }
            PlanTest::LoadUp => dip(r.load_up.as_ref()?),
            PlanTest::LoadDown => bump(r.load_down.as_ref()?),
            PlanTest::Recovery => {
                let both = [(r.load_up.as_ref(), "急増"), (r.load_down.as_ref(), "急減")];
                let (m, n) = both.iter().filter_map(|(m, n)| Some(((*m)?, *n))).max_by(|a, b| a.0.settled.cmp(&b.0.settled).reverse().then(a.0.recovery.total_cmp(&b.0.recovery)))?;
                cell(m.recovery, "s", Some(m.settled && m.recovery <= l.recovery), n.into())
            }
            PlanTest::LineUp => bump(r.line_up.as_ref()?),
            PlanTest::LineDown => dip(r.line_down.as_ref()?),
            PlanTest::ShortCoil => cell(r.shorted.as_ref()?.coil, "A", None, String::new()),
            PlanTest::ShortBack => {
                let m = r.freed.as_ref()?;
                let v = pct(sign * (m.after - nominal));
                let back = if m.settled && v.abs() <= l.volts_pct { "戻ります" } else { "戻りません" };
                cell(v, "%", None, format!("{back}。いちばん高い所 {:.3} V", far(m)))
            }
        }
    }

    /// The tests that failed, and those that could not be solved.
    pub fn failures(&self, l: &PlanLimits) -> usize {
        let failed = self.table(l).iter().flat_map(|r| &r.cells).filter(|c| c.as_ref().is_some_and(|c| c.pass == Some(false))).count();
        failed + self.runs.iter().map(|r| r.errors.len()).sum::<usize>()
    }
}

fn limit_text(test: PlanTest, l: &PlanLimits) -> String {
    match test {
        PlanTest::Overshoot => format!("{} % まで", l.overshoot_pct),
        PlanTest::Volts => format!("±{} %", l.volts_pct),
        PlanTest::Ripple => format!("{} % まで", l.ripple_pct),
        PlanTest::Efficiency => l.efficiency_pct.map_or(String::new(), |e| format!("{e} % 以上")),
        PlanTest::LoadUp | PlanTest::LoadDown | PlanTest::LineUp | PlanTest::LineDown => format!("{} % まで", l.step_pct),
        PlanTest::Recovery => format!("{} まで", crate::format_time(l.recovery)),
        PlanTest::StartTime | PlanTest::ShortCoil | PlanTest::ShortBack => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_is_read_from_its_wave() {
        let t: Vec<f64> = (0..6000).map(|k| 1e-3 + k as f64 * 1e-6).collect();
        let v: Vec<f64> = t.iter().map(|t| 5.0 - 0.5 * (-(t - 1e-3) / 100e-6).exp()).collect();
        let coil = vec![1.0; t.len()];
        let m = read_move(Seen { t, v, coil }, 5.0, 5.0, 0.0, true);
        // within 50 mV after ln(10) time constants
        assert!((m.low - 4.5).abs() < 1e-9 && (m.recovery - 230e-6).abs() < 3e-6, "{} {}", m.low, m.recovery);
        assert!(m.wave.t[0] == 0.0 && m.wave.t.len() <= 2000 && m.wave.v.len() == m.wave.t.len());
    }

    #[test]
    fn the_table_judges_what_was_measured() {
        let up = Move { before: 5.0, after: 4.95, low: 4.6, high: 5.0, recovery: 100e-6, settled: true, ..Default::default() };
        let start = Move { after: 5.0, high: 5.4, settled: true, recovery: 1e-3, ..Default::default() };
        let r = PlanReport { load: "I1".into(), net: "OUT".into(), full: 1.0, runs: vec![PlanRun { vin: 12.0, start: Some(start), load_up: Some(up), ..Default::default() }] };
        let l = PlanLimits::default();
        let t = r.table(&l);
        let cell = |k: PlanTest| t.iter().find(|r| r.test == k).unwrap().cells[0].clone().unwrap();
        assert!((cell(PlanTest::Overshoot).value - 8.0).abs() < 1e-6 && cell(PlanTest::Overshoot).pass == Some(false));
        assert!((cell(PlanTest::LoadUp).value - 7.0).abs() < 1e-6 && cell(PlanTest::LoadUp).pass == Some(false));
        assert_eq!(cell(PlanTest::Recovery).pass, Some(true));
        assert_eq!(r.failures(&l), 2);
        assert_eq!(r.failures(&PlanLimits { overshoot_pct: 10.0, step_pct: 8.0, ..l }), 0);
    }

    /// An open-loop chopper: 100 kHz at a duty of a half, so the output follows the input and the load pulls it down.
    #[test]
    fn a_chopper_goes_through_the_whole_plan() {
        let mut c = Circuit::new();
        let (vin, gate, sw, x, out) = (c.node("VIN"), c.node("G"), c.node("SW"), c.node("X"), c.node("OUT"));
        c.add(Element::vdc("V1", vin, 0, 10.0));
        c.add(Element::VSource { name: "V2".into(), p: gate, n: 0, wave: Waveform::Pulse { v1: 0.0, v2: 5.0, td: 0.0, tr: 50e-9, tf: 50e-9, pw: 4.95e-6, per: 10e-6 }, ac: None });
        c.add(Element::Switch { name: "S1".into(), a: vin, b: sw, cp: gate, cn: 0, model: crate::SwitchModel { ron: 0.05, roff: 1e6, vt: 2.5, vw: 0.5 } });
        c.add(Element::Diode { name: "D1".into(), a: 0, k: sw, model: crate::DiodeModel::default() });
        c.add(Element::Inductor { name: "L1".into(), a: sw, b: x, l: 100e-6 });
        c.add(Element::Resistor { name: "R1".into(), a: x, b: out, r: 0.3 });
        c.add(Element::Capacitor { name: "C1".into(), a: out, b: 0, c: 22e-6 });
        c.add(Element::Resistor { name: "R2".into(), a: out, b: 0, r: 5.0 });
        let base = SettleSettings { tstep: 400e-9, limit: 10e-3, ..Default::default() };
        let s = PlanSettings { base, input: "V1".into(), volts: vec![10.0, 12.0], full: None, short: true, short_for: 100e-6 };
        let r = supply_plan(&c, &s, None).unwrap();
        assert_eq!((r.load.as_str(), r.net.as_str(), r.runs.len()), ("R2", "OUT", 2));
        let a = &r.runs[0];
        assert!(a.errors.is_empty() && a.loads.len() == 3, "{:?}", a.errors);
        // the lighter the load the higher the output; the jump of the input by a fifth shows in full
        assert!(output(&a.loads[0].1, "R2").0 > output(&a.loads[2].1, "R2").0 + 0.1);
        let up = a.line_up.as_ref().unwrap();
        assert!(up.after > 1.15 * up.before && r.runs[1].line_up.is_none(), "{} {}", up.before, up.after);
        assert!(a.load_up.as_ref().unwrap().low < a.load_up.as_ref().unwrap().after);
        assert!(a.shorted.as_ref().unwrap().after.abs() < 0.5 && (a.freed.as_ref().unwrap().after - up.before).abs() < 0.1);
        assert_eq!(r.table(&PlanLimits::default()).len(), 12);
        // a source that is not there is said
        let s = PlanSettings { input: "V9".into(), ..s };
        assert!(supply_plan(&c, &s, None).unwrap_err().to_string().contains("V9"));
    }

    /// `cargo test -p sim-core --release plan_bench -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement, a minute long"]
    fn plan_bench() {
        for (name, tstep) in [("buck_lm2596", 100e-9), ("buck_tps62933", 40e-9)] {
            let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples").join(format!("{name}.schjson"));
            let sch: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
            let c = crate::from_schematic(&sch).unwrap();
            let clock = std::time::Instant::now();
            let s = PlanSettings { base: SettleSettings { tstep, limit: 5e-3, ..Default::default() }, input: "V1".into(), volts: vec![9.0, 12.0, 24.0], full: None, short: true, short_for: 200e-6 };
            let r = supply_plan(&c, &s, None).unwrap();
            println!("== {name} {:.1} s, load {} on {}, {} A", clock.elapsed().as_secs_f64(), r.load, r.net, r.full);
            for row in r.table(&PlanLimits::default()) {
                println!("{:12} {:10} {}", row.test.key(), row.limit, row.cells.iter().map(|c| c.as_ref().map_or("-".into(), |c| format!("{:.4}{} {:?} [{}]", c.value, c.unit, c.pass, c.at))).collect::<Vec<_>>().join(" | "));
            }
            for x in &r.runs {
                println!("{} errors {:?}", x.vin, x.errors);
            }
        }
    }
}
