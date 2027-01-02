//! The schematic's sections of the design report (`crate::report`): the sheets, the parts, the checks and every analysis with a result.
//! The usual ones (DC, transient, AC, the supply's efficiency and plan, the SOA) are written as tables and graphs of their own; the others
//! as the picture their viewer shows. The tables beside the usual ones are in `report_more.rs`.

use super::*;
use crate::report::chart::{color, Axis, Chart, Line};
use crate::report::{escape, judged, list, paragraph, table, Body, Section};
use sim_core::supplyplan::PlanTest;
use sim_core::{evaluate_spec, evaluate_worst_spec, RatingLevel, SpecEval, SpecInputs};

/// The size the viewers' pictures are drawn at.
const PICTURE: Vec2 = Vec2::new(1000.0, 380.0);

pub(super) fn axis(label: &str, unit: &str, log: bool, plain: bool) -> Axis {
    Axis { label: label.into(), unit: unit.into(), log, plain }
}

pub(super) fn zip(x: &[f64], y: impl IntoIterator<Item = f64>) -> Vec<[f64; 2]> {
    x.iter().copied().zip(y).map(|(x, y)| [x, y]).collect()
}

/// Findings, the ones over a limit first.
pub(super) fn findings(items: impl Iterator<Item = (RatingLevel, String)>) -> String {
    let mut v: Vec<(RatingLevel, String)> = items.collect();
    v.sort_by_key(|(l, _)| *l != RatingLevel::Over);
    let rows: Vec<String> = v.iter().map(|(l, m)| if *l == RatingLevel::Over { judged(Some(false), &i18n::tr_dyn(m)) } else { escape(&i18n::tr_dyn(m)) }).collect();
    if rows.is_empty() { String::new() } else { format!("<h3>{}</h3>{}", escape(i18n::tr("定格の指摘")), list(&rows)) }
}

/// The sections so far, and what tells an old result from one of the circuit as drawn.
pub(super) struct Sections {
    list: Vec<Section>,
    now: u64,
    made: std::collections::BTreeMap<&'static str, made::Made>,
}

impl Sections {
    /// Whether the result `run` is of another circuit than the one drawn.
    pub fn old(&self, run: &str) -> bool {
        self.made.get(run).is_some_and(|m| m.circuit != self.now)
    }

    /// A section made of the results `runs` (the first one's conditions are written under the title).
    fn add(&mut self, key: &'static str, title: &str, body: Option<Body>, runs: &[&str]) {
        // (a result with no mark is of a file that was open before)
        let Some(body) = body.filter(|b| !b.html.is_empty() && runs.iter().all(|r| self.made.contains_key(r) || *r == "curve" || *r == "settle")) else { return };
        let mut s = body.section(key, title);
        s.stale = runs.iter().any(|r| self.old(r));
        if key != "measured" {
            s.how = runs.iter().find_map(|r| self.made.get(r).map(|m| report_more::how_text(r, m))).unwrap_or_default();
        }
        self.list.push(s);
    }
}

/// The most points of a recording that are drawn as dots; a scope's is a line.
const FEW: usize = 60;

/// The run a spec's value is read from.
pub(super) fn run_of(kind: sim_core::SpecKind) -> &'static str {
    use sim_core::SpecKind::*;
    match kind {
        DcVoltage | DcCurrent | DcVoltageWorst => "dc",
        TranMean | TranPp | TranMax | TranMin => "tran",
        AcCutoff | AcGainAt | PhaseMargin | AcCutoffWorst => "ac",
    }
}

/// How much of its range a value uses: 0 in the middle, 1 at an end; with one end only, how near it is to that end (for values and
/// limits above 0).
fn range_used(v: f64, lo: Option<f64>, hi: Option<f64>) -> Option<f64> {
    match (lo, hi) {
        (Some(a), Some(b)) if b > a => Some(((v - (a + b) / 2.0) / ((b - a) / 2.0)).abs()),
        (None, Some(b)) if b > 0.0 && v >= 0.0 => Some(v / b),
        (Some(a), None) if a > 0.0 && v > 0.0 => Some(a / v),
        _ => None,
    }
}

