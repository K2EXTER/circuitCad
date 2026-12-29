//! The power derating curves of a data sheet ("Power Dissipation vs. Ambient Temperature"): flat up to a temperature, then a
//! straight line down to nothing. The line's slope is one over the thermal resistance the maker rates the part by, and its two
//! ends are the temperature the power starts to fall from and the highest junction temperature. For a part whose sheet draws
//! the derating but does not write it as "Derate above 25°C 2.8 mW/°C" (候補 Q2).

use crate::figures::Figure;
use crate::text::{Rect, Word, normalize};
use crate::thermal::{ThermalRow, To};

/// A derating curve read off a plot (temperatures in °C, powers in W).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Derating {
    /// The slope's inverse (K/W).
    pub k_per_w: f64,
    /// The power of the flat part, and the temperature the line leaves it at (None: the flat part was not read).
    pub flat: Option<(f64, f64)>,
    /// The first point as read (its power and temperature), the upper end of the falling part: where it starts, when the flat part was lost on a line of the grid.
    pub start: (f64, f64),
    /// Where the line reaches 0 W: the highest junction temperature it is drawn for.
    pub zero_at: f64,
}

/// The farthest a point of the falling part may be from the straight line, in parts of the highest power.
const STRAIGHT: f64 = 0.03;

/// A derating read from a curve's points. None for anything that is not flat and then straight down.
pub fn fit(points: &[(f64, f64)]) -> Option<Derating> {
    let mut p: Vec<(f64, f64)> = points.iter().copied().filter(|v| v.0.is_finite() && v.1.is_finite()).collect();
    p.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (first, last) = (*p.first()?, *p.last()?);
    // a curve taken from the page's lines has a point per corner: some between them, a degree apart
    let mut dense = vec![first];
    for w in p.windows(2) {
        let n = (w[1].0 - w[0].0).ceil().max(1.0) as usize;
        dense.extend((1..=n).map(|i| (w[0].0 + (w[1].0 - w[0].0) * i as f64 / n as f64, w[0].1 + (w[1].1 - w[0].1) * i as f64 / n as f64)));
    }
    let top = dense.iter().map(|v| v.1).fold(0.0, f64::max);
    if top <= 0.0 || first.0 < -80.0 || last.0 > 260.0 {
        return None;
    }
    // the falling part, clear of both corners (and of a drop straight down at the highest temperature)
    let fall: Vec<(f64, f64)> = dense.iter().copied().filter(|v| v.1 < 0.85 * top && v.1 > 0.2 * top).collect();
    if fall.len() < 5 || fall[fall.len() - 1].0 - fall[0].0 < 5.0 {
        return None;
    }
    let n = fall.len() as f64;
    let (mx, my) = (fall.iter().map(|v| v.0).sum::<f64>() / n, fall.iter().map(|v| v.1).sum::<f64>() / n);
    let slope = fall.iter().map(|v| (v.0 - mx) * (v.1 - my)).sum::<f64>() / fall.iter().map(|v| (v.0 - mx).powi(2)).sum::<f64>();
    if slope >= 0.0 {
        return None;
    }
    let line = |t: f64| my + slope * (t - mx);
    if fall.iter().any(|v| (v.1 - line(v.0)).abs() > STRAIGHT * top) {
        return None;
    }
    let zero_at = mx - my / slope;
    if !(60.0..=260.0).contains(&zero_at) {
        return None;
    }
    // before the line: flat, or not there (the falling part alone was drawn as a line of its own)
    let before: Vec<f64> = dense.iter().filter(|v| v.0 < fall[0].0 && line(v.0) > 1.05 * top).map(|v| v.1).collect();
    if before.iter().any(|y| *y < (1.0 - 2.0 * STRAIGHT) * top) {
        return None;
    }
    let flat = (before.len() >= 3).then(|| {
        let mut b = before.clone();
        b.sort_by(f64::total_cmp);
        let power = b[b.len() / 2];
        (power, mx + (power - my) / slope)
    });
    Some(Derating { k_per_w: -1.0 / slope, flat, start: (first.1, first.0), zero_at })
}

/// Whether a caption is of a power's derating with the temperature: not one pulse's, not a current's, not against the output
/// power or the copper's size.
fn is_derating(caption: &str) -> bool {
    let t = normalize(caption);
    let has = |keys: &[&str]| keys.iter().any(|k| t.contains(k));
    has(&["dissipation", "dissiption", "power derating", "derating curve", "許容損失", "全損失", "電力軽減", "電力低減"]) && !has(&["pulse", "current", "output power", "copper", "thermal resistance", "percent", "relative", "電流"])
}

