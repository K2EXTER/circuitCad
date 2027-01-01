//! The board's sections of the design report (`crate::report`): its pictures, how it is made (layers and rules), the currents and
//! widths, the requirements on the copper, the rule check, the checks before ordering and the heat map.

use super::*;
use crate::report::{escape, judged, list, paragraph, table, Body, Section};
use pcb_core::fab::Level;
use pcb_core::Side;

/// The findings listed; the rest are counted.
const LISTED: usize = 30;

impl BoardEditor {
    pub(crate) fn report_sections(&mut self) -> Vec<Section> {
        let mut out = vec![];
        if self.board.parts.is_empty() && self.board.tracks.is_empty() {
            return out;
        }
        let mut add = |key: &'static str, title: &str, body: Body| out.push(body.section(key, title));
        add("board", i18n::tr("基板"), self.report_pictures().into());
        add("making", i18n::tr("層の構成と設計ルール"), self.report_making());
        if let Some(b) = self.report_widths() {
            add("widths", i18n::tr("電流と線幅"), b);
        }
        if let Some(b) = self.report_board_requirements() {
            add("boardreq", i18n::tr("要件の表と基板の照らし合わせ"), b);
        }
        add("drc", i18n::tr("基板の点検 (DRC)"), self.report_drc());
        add("order", i18n::tr("発注前のチェック"), self.report_order());
        add("advice", i18n::tr("ノイズと割れの点検"), self.report_advice());
        if let Some(b) = self.report_heat() {
            add("heat", i18n::tr("基板の熱の地図 (目安)"), b);
        }
        out
    }

    fn report_pictures(&self) -> String {
        let b = &self.board;
        let span = |f: fn(&Point) -> f64| {
            let (lo, hi) = b.outline.iter().map(f).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
            (hi - lo).max(0.0)
        };
        let mut html = paragraph(&i18n::trf!("外形 {:.1} × {:.1} mm、部品 {} 個", span(|p| p.x), span(|p| p.y), b.parts.len()));
        for (side, name) in [(Side::Top, i18n::tr("表")), (Side::Bottom, i18n::tr("裏 (裏返して見たところ)"))] {
            if let Ok(svg) = pcb_core::svg::board_svg(b, &pcb_core::svg::SvgOpts { side, silk: true }) {
                // (a file of its own starts with an XML line, which has no place inside a page)
                let svg = svg.find("<svg").map_or(svg.as_str(), |i| &svg[i..]);
                html += &format!("<h3>{}</h3><figure>{svg}</figure>", escape(name));
            }
        }
        html
    }