/// The summary's words for the ratings an analysis checked.
fn ratings_words(levels: impl Iterator<Item = RatingLevel>) -> (Option<bool>, String) {
    let (over, near) = levels.fold((0, 0), |(o, n), l| if l == RatingLevel::Over { (o + 1, n) } else { (o, n + 1) });
    match (over, near) {
        (0, 0) => (Some(true), i18n::tr("定格の指摘なし").into()),
        (0, n) => (Some(true), i18n::trf!("定格に近いもの {n} 件")),
        (o, _) => (Some(false), i18n::trf!("定格を超えたもの {o} 件")),
    }
}

impl SchEditor {
    /// The sections there is something for.
    pub(crate) fn report_sections(&mut self) -> Vec<Section> {
        let mut out = Sections { list: vec![], now: self.circuit_key(), made: self.made.clone() };
        if self.sch.components.is_empty() && self.sch.sheet_count() <= 1 {
            return out.list;
        }
        out.add("schematic", i18n::tr("回路図"), Some(self.report_sheets().into()), &[]);
        let (specs, old) = self.report_specs(&out);
        out.add("spec", i18n::tr("目標と合否"), specs, &[]);
        if let Some(s) = out.list.last_mut().filter(|s| s.key == "spec") {
            s.stale = old;
        }
        if let Some((body, runs)) = self.report_measured() {
            out.add("measured", i18n::tr("実測との比べ"), Some(body), &runs);
        }
        out.add("conditions", i18n::tr("計算の条件"), Some(self.report_conditions()), &[]);
        out.add("checks", i18n::tr("回路図の点検 (ERC)"), Some(self.report_erc()), &[]);
        out.add("requirements", i18n::tr("設計の要件と理由"), self.report_requirements(), &[]);
        out.add("dc", i18n::tr("DC動作点"), self.report_dc(), &["dc"]);
        out.add("tran", i18n::tr("過渡解析"), self.report_tran(), &["tran"]);
        // the analyses of the AC viewer: the one it shows, and the ones it showed before
        let title = |key: &str| match key {
            "loopgain" => "ループゲイン (帰還の安定性)",
            "polezero" => "極と零 (伝達関数)",
            "psrr" => "電源除去比 (PSRR)",
            "cmrr" => "同相除去比 (CMRR)",
            _ => "AC解析",
        };
        for (key, (v, m)) in &self.ac_kept {
            out.made.insert(key, m.clone());
            out.add(key, i18n::tr(title(key)), self.report_ac(v), &[key]);
        }
        if let Some(v) = &self.ac {
            out.add(v.kind(), i18n::tr(title(v.kind())), self.report_ac(v), &["ac"]);
        }
        out.add("settle", i18n::tr("電源の効率と損失"), self.settle.report(), &["settle", "curve"]);
        out.add("supplyplan", i18n::tr("電源の検証プラン"), self.report_plan(), &["supplyplan"]);
        out.add("soa", i18n::tr("安全動作領域 (SOA)"), self.report_soa(), &["soa"]);
        out.add("selfheat", i18n::tr("自己発熱 (部品の温度上昇)"), self.report_selfheat(), &["selfheat"]);
        out.add("budget", i18n::tr("電源の予算表"), self.report_budget(), &["budget"]);
        out.add("supplynoise", i18n::tr("電源の雑音の予算"), self.report_supply_noise(), &["supplynoise"]);
        out.add("battery", i18n::tr("電池の持ち時間"), self.report_battery(), &["battery"]);
        let applied = self.fitted_values_in();
        // (values put into the drawing changed it: the answer is not old because of that)
        out.add("valuefit", i18n::tr("値を自動で合わせる"), self.report_value_fit(), if applied { &[] } else { &["valuefit"] });
        let others = [
            ("sweep", "DCスイープ", WaveMode::Sweep),
            ("param", "パラメータスイープ", WaveMode::Param),
            ("noise", "ノイズ解析", WaveMode::Noise),
            ("impedance", "インピーダンス", WaveMode::Impedance),
            ("rootlocus", "根軌跡", WaveMode::Locus),
            ("mc", "ばらつき", WaveMode::Mc),
            ("sens", "感度", WaveMode::Sens),
            ("faultwave", "故障の比較", WaveMode::Fault),
            ("inrush", "突入電流", WaveMode::Inrush),
            ("filterres", "フィルタの共振", WaveMode::FilterRes),
            ("antires", "バイパスコンデンサの反共振", WaveMode::Antires),
            ("heattran", "温度の時間変化", WaveMode::HeatTran),
        ];
        for (key, title, mode) in others {
            let body = match self.failure_of(mode) {
                Some(why) => Some(Body::failed(&why)),
                None => self.viewer_picture(mode).map(Body::from),
            };
            let body = if mode == WaveMode::Inrush { body.map(|b| self.with_inrush_table(b)) } else { body };
            out.add(key, i18n::tr(title), body, &[key]);
        }
        out.add("fault", i18n::tr("故障を順に試した結果"), self.report_fault_scan(), &["fault"]);
        out.add("misuse", i18n::tr("使う人の誤り (逆接続など)"), self.report_misuse(), &["misuse"]);
        out.add("leak", i18n::tr("汚れの漏れの点検"), self.report_leak(), &["leak"]);
        out.add("coverage", i18n::tr("モデルの前提"), Some(self.report_coverage()), &[]);
        out.add("parts", i18n::tr("部品表"), self.report_parts().map(Body::from), &[]);
        out.list
    }

