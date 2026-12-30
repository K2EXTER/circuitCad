//! The captions of a data sheet's graphs ("Figure 9. DC Current Gain", "Fig. 3 - Reverse Light Current vs. Irradiance")
//! and which curve of a part each graph shows, so that a field of the part form can be taken to its graph.

use crate::text::{Rect, Word, normalize};

/// A curve the part form reads off a graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    /// Forward current against forward voltage (a diode, an LED).
    Forward,
    /// Capacitance against reverse voltage.
    Capacitance,
    /// A transistor's DC current gain (hFE) against collector current.
    DcGain,
    VbeOn,
    VbeSat,
    VceSat,
    /// Transient thermal impedance against pulse time.
    ThermalImpedance,
    /// An optocoupler's current transfer ratio against forward current.
    Ctr,
    /// A photodiode's light current against irradiance.
    LightCurrent,
    /// A regulator's dropout voltage against its output (load) current.
    Dropout,
    /// Ripple rejection (PSRR) against frequency.
    Ripple,
    /// Output (or input-referred) noise spectral density against frequency.
    NoiseDensity,
    /// A power inductor's inductance against its DC current (the saturation).
    Inductance,
}

/// A graph's caption on a page.
#[derive(Clone, Debug)]
pub struct Figure {
    pub page: usize,
    /// Where the caption is (its first line).
    pub rect: Rect,
    /// The caption as printed, a second line joined when the first breaks off ("… vs. Forward" / "Current").
    pub caption: String,
    pub curves: Vec<Curve>,
    /// Where the graph itself likely is (above or below the caption, as the maker places them; `place_graphs`), to
    /// bring the graph into view rather than its caption.
    pub area: Rect,
    /// The area on the other side of the caption.
    other: Rect,
    /// Numbers printed in the caption's column above and below it (tick labels of a graph).
    numbers: (usize, usize),
}

impl Figure {
    /// A plot found by its frame (`plot_read::page_frames`), without a caption of its own: its title is the text nearest above the
    /// frame (or, with none, below its tick labels), and its area the frame with room for the tick labels.
    pub fn of_frame(page: usize, frame: Rect, words: &[Word]) -> Figure {
        let near = |y0: f32, y1: f32| {
            let mut w: Vec<&Word> = words.iter().filter(|w| w.rect.y0 >= y0 && w.rect.y1 <= y1 && w.rect.x1 > frame.x0 - 40.0 && w.rect.x0 < frame.x1 + 20.0).collect();
            w.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
            w.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
        };
        let has_words = |t: &String| t.chars().filter(|c| c.is_alphabetic()).count() > 3;
        let caption = [near(frame.y0 - 16.0, frame.y0 - 1.0), near(frame.y0 - 28.0, frame.y0 - 12.0), near(frame.y1 + 12.0, frame.y1 + 30.0), near(frame.y1 + 26.0, frame.y1 + 44.0)].into_iter().find(has_words).unwrap_or_default();
        let area = Rect { x0: frame.x0 - 50.0, y0: frame.y0 - 8.0, x1: frame.x1 + 14.0, y1: frame.y1 + 24.0 };
        let curves = curves(&caption);
        Figure { page, rect: Rect { x0: frame.x0, y0: area.y1, x1: frame.x1, y1: area.y1 + 8.0 }, caption, curves, area, other: area, numbers: (0, 0) }
    }
}

/// How far a graph reaches from its caption (points).
const GRAPH_REACH: f32 = 230.0;

/// The areas above and below a caption, and how many numbers are in each.
fn sides(words: &[Word], caption: Rect) -> (Rect, Rect, (usize, usize)) {
    let (x0, x1) = (caption.x0 - 60.0, caption.x1.max(caption.x0 + 200.0) + 60.0);
    let above = Rect { x0, y0: caption.y0 - GRAPH_REACH, x1, y1: caption.y1 };
    let below = Rect { x0, y0: caption.y0, x1, y1: caption.y1 + GRAPH_REACH };
    let numbers = |y0: f32, y1: f32| {
        words
            .iter()
            .filter(|w| {
                let (cx, cy) = ((w.rect.x0 + w.rect.x1) / 2.0, (w.rect.y0 + w.rect.y1) / 2.0);
                cx > x0 && cx < x1 && cy > y0 && cy < y1
            })
            .flat_map(|w| w.tokens())
            .filter(|t| crate::graph::tick_value(t).is_some())
            .count()
    };
    (above, below, (numbers(above.y0, caption.y0), numbers(caption.y1, below.y1)))
}

/// A graph taller than `GRAPH_REACH` (Würth's half-page graphs, 370 points from title to the current axis): the area goes
/// on down while numbers (tick labels) keep coming within 60 points of each other, in the area's columns.
fn grow_down(words: &[Word], area: Rect) -> Rect {
    let mut ys: Vec<f32> = words
        .iter()
        .filter(|w| {
            let cx = (w.rect.x0 + w.rect.x1) / 2.0;
            cx > area.x0 && cx < area.x1 && w.rect.y0 > area.y0 && w.tokens().any(|t| crate::graph::tick_value(t).is_some())
        })
        .map(|w| (w.rect.y0 + w.rect.y1) / 2.0)
        .collect();
    ys.sort_by(|a, b| a.total_cmp(b));
    let mut bottom = area.y1;
    for y in ys {
        if y <= bottom {
            continue;
        }
        if y - bottom > 60.0 {
            break;
        }
        bottom = y + 10.0;
    }
    Rect { y1: bottom.max(area.y1), ..area }
}