    /// The layers from the top, and the least sizes the board is drawn to.
    fn report_making(&self) -> Body {
        let (b, r) = (&self.board, &self.board.rules);
        let mut html = String::new();
        let n = b.inner_layers as usize + 2;
        match b.layer_table() {
            Some(t) => {
                let mut rows = vec![];
                for (k, c) in t.copper.iter().enumerate() {
                    let side = if k == 0 { Side::Top } else if k + 1 == t.copper.len() { Side::Bottom } else { Side::Inner(k as u8) };
                    rows.push(vec![escape(&i18n::tr_dyn(&side.label())), escape(&format!("{} {} µm{}", i18n::tr("銅"), c.um, if c.plane { i18n::tr(" (ベタの層)") } else { "" }))]);
                    if let Some(d) = t.dielectric.get(k) {
                        rows.push(vec!["　".into(), escape(&format!("{} {} mm (εr {})", if d.prepreg { i18n::tr("プリプレグ") } else { i18n::tr("コア") }, d.mm, d.er))]);
                    }
                }
                html += &paragraph(&i18n::trf!("銅 {} 層、厚さ {} mm", n, format!("{:.2}", t.total_mm())));
                html += &table(&[i18n::tr("層"), i18n::tr("材料と厚さ")], &rows);
            }
            None => html += &paragraph(&i18n::trf!("銅 {} 層。層ごとの厚さの表は決めていません (厚さ {} mm として計算)", n, b.thickness_mm())),
        }
        let least = |f: &mut dyn Iterator<Item = f64>| f.reduce(f64::min).map_or("—".to_string(), |v| format!("{v:.3} mm"));
        let mm = |v: f64| format!("{v} mm");
        let rows = [
            (i18n::tr("線幅"), mm(r.min_track_width), least(&mut b.tracks.iter().map(|t| t.width))),
            (i18n::tr("銅どうしの間隔"), mm(r.min_clearance), "—".into()),
            (i18n::tr("銅から基板の端まで"), mm(r.edge_clearance), "—".into()),
            (i18n::tr("ビアの穴"), mm(r.min_drill), least(&mut b.vias.iter().map(|v| v.drill))),
            (i18n::tr("ビアの銅の輪"), mm(r.min_annular_ring), least(&mut b.vias.iter().map(|v| (v.diameter - v.drill) / 2.0))),
            (i18n::tr("ビアの穴どうしの間"), mm(r.via_hole_gap), "—".into()),
            (i18n::tr("部品の穴・ネジ穴との間"), mm(r.pad_hole_gap), "—".into()),
        ];
        html += &format!("<h3>{}</h3>", escape(i18n::tr("設計ルール")));
        html += &table(&[i18n::tr("項目"), i18n::tr("ルールの下限"), i18n::tr("この基板でいちばん小さい所")], &rows.map(|(a, b, c)| vec![escape(a), escape(&b), escape(&c)]));
        if !b.class_gaps.is_empty() {
            let rows: Vec<Vec<String>> = b.class_gaps.iter().map(|g| vec![escape(&g.a), escape(&g.b), escape(&mm(g.clearance))]).collect();
            html += &format!("<h3>{}</h3>", escape(i18n::tr("ネットクラスどうしの間隔")));
            html += &table(&[i18n::tr("クラス"), i18n::tr("相手のクラス"), i18n::tr("間隔")], &rows);
        }
        html.into()
    }

    /// The nets with a declared current: the width it needs and the thinnest track there is.
    fn report_widths(&self) -> Option<Body> {
        let mut v = pcb_core::current::net_widths(&self.board, &pcb_core::drc::connectivity(&self.board), &pcb_core::current::CopperSpec::default());
        if v.is_empty() {
            return None;
        }
        v.sort_by(|a, b| b.amps.total_cmp(&a.amps));
        let thin = v.iter().filter(|w| w.too_thin()).count();
        let rows: Vec<Vec<String>> = v
            .iter()
            .take(LISTED)
            .map(|w| {
                let now = w.thinnest.map_or(escape(i18n::tr("配線なし (ベタだけか、まだ)")), |t| judged(Some(!w.too_thin()), &format!("{t:.2} mm")));
                vec![escape(&w.net), format!("{:.3} A", w.amps), format!("{:.2} mm", pcb_core::current::round_up_width(w.needed)), now]
            })
            .collect();
        let mut html = paragraph(i18n::tr("電流の決まっているネットだけ。要る線幅は、銅箔 35 µm・温度上昇 10 ℃ の外層 (IPC-2221) の目安です。"));
        html += &table(&[i18n::tr("ネット"), i18n::tr("電流"), i18n::tr("要る線幅"), i18n::tr("いちばん細い配線")], &rows);
        if v.len() > LISTED {
            html += &paragraph(&i18n::trf!("ほか {} 本", v.len() - LISTED));
        }
        let words = if thin == 0 { i18n::trf!("電流の決まっている {} 本に、細すぎる配線はありません", v.len()) } else { i18n::trf!("細すぎるネット {} 本", thin) };
        Some(Body::from(html).says(Some(thin == 0), words))
    }