/// What the temperature of the axis is of, from the caption, else from the words under the plot.
fn to_of(caption: &str, under: &str) -> To {
    let has = |t: &str, keys: &[&str]| keys.iter().any(|k| t.contains(k));
    for t in [normalize(caption), normalize(under)] {
        if has(&t, &["ambient", "周囲", "tamb"]) {
            return To::Ambient;
        }
        if has(&t, &["case", "ケース"]) {
            return To::Case;
        }
        if has(&t, &["lead", "terminal", "端子"]) {
            return To::Lead;
        }
    }
    To::Ambient
}

/// The unit the words beside the vertical axis say, in watts ("(mW)", "- mW", "POWER DISSIPATION (W)"). None without one: a
/// figure of 250 could be milliwatts or per cent.
fn watts_beside(words: &[Word], plot: Rect) -> Option<f64> {
    let beside: Vec<&Word> = words.iter().filter(|w| w.rect.x1 <= plot.x0 + 2.0 && w.rect.x1 > plot.x0 - 60.0 && w.rect.y1 > plot.y0 - 25.0 && w.rect.y0 < plot.y1 + 5.0).collect();
    // a title up the page printed a letter a word: each column read upwards
    let mut col: Vec<(f32, Vec<&Word>)> = vec![];
    let (letters, whole): (Vec<&Word>, Vec<&Word>) = beside.into_iter().partition(|w| w.text.chars().count() == 1);
    for w in letters {
        let x = (w.rect.x0 + w.rect.x1) / 2.0;
        match col.iter_mut().find(|c| (c.0 - x).abs() < 2.5) {
            Some(c) => c.1.push(w),
            None => col.push((x, vec![w])),
        }
    }
    let mut texts: Vec<String> = whole.iter().map(|w| w.text.clone()).collect();
    texts.extend(col.into_iter().map(|(_, mut c)| {
        c.sort_by(|a, b| b.rect.y0.total_cmp(&a.rect.y0));
        c.iter().map(|w| w.text.as_str()).collect::<String>()
    }));
    let says = |units: &[&str]| texts.iter().any(|t| t.split(|c: char| !c.is_alphanumeric()).any(|t| units.contains(&t)));
    // (milliwatts first: the "W" of a "m" "W" printed apart is not watts)
    if says(&["mW"]) {
        Some(1e-3)
    } else {
        says(&["W", "watts", "Watts", "WATTS"]).then_some(1.0)
    }
}

impl crate::Datasheet {
    /// The power derating curves drawn in the sheet, as rows like the ones of a written derating. A plot with several of them
    /// (a curve per heat sink) gives none: which is the part's is not in the picture. Draws the pages it reads.
    pub fn derating_curves(&self) -> Vec<ThermalRow> {
        let mut out: Vec<ThermalRow> = vec![];
        for f in self.figures().iter().filter(|f| is_derating(&f.caption)) {
            if let Some((to, d)) = self.derating_of(f) {
                // a line that starts inside the plot starts where the flat part ends
                let (p, t) = d.flat.unwrap_or(d.start);
                let lost = if d.flat.is_none() { " (平らな所は読めず、斜めの線の始まり)" } else { "" };
                let row = ThermalRow {
                    page: f.page,
                    to,
                    k_per_w: d.k_per_w,
                    text: format!("図「{}」: {p:.3} W、{t:.0} °C{lost} から下がり、{:.0} °C で 0 W", f.caption.trim(), d.zero_at),
                    from_derating: true,
                    derate_from: Some(t.round()),
                    columns: 1,
                    per_package: false,
                    cells: vec![],
                };
                // (one graph under two captions, "Fig.2 Collector Power" and its second line)
                if !out.iter().any(|o| o.page == row.page && o.to == row.to && (o.k_per_w / row.k_per_w - 1.0).abs() < 0.01) {
                    out.push(row);
                }
            }
        }
        out
    }