    /// The titles of the analyses with no result, for the report's summary.
    pub(crate) fn report_not_run(&self) -> Vec<&'static str> {
        if self.sch.components.is_empty() {
            return vec![];
        }
        let now = self.circuit_key();
        // (the spec table and the model's assumptions are not runs; looking for a fault is for a circuit that is broken)
        let kept = |k: &str| !matches!(k, "spec" | "coverage" | "diagnose" | "valuefit");
        panel::analysis_sections().iter().filter(|(k, ..)| kept(k) && self.run_state(k, now) == batch::RunState::Missing).map(|(_, t, _)| i18n::tr(t).split(" (").next().unwrap_or_default()).collect()
    }

    /// Why the analysis shown in the viewer as `mode` did not come out.
    fn failure_of(&self, mode: WaveMode) -> Option<Vec<String>> {
        fn many<T>(r: Option<&Result<T, Vec<String>>>) -> Option<Vec<String>> {
            r?.as_ref().err().cloned()
        }
        fn one<T>(r: Option<&Result<T, String>>) -> Option<Vec<String>> {
            r?.as_ref().err().map(|e| vec![e.clone()])
        }
        match mode {
            WaveMode::Sweep => many(self.sweep.as_ref().map(|v| &v.outcome)),
            WaveMode::Param => many(self.param.as_ref().map(|v| &v.outcome)),
            WaveMode::Noise => many(self.noise.as_ref().map(|v| &v.outcome)),
            WaveMode::Impedance => many(self.z.as_ref().map(|v| &v.outcome)),
            WaveMode::Locus => many(self.locus.as_ref().map(|v| &v.outcome)),
            WaveMode::Mc => many(self.mc.as_ref().map(|v| &v.outcome)),
            WaveMode::Sens => many(self.sens.as_ref().map(|v| &v.outcome)),
            WaveMode::Inrush => one(self.inrush.view.as_ref()),
            WaveMode::FilterRes => one(self.filter_res.result.as_ref()),
            WaveMode::Antires => one(self.antires.result.as_ref()),
            WaveMode::HeatTran => one(self.heat.tran.as_ref()),
            _ => None,
        }
    }

    /// Every sheet as a picture; the voltages of the last DC run are on the shown one.
    fn report_sheets(&mut self) -> String {
        let (shown, n) = (self.sch.active_sheet, self.sch.sheet_count());
        let saved = (self.selected.take(), std::mem::take(&mut self.multi));
        let mut html = String::new();
        for k in 0..n {
            // (the drawing is put back below: no step of the undo history comes of it)
            if k != self.sch.active_sheet && !self.sch.switch_sheet(k) {
                continue;
            }
            let Some(svg) = self.sheet_svg() else { continue };
            if n > 1 {
                html += &format!("<h3>{}</h3>", escape(&self.sch.sheet_name(k)));
            }
            html += &format!("<figure>{svg}</figure>");
        }
        if self.sch.active_sheet != shown {
            self.sch.switch_sheet(shown);
        }
        (self.selected, self.multi) = saved;
        html
    }

    fn report_parts(&self) -> Option<String> {
        let rows = sch_core::system::system_bom(&[("", &self.sch)], &[1]);
        let shops = rows.iter().any(|r| !r.shops.is_empty());
        let mpn = rows.iter().any(|r| !r.maker.is_empty() || !r.mpn.is_empty());
        let own = sch_core::system::own_columns(&rows);
        let cells: Vec<Vec<String>> = rows
            .iter()
            .map(|r| {
                let refs: Vec<&str> = r.per_board.iter().flat_map(|(_, v)| v.iter().map(String::as_str)).collect();
                let mut v = vec![escape(&refs.join(", ")), escape(&i18n::tr_dyn(&r.part)), escape(&r.value), escape(&r.footprint), r.total.to_string()];
                if mpn {
                    v.push(escape(format!("{} {}", r.maker, r.mpn).trim()));
                }
                v.extend(own.iter().map(|n| escape(r.fields.get(n).map_or("", String::as_str))));
                if shops {
                    v.push(escape(&r.shops.iter().map(|(s, n)| format!("{s}: {n}")).collect::<Vec<_>>().join(", ")));
                }
                v
            })
            .collect();
        let mut head = vec![i18n::tr("部品番号"), i18n::tr("部品"), i18n::tr("値"), i18n::tr("フットプリント"), i18n::tr("数")];
        if mpn {
            head.push(i18n::tr("メーカー型番"));
        }
        head.extend(own.iter().map(String::as_str));
        if shops {
            head.push(i18n::tr("店の型番"));
        }
        (!cells.is_empty()).then(|| table(&head, &cells))
    }

    fn report_erc(&self) -> Body {
        let mut p = erc(&self.sch);
        p.extend(self.conversion_problems());
        let count = |s: Severity| p.iter().filter(|p| p.severity == s).count();
        let (errors, warnings) = (count(Severity::Error), count(Severity::Warning));
        let head = i18n::trf!("エラー {errors} 件、注意 {warnings} 件");
        let rows: Vec<String> = p.iter().filter(|p| p.severity != Severity::Info).map(|p| if p.severity == Severity::Error { judged(Some(false), &i18n::tr_dyn(&p.message)) } else { escape(&i18n::tr_dyn(&p.message)) }).collect();
        let mut html = format!("<p>{}</p>{}", judged(Some(errors == 0), &head), if rows.is_empty() { String::new() } else { list(&rows) });
        let info: Vec<String> = p.iter().filter(|p| p.severity == Severity::Info).map(|p| escape(&i18n::tr_dyn(&p.message))).collect();
        if !info.is_empty() {
            html += &format!("<h3>{}</h3>{}", escape(i18n::tr("参考と、承知した例外")), list(&info));
        }
        if !self.sch.erc_skip.is_empty() {
            html += &paragraph(&i18n::trf!("「描きかけの範囲」が {} か所あり、その中は点検していません", self.sch.erc_skip.len()));
        }
        Body::from(html).says(Some(errors == 0), head)
    }

    /// The spec table, and whether a value in it is of another circuit than the one drawn (such a row is not judged).
    fn report_specs(&mut self, results: &Sections) -> (Option<Body>, bool) {
        if self.spec_rows() == 0 {
            return (None, false);
        }
        let specs = self.all_specs();
        let worst: Vec<Option<Result<sim_core::WorstCase, String>>> = specs.iter().map(|s| s.kind.is_worst().then(|| self.worst_for_spec(s.kind, &s.target))).collect();
        let inputs = self.spec_inputs();
        let (mut good, mut bad, mut open, mut old) = (0, 0, 0, false);
        let mut tight = vec![];
        let mut rows: Vec<Vec<String>> = vec![];
        for (s, w) in specs.iter().zip(worst) {
            let e = match w {
                None => evaluate_spec(s, &inputs),
                Some(Ok(w)) => evaluate_worst_spec(s, &w),
                Some(Err(note)) => SpecEval { value: None, pass: None, note },
            };
            let stale = e.value.is_some() && !s.kind.is_worst() && results.old(run_of(s.kind));
            old |= stale;
            let pass = if stale { None } else { e.pass };
            match pass {
                Some(true) => good += 1,
                Some(false) => bad += 1,
                None => open += 1,
            }
            let unit = s.kind.unit();
            let end = |v: Option<f64>| v.map_or(String::new(), |v| format!("{}{unit}", format_value(v)));
            let value = e.value.map_or("—".into(), |v| eng(v, unit));
            if let (Some(true), Some(v), false) = (pass, e.value, s.kind.is_worst())
                && let Some(u) = range_used(v, s.lo, s.hi)
            {
                tight.push((format!("{} {}", i18n::tr(s.kind.label()), s.target), u));
            }
            let note = if stale { i18n::tr("前の回路の値です。解析し直すと合否が出ます").to_string() } else { i18n::tr_dyn(&e.note).to_string() };
            rows.push(vec![escape(i18n::tr(s.kind.label())), escape(&s.target), escape(&format!("{} 〜 {}", end(s.lo), end(s.hi))), judged(pass, &value), escape(&note)]);
        }
        let mut words = if bad > 0 { i18n::trf!("不合格 {bad} 個、合格 {good} 個") } else { i18n::trf!("合格 {good} 個") };
        if open > 0 {
            words += &i18n::trf!("、まだ決まらない {open} 個");
        }
        let pass = if bad > 0 { Some(false) } else { (open == 0).then_some(true) };
        let html = format!("<p>{}</p>{}", judged(pass, &words), table(&[i18n::tr("項目"), i18n::tr("測る所"), i18n::tr("範囲"), i18n::tr("値"), i18n::tr("メモ")], &rows));
        // the section itself is not old while other rows are judged: each old row says so
        (Some(Body { tight, ..Body::from(html).says(pass, words) }), old && good + bad == 0)
    }

    pub(super) fn spec_inputs(&self) -> SpecInputs<'_> {
        let mine = |key: &str| self.made.contains_key(key);
        SpecInputs {
            dc: self.dc.as_ref().and_then(|v| v.outcome.as_ref().ok()),
            tran: self.tran.as_ref().filter(|_| mine("tran")).and_then(|v| v.outcome.as_ref().ok()),
            ac: self.ac.as_ref().filter(|_| mine("ac")).and_then(|v| v.outcome.as_ref().ok()),
        }
    }

    fn report_dc(&self) -> Option<Body> {
        let r = match &self.dc.as_ref()?.outcome {
            Ok(r) => r,
            Err(e) => return Some(Body::failed(e)),
        };
        let rows: Vec<Vec<String>> = r.voltages.iter().filter(|(n, _)| !n.contains('.') && n != "GND" && n != "0").map(|(n, v)| vec![escape(n), escape(&eng(if v.abs() < 1e-9 { 0.0 } else { *v }, "V"))]).collect();
        let issues = sim_core::check_ratings(&self.with_library_ratings(), r);
        let says = ratings_words(issues.iter().map(|i| i.level));
        let html = format!("{}{}", table(&[i18n::tr("ネット"), i18n::tr("電圧")], &rows), findings(issues.into_iter().map(|i| (i.level, i.message))));
        Some(Body::from(html).says(says.0, says.1))
    }

    fn report_tran(&self) -> Option<Body> {
        let v = self.tran.as_ref()?;
        let r = match &v.outcome {
            Ok(r) => r,
            Err(e) => return Some(Body::failed(e)),
        };
        let mut html = String::new();
        let mut units: Vec<&str> = vec![];
        for s in r.signals.iter().filter(|s| v.selected.contains(&s.name)) {
            if !units.contains(&s.unit) {
                units.push(s.unit);
            }
        }
        for unit in units {
            let picked = r.signals.iter().filter(|s| s.unit == unit && v.selected.contains(&s.name));
            let mut lines: Vec<Line> = picked.enumerate().map(|(k, s)| Line { name: s.name.clone(), pts: zip(&r.time, s.values.iter().copied()), color: color(k).into(), dots: false }).collect();
            for c in self.bench.tran.iter().filter(|c| r.signals.iter().any(|s| s.unit == unit && s.name == c.signal && v.selected.contains(&s.name))) {
                lines.push(Line { name: i18n::trf!("実測 {}", c.name), pts: zip(&c.shifted_x(), c.y.iter().copied()), color: color(lines.len()).into(), dots: c.x.len() <= FEW });
            }
            html += &Chart { x: axis(i18n::tr("時間"), "s", false, false), y: axis("", unit, false, false), lines, marks: vec![] }.svg();
        }
        html += &findings(v.peaks.iter().map(|p| (p.level, p.message.clone())));
        if let (Some(a), Some(b)) = (r.time.first(), r.time.last()) {
            html = paragraph(&i18n::trf!("計算した時間: {} 〜 {}", eng(*a, "s"), eng(*b, "s"))) + &html;
        }
        let says = ratings_words(v.peaks.iter().map(|p| p.level));
        Some(Body::from(html).says(says.0, says.1))
    }

    fn report_ac(&self, v: &AcView) -> Option<Body> {
        let r = match &v.outcome {
            Ok(r) => r,
            Err(e) => return Some(Body::failed(e)),
        };
        let picked: Vec<&sim_core::AcSignal> = r.signals.iter().filter(|s| v.selected.contains(&s.name)).collect();
        let chart = |unit: &str, label: &str, f: &dyn Fn(&sim_core::AcSignal) -> Vec<f64>| {
            let mut lines: Vec<Line> = picked.iter().enumerate().map(|(k, s)| Line { name: s.name.clone(), pts: zip(&r.freq, f(s)), color: color(k).into(), dots: false }).collect();
            for c in self.bench.ac.iter().filter(|c| picked.iter().any(|s| s.name == c.signal)) {
                let y = if unit == "dB" { &c.y } else { &c.phase };
                if y.len() == c.x.len() {
                    lines.push(Line { name: i18n::trf!("実測 {}", c.name), pts: zip(&c.x, y.iter().copied()), color: color(lines.len()).into(), dots: c.x.len() <= FEW });
                }
            }
            format!("<h3>{}</h3>{}", escape(label), Chart { x: axis(i18n::tr("周波数"), "Hz", true, false), y: axis("", unit, false, true), lines, marks: vec![] }.svg())
        };
        let mut html = chart("dB", i18n::tr("大きさ"), &|s| s.mag().iter().map(|m| 20.0 * m.max(1e-15).log10()).collect());
        html += &chart("°", i18n::tr("位相"), &|s| s.phase_deg());
        if !v.notes.is_empty() {
            html += &list(&v.notes.iter().map(|n| escape(&i18n::tr_dyn(n))).collect::<Vec<_>>());
        }
        if v.loop_run {
            return Some(self.with_margins(r, html));
        }
        if let (true, Some(s)) = (v.pz_run, &self.pz) {
            let b = s.report();
            return Some(Body { html: b.html + &html, ..b });
        }
        let body = Body::from(html);
        Some(match v.notes.first() {
            Some(n) if v.psrr_run || v.cmrr_run => body.says(None, i18n::tr_dyn(n).to_string()),
            _ => body,
        })
    }

    fn report_plan(&self) -> Option<Body> {
        let r = match self.supply_plan.report()? {
            Ok(r) => r,
            Err(e) => return Some(Body::failed(std::slice::from_ref(e))),
        };
        let limits = self.supply_plan.limits();
        let bad = r.failures(&limits);
        let head = if bad == 0 { i18n::tr("全部合格").to_string() } else { i18n::trf!("不合格が {bad} 個") };
        let mut titles = vec![i18n::tr("試験").to_string()];
        titles.extend(r.runs.iter().map(|x| i18n::trf!("入力 {}", eng(x.vin, "V"))));
        titles.push(i18n::tr("範囲").to_string());
        let rows: Vec<Vec<String>> = r
            .table(&limits)
            .iter()
            .map(|row| {
                let mut cells = vec![escape(&i18n::tr_dyn(row.test.label()))];
                cells.extend(row.cells.iter().map(|c| c.as_ref().map_or("—".into(), |c| judged(c.pass, &supply_plan_ui::cell_text(c)))));
                cells.push(escape(if row.limit.is_empty() { i18n::tr("参考") } else { &row.limit }));
                cells
            })
            .collect();
        let mut html = format!("<p>{}</p>{}", judged(Some(bad == 0), &head), paragraph(&i18n::trf!("出力 {} {} (負荷 {}、全負荷 {})", r.net, eng(r.nominal(&limits), "V"), r.load, eng(r.full, "A"))));
        html += &table(&titles.iter().map(String::as_str).collect::<Vec<_>>(), &rows);
        for t in [PlanTest::Overshoot, PlanTest::LoadUp, PlanTest::LoadDown] {
            let waves = r.runs.iter().enumerate().filter_map(|(k, x)| supply_plan_ui::wave_of(x, t).map(|m| (k, x, m)));
            let lines: Vec<Line> = waves.map(|(k, x, m)| Line { name: i18n::trf!("入力 {}", eng(x.vin, "V")), pts: zip(&m.wave.t, m.wave.v.iter().copied()), color: color(k).into(), dots: false }).collect();
            if !lines.is_empty() {
                let label = if t == PlanTest::Overshoot { i18n::tr("起動").to_string() } else { i18n::tr_dyn(t.label()).to_string() };
                html += &format!("<h3>{}</h3>{}", escape(&label), Chart { x: axis(i18n::tr("時間"), "s", false, false), y: axis("", "V", false, false), lines, marks: vec![] }.svg());
            }
        }
        Some(Body::from(html).says(Some(bad == 0), head))
    }

    fn report_soa(&self) -> Option<Body> {
        let r = match self.soa.report()? {
            Ok(r) => r,
            Err(e) => return Some(Body::failed(std::slice::from_ref(e))),
        };
        let mut html = String::new();
        for p in &r.parts {
            html += &format!("<h3>{}</h3><p>{}</p>", escape(&p.refdes), judged(Some(p.used() <= 1.0), &i18n::tr_dyn(&p.message())));
            let mut lines: Vec<Line> = p
                .rating
                .curves
                .iter()
                .enumerate()
                .map(|(k, c)| {
                    let (a, b) = (c.points.first().map_or(1.0, |q| q[0]), c.points.last().map_or(10.0, |q| q[0]));
                    // from a third of the corner's voltage on: the ceiling or the same power
                    let mut volts: Vec<f64> = (0..20).map(|n| a / 3.0 * 3f64.powf(n as f64 / 20.0)).collect();
                    volts.extend(c.points.iter().map(|q| q[0]).filter(|v| *v <= b));
                    Line { name: soa_ui::line_name(c.t), pts: volts.iter().map(|v| [*v, p.derate * p.rating.amps(c, *v)]).collect(), color: color(k).into(), dots: false }
                })
                .collect();
            let least = lines.iter().flat_map(|l| &l.pts).fold([f64::MAX; 2], |m, q| [m[0].min(q[0]), m[1].min(q[1])]);
            let path: Vec<[f64; 2]> = p.path.iter().filter(|q| q[0] >= least[0] && q[1] >= least[1]).copied().collect();
            if !path.is_empty() {
                lines.push(Line { name: i18n::tr("計算した動き").into(), pts: path, color: "#111".into(), dots: false });
            }
            let marks = p.worst.iter().map(|w| ([w.v, w.i], "#cf222e".to_string())).collect();
            html += &Chart { x: axis(p.what, "V", true, false), y: axis("", "A", true, false), lines, marks }.svg();
            if !p.rating.from.is_empty() {
                html += &paragraph(&p.rating.from);
            }
        }
        if !r.without.is_empty() {
            html += &paragraph(&i18n::trf!("図のデータが無い部品: {}", r.without.join("、")));
        }
        let over = r.parts.iter().filter(|p| p.used() > 1.0).count();
        let words = if over > 0 { i18n::trf!("限りを超えた部品 {over} 個") } else { i18n::trf!("図のある {} 個は、どれも限りの内側", r.parts.len()) };
        let tight = r.parts.iter().map(|p| (p.refdes.clone(), p.used())).collect();
        let body = Body { html, tight, verdict: None };
        Some(if r.parts.is_empty() { body.says(None, i18n::tr("図のある部品がありません").into()) } else { body.says(Some(over == 0), words) })
    }

    /// What the waveform viewer shows for `mode`, as a picture; none when there is nothing.
    fn viewer_picture(&mut self, mode: WaveMode) -> Option<String> {
        // a viewer that was closed with its × still has its result
        let open = (self.inrush.open, self.filter_res.open, self.antires.open, self.heat.tran_open);
        (self.inrush.open, self.filter_res.open, self.antires.open, self.heat.tran_open) = (true, true, true, true);
        let saved = std::mem::replace(&mut self.wave_mode, mode);
        let shapes = self.has_wave().then(|| {
            let ctx = egui::Context::default();
            crate::startup::install_japanese_font(&ctx);
            ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
            let input = || egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, PICTURE)), ..Default::default() };
            // (twice: the first pass measures)
            ctx.run_ui(input(), |ui| self.wave_panel(ui)).textures_delta.clear();
            let mut out = ctx.run_ui(input(), |ui| self.wave_panel(ui));
            out.textures_delta.clear();
            out.shapes
        });
        self.wave_mode = saved;
        (self.inrush.open, self.filter_res.open, self.antires.open, self.heat.tran_open) = open;
        shapes.map(|s| format!("<figure>{}</figure>", svg::shapes_to_svg(&s, Color32::from_gray(27))))
    }
}