    /// The requirements table against the copper and the places of the parts.
    fn report_board_requirements(&self) -> Option<Body> {
        let r = pcb_core::requirements::check(&self.board);
        if r.checked == 0 && r.findings.is_empty() && r.waived.is_empty() && r.missing.is_empty() {
            return None;
        }
        let n = r.findings.len();
        let head = if n == 0 { i18n::trf!("調べた {} 件は、どれも守れています", r.checked) } else { i18n::trf!("守れていないもの {} 件", n) };
        let mut html = format!("<p>{}</p>", judged(Some(n == 0), &head));
        let mut part = |title: &str, rows: Vec<String>| {
            if !rows.is_empty() {
                html += &format!("<h3>{}</h3>{}", escape(title), list(&rows));
            }
        };
        part(i18n::tr("守れていないもの"), r.findings.iter().map(|f| escape(&i18n::tr_dyn(&f.message))).collect());
        part(i18n::tr("承知した例外"), r.waived.iter().map(|(f, why)| escape(&i18n::trf!("{} — 理由: {}", i18n::tr_dyn(&f.message), if why.trim().is_empty() { "—" } else { why }))).collect());
        part(i18n::tr("基板に無い名前 (調べていません)"), r.missing.iter().map(|m| escape(m)).collect());
        Some(Body::from(html).says(Some(n == 0), head))
    }

    /// What the board may get away with (`advice_ui.rs`), the reason once for each kind.
    fn report_advice(&mut self) -> Body {
        let found = self.advice_now().to_vec();
        if found.is_empty() {
            let none = i18n::tr("気になる所は見つかりませんでした");
            return Body::from(paragraph(none)).says(Some(true), none.into());
        }
        let head = i18n::trf!("気になる所 {} 件", found.len());
        let mut kinds: Vec<&str> = found.iter().map(|a| a.kind).collect();
        kinds.dedup();
        let rows: Vec<Vec<String>> = kinds
            .iter()
            .map(|k| {
                let of: Vec<&pcb_core::advice::Advice> = found.iter().filter(|a| a.kind == *k).collect();
                let what: Vec<String> = of.iter().map(|a| escape(&format!("{} ({:.1}, {:.1})", i18n::tr_dyn(&a.what), a.at.x, a.at.y))).collect();
                vec![escape(i18n::tr(of[0].topic.label())), what.join("<br>"), escape(&i18n::tr_dyn(of[0].why)), escape(&i18n::tr_dyn(of[0].fix))]
            })
            .collect();
        let html = paragraph(i18n::tr("動くけれど、あとで困りやすい所です。発注は止めません。")) + &table(&[i18n::tr("種類"), i18n::tr("どこで"), i18n::tr("なぜ"), i18n::tr("直し方")], &rows);
        Body::from(html).says(None, head)
    }

    /// The checks of the order window, made now.
    fn report_order(&self) -> Body {
        let fab = self.selected_fab();
        let mut checks = pcb_core::fab::preflight(&self.board, fab);
        if let Some((blocking, summary)) = &self.order.sync {
            checks.insert(0, pcb_core::fab::schematic_sync_check(summary, *blocking));
        }
        let count = |l: Level| checks.iter().filter(|c| c.level == l).count();
        let (errors, warnings) = (count(Level::Error), count(Level::Warn));
        let head = if errors + warnings == 0 { i18n::tr("止まる所はありません").to_string() } else { i18n::trf!("直さないと発注できない所 {} 件、確かめる所 {} 件", errors, warnings) };
        let mut html = format!("<p>{}</p>", judged(Some(errors == 0), &head));
        html += &paragraph(&fab.map_or(i18n::tr("発注先は選んでいません (どこでも通りやすい値で調べています)").to_string(), |f| i18n::trf!("発注先: {}", i18n::tr(f.name))));
        let rows: Vec<Vec<String>> = checks
            .iter()
            .map(|c| {
                let level = match c.level {
                    Level::Error => judged(Some(false), i18n::tr("直す")),
                    Level::Warn => escape(i18n::tr("確かめる")),
                    Level::Info => escape(i18n::tr("参考")),
                    Level::Ok => judged(Some(true), i18n::tr("よし")),
                };
                vec![level, escape(&i18n::tr_dyn(&c.title)), if c.level == Level::Ok { String::new() } else { escape(&i18n::tr_dyn(&c.detail)) }]
            })
            .collect();
        html += &table(&[i18n::tr("結果"), i18n::tr("項目"), i18n::tr("説明")], &rows);
        Body::from(html).says(Some(errors == 0), head)
    }