    fn derating_of(&self, f: &Figure) -> Option<(To, Derating)> {
        let axes = self.figure_axes(f)?;
        if axes.x.log || axes.y.log {
            return None;
        }
        let ends = |t: &[(f32, String)]| t.iter().map(|v| v.0).fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v), a.1.max(v)));
        let ((x0, x1), (y0, y1)) = (ends(&axes.x.ticks), ends(&axes.y.ticks));
        let ticks = Rect { x0, y0, x1, y1 };
        let words = self.words_with_drawn(f.page, f.area);
        // (a prefix the axis's reading found, by the OCR for a drawn title, is the unit's: the caption says it is a power)
        let unit = if axes.y.prefix == 1.0 { watts_beside(&words, ticks)? } else { axes.y.prefix };
        // the plot alone, clear of its neighbour, and the tick labels moved onto their lines of the grid
        let mut near = f.clone();
        near.area = Rect { x0: x0 - 15.0, y0: y0 - 15.0, x1: x1 + 15.0, y1: y1 + 15.0 };
        let mut axes = self.axes_on_grid(&near, axes).0;
        axes.y.prefix = unit;
        let img = self.render(f.page, 4.0).ok()?;
        let k = img.width as f32 / self.page_size(f.page)?.0;
        // the frame, or where the tick labels say the plot is (a frame not drawn, or a pale one)
        let frame = crate::plot_read::plot_frame(&img, k, near.area).unwrap_or(ticks);
        let plot = crate::plot_curves::read_plot_lines(&img, k, frame, self.words(f.page), Some(&axes), crate::graph::Colour::Any, &self.vector_curves(f.page, frame));
        let fits: Vec<Derating> = plot.curves.iter().filter_map(|c| fit(&c.values)).collect();
        let &[d] = &fits[..] else { return None };
        let under: String = words.iter().filter(|w| w.rect.y0 > y1 && w.rect.y0 < y1 + 45.0 && w.rect.x1 > x0 && w.rect.x0 < x1).map(|w| format!("{} ", w.text)).collect();
        Some((to_of(&f.caption, &under), d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_and_a_straight_fall_give_the_resistance_and_both_ends() {
        // 350 mW to 25 °C, nothing at 150 °C: 2.8 mW/K (MMBF5457)
        let d = fit(&[(0.0, 0.35), (25.0, 0.35), (150.0, 0.0)]).unwrap();
        assert!((d.k_per_w - 357.14).abs() < 0.5 && (d.zero_at - 150.0).abs() < 0.2, "{d:?}");
        let (p, t) = d.flat.unwrap();
        assert!((p - 0.35).abs() < 1e-6 && (t - 25.0).abs() < 0.2, "{d:?}");
        // cut off at 110 °C, straight down (an optocoupler): the line goes on to where it would end
        let d = fit(&[(-55.0, 0.15), (25.0, 0.15), (110.0, 0.02), (110.0, 0.0)]).unwrap();
        assert!((d.k_per_w - 85.0 / 0.13).abs() < 1.0, "{d:?}");
        // the falling part alone
        let d = fit(&[(100.0, 0.07), (110.0, 0.032)]).unwrap();
        assert!((d.k_per_w - 263.2).abs() < 1.0 && d.flat.is_none(), "{d:?}");
    }

    #[test]
    fn other_curves_give_nothing() {
        assert_eq!(fit(&[(0.0, 0.1), (100.0, 0.5)]), None, "rising");
        assert_eq!(fit(&(0..150).map(|t| (t as f64, 10.0 * (-t as f64 / 40.0).exp())).collect::<Vec<_>>()), None, "bent");
        assert_eq!(fit(&[(0.0, 1.0), (1000.0, 0.0)]), None, "not a temperature");
        assert_eq!(fit(&[(0.0, 0.5), (40.0, 1.0), (60.0, 1.0), (150.0, 0.0)]), None, "rises first");
        assert!(is_derating("Fig. 1 - Admissible Power Dissipation vs. Ambient Temperature"));
        assert!(!is_derating("Figure 10. Single Pulse Maximum Power Dissipation") && !is_derating("Fig. 1 - Forward Current Derating Curve"));
        assert!(!is_derating("Figure 6-7. Device Dissipation vs Output Power"));
    }

    /// The sheets at hand (`microohm-meter/`, not in the repository), against the numbers printed in them.
    #[test]
    #[ignore]
    fn drawn_deratings_agree_with_the_printed_ones() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter");
        // MMBF5457: "derate above 25 °C 2.8 mW/°C"; 4N35: 3.8 mW/°C above 100 °C (the LED)
        for (f, want, from) in [("mmbf5457-d.pdf", 357.1, Some(25.0)), ("4n35-d.pdf", 263.2, Some(100.0)), ("1n4728a.pdf", 115.4, Some(25.0)), ("LTV-8X7.pdf", 653.8, Some(25.0)), ("bat42.pdf", 290.0, Some(67.0))] {
            let Ok(ds) = crate::Datasheet::open_file(&dir.join(f)) else { continue };
            let r = ds.derating_curves().into_iter().next().unwrap_or_else(|| panic!("{f}"));
            assert!((r.k_per_w / want - 1.0).abs() < 0.03, "{f}: {r:?}");
            if let Some(t) = from {
                assert!((r.derate_from.unwrap() - t).abs() <= 2.0, "{f}: {r:?}");
            }
        }
    }
}
