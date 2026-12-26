//! The report's sections around the results (`report.rs`): the conditions of the runs, what the models leave out, the requirements and
//! their reasons, the bench readings against the simulation; and the analyses that are a table (self-heating, budget, battery ...).

use super::bench_data::{db_at, value_at};
use super::made::Made;
use super::report::{findings, run_of};
use super::*;
use crate::report::{escape, judged, list, paragraph, table, Body};
use sim_core::{compare_readings, measure_spec, split_readings, Agreement, Danger, RatingLevel};

/// The rows of a table that can be long; the rest are counted.
const LISTED: usize = 40;

/// A phase margin (°) under this rings for long: named as something to look at.
const LITTLE: f64 = 30.0;

fn h3(text: &str) -> String {
    format!("<h3>{}</h3>", escape(text))
}

/// A table of texts (not HTML yet).
fn plain(head: &[&str], rows: Vec<Vec<String>>) -> String {
    let rows: Vec<Vec<String>> = rows.into_iter().map(|r| r.iter().map(|c| escape(c)).collect()).collect();
    table(head, &rows)
}

fn volts(v: f64) -> String {
    eng(v, "V")
}

/// The conditions of a run, under its section's title. Only what that run takes from the boxes.
pub(super) fn how_text(key: &str, m: &Made) -> String {
    let mut w = vec![];
    // (the loop gain, the poles and the impedance do not take the box "回路の温度", so nothing is said there)
    let warm = ["dc", "tran", "budget", "battery", "supplynoise", "leak", "misuse", "inrush", "filterres", "antires", "settle", "curve", "supplyplan", "soa", "valuefit", "fault", "mc", "sens"];
    if let (true, Some(t)) = (warm.contains(&key), m.temp) {
        w.push(i18n::trf!("回路の温度 {} ℃", format_value(t)));
    }
    if matches!(key, "tran" | "battery") {
        if m.uic {
            w.push(i18n::tr("電源を入れた瞬間から (コンデンサは空)").to_string());
        }
        if m.tran_heat && key == "tran" {
            w.push(i18n::tr("トランジスタの発熱を入れて計算").to_string());
        }
    }
    if matches!(key, "mc" | "sens" | "valuefit") {
        let [r, c, l, v] = &m.tol;
        w.push(i18n::trf!("許容差 R ±{} %・C ±{} %・L ±{} %・電源 ±{} %", zero(r), zero(c), zero(l), zero(v)));
    }
    w.join("、")
}

fn zero(t: &str) -> &str {
    if t.is_empty() { "0" } else { t }
}

fn agreement(a: Agreement) -> (Option<bool>, &'static str) {
    match a {
        Agreement::Close => (Some(true), i18n::tr("よく合っています")),
        Agreement::Some => (None, i18n::tr("少し差があります")),
        Agreement::Far => (Some(false), i18n::tr("大きく違います")),
    }
}

/// A typed value with its unit, as it was typed when it does not read.
fn eng_text(t: &str, unit: &str) -> String {
    parse_value(t).map_or_else(|| t.to_string(), |v| eng(v, unit))
}

fn failed(e: &String) -> Option<Body> {
    Some(Body::failed(std::slice::from_ref(e)))
}

impl SchEditor {
    /// What every run takes: the sources, the temperature, the wiring of the board, the measured conditions, the solver's settings.
    pub(super) fn report_conditions(&self) -> Body {
        let flat = self.sch.flat();
        let mut rows: Vec<Vec<String>> = flat.components.iter().filter(|c| matches!(c.kind, Kind::VSource | Kind::ISource)).map(|c| vec![c.refdes.clone(), i18n::tr_dyn(&c.kind.label()).to_string(), c.value.clone()]).collect();
        rows.extend(sim_core::battery::batteries(&flat).into_iter().map(|b| vec![b.refdes, i18n::tr("電池").to_string(), format!("{} ({} mAh)", b.part, b.capacity_mah)]));
        let mut html = if rows.is_empty() { paragraph(i18n::tr("電源の部品がありません")) } else { h3(i18n::tr("電源と信号")) + &plain(&[i18n::tr("部品番号"), i18n::tr("種類"), i18n::tr("値")], rows) };
        let mut w = vec![match self.sim_temp() {
            Ok(t) => i18n::trf!("いまの回路の温度の欄: {} ℃ (結果ごとの温度は、その項目に書いてあります)", format_value(t)),
            Err(e) => e,
        }];
        w.push(if self.wiring.is_empty() { i18n::tr("基板の配線の抵抗とインダクタンスは入れていません (配線は 0 Ω)").into() } else { i18n::trf!("基板の配線の抵抗とインダクタンスを入れています ({} か所)", self.wiring.len()) });
        if !self.couplings.is_empty() {
            w.push(i18n::trf!("配線どうしの磁気の結合を入れています ({} 組)", self.couplings.len()));
        }
        if self.bench.cond.active().is_some() {
            w.push(i18n::trf!("「実測の条件で計算する」が入っています: {}", self.bench.cond.words()));
        }
        let (o, d) = (sim_core::options(), sim_core::SimOptions::default());
        if o != d {
            w.push(i18n::trf!("計算の設定を変えています: 相対誤差 {}・電圧 {}・電流 {}・GMIN {}・過渡の誤差 {}", o.reltol, o.vntol, o.abstol, o.gmin, o.lte_reltol));
        }
        html += &list(&w.iter().map(|t| escape(t)).collect::<Vec<_>>());
        html.into()
    }