    fn report_drc(&mut self) -> Body {
        // checked now, with the list on the screen left as it is
        let shown = (std::mem::take(&mut self.violations), self.drc_ran, self.status.clone());
        self.run_drc();
        let found = std::mem::replace(&mut self.violations, shown.0);
        (self.drc_ran, self.status) = (shown.1, shown.2);
        let n = found.len();
        let words = if n == 0 { i18n::tr("違反はありません").to_string() } else { i18n::trf!("違反 {n} 件") };
        let head = judged(Some(n == 0), &words);
        let mut rows: Vec<String> = found.iter().take(LISTED).map(|v| escape(&format!("{} ({:.1}, {:.1})", i18n::tr_dyn(&v.message), v.at.x, v.at.y))).collect();
        if n > LISTED {
            rows.push(escape(&i18n::trf!("ほか {} 件", n - LISTED)));
        }
        let mut html = format!("<p>{head}</p>{}", if rows.is_empty() { String::new() } else { list(&rows) });
        if !self.board.accepted.is_empty() {
            let kept: Vec<String> = self.board.accepted.iter().map(|a| escape(&i18n::trf!("{} — 理由: {}", i18n::tr_dyn(&a.message), a.note))).collect();
            html += &format!("<h3>{}</h3>{}", escape(i18n::tr("承知した指摘")), list(&kept));
        }
        Body::from(html).says(Some(n == 0), words)
    }

    fn report_heat(&self) -> Option<Body> {
        let m = self.thermal.result.as_ref()?.as_ref().ok()?;
        let (hot, at) = m.hottest();
        let mut html = paragraph(&i18n::trf!("いちばん熱いのは ({:.1}, {:.1}) の {:.1} ℃ (周囲 {:.0} ℃)", at.x, at.y, hot, m.ambient_c));
        // the top layer's cells, runs of the same colour as one box
        let g = &m.grid;
        let cells = m.temp.first()?;
        let scale = |t: f64| (((t - m.ambient_c) / (hot - m.ambient_c).max(1e-6)).clamp(0.0, 1.0) * 24.0).round() as i32;
        let mut boxes = String::new();
        for j in 0..g.h {
            let row = &cells[j * g.w..(j + 1) * g.w];
            let mut i = 0;
            while i < g.w {
                let level = row[i].is_finite().then(|| scale(row[i]));
                let n = row[i..].iter().take_while(|t| t.is_finite().then(|| scale(**t)) == level).count();
                if let Some(l) = level {
                    let [r, gg, b] = view3d::heat_color(l as f64 / 24.0);
                    boxes += &format!("<rect x=\"{i}\" y=\"{}\" width=\"{n}\" height=\"1.03\" fill=\"#{r:02x}{gg:02x}{b:02x}\"/>", g.h - 1 - j);
                }
                i += n;
            }
        }
        html += &format!("<figure><svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" width=\"600\">{boxes}</svg><figcaption>{}</figcaption></figure>", g.w, g.h, escape(&i18n::trf!("表の銅の温度。暗い色 {:.0} ℃ から明るい色 {:.0} ℃", m.ambient_c, hot)));
        let mut parts: Vec<_> = m.parts.iter().collect();
        parts.sort_by(|a, b| b.junction.total_cmp(&a.junction));
        let rows: Vec<Vec<String>> = parts.iter().take(LISTED).map(|p| vec![escape(&p.refdes), format!("{:.2} W", p.power), format!("{:.0} ℃", p.junction), format!("{:.0} ℃", p.pad_max)]).collect();
        html += &table(&[i18n::tr("部品"), i18n::tr("発熱"), i18n::tr("接合部"), i18n::tr("パッド")], &rows);
        Some(Body::from(html).says(None, i18n::trf!("いちばん熱い所 {} ℃ (周囲 {} ℃)", format!("{hot:.0}"), format!("{:.0}", m.ambient_c))))
    }
}