/// Puts each graph's area on the side of its caption the maker uses: the topmost caption of a page has a graph on
/// its side only (above it there is only the page's header), so the pages' topmost captions vote. Without tick labels
/// as text (drawn as lines) there is no vote, and the graphs stay above, as most makers place them.
pub fn place_graphs(figures: &mut [Figure]) {
    let mut pages: Vec<usize> = figures.iter().map(|f| f.page).collect();
    pages.dedup();
    let (mut above, mut below) = (0, 0);
    for p in pages {
        if let Some(top) = figures.iter().filter(|f| f.page == p).min_by(|a, b| a.rect.y0.total_cmp(&b.rect.y0)) {
            match top.numbers {
                (a, _) if a >= 3 => above += 1,
                (_, b) if b >= 3 => below += 1,
                _ => {}
            }
        }
    }
    if below > above {
        for f in figures {
            std::mem::swap(&mut f.area, &mut f.other);
        }
    }
}

/// Starts a caption: "Fig.", "Fig", "Figure", "Fig.7", "図1" (not "Figures", nor "Noise Figure" in a table).
fn starts_caption(w: &Word, next: Option<&&Word>) -> bool {
    let t = normalize(&w.text);
    let rest = if let Some(r) = t.strip_prefix("figure") {
        r
    } else if let Some(r) = t.strip_prefix("fig") {
        r
    } else if let Some(r) = t.strip_prefix('図') {
        r
    } else {
        return false;
    };
    let rest = rest.trim_start_matches('.');
    if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return true;
    }
    // the number is the next word ("Figure 7.", "Fig. 3")
    rest.is_empty() && next.is_some_and(|n| n.text.chars().next().is_some_and(|c| c.is_ascii_digit()))
}

/// The words of a page in lines (by baseline), each left to right.
pub(crate) fn lines(words: &[Word]) -> Vec<Vec<&Word>> {
    let mut sorted: Vec<&Word> = words.iter().collect();
    sorted.sort_by(|a, b| a.baseline().total_cmp(&b.baseline()).then(a.rect.x0.total_cmp(&b.rect.x0)));
    let mut out: Vec<Vec<&Word>> = vec![];
    for w in sorted {
        match out.last_mut() {
            Some(l) if (l[0].baseline() - w.baseline()).abs() < 2.0 => l.push(w),
            _ => out.push(vec![w]),
        }
    }
    for l in &mut out {
        l.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
    }
    out
}

/// A word as a plain lower case word without the punctuation around it.
fn plain(w: &str) -> String {
    normalize(w).trim_matches(|c: char| !c.is_alphanumeric()).to_string()
}

/// The caption's text breaks off and goes on on the next line: it ends on a joining word, or has a "vs." with at most
/// one word after it; or the next line has "vs." among its first three words.
fn runs_on(text: &[&str], next: &[&str]) -> bool {
    let words: Vec<String> = text.iter().map(|t| plain(t)).filter(|t| !t.is_empty()).collect();
    let Some(last) = words.last() else { return false };
    if ["vs", "versus", "with", "of", "and", "to", "on", "for"].contains(&last.as_str()) {
        return true;
    }
    if let Some(i) = words.iter().rposition(|w| w == "vs" || w == "versus") {
        return words.len() - i - 1 <= 1;
    }
    // the next line starts with "vs.", or has it among its first words ("Power Supply Ripple" / "Rejection vs. Frequency",
    // Microchip's MCP1700)
    next.iter().take(3).any(|f| ["vs", "versus"].contains(&plain(f).as_str()))
}

/// The graph captions of a page.
pub fn figures(page: usize, words: &[Word]) -> Vec<Figure> {
    let lines = lines(words);
    let mut out = vec![];
    for (li, line) in lines.iter().enumerate() {
        // where captions start on the line: the first word, or after a wide gap (two graphs side by side)
        let starts: Vec<usize> = (0..line.len())
            .filter(|&i| {
                let gap_before = i == 0 || line[i].rect.x0 - line[i - 1].rect.x1 > 2.0 * line[i].em().max(4.0);
                gap_before && starts_caption(line[i], line.get(i + 1))
            })
            .collect();
        for (k, &s) in starts.iter().enumerate() {
            let end = starts.get(k + 1).copied().unwrap_or(line.len());
            let own = &line[s..end];
            // a sentence that starts with a figure's name ("Figure 7-1 shows the typical application circuit …")
            if own.len() > 14 {
                continue;
            }
            // a caption is cut at a gap of 3 em between its words (another column's text goes on on the line); TI's
            // 「図 7-1 を参照」 (see) and 「図 9-1 に示す」 (shown in) are references
            let em0 = own[0].em().max(4.0);
            let cut = own.windows(2).position(|w| w[1].rect.x0 - w[0].rect.x1 > 3.0 * em0).map_or(own.len(), |i| i + 1);
            if own[..cut].iter().any(|w| w.text.contains("参照") || w.text.contains("に示す")) {
                continue;
            }
            let own = &own[..cut];
            let em = own[0].em().max(4.0);
            let x0 = own[0].rect.x0;
            let x1 = own.iter().map(|w| w.rect.x1).fold(f32::MIN, f32::max);
            let right = starts.get(k + 1).map_or(f32::MAX, |&n| line[n].rect.x0);
            let rect = own.iter().fold(own[0].rect, |r, w| Rect { x0: r.x0.min(w.rect.x0), y0: r.y0.min(w.rect.y0), x1: r.x1.max(w.rect.x1), y1: r.y1.max(w.rect.y1) });
            let mut text: Vec<&str> = own.iter().map(|w| w.text.as_str()).collect();
            // the line below, under this caption only
            if let Some(below) = lines.get(li + 1)
                && below[0].baseline() - own[0].baseline() < 2.4 * em
            {
                let more: Vec<&str> = below.iter().filter(|w| w.rect.x0 >= x0 - 2.0 * em && w.rect.x1 <= x1 + 2.0 * em && w.rect.x0 < right).map(|w| w.text.as_str()).collect();
                if !more.is_empty() && !below.iter().any(|w| w.rect.x0 >= x0 - 2.0 * em && w.rect.x0 < right && starts_caption(w, None)) && runs_on(&text, &more) {
                    text.extend(more);
                }
            }
            let caption = text.join(" ");
            let curves = curves(&caption);
            let (area, other, numbers) = sides(words, rect);
            out.push(Figure { page, rect, caption, curves, area, other, numbers });
        }
    }
    // references to figures down a table's column ("Figure 6-6" in the conditions of ULN2003A's electrical
    // characteristics, row under row): captions of other figures starting at one place across, within 5 lines of each
    // other, are no captions (a page's graphs are never that close: Bourns' PYU-RT's captions are 6 lines apart; one
    // caption written twice, LTV-817's, is one)
    let number = |f: &Figure| crate::plot_read::figure_number(&f.caption);
    // (a table's cells may be centred: one place across is the start or the middle of "Figure N", within 3 points)
    let mid = |f: &Figure| f.rect.x0 + 0.5 * (f.rect.y1 - f.rect.y0) * 4.0;
    let stacked = |f: &Figure| {
        out.iter().any(|g| number(g) != number(f) && ((g.rect.x0 - f.rect.x0).abs() < 3.0 || (mid(g) - mid(f)).abs() < 3.0) && (g.rect.y0 - f.rect.y0).abs() < 5.0 * (f.rect.y1 - f.rect.y0).max(4.0))
    };
    let keep: Vec<bool> = out.iter().map(|f| !stacked(f)).collect();
    out.into_iter().zip(keep).filter(|(_, k)| *k).map(|(f, _)| f).collect()
}

