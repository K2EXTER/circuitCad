//! The board's sections of the design report (`crate::report`): its pictures, the rule check and the heat map.

use super::*;
use crate::report::{escape, judged, list, paragraph, table, Section};
use pcb_core::Side;

/// The findings listed; the rest are counted.
const LISTED: usize = 30;

impl BoardEditor {
    pub(crate) fn report_sections(&mut self) -> Vec<Section> {
        let mut out = vec![];
        if self.board.parts.is_empty() && self.board.tracks.is_empty() {
            return out;
        }
        let mut add = |key: &'static str, title: &str, html: String| out.push(Section { key, title: title.to_string(), html, stale: false });
        add("board", i18n::tr("基板"), self.report_pictures());
        add("drc", i18n::tr("基板の点検 (DRC)"), self.report_drc());
        if let Some(h) = self.report_heat() {
            add("heat", i18n::tr("基板の熱の地図 (目安)"), h);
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

    fn report_drc(&mut self) -> String {
        // checked now, with the list on the screen left as it is
        let shown = (std::mem::take(&mut self.violations), self.drc_ran, self.status.clone());
        self.run_drc();
        let found = std::mem::replace(&mut self.violations, shown.0);
        (self.drc_ran, self.status) = (shown.1, shown.2);
        let n = found.len();
        let head = judged(Some(n == 0), &if n == 0 { i18n::tr("違反はありません").to_string() } else { i18n::trf!("違反 {n} 件") });
        let mut rows: Vec<String> = found.iter().take(LISTED).map(|v| escape(&format!("{} ({:.1}, {:.1})", i18n::tr_dyn(&v.message), v.at.x, v.at.y))).collect();
        if n > LISTED {
            rows.push(escape(&i18n::trf!("ほか {} 件", n - LISTED)));
        }
        format!("<p>{head}</p>{}", if rows.is_empty() { String::new() } else { list(&rows) })
    }

    fn report_heat(&self) -> Option<String> {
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
        Some(html)
    }
}