    /// What the simulation leaves out or only guesses.
    pub(super) fn report_coverage(&mut self) -> Body {
        let cov = self.model_coverage();
        let mut html = paragraph(&i18n::trf!("計算に入る部品 {} 個 (記号・ピンヘッダを除く)", cov.total));
        for (title, what, notes) in [
            (i18n::tr("計算に入っていない部品"), i18n::tr("モデルがないので、回路にないものとして計算しています"), &cov.ignored),
            (i18n::tr("汎用の標準値で計算した部品"), i18n::tr("型番の特性ではなく、標準の値で計算しています"), &cov.generic),
            (i18n::tr("モデルに注意書きがある部品"), "", &cov.caveats),
            (i18n::tr("シミュレーション専用の部品"), i18n::tr("試験用の電源や、つなぐ相手の代わりです。基板には載りません"), &cov.test_sources),
        ] {
            if notes.is_empty() {
                continue;
            }
            html += &h3(title);
            if !what.is_empty() {
                html += &paragraph(what);
            }
            // parts of the same number carry the same notes: once for all of them
            let mut groups: Vec<(&[String], Vec<String>)> = vec![];
            for p in notes.iter() {
                let name = format!("{} ({})", p.refdes, p.value);
                match groups.iter_mut().find(|(n, _)| *n == p.notes.as_slice()) {
                    Some((_, names)) => names.push(name),
                    None => groups.push((&p.notes, vec![name])),
                }
            }
            let notes_of = |n: &[String]| if n.is_empty() { String::new() } else { list(&n.iter().map(|t| escape(&i18n::tr_dyn(t))).collect::<Vec<_>>()) };
            html += &list(&groups.iter().map(|(n, names)| escape(&names.join("、")) + &notes_of(n)).collect::<Vec<_>>());
        }
        let words = match (cov.ignored.len(), cov.is_clean()) {
            (0, true) => i18n::tr("モデルのない部品も、汎用の値の部品もありません").to_string(),
            (0, false) => i18n::trf!("汎用の値の部品 {} 個、注意書きのある部品 {} 個", cov.generic.len(), cov.caveats.len()),
            (n, _) => i18n::trf!("計算に入っていない部品が {} 個あります", n),
        };
        Body::from(html).says(None, words)
    }

    /// The requirements table with its reasons.
    pub(super) fn report_requirements(&self) -> Option<Body> {
        let q = &self.sch.requirements;
        if q.is_empty() {
            return None;
        }
        let (reason, name) = (i18n::tr("理由"), i18n::tr("名前"));
        let mut html = String::new();
        if !q.net_rules.is_empty() {
            let rows = q.net_rules.iter().map(|r| {
                let mut w = vec![];
                if let Some(role) = pcb_core::model::Role::parse(&r.role).filter(|_| !r.role.is_empty()) {
                    w.push(i18n::tr(role.label()).to_string());
                }
                for (v, what) in [(r.width, i18n::tr("線幅")), (r.clearance, i18n::tr("間隔")), (r.max_length, i18n::tr("長さの上限"))] {
                    if v > 0.0 {
                        w.push(format!("{what} {v} mm"));
                    }
                }
                if r.current > 0.0 {
                    w.push(eng(r.current, "A"));
                }
                vec![r.name.clone(), r.nets.join(", "), w.join("、"), r.note.clone()]
            });
            html += &(h3(i18n::tr("ネットの性質")) + &plain(&[name, i18n::tr("ネット"), i18n::tr("決めたこと"), reason], rows.collect()));
        }
        let mut rows: Vec<Vec<String>> = vec![];
        rows.extend(q.groups.iter().map(|g| {
            let near = if g.max_dist > 0.0 { i18n::trf!("{} を {} mm 以内に置く", g.parts.join(", "), g.max_dist) } else { i18n::trf!("{} を近くに置く", g.parts.join(", ")) };
            vec![g.name.clone(), near, g.note.clone()]
        }));
        rows.extend(q.apart.iter().map(|a| vec![a.name.clone(), i18n::trf!("{} と {} を {} mm 以上離す", a.a.join(", "), a.b.join(", "), a.min_dist), a.note.clone()]));
        rows.extend(q.bypass.iter().map(|b| vec![b.ic.clone(), i18n::trf!("{} は {} のバイパス ({} mm 以内)", b.caps.join(", "), b.ic, b.limit()), b.note.clone()]));
        rows.extend(q.measures.iter().map(|m| {
            let (what, unit, _) = m.kind().unwrap_or((m.what.as_str(), "", 0));
            let end = if m.is_min() { i18n::tr("以上") } else { i18n::tr("以下") };
            vec![m.name.clone(), format!("{} ({}): {} {unit} {end}", i18n::tr_dyn(what), m.pads.join(" → "), m.limit), m.note.clone()]
        }));
        if !rows.is_empty() {
            html += &(h3(i18n::tr("置き方と配線")) + &plain(&[name, i18n::tr("決めたこと"), reason], rows));
        }
        if !q.waivers.is_empty() {
            html += &(h3(i18n::tr("承知した例外")) + &plain(&[i18n::tr("何を"), reason], q.waivers.iter().map(|w| vec![w.label(), w.note.clone()]).collect()));
        }
        let missing = self.sch.requirement_problems();
        if !missing.is_empty() {
            html += &(h3(i18n::tr("回路図に無い名前")) + &list(&missing.iter().map(|m| escape(&i18n::tr_dyn(m))).collect::<Vec<_>>()));
        }
        Some(html.into())
    }