/// The union of two rectangles.
fn union(a: Rect, b: Rect) -> Rect {
    Rect { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1) }
}

/// A line's words in pieces parted by gaps wider than two letters (titles of graphs side by side on one line).
fn pieces<'a>(line: &[&'a Word]) -> Vec<Vec<&'a Word>> {
    let mut out: Vec<Vec<&Word>> = vec![];
    for (i, w) in line.iter().enumerate() {
        match out.last_mut() {
            Some(p) if i > 0 && w.rect.x0 - line[i - 1].rect.x1 <= 2.0 * w.em().max(4.0) => p.push(w),
            _ => out.push(vec![w]),
        }
    }
    out
}

/// A line of words that reads as a title: two words of three letters or more, and no "=" (a condition in the plot).
fn texty(line: &[&Word]) -> bool {
    line.iter().filter(|w| w.text.chars().filter(|c| c.is_alphabetic()).count() >= 3).count() >= 2 && !line.iter().any(|w| w.text.contains('='))
}

/// The graphs of a page that have a title instead of a numbered caption, as their captions (text joined with " vs "
/// and the horizontal axis' title, so that `curves` can tell what is shown against what). Two ways of printing them:
///
/// - Linear Technology (LT3045): no "Figure"; each graph's title above it (one to three lines), the horizontal axis'
///   title under it, and a code at its lower right ("3045 G43"). The code marks the graph's column (the 185 points to
///   its left) and its bottom; the title is the first lines of words of the column below the code above it.
/// - A short line with "vs." and the graph's numbers below it (AMS1117: "Ripple Rejection vs. Current"), two graphs
///   side by side on one line parted by a wide gap.
///
/// A title inside a numbered caption's graph (`captioned`) is left out: that caption names it.
pub fn titled(page: usize, words: &[Word], captioned: &[Figure]) -> Vec<Figure> {
    let lines = lines(words);
    let mid = |r: &Rect| ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
    let inside = |r: &Rect, a: &Rect| {
        let (x, y) = mid(r);
        x > a.x0 && x < a.x1 && y > a.y0 && y < a.y1
    };
    let named = |area: &Rect| captioned.iter().any(|f| f.page == page && (inside(&f.rect, area) || inside(area, &f.area)));
    let mut out: Vec<Figure> = vec![];
    // Linear Technology's codes: "G07" just after a word with a digit ("3045")
    let mut codes: Vec<Rect> = vec![];
    for l in &lines {
        for i in 1..l.len() {
            let t = l[i].text.as_str();
            let code = (3..=4).contains(&t.len()) && t.starts_with('G') && t[1..].chars().all(|c| c.is_ascii_digit());
            let before = l[i - 1];
            if code && l[i].rect.x0 - before.rect.x1 < 6.0 && before.text.len() <= 6 && before.text.chars().any(|c| c.is_ascii_digit()) {
                codes.push(union(before.rect, l[i].rect));
            }
        }
    }
    for c in &codes {
        let (x0, x1) = (c.x1 - 185.0, c.x1 + 8.0);
        // the code above in the same column (the graph above ends there), or as far as a graph reaches
        let top = codes.iter().filter(|o| o.y1 < c.y0 - 20.0 && o.x1 > x0 && o.x0 < x1).map(|o| o.y1).fold(c.y0 - GRAPH_REACH, f32::max);
        // the pieces of each line (parted by wide gaps) that lie in the column: the page's heading running across the
        // columns ("TYPICAL PERFORMANCE CHARACTERISTICS TJ = 25°C, unless otherwise noted.") is no column's
        let col: Vec<Vec<&Word>> = lines
            .iter()
            .flat_map(|l| pieces(l))
            .filter(|p| {
                let (a, b) = (p[0].rect, p[p.len() - 1].rect);
                a.x0 >= x0 - 2.0 && b.x1 <= x1 + 2.0 && a.y0 > top && a.y1 < c.y0
            })
            .collect();
        let Some(first) = col.iter().position(|l| texty(l)) else { continue };
        let em = col[first][0].em().max(4.0);
        let mut title: Vec<&Word> = col[first].clone();
        let mut base = col[first][0].baseline();
        for l in &col[first + 1..] {
            if l[0].baseline() - base < 1.8 * em && texty(l) {
                title.extend(l.iter().copied());
                base = l[0].baseline();
            } else {
                break;
            }
        }
        // the horizontal axis' title: the line just above the code
        let axis: Vec<&str> = col
            .iter()
            .rev()
            .find(|l| c.y0 - l[0].rect.y1 < 14.0 && l.iter().any(|w| w.text.chars().filter(|ch| ch.is_alphabetic()).count() >= 3))
            .map(|l| l.iter().map(|w| w.text.as_str()).collect())
            .unwrap_or_default();
        let rect = title.iter().fold(title[0].rect, |r, w| union(r, w.rect));
        let area = Rect { x0, y0: rect.y0, x1, y1: c.y1 };
        if named(&area) {
            continue;
        }
        let head: Vec<&str> = title.iter().map(|w| w.text.as_str()).collect();
        let caption = if axis.is_empty() { head.join(" ") } else { format!("{} vs {}", head.join(" "), axis.join(" ")) };
        let curves = curves(&caption);
        out.push(Figure { page, rect, caption, curves, area, other: Rect { x0, y0: rect.y0, x1: x0, y1: rect.y0 }, numbers: (0, 0) });
    }
    // short lines with "vs." and a graph below
    for line in &lines {
        for part in pieces(line) {
            let part = &part[..];
            let plain_words: Vec<String> = part.iter().map(|w| plain(&w.text)).filter(|t| !t.is_empty()).collect();
            // "vs." or a lower case "vs" ("VS" is the supply voltage's symbol: "VS = 3V to 36V", LM324); no condition ("=")
            let vs = part.iter().any(|w| {
                let t = w.text.trim_end_matches(',');
                t == "vs" || t.eq_ignore_ascii_case("vs.") || t.eq_ignore_ascii_case("versus")
            });
            if plain_words.len() > 10 || plain_words.len() < 3 || !vs || part.iter().any(|w| w.text.contains('=')) || starts_caption(part[0], part.get(1)) {
                continue;
            }
            // a numbered caption the caption reader missed ("図 図 6-1. On-Resistance vs …", whose graph is above it) and
            // a piece of a sentence ("… low output drift versus") are not titles
            let lower_start = part[0].text.chars().next().is_some_and(|c| c.is_lowercase());
            if lower_start || part.iter().any(|w| w.text.starts_with('図') || plain(&w.text).starts_with("fig")) {
                continue;
            }
            let rect = part.iter().fold(part[0].rect, |r, w| union(r, w.rect));
            if out.iter().any(|f| inside(&rect, &f.area)) {
                continue;
            }
            let (above, below, numbers) = sides(words, rect);
            if numbers.1 < 3 || named(&below) {
                continue;
            }
            let below = grow_down(words, below);
            let caption: String = part.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
            let curves = curves(&caption);
            out.push(Figure { page, rect, caption, curves, area: below, other: above, numbers: (0, 0) });
        }
    }
    out
}