    /// The bench readings against the simulation, and the runs they are compared with.
    pub(super) fn report_measured(&mut self) -> Option<(Body, Vec<&'static str>)> {
        let (mut html, mut runs): (String, Vec<&'static str>) = (String::new(), vec![]);
        let mut levels: Vec<Agreement> = vec![];
        // the rows of the spec table with a reading
        let texts = self.measured_texts();
        let specs = self.all_specs();
        let inputs = self.spec_inputs();
        let none = || escape(i18n::tr("計算の値がまだありません"));
        let mut rows = vec![];
        for (s, t) in specs.iter().zip(&texts).filter(|(_, t)| !t.trim().is_empty()) {
            let place = escape(&format!("{} {}", i18n::tr(s.kind.label()), s.target));
            let unit = s.kind.unit();
            let found = split_readings(t, parse_value).and_then(|m| {
                let sim = measure_spec(s, &inputs).ok()?;
                Some((sim, compare_readings(s.kind, sim, &m, None)?))
            });
            rows.push(match found {
                Some((sim, r)) => {
                    runs.push(run_of(s.kind));
                    levels.push(r.level);
                    let (pass, words) = agreement(r.level);
                    let many = if r.each.len() > 1 { i18n::trf!(" ({} 個の平均、{} 〜 {})", r.each.len(), eng(r.min, unit), eng(r.max, unit)) } else { String::new() };
                    let diff = r.mean - sim;
                    let share = if sim.abs() > 1e-12 { format!(" ({:+.1} %)", 100.0 * diff / sim) } else { String::new() };
                    vec![place, escape(&eng(sim, unit)), escape(&format!("{}{many}", eng(r.mean, unit))), escape(&format!("{}{share}", eng(diff, unit))), judged(pass, words)]
                }
                None => vec![place, "—".into(), escape(t), "—".into(), none()],
            });
        }
        // the nets read with a meter
        let dc = self.dc.as_ref().and_then(|v| v.outcome.as_ref().ok());
        for r in &self.bench.dc {
            let shown = if r.uncert > 0.0 { format!("{} ± {}", volts(r.volts), volts(r.uncert)) } else { volts(r.volts) };
            rows.push(match dc.and_then(|d| d.voltage(&r.net)) {
                Some(p) => {
                    runs.push("dc");
                    let (diff, agree) = judge(p, None, r.volts, r.uncert);
                    let level = match agree {
                        Agree::Good => Agreement::Close,
                        Agree::Off => Agreement::Some,
                        Agree::Far => Agreement::Far,
                    };
                    levels.push(level);
                    let (pass, words) = agreement(level);
                    vec![escape(&r.net), escape(&volts(p)), escape(&shown), escape(&volts(diff)), judged(pass, words)]
                }
                None => vec![escape(&r.net), "—".into(), escape(&shown), "—".into(), none()],
            });
        }
        if !rows.is_empty() {
            html += &table(&[i18n::tr("測った所"), i18n::tr("計算"), i18n::tr("実測"), i18n::tr("差"), i18n::tr("比べ")], &rows);
        }
        // the recordings: how far they are from the curve, at their own points
        let (tran, ac) = (self.tran.as_ref().and_then(|v| v.outcome.as_ref().ok()), self.ac.as_ref().and_then(|v| v.outcome.as_ref().ok()));
        let row = |name: &str, signal: &str, unit: &str, d: &[f64]| {
            let rms = (d.iter().map(|x| x * x).sum::<f64>() / d.len().max(1) as f64).sqrt();
            let most = d.iter().fold(0.0f64, |m, x| m.max(x.abs()));
            let text = |v: f64| if d.is_empty() { "—".to_string() } else if unit == "dB" { format!("{v:.2} dB") } else { eng(v, unit) };
            vec![name.to_string(), signal.to_string(), d.len().to_string(), text(rms), text(most)]
        };
        let mut rows = vec![];
        for c in &self.bench.tran {
            let d: Vec<f64> = tran.and_then(|r| Some((r, r.signal(&c.signal)?))).map(|(r, s)| c.shifted_x().iter().zip(&c.y).filter_map(|(t, y)| Some(y - value_at(&r.time, &s.values, *t)?)).collect()).unwrap_or_default();
            runs.extend((!d.is_empty()).then_some("tran"));
            rows.push(row(&c.name, &c.signal, "V", &d));
        }
        for c in &self.bench.ac {
            let d: Vec<f64> = ac.and_then(|r| Some((r, r.signal(&c.signal)?.db()))).map(|(r, db)| c.x.iter().zip(&c.y).filter_map(|(x, y)| Some(y - db_at(&r.freq, &db, *x)?)).collect()).unwrap_or_default();
            runs.extend((!d.is_empty()).then_some("ac"));
            rows.push(row(&c.name, &c.signal, "dB", &d));
        }
        if !rows.is_empty() {
            html += &(h3(i18n::tr("測った波形と周波数特性")) + &paragraph(i18n::tr("比べた信号をグラフに出していれば、過渡解析と AC 解析のグラフに重ねてあります。")));
            html += &plain(&[i18n::tr("名前"), i18n::tr("比べた信号"), i18n::tr("比べた点"), i18n::tr("差の実効値"), i18n::tr("いちばん大きい差")], rows);
        }
        if !self.bench.logs.is_empty() {
            html += &(h3(i18n::tr("時間の記録")) + &list(&self.bench.logs.iter().map(|l| escape(&i18n::trf!("{} ({} 点)", l.name, l.log.t.len()))).collect::<Vec<_>>()));
        }
        // the actual parts' values, whether the runs use them or not
        let cond = &self.bench.cond;
        if !cond.is_empty() {
            let mut rows: Vec<Vec<String>> = vec![];
            if !cond.room.trim().is_empty() {
                rows.push(vec![i18n::tr("部屋の温度").into(), "—".into(), format!("{} ℃", cond.room.trim())]);
            }
            rows.extend(cond.sources.iter().map(|(r, t)| vec![i18n::trf!("{} の出力抵抗", r), "—".into(), eng_text(t, "Ω")]));
            rows.extend(cond.parts.iter().map(|(r, t)| vec![r.clone(), self.sch.components.iter().find(|c| c.refdes == *r).map_or("—".into(), |c| c.value.clone()), t.clone()]));
            html += &(h3(i18n::tr("測ったときの条件と、部品の実物の値")) + &paragraph(if cond.on { i18n::tr("計算に入れています。") } else { i18n::tr("計算には入れていません (回路図の値のままです)。") }));
            html += &plain(&[i18n::tr("何の"), i18n::tr("回路図の値"), i18n::tr("測った値")], rows);
        }
        if html.is_empty() {
            return None;
        }
        let far = levels.iter().filter(|l| **l == Agreement::Far).count();
        let body = Body::from(html);
        let body = match (levels.len(), far) {
            (0, _) => body,
            (n, 0) => body.says(Some(true), i18n::trf!("{} 個を比べて、大きく違う所はありません", n)),
            (n, k) => body.says(Some(false), i18n::trf!("{} 個のうち {} 個が大きく違います", n, k)),
        };
        Some((body, runs))
    }

    /// The loop gain's margins in front of its graphs.
    pub(super) fn with_margins(&self, r: &AcResult, graphs: String) -> Body {
        let found = r.signal("T ループゲイン").and_then(|t| stability_margins(&r.freq, &t.db(), &t.phase_deg()));
        let Some(m) = found.filter(|m| m.gain_crossover.is_some()) else {
            let none = i18n::tr("計算した範囲に、ゲインが 0 dB を切る所がありません");
            return Body::from(paragraph(none) + &graphs).says(None, none.into());
        };
        let (pm, deg) = (m.phase_margin.unwrap_or(0.0), |v: f64| format!("{v:.0}°"));
        let mut rows = vec![vec![escape(i18n::tr("位相余裕")), judged((pm < LITTLE).then_some(false), &deg(pm)), escape(&m.gain_crossover.map_or("—".into(), |f| eng(f, "Hz")))]];
        rows.push(match (m.gain_margin, m.phase_crossover) {
            (Some(g), Some(f)) => vec![escape(i18n::tr("ゲイン余裕")), judged((g <= 0.0).then_some(false), &format!("{g:.1} dB")), escape(&eng(f, "Hz"))],
            _ => vec![escape(i18n::tr("ゲイン余裕")), "—".into(), escape(i18n::tr("計算した範囲で、位相が −180° に届きません"))],
        });
        let html = table(&[i18n::tr("項目"), i18n::tr("値"), i18n::tr("周波数")], &rows) + &paragraph(i18n::tr("位相余裕は 45° 以上がよく使われる目安です。0° 以下なら発振します。"));
        let words = if pm <= 0.0 { i18n::trf!("位相余裕 {} (発振します)", deg(pm)) } else if pm < LITTLE { i18n::trf!("位相余裕 {} (少なすぎます。目安は 45° 以上)", deg(pm)) } else { i18n::trf!("位相余裕 {}", deg(pm)) };
        Body::from(html + &graphs).says((pm < LITTLE).then_some(false), words)
    }

    pub(super) fn report_selfheat(&self) -> Option<Body> {
        let v = match self.heat.view.as_ref()? {
            Ok(v) => v,
            Err(e) => return failed(e),
        };
        let mut tight = vec![];
        let mut rows: Vec<Vec<String>> = vec![];
        for p in v.parts.iter().take(LISTED) {
            let c = v.checks.iter().find(|c| c.name == p.name);
            let limit = c.map_or("—".into(), |c| format!("{:.0} ℃{}", c.limit.t_max, if c.limit.source == sim_core::LimitSource::Guess { i18n::tr(" (目安)") } else { "" }));
            if let Some(c) = c.filter(|c| c.limit.t_max > v.ambient) {
                tight.push((p.name.clone(), (c.temp_c - v.ambient) / (c.limit.t_max - v.ambient)));
            }
            let over = c.and_then(|c| c.level) == Some(RatingLevel::Over);
            rows.push(vec![escape(&p.name), escape(&eng(p.power, "W")), judged(over.then_some(false), &format!("{:.0} ℃", p.temp_c)), escape(&limit), format!("{:.0} K/W", p.theta)]);
        }
        let mut html = paragraph(&i18n::trf!("周囲の温度 {} ℃。熱抵抗を入れていない部品は、パッケージの大きさからの目安です。", format_value(v.ambient)));
        html += &table(&[i18n::tr("部品"), i18n::tr("電力"), i18n::tr("温度"), i18n::tr("上限"), i18n::tr("熱抵抗")], &rows);
        if v.parts.len() > LISTED {
            html += &paragraph(&i18n::trf!("ほか {} 個", v.parts.len() - LISTED));
        }
        html += &findings(v.checks.iter().filter_map(|c| Some((c.level?, c.message.clone()))));
        if !v.nodes.is_empty() {
            html += &(h3(i18n::tr("温まって動いた電圧")) + &plain(&[i18n::tr("ネット"), i18n::tr("冷えているとき"), i18n::tr("温まったあと")], v.nodes.iter().map(|(n, a, b)| vec![n.clone(), format!("{a:.6} V"), format!("{b:.6} V")]).collect()));
        }
        let over = v.checks.iter().filter(|c| c.level == Some(RatingLevel::Over)).count();
        let body = Body { tight, ..html.into() };
        Some(match (over, v.parts.iter().max_by(|a, b| a.temp_c.total_cmp(&b.temp_c))) {
            (0, Some(p)) => body.says(Some(true), i18n::trf!("いちばん熱いのは {} の {} ℃。上限の内側", p.name, format!("{:.0}", p.temp_c))),
            (0, None) => body.says(None, i18n::tr("電力が出ている部品はありません").into()),
            (n, _) => body.says(Some(false), i18n::trf!("温度の上限を超えた部品 {} 個", n)),
        })
    }

    pub(super) fn report_budget(&self) -> Option<Body> {
        let rails = match self.budget.as_ref()? {
            Ok(r) => r,
            Err(e) => return failed(e),
        };
        if rails.is_empty() {
            return Some(Body::from(paragraph(i18n::tr("電源のレールが見つかりませんでした"))));
        }
        let amps = |a: f64| eng(a, "A");
        let mut rows: Vec<Vec<String>> = vec![];
        for r in rails {
            let left = match r.headroom {
                Some((h, why)) if h < 0.0 => judged(Some(false), &i18n::trf!("{} 超過 ({})", amps(-h), i18n::tr(why.label()))),
                Some((h, why)) => escape(&format!("{} ({})", amps(h), i18n::tr(why.label()))),
                None => "—".into(),
            };
            let heat = r.heat_w.zip(r.temp_c).map_or("—".into(), |(p, t)| format!("{}・{t:.0} ℃", eng(p, "W")));
            rows.push(vec![escape(&format!("{}{} ({})", "　".repeat(r.depth), r.net, r.source)), escape(&volts(r.volts)), escape(&amps(r.amps)), escape(&r.rated.map_or("—".into(), amps)), left, escape(&heat)]);
        }
        let html = table(&[i18n::tr("レール"), i18n::tr("電圧"), i18n::tr("電流"), i18n::tr("定格"), i18n::tr("あと流せる電流"), i18n::tr("発熱・温度")], &rows);
        let tight = rails.iter().filter_map(|r| r.headroom.map(|(h, _)| (r.net.clone(), r.amps / (r.amps + h).max(1e-12)))).collect();
        let over = rails.iter().filter(|r| r.headroom.is_some_and(|(h, _)| h < 0.0)).count();
        let known = rails.iter().any(|r| r.headroom.is_some());
        let body = Body { tight, ..html.into() };
        Some(match over {
            0 if known => body.says(Some(true), i18n::trf!("レール {} 本、流しすぎのものはありません", rails.len())),
            0 => body.says(None, i18n::trf!("レール {} 本。定格の分かる電源がありません", rails.len())),
            n => body.says(Some(false), i18n::trf!("流しすぎのレール {} 本", n)),
        })
    }

    pub(super) fn report_supply_noise(&self) -> Option<Body> {
        let b = match self.supply_noise.result.as_ref()? {
            Ok(b) => b,
            Err(e) => return failed(e),
        };
        let rms = |v: f64| eng(v, "V rms");
        let rows = b.hops.iter().map(|h| vec![format!("{} ({:.2} V)", h.net, h.volts), i18n::tr_dyn(&h.stage.label()).to_string(), rms(h.total_rms), h.atten_db.map_or("—".into(), |a| format!("{a:.0} dB")), rms(h.ripple_rms), h.noise_rms.map_or("—".into(), rms)]);
        let mut html = paragraph(&i18n::trf!("負荷 {}、帯 {} 〜 {}", b.load, eng(b.f_lo, "Hz"), eng(b.f_hi, "Hz")));
        html += &plain(&[i18n::tr("ネット"), i18n::tr("段"), i18n::tr("合計"), i18n::tr("下げた"), i18n::tr("リップル"), i18n::tr("雑音")], rows.collect());
        html += &paragraph(&i18n::tr_dyn(&b.verdict));
        if !b.notes.is_empty() {
            html += &list(&b.notes.iter().map(|n| escape(&i18n::tr_dyn(n))).collect::<Vec<_>>());
        }
        Some(Body::from(html).says(None, i18n::trf!("{} の合計 {}", b.load, rms(b.hops.last().map_or(0.0, |h| h.total_rms)))))
    }

    pub(super) fn report_battery(&self) -> Option<Body> {
        use sim_core::battery::hours_text;
        let v = match self.bat.view.as_ref()? {
            Ok(v) => v,
            Err(e) => return failed(e),
        };
        let rows = v.iter().map(|b| {
            let stop = match b.stop_volts {
                Some(v) if b.by_condition => i18n::trf!("電池が {} になったとき (残り {} %)", volts(v), format!("{:.0}", 100.0 * b.stop_soc)),
                _ => i18n::tr("電池の終わりまで").to_string(),
            };
            vec![format!("{} ({}, {} mAh)", b.battery.refdes, b.battery.part, b.battery.capacity_mah), hours_text(b.hours), eng(b.i_avg, "A"), eng(b.i_peak, "A"), stop]
        });
        let mut html = plain(&[i18n::tr("電池"), i18n::tr("持ち時間"), i18n::tr("平均の電流"), i18n::tr("いちばん大きい電流"), i18n::tr("止まるとき")], rows.collect());
        let notes: Vec<String> = v.iter().flat_map(|b| &b.notes).map(|n| escape(&i18n::tr_dyn(n))).collect();
        if !notes.is_empty() {
            html += &list(&notes);
        }
        Some(Body::from(html).says(None, v.iter().map(|b| format!("{} {}", b.battery.refdes, hours_text(b.hours))).collect::<Vec<_>>().join("、")))
    }

    /// Whether the values the fit found are the ones in the drawing.
    pub(super) fn fitted_values_in(&self) -> bool {
        let Some((_, Ok(f))) = &self.value_fit.result else { return false };
        let now = |r: &str| self.sch.components.iter().find(|c| c.refdes == r).and_then(|c| parse_value(c.value.split_whitespace().next()?));
        self.value_fit.applied && f.parts.iter().all(|p| now(&p.refdes).is_some_and(|v| (v / p.rounded - 1.0).abs() < 1e-6))
    }

    pub(super) fn report_value_fit(&self) -> Option<Body> {
        let f = match &self.value_fit.result.as_ref()?.1 {
            Ok(f) => f,
            Err(e) => return failed(e),
        };
        let cell = |e: &sim_core::SpecEval, unit: &str| e.value.map_or("—".to_string(), |v| judged(e.pass, &eng(v, unit)));
        let goals: Vec<Vec<String>> = f.goals.iter().map(|g| vec![escape(&format!("{} {}", i18n::tr(g.spec.kind.label()), g.spec.target)), cell(&g.before, g.spec.kind.unit()), cell(&g.rounded, g.spec.kind.unit())]).collect();
        let parts = f.parts.iter().map(|p| vec![p.refdes.clone(), format_value(p.before), format_value(p.exact), format_value(p.rounded)]).collect();
        let mut html = plain(&[i18n::tr("部品"), i18n::tr("前の値"), i18n::tr("計算の値"), i18n::tr("使う値")], parts);
        html += &table(&[i18n::tr("目標"), i18n::tr("前"), i18n::tr("使う値で")], &goals);
        html += &paragraph(if self.fitted_values_in() { i18n::tr("回路図に入れてあります。") } else { i18n::tr("回路図には、まだ入れていません。") });
        let ok = f.rounded_ok();
        Some(Body::from(html).says(Some(ok), if ok { i18n::tr("使う値で、目標を全部満たします").into() } else { i18n::tr("使う値では、満たせない目標があります").into() }))
    }

    /// The peaks of the inrush under its graph.
    pub(super) fn with_inrush_table(&self, b: Body) -> Body {
        let Some(Ok((v, r_source))) = &self.inrush.view else { return b };
        let over = v.iter().flat_map(|x| &x.parts).filter(|p| p.over()).count();
        let mut rows = vec![];
        for x in v {
            rows.push(vec![escape(&x.source), escape(&eng(x.peak, "A")), "—".into()]);
            rows.extend(x.parts.iter().map(|p| vec![escape(&format!("　{}", p.part)), judged(p.over().then_some(false), &eng(p.peak, "A")), escape(&p.rated.map_or("—".into(), |r| eng(r, "A")))]));
        }
        let facts: Vec<String> = v.iter().map(|x| escape(&i18n::trf!("{}: 落ち着いたあと {}、I²t {}", x.source, eng(x.steady, "A"), eng(x.i2t, "A²s")))).collect();
        let html = b.html + &paragraph(&i18n::trf!("電源の抵抗 {}", eng(*r_source, "Ω"))) + &table(&[i18n::tr("電源と通り道の部品"), i18n::tr("ピーク"), i18n::tr("定格")], &rows) + &list(&facts);
        let peak = v.iter().map(|x| format!("{} {}", x.source, eng(x.peak, "A"))).collect::<Vec<_>>().join("、");
        let words = if over > 0 { i18n::trf!("ピーク {}。定格を超えた部品 {} 個", peak, over) } else { i18n::trf!("ピーク {}", peak) };
        Body::from(html).says((over > 0).then_some(false), words)
    }

    pub(super) fn report_fault_scan(&self) -> Option<Body> {
        let scan = &self.fault_ui.scan;
        if scan.is_empty() {
            return None;
        }
        let mut rows: Vec<&fault::ScanRow> = scan.iter().filter(|r| r.danger != Danger::Safe).collect();
        rows.sort_by_key(|r| r.danger != Danger::Danger);
        let bad = rows.len();
        let head = i18n::trf!("{} 通りの故障のうち、ほかの部品も危なくなるのは {} 通り", scan.len(), bad);
        let cells = rows.iter().take(LISTED).map(|r| {
            let moved = match &r.worst {
                Some((n, a, b)) if r.severity.is_finite() => format!("{n}: {} → {}", volts(*a), volts(*b)),
                _ => i18n::tr("計算できない (大きな電流か、不安定)").to_string(),
            };
            vec![i18n::tr_dyn(&r.label).to_string(), moved, r.at_risk.join("、")]
        });
        let mut html = paragraph(&head);
        if bad > 0 {
            html += &plain(&[i18n::tr("故障"), i18n::tr("いちばん動いた電圧"), i18n::tr("危ない部品")], cells.collect());
        }
        if bad > LISTED {
            html += &paragraph(&i18n::trf!("ほか {} 件", bad - LISTED));
        }
        // what a broken part does is not a pass or a fail of the design
        Some(Body::from(html).says(None, head))
    }

    pub(super) fn report_misuse(&self) -> Option<Body> {
        let v = match self.misuse.view.as_ref()? {
            Ok(v) => v,
            Err(e) => return failed(e),
        };
        let lines = |l: &[String]| l.iter().map(|t| escape(&i18n::tr_dyn(t))).collect::<Vec<_>>().join("<br>");
        let mut rows: Vec<Vec<String>> = vec![];
        for r in v {
            let (pass, words) = match r.level {
                Danger::Safe => (Some(true), i18n::tr("安全")),
                Danger::Caution => (None, i18n::tr("注意")),
                Danger::Danger => (Some(false), i18n::tr("危ない")),
            };
            rows.push(vec![escape(&i18n::tr_dyn(&r.misuse.title())), judged(pass, words), lines(&r.summary()), lines(&r.advice)]);
        }
        let bad = v.iter().filter(|r| r.level == Danger::Danger).count();
        let words = if bad == 0 { i18n::trf!("{} 件とも、定格を超える部品はありません", v.len()) } else { i18n::trf!("{} 件のうち {} 件で部品が危ない", v.len(), bad) };
        Some(Body::from(table(&[i18n::tr("誤り"), i18n::tr("結果"), i18n::tr("何が起きるか"), i18n::tr("直し方")], &rows)).says(Some(bad == 0), words))
    }

    pub(super) fn report_leak(&self) -> Option<Body> {
        let r = match self.leak.view.as_ref()? {
            Ok(r) => r,
            Err(e) => return failed(e),
        };
        // from here up a wet, dirty surface is enough (red in the panel too)
        let weak = |t: Option<f64>| t.is_some_and(|t| t >= 470e3);
        let mut rows: Vec<Vec<String>> = vec![];
        for p in r.paths.iter().take(LISTED) {
            let at = p.threshold.map_or(i18n::tr("1kΩ でも壊れない").to_string(), |t| i18n::trf!("{} 以下", eng(t, "Ω")));
            rows.push(vec![escape(&format!("{} ({:.0} V) → {} ({})", p.from, p.from_volts, p.to, p.part)), judged(weak(p.threshold).then_some(false), &at), escape(p.broken.as_deref().unwrap_or("—"))]);
        }
        let n = r.paths.iter().filter(|p| weak(p.threshold)).count();
        let words = if n == 0 { i18n::tr("湿った汚れで壊れる所は見つかりません").to_string() } else { i18n::trf!("湿った汚れで壊れうる所 {} か所", n) };
        Some(Body::from(table(&[i18n::tr("どこから → どこへ"), i18n::tr("壊れ始める漏れ"), i18n::tr("壊れる部品")], &rows)).says(Some(n == 0), words))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::Section;

    fn open(name: &str) -> SchEditor {
        let mut e = SchEditor::default();
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples").join(name));
        e
    }

    fn get<'a>(v: &'a [Section], key: &str) -> &'a Section {
        v.iter().find(|s| s.key == key).unwrap_or_else(|| panic!("{key} in {:?}", v.iter().map(|s| s.key).collect::<Vec<_>>()))
    }

    #[test]
    fn a_changed_part_makes_the_results_old_and_a_title_or_another_sheet_does_not() {
        let mut e = open("rc_lowpass_measured.schjson");
        e.run_dc();
        e.run_ac();
        // a run given as a picture: these had no mark of the circuit before
        e.run_self_heat().unwrap();
        let v = e.report_sections();
        assert!(v.iter().all(|s| !s.stale));
        assert_eq!(get(&v, "spec").verdict.as_ref().unwrap().0, Some(true));
        e.sch.title_block.author = "A".into();
        e.sch.add_sheet();
        e.sch.switch_sheet(0);
        e.run_ac();
        e.sch.switch_sheet(1);
        assert!(!get(&e.report_sections(), "ac").stale, "the sheet shown is not part of the circuit");
        e.sch.switch_sheet(0);
        e.sch.components.iter_mut().find(|c| c.refdes == "R1").unwrap().value = "2k".into();
        let v = e.report_sections();
        assert!(get(&v, "ac").stale && get(&v, "spec").stale && get(&v, "measured").stale);
        // the pass of the old circuit is not shown as one
        assert_eq!(get(&v, "spec").verdict.as_ref().unwrap().0, None);
        assert!(!get(&v, "spec").html.contains("class=\"ok\""));
    }

    #[test]
    fn a_run_edited_meanwhile_is_of_the_circuit_it_started_with() {
        let mut e = open("rc_lowpass_measured.schjson");
        e.job_made = Some(e.made_now());
        e.sch.components[0].value = "3k".into();
        e.mark_made("dc");
        e.job_made = None;
        assert_ne!(e.made["dc"].circuit, e.circuit_key());
    }