/// What a caption's graph shows, from its words. Graphs against temperature, relative or normalised values, ratings
/// (derating, safe operating area) and test circuits show none of the curves the form reads.
pub fn curves(caption: &str) -> Vec<Curve> {
    let mut t = String::new();
    for c in normalize(caption).chars() {
        t.push(if c.is_alphanumeric() { c } else { ' ' });
    }
    let t = format!(" {} ", t.split_whitespace().collect::<Vec<_>>().join(" "));
    let has = |s: &str, keys: &[&str]| keys.iter().any(|k| s.contains(k));
    if has(&t, &[" derating", " safe operating", " test circuit", " waveform", " surge", " dissipation", " power rating", " schematic", " drawing", "定格"]) {
        return vec![];
    }
    if has(&t, &[" transient thermal", " thermal response", "過渡熱"]) {
        return vec![Curve::ThermalImpedance];
    }
    // what is shown, and what it is shown against
    let split = [" vs ", " versus ", " variation with ", " as a function of "].iter().filter_map(|s| t.find(s).map(|i| (i, s.len()))).min();
    let (what, against) = match split {
        Some((i, n)) => (&t[..i + 1], &t[i + n - 1..]),
        None => (t.as_str(), ""),
    };
    if has(what, &[" relative ", " normalized ", " normalised ", " small signal", " bandwidth", "相対"])
        || has(against, &[" temperature", " ambient", " wavelength", " angular", " duty", " illuminance", " time ", " load resistance", " lead length", "温度"])
    {
        return vec![];
    }
    // a regulator's curves: the dropout against the current it carries; the ripple rejection and the noise density against frequency
    if has(what, &[" dropout", "ドロップアウト"]) {
        return if has(against, &[" current", " load", "電流"]) { vec![Curve::Dropout] } else { vec![] };
    }
    if has(what, &[" ripple rejection", " psrr ", " power supply rejection", " supply rejection", "リップル除去"]) {
        // a caption that does not say against what (TI's "Ripple Rejection (New Chip, CSO: RFB)") is taken too: the
        // form reads it only when its horizontal axis is a log one (frequency)
        return if (against.is_empty() && !has(what, &[" circuit"])) || has(against, &[" frequency", "周波数"]) { vec![Curve::Ripple] } else { vec![] };
    }
    if has(what, &[" noise spectral density", " noise density", " noise voltage density", "雑音密度"]) || (has(what, &[" noise", "雑音"]) && has(against, &[" frequency", "周波数"])) {
        return vec![Curve::NoiseDensity];
    }
    // a coil's inductance against the DC current through it (Würth's "Typical Inductance vs. Current Characteristics", the
    // "L vs. DC current" or "DC bias" of others): its saturation
    if has(what, &[" inductance", "インダクタンス"]) || (has(what, &[" l "]) && has(against, &[" dc", " current", " idc", "電流"])) {
        return if has(against, &[" current", " idc", " dc bias", " dc superposition", "電流", "直流重畳"]) { vec![Curve::Inductance] } else { vec![] };
    }
    if has(what, &[" capacitance", "容量"]) && !has(what, &[" gate charge"]) {
        return vec![Curve::Capacitance];
    }
    if has(what, &[" current transfer ratio", " ctr ", "電流伝達率"]) {
        return if against.is_empty() || has(against, &[" forward", "順"]) { vec![Curve::Ctr] } else { vec![] };
    }
    if has(what, &[" light current", " photocurrent", " photo current", "光電流"]) {
        return if has(against, &[" irradiance", "放射照度"]) { vec![Curve::LightCurrent] } else { vec![] };
    }
    if has(what, &[" forward current", " forward voltage", " forward characteristic", "順方向"]) && !has(what, &[" reverse"]) {
        return vec![Curve::Forward];
    }
    // a transistor's curves are against collector current (an optocoupler's saturation voltage is against forward current)
    if has(against, &[" forward"]) {
        return vec![];
    }
    if has(what, &[" current gain", " hfe ", "電流増幅率"]) {
        return vec![Curve::DcGain];
    }
    if has(what, &[" base emitter saturation"]) {
        return vec![Curve::VbeSat];
    }
    if has(what, &[" collector emitter saturation voltage", " collector saturation voltage"]) {
        return vec![Curve::VceSat];
    }
    if has(what, &[" base emitter on voltage"]) {
        return vec![Curve::VbeOn];
    }
    // "On" Voltages, "Saturation" and "On" Voltages: the three on one graph
    if has(what, &[" on voltage"]) {
        return vec![Curve::VbeOn, Curve::VbeSat, Curve::VceSat];
    }
    vec![]
}

/// The figures that show `curve`, the likeliest first, in page order. When a sheet has a "DC current gain", its plain
/// "current gain" figures are the small signal hfe (2N3903's "h parameters" at 1 kHz) and are left out.
pub fn showing(figures: &[Figure], curve: Curve) -> Vec<&Figure> {
    let mut v: Vec<&Figure> = figures.iter().filter(|f| f.curves.contains(&curve)).collect();
    let dc = |f: &Figure| normalize(&f.caption).contains("dc");
    if curve == Curve::DcGain && v.iter().any(|f| dc(f)) {
        v.retain(|f| dc(f));
    }
    v
}

/// The values of `name=…` printed in a figure's graph or in the two lines under its caption ("VCE = 10 V", "(VCE = 5.0
/// Vdc, f = 1.0 kHz)"), each once, in the order they are printed. A graph of one curve per value (P2N2222A's
/// "VCE = 1.0 V" and "10 V") gives several.
pub fn conditions(words: &[Word], f: &Figure, name: &str) -> Vec<f64> {
    let under = Rect { x0: f.area.x0, y0: f.rect.y0 - 1.0, x1: f.area.x1, y1: f.rect.y1 + 24.0 };
    let area = Rect { x0: f.area.x0, y0: f.area.y0.min(under.y0), x1: f.area.x1, y1: f.area.y1.max(under.y1) };
    let inside = |r: &Rect| r.x0 >= area.x0 && r.x1 <= area.x1 && r.y0 >= area.y0 && r.y1 <= area.y1;
    let key = normalize(name);
    let mut out: Vec<f64> = vec![];
    for w in words.iter().filter(|w| inside(&w.rect) && normalize(&w.text).trim_start_matches('(').starts_with(&key)) {
        // the name and the few words to its right, which may sit a little higher ("VCE" with its subscript drawn
        // lower than "= 1.0 V" in 2N3903's Figure 15), and may reach past the area at the graph's right edge
        let mid = |r: &Rect| (r.y0 + r.y1) / 2.0;
        let mut right: Vec<&Word> = words.iter().filter(|o| o.rect.x0 > w.rect.x0 && o.rect.x0 - w.rect.x1 < 40.0 && (mid(&o.rect) - mid(&w.rect)).abs() < 4.0).collect();
        right.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
        let text = std::iter::once(w).chain(right.into_iter().take(4)).map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
        if let Some(v) = crate::spec_table::condition(&text, name)
            && v > 0.0
            && !out.iter().any(|o| (o - v).abs() <= 1e-9 * v.max(1.0))
        {
            out.push(v);
        }
    }
    out
}