    #[test]
    fn an_analysis_that_fails_says_so() {
        let mut e = open("bench_conditions.schjson");
        e.run_ac();
        let v = e.report_sections();
        let s = get(&v, "ac");
        assert!(s.verdict.as_ref().unwrap().0 == Some(false) && s.html.contains("AC 1"), "{}", s.html);
        // the bench's room and parts are listed, and that the runs do not take them
        assert!(get(&v, "measured").html.contains("9.981k") && get(&v, "measured").html.contains("計算には入れていません"));
    }

    #[test]
    fn the_analyses_that_are_tables_are_in_it() {
        let mut e = open("power_budget.schjson");
        e.run_budget();
        e.heat.view = Some(e.run_self_heat());
        e.run_misuse();
        let v = e.report_sections();
        assert!(get(&v, "budget").html.contains("5V") && !get(&v, "budget").tight.is_empty());
        assert!(get(&v, "selfheat").tight.iter().any(|t| t.0 == "U1" && t.1 > 0.3 && t.1 < 1.0));
        assert_eq!(get(&v, "misuse").verdict.as_ref().unwrap().0, Some(false));
        assert!(get(&v, "coverage").html.contains("LM7805") && get(&v, "conditions").html.contains("V1"));
        let left = e.report_not_run();
        assert!(left.contains(&"過渡解析") && !left.contains(&"電源の予算表"), "{left:?}");
    }

    #[test]
    fn a_loop_gain_gives_its_margin_and_the_requirements_their_reasons() {
        let mut e = open("loop_cap_load.schjson");
        e.set_loop_settings("R3", "");
        e.analyze_loop();
        e.sch.requirements.apart.push(design_spec::KeepApart { name: "帰還".into(), a: vec!["R3".into()], b: vec!["V1".into()], min_dist: 5.0, note: "雑音を拾わない <ように>".into() });
        let v = e.report_sections();
        let s = get(&v, "loopgain");
        assert!(s.html.contains("位相余裕") && s.verdict.as_ref().unwrap().1.contains("少なすぎます") && !s.stale, "{:?}", s.verdict);
        assert!(get(&v, "requirements").html.contains("&lt;ように&gt;"));
    }
}