/// The two resistors a Darlington's circuit drawing gives (R1 from the base to the middle point, R2 from there to the
/// emitter), as (R1, R2) in ohms: the first line of a page with two values each after "≈" ("≈ 8.0 k ≈ 120", onsemi's
/// TIP120) or after "R1" / "R2" with an ohm unit ("R1 Typ. = 5 kΩ R2 Typ. = 150 Ω"). R1 is the larger. None without one.
pub fn darlington_resistors(words: &[Word]) -> Option<(f64, f64)> {
    // a value and its unit: "8.0" "k", "8.0k", "5" "kΩ", "150Ω"
    let value = |toks: &[String], i: usize, needs_ohm: bool| -> Option<f64> {
        let t = toks.get(i)?.trim_start_matches(['≈', '~', '=']);
        let digits: String = t.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        let x: f64 = digits.parse().ok()?;
        let unit = match &t[digits.len()..] {
            "" => toks.get(i + 1).map(String::as_str).filter(|u| ["k", "kω", "ω", "m", "mω", "ohm", "ohms"].contains(u)).unwrap_or(""),
            u => u,
        };
        let k = match unit.trim_end_matches(['ω', 's']).trim_end_matches("ohm") {
            "k" => 1e3,
            "m" => 1e6,
            _ => 1.0,
        };
        (!needs_ohm || !unit.is_empty()).then_some(x * k)
    };
    for line in lines(words) {
        // "Ω" as the Greek omega, lower case: "kω"
        let toks: Vec<String> = line.iter().map(|w| normalize(&w.text).replace('\u{2126}', "ω")).collect();
        let mut found = vec![];
        for (i, t) in toks.iter().enumerate() {
            if t.starts_with('≈') || t == "~" {
                let at = if t.len() > '≈'.len_utf8() && t.starts_with('≈') { i } else { i + 1 };
                found.extend(value(&toks, at, false));
            } else if t == "r1" || t == "r2" {
                // the next value within a few words ("R1 Typ. = 5 kΩ")
                found.extend((i + 1..(i + 5).min(toks.len())).find_map(|j| value(&toks, j, true)));
            }
        }
        if let [a, b, ..] = found[..] {
            let (r1, r2) = (a.max(b), a.min(b));
            if r1 > r2 && (500.0..=100e3).contains(&r1) && (20.0..=10e3).contains(&r2) {
                return Some((r1, r2));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// References to figures are no captions: down a table's conditions column (ULN2003A: "Figure 6-6" and "Figure
    /// 6-10" a line apart, the cells after them on their lines), and TI's 「図 7-1 を参照」. One caption written twice,
    /// and two graphs' captions 6 lines apart, are captions; a caption is cut where another column's text goes on.
    #[test]
    fn references_in_a_tables_column_are_no_captions() {
        // (each word's top at y: the helper `w` takes its baseline)
        let w = |t: &str, x: f32, y: f32| w(t, x, y + 8.0);
        let words = vec![
            w("Figure", 228.0, 254.0), w("6-6", 253.0, 254.0), w("VCE", 300.0, 254.0), w("=", 318.0, 254.0), w("2", 325.0, 254.0), w("V", 331.0, 254.0),
            w("Figure", 225.7, 273.0), w("6-10", 250.6, 273.0), w("13", 300.0, 273.0), w("V", 312.0, 273.0),
            w("図", 60.0, 120.0), w("7-1", 68.0, 120.0), w("を参照", 86.0, 120.0),
            w("Fig.", 60.0, 400.0), w("2", 80.0, 400.0), w("Value", 90.0, 400.0), w("at", 300.0, 400.0), w("Tk=90", 312.0, 400.0),
            w("Fig.", 60.0, 451.0), w("3", 80.0, 451.0), w("Value", 90.0, 451.0),
        ];
        let f = figures(0, &words);
        let captions: Vec<&str> = f.iter().map(|f| f.caption.as_str()).collect();
        assert_eq!(captions, ["Fig. 2 Value", "Fig. 3 Value"]);
    }

    #[test]
    fn captions_say_which_curve() {
        use Curve::*;
        for (caption, want) in [
            ("Figure 9. DC Current Gain", vec![DcGain]),
            ("Fig.7 Forward Current vs. Forward Voltage", vec![Forward]),
            ("Fig. 3 - Typical Instantaneous Forward Characteristics", vec![Forward]),
            ("Figure 1. Typical Forward Voltage", vec![Forward]),
            ("Fig. 6 - Diode Capacitance vs. Reverse Voltage", vec![Capacitance]),
            ("Figure 8: Capacitance Characteristics", vec![Capacitance]),
            ("Figure 11. \u{201C}On\u{201D} Voltages", vec![VbeOn, VbeSat, VceSat]),
            ("Figure 2. \u{201C}Saturation\u{201D} and \u{201C}On\u{201D} Voltages", vec![VbeOn, VbeSat, VceSat]),
            ("Figure 3. Base\u{2212}Emitter Saturation Voltage", vec![VbeSat]),
            ("Figure 4. Base\u{2212}Emitter On Voltage", vec![VbeOn]),
            ("Figure 2. Collector\u{2212}Emitter Saturation Voltage", vec![VceSat]),
            ("Fig 11. Maximum Effective Transient Thermal Impedance, Junction-to-Case", vec![ThermalImpedance]),
            ("Figure 5. Thermal Response", vec![ThermalImpedance]),
            ("Fig.6 Current Transfer Ratio vs. Forward Current", vec![Ctr]),
            ("Fig. 3 - Reverse Light Current vs. Irradiance", vec![LightCurrent]),
            // not the curves the form reads
            ("Fig. 4 - Reverse Light Current vs. Illuminance", vec![]),
            ("Fig.9 Relative Current Transfer Ratio vs. Ambient Temperature", vec![]),
            ("Fig.1 Forward Current vs. Ambient Temperature", vec![]),
            ("Fig. 1 - Typical Forward Voltage vs. Junction Temperature", vec![]),
            ("Figure 1. Normalized DC Current Gain", vec![]),
            ("Figure 6. Current\u{2212}Gain \u{2212} Bandwidth Product", vec![]),
            ("Figure 7. Small\u{2212}Signal Current Gain", vec![]),
            ("Figure 10. Collector Saturation Region", vec![]),
            ("Fig. 1 - Forward Current Derating Curve", vec![]),
            ("Fig. 2 - Maximum Non-Repetitive Peak Forward Surge Current", vec![]),
            ("Figure 7: Gate-Charge Characteristics", vec![]),
            ("Fig.12 Collector-emitter Saturation Voltage vs. Forward Current", vec![]),
        ] {
            assert_eq!(curves(caption), want, "{caption}");
        }
    }

    fn w(text: &str, x0: f32, y: f32) -> Word {
        Word::for_test(text, x0, y - 8.0, x0 + 5.0 * text.chars().count() as f32, y)
    }

    #[test]
    fn graphs_are_on_the_side_of_the_captions_the_maker_uses() {
        let caption = |page: usize, y: f32| Figure {
            page,
            rect: Rect { x0: 100.0, y0: y, x1: 200.0, y1: y + 8.0 },
            caption: String::new(),
            curves: vec![],
            area: Rect { x0: 40.0, y0: y - GRAPH_REACH, x1: 260.0, y1: y + 8.0 },
            other: Rect { x0: 40.0, y0: y, x1: 260.0, y1: y + 8.0 + GRAPH_REACH },
            numbers: (0, 6),
        };
        // Sharp: the captions over their graphs, the top one of each page with nothing over it
        let mut f = vec![caption(5, 100.0), caption(5, 400.0), caption(6, 80.0)];
        f[1].numbers = (9, 6);
        place_graphs(&mut f);
        assert!(f.iter().all(|f| f.area.y0 >= f.rect.y0), "{:?}", f.iter().map(|f| f.area).collect::<Vec<_>>());
        // onsemi, Vishay: under their graphs, so the top one has tick labels over it
        let mut f = vec![caption(5, 300.0), caption(5, 600.0)];
        f[0].numbers = (12, 6);
        place_graphs(&mut f);
        assert!(f.iter().all(|f| f.area.y1 <= f.rect.y1));
        // tick labels drawn as lines: above
        let mut f = vec![caption(5, 300.0)];
        f[0].numbers = (0, 0);
        place_graphs(&mut f);
        assert!(f[0].area.y1 <= f[0].rect.y1);
        // the numbers counted are the tick labels over the caption in its column, a run of labels read as one word too
        let words = vec![w("0.1 1 10 100", 100.0, 280.0), w("1000", 100.0, 320.0), w("5", 600.0, 280.0)];
        assert_eq!(sides(&words, Rect { x0: 100.0, y0: 300.0, x1: 200.0, y1: 308.0 }).2, (4, 1));
    }

    #[test]
    fn two_captions_side_by_side_and_one_on_two_lines() {
        // Fig.6's caption goes on on the next line; Fig.7 sits beside it; a sentence that names a figure is not one
        let words = vec![
            w("Fig.6", 50.0, 300.0),
            w("Current", 80.0, 300.0),
            w("Transfer", 120.0, 300.0),
            w("Ratio", 165.0, 300.0),
            w("vs.", 195.0, 300.0),
            w("Forward", 215.0, 300.0),
            w("Fig.7", 330.0, 300.0),
            w("DC", 360.0, 300.0),
            w("Current", 375.0, 300.0),
            w("Gain", 415.0, 300.0),
            w("Current", 120.0, 311.0),
            w("as", 50.0, 400.0),
            w("described", 62.0, 400.0),
            w("in", 110.0, 400.0),
            w("Figure", 122.0, 400.0),
            w("5", 155.0, 400.0),
            // a sentence that starts with a figure's name
            w("Figure", 50.0, 500.0),
            w("7-1", 82.0, 500.0),
        ];
        let long: Vec<Word> = "shows the typical application circuit for the part and the input and output capacitors".split(' ').enumerate().map(|(i, t)| w(t, 100.0 + 60.0 * i as f32, 500.0)).collect();
        let words: Vec<Word> = words.into_iter().chain(long).collect();
        let f = figures(2, &words);
        assert_eq!(f.len(), 2, "{f:?}");
        assert_eq!(f[0].caption, "Fig.6 Current Transfer Ratio vs. Forward Current");
        assert_eq!(f[0].curves, vec![Curve::Ctr]);
        assert_eq!(f[1].caption, "Fig.7 DC Current Gain", "the line below is under Fig.6, not Fig.7");
        assert_eq!(f[1].curves, vec![Curve::DcGain]);
        assert_eq!(showing(&f, Curve::DcGain)[0].page, 2);
    }

    #[test]
    fn graphs_titled_without_a_number_are_found() {
        // Linear Technology: a heading across the page, each graph's title above it, its axis' title and code under it
        let mut words: Vec<Word> = ["TYPICAL", "PERFORMANCE", "CHARACTERISTICS", "TJ", "=", "25°C,", "unless", "otherwise", "noted."]
            .iter()
            .scan(45.0, |x, t| {
                let word = w(t, *x, 91.0);
                *x = word.rect.x1 + 4.0;
                Some(word)
            })
            .collect();
        for (t, x) in [("Typical", 74.0), ("Dropout", 112.0), ("Voltage", 150.0), ("Power", 251.0), ("Supply", 281.0), ("Ripple", 316.0), ("Rejection", 350.0)] {
            words.push(w(t, x, 136.0));
        }
        for (t, x, y) in [("500", 55.0, 150.0), ("250", 55.0, 215.0), ("0", 60.0, 280.0), ("OUTPUT", 100.0, 290.0), ("CURRENT", 133.0, 290.0), ("(mA)", 171.0, 290.0)] {
            words.push(w(t, x, y));
        }
        for (t, x) in [("FREQUENCY", 290.0), ("(Hz)", 340.0)] {
            words.push(w(t, x, 290.0));
        }
        for (t, x) in [("3045", 180.0), ("G14", 201.0), ("3045", 380.0), ("G43", 401.0)] {
            words.push(w(t, x, 302.0));
        }
        let f = titled(4, &words, &[]);
        assert_eq!(f.len(), 2, "{f:?}");
        assert_eq!(f[0].caption, "Typical Dropout Voltage vs OUTPUT CURRENT (mA)", "the page's heading is no graph's title");
        assert_eq!(f[0].curves, vec![Curve::Dropout]);
        assert_eq!(f[1].caption, "Power Supply Ripple Rejection vs FREQUENCY (Hz)");
        assert_eq!(f[1].curves, vec![Curve::Ripple]);
        assert!(f[0].area.y0 < f[0].area.y1 && f[0].area.y1 >= 302.0 - 8.0, "the graph is below its title, down to the code");

        // AMS: a title with "vs." over numbers, beside one without; "VS" the supply voltage is not "vs."
        let mut words = vec![w("Load", 50.0, 300.0), w("Regulation", 75.0, 300.0), w("Ripple", 330.0, 300.0), w("Rejection", 365.0, 300.0), w("vs.", 415.0, 300.0), w("Current", 435.0, 300.0)];
        for (i, y) in [350.0, 380.0, 410.0].iter().enumerate() {
            words.push(w(&format!("{}", 10 * (i + 1)), 340.0, *y));
            words.push(w(&format!("{}", 10 * (i + 1)), 60.0, y + 300.0));
        }
        words.extend([w("VS", 50.0, 600.0), w("=", 65.0, 600.0), w("3V", 75.0, 600.0), w("to", 90.0, 600.0), w("36V", 102.0, 600.0)]);
        let f = titled(5, &words, &[]);
        assert_eq!(f.iter().map(|f| f.caption.as_str()).collect::<Vec<_>>(), vec!["Ripple Rejection vs. Current"]);
        assert!(f[0].area.y0 >= 290.0, "the graph is below the title");
    }

    /// A coil's inductance against its DC current, as Würth and others caption it; not the temperature rise beside it.
    #[test]
    fn a_coils_inductance_against_current_is_its_saturation() {
        assert_eq!(curves("Typical Inductance vs. Current Characteristics:"), vec![Curve::Inductance]);
        assert_eq!(curves("Inductance vs. DC Bias Current"), vec![Curve::Inductance]);
        assert_eq!(curves("L vs. DC current"), vec![Curve::Inductance]);
        assert!(curves("Inductance vs. Frequency").is_empty());
        assert!(curves("Typical Temperature Rise vs. Current Characteristics:").is_empty());
    }

    #[test]
    fn a_plain_current_gain_is_left_out_beside_a_dc_one() {
        let fig = |page: usize, caption: &str| {
            let r = Rect { x0: 0.0, y0: 0.0, x1: 1.0, y1: 1.0 };
            Figure { page, rect: r, caption: caption.into(), curves: vec![Curve::DcGain], area: r, other: r, numbers: (0, 0) }
        };
        // 2N3903: the small signal hfe on p.5, the DC gain on p.6
        let f = [fig(4, "Figure 11. Current Gain"), fig(5, "Figure 15. DC Current Gain")];
        let pages: Vec<usize> = showing(&f, Curve::DcGain).iter().map(|f| f.page).collect();
        assert_eq!(pages, vec![5]);
        // with no DC one, the plain one is what there is
        assert_eq!(showing(&f[..1], Curve::DcGain).len(), 1);
    }

    #[test]
    fn the_condition_printed_in_a_graph_is_read() {
        let t = Word::for_test;
        // 2N3903's Figure 15: the graph above its caption, "VCE" drawn 3 points lower than "= 1.0 V" and the "V"
        // past the area's right edge; "VCE(sat)" and a graph outside the area are not it
        let fig = Figure {
            page: 0,
            rect: Rect { x0: 250.0, y0: 260.0, x1: 370.0, y1: 268.0 },
            caption: "Figure 15. DC Current Gain".into(),
            curves: vec![Curve::DcGain],
            area: Rect { x0: 190.0, y0: 30.0, x1: 513.0, y1: 268.0 },
            other: Rect { x0: 190.0, y0: 260.0, x1: 513.0, y1: 498.0 },
            numbers: (0, 0),
        };
        let words = [
            t("VCE", 487.0, 93.0, 499.0, 101.0),
            t("=", 501.0, 90.0, 505.0, 98.0),
            t("1.0", 507.0, 90.0, 515.0, 98.0),
            t("V", 517.0, 90.0, 521.0, 98.0),
            t("VCE(sat)", 300.0, 150.0, 330.0, 158.0),
            t("@", 332.0, 150.0, 338.0, 158.0),
            t("=", 340.0, 150.0, 344.0, 158.0),
            t("10", 346.0, 150.0, 354.0, 158.0),
            t("VCE", 300.0, 400.0, 312.0, 408.0),
            t("=10", 314.0, 400.0, 326.0, 408.0),
            t("V", 328.0, 400.0, 332.0, 408.0),
        ];
        assert_eq!(conditions(&words, &fig, "VCE"), vec![1.0]);
        // one curve per voltage, the minus of a PNP's dropped
        let words = [t("VCE", 300.0, 100.0, 312.0, 108.0), t("=", 314.0, 100.0, 318.0, 108.0), t("1.0", 320.0, 100.0, 328.0, 108.0), t("V", 330.0, 100.0, 334.0, 108.0), t("VCE", 300.0, 200.0, 312.0, 208.0), t("=", 314.0, 200.0, 318.0, 208.0), t("\u{2212}10", 320.0, 200.0, 330.0, 208.0), t("V", 332.0, 200.0, 336.0, 208.0)];
        assert_eq!(conditions(&words, &fig, "VCE"), vec![1.0, 10.0]);
    }

    #[test]
    fn a_darlingtons_resistors_are_read_off_its_drawing() {
        let line = |texts: &[&str], y: f32| -> Vec<Word> { texts.iter().enumerate().map(|(i, t)| Word::for_test(t, 100.0 + 30.0 * i as f32, y, 120.0 + 30.0 * i as f32, y + 8.0)).collect() };
        // onsemi's TIP120: the values only, for the NPN and the PNP side by side
        let w = line(&["≈", "8.0", "k", "≈", "120", "≈", "8.0", "k", "≈", "120"], 100.0);
        assert_eq!(darlington_resistors(&w), Some((8000.0, 120.0)));
        // with the names and ohms; a line of other numbers before it is not it
        let mut w = line(&["Base", "Current", "120", "mAdc"], 50.0);
        w.extend(line(&["R1", "Typ.", "=", "5", "k\u{2126}", "R2", "Typ.", "=", "150", "\u{2126}"], 100.0));
        assert_eq!(darlington_resistors(&w), Some((5000.0, 150.0)));
        assert_eq!(darlington_resistors(&line(&["≈", "8.0", "k"], 100.0)), None);
    }
}
