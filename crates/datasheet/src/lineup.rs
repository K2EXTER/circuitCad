//! Lineup tables: one row per part number, the way capacitor, inductor and resistor series list their values (Nichicon's
//! "Dimensions" table: capacitance, case size, tan δ, leakage, impedance, ripple current, part number). A row is a line
//! with one part number and at least three numbers; the columns are the places where most rows have a cell, and each
//! column is named by the header words above the first row. [`electrolytic`] reads an aluminium electrolytic capacitor's
//! values out of such rows (`ccad lineup`, the part form's lineup picker), [`inductor`] a power inductor's.

use crate::suggest::looks_like_part_number;
use crate::text::Word;

/// One page's lineup table.
#[derive(Clone, Debug, PartialEq)]
pub struct Lineup {
    /// From 0.
    pub page: usize,
    /// The header words of each column, top to bottom ("Rated Ripple （mArms） （105℃/100kHz）"); the part number's
    /// column is one of them.
    pub headers: Vec<String>,
    pub rows: Vec<LineupRow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LineupRow {
    /// The part number, "" for a table without them (Rubycon's: the part number is made from the values).
    pub part: String,
    /// One per header, "" where the row has nothing in that column.
    pub cells: Vec<String>,
    /// The number written once beside the row's group of rows (the rated voltage "6.3", "16 (1C)"), "" without.
    pub group: String,
    /// A mark printed in the row besides its values (Rubycon's "●" for the EFU option), "" without.
    pub mark: String,
}

/// A case size "8×11.5" (diameter × length, or width × length).
pub fn case_size(s: &str) -> Option<(f64, f64)> {
    let s = s.trim().trim_end_matches([',', ';']);
    let (a, b) = s.split_once(['×', 'x', 'X', '*'])?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

fn number(s: &str) -> Option<f64> {
    s.trim().trim_end_matches(['*', '※', ',']).replace(',', "").parse::<f64>().ok().filter(|v| v.is_finite())
}

fn is_cell_value(s: &str) -> bool {
    number(s).is_some() || case_size(s).is_some()
}

fn center(w: &Word) -> (f32, f32) {
    ((w.rect.x0 + w.rect.x1) / 2.0, (w.rect.y0 + w.rect.y1) / 2.0)
}

/// The words of a page grouped into lines (top to bottom, each left to right).
fn lines(words: &[Word]) -> Vec<Vec<&Word>> {
    let mut ws: Vec<&Word> = words.iter().filter(|w| !w.text.trim().is_empty()).collect();
    ws.sort_by(|a, b| center(a).1.total_cmp(&center(b).1));
    let mut out: Vec<Vec<&Word>> = vec![];
    let mut last = f32::MIN;
    for w in ws {
        let y = center(w).1;
        let tol = (w.em() * 0.35).clamp(1.5, 4.0);
        if (y - last).abs() > tol || out.is_empty() {
            out.push(vec![]);
            last = y;
        }
        out.last_mut().unwrap().push(w);
    }
    for l in &mut out {
        l.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
    }
    out
}

fn is_row_part(t: &str) -> bool {
    t.len() >= 6 && looks_like_part_number(t) && case_size(t).is_none() && t.chars().any(|c| c.is_ascii_alphabetic())
}

/// A row found on a line: the line, its part number word (None in a table without them), its value words, the marks
/// between them.
type Found<'a> = (usize, Option<&'a Word>, Vec<&'a Word>, String);

/// The lineup table of one page, if it has one (the first of `lineups_on`).
pub fn lineup_on(page: usize, words: &[Word]) -> Option<Lineup> {
    lineups_on(page, words).into_iter().next()
}

/// The lineup tables of one page (at least three rows each). Rows are lines with a part number (the first, when a row has
/// two: Panasonic FK's standard and vibration-proof ones) and three or more
/// numbers; without such lines, a capacitor's table without part numbers: a row starts at a number followed by a case
/// size ("100  5×11  150  0.90  3.6"), so that two tables side by side (Rubycon's) are two rows on a line, and the
/// rows are sorted into tables by where they start.
pub fn lineups_on(page: usize, words: &[Word]) -> Vec<Lineup> {
    let ls = lines(words);
    let mut rows: Vec<Found> = vec![];
    for (i, l) in ls.iter().enumerate() {
        let parts: Vec<&&Word> = l.iter().filter(|w| is_row_part(w.text.trim())).collect();
        let values: Vec<&Word> = l.iter().copied().filter(|w| is_cell_value(&w.text)).collect();
        if !parts.is_empty() && values.len() >= 3 {
            rows.push((i, Some(parts[0]), values, String::new()));
        }
    }
    if rows.len() >= 3 {
        return build(page, &ls, rows).into_iter().collect();
    }
    // segments: from a number right before a case size to the next such number
    let mut segs: Vec<Found> = vec![];
    for (i, l) in ls.iter().enumerate() {
        // (a mark may stand between the number and the size: Rubycon's "12 ● 5×11")
        let is_mark = |w: &Word| !is_cell_value(&w.text) && (1..=2).contains(&w.text.trim().chars().count());
        let size_after = |k: usize| l.get(k + 1).is_some_and(|w| case_size(&w.text).is_some()) || (l.get(k + 1).is_some_and(|w| is_mark(w)) && l.get(k + 2).is_some_and(|w| case_size(&w.text).is_some()));
        let starts: Vec<usize> = (0..l.len()).filter(|&k| number(&l[k].text).is_some() && size_after(k)).collect();
        for (n, &k) in starts.iter().enumerate() {
            let end = starts.get(n + 1).copied().unwrap_or(l.len());
            let values: Vec<&Word> = l[k..end].iter().copied().filter(|w| is_cell_value(&w.text)).collect();
            // a mark: a word of one or two characters that is not a value ("●", "*")
            // marks by where they are, not by line: inside the row's width (not a note's mark further right) and its
            // height, a little lower too (Rubycon's "●" sits low in the cell and is sometimes no part of the line)
            let (x0, right) = (values.first().map_or(f32::MAX, |w| w.rect.x0), values.last().map_or(f32::MIN, |w| w.rect.x1));
            let (y0, y1) = (values.iter().map(|w| w.rect.y0).fold(f32::MAX, f32::min), values.iter().map(|w| w.rect.y1).fold(f32::MIN, f32::max));
            let marks: Vec<&str> = words
                .iter()
                .filter(|w| is_mark(w) && w.rect.x0 >= x0 && w.rect.x1 <= right && center(w).1 >= y0 - 1.0 && center(w).1 <= y1 + 3.0)
                .map(|w| w.text.trim())
                .collect();
            if values.len() >= 3 {
                segs.push((i, None, values, marks.join("")));
            }
        }
    }
    // tables: segments starting within 25 points of each other
    let mut tables: Vec<(f32, Vec<Found>)> = vec![];
    for s in segs {
        let x = s.2[0].rect.x0;
        match tables.iter_mut().find(|t| (t.0 - x).abs() < 25.0) {
            Some(t) => t.1.push(s),
            None => tables.push((x, vec![s])),
        }
    }
    tables.sort_by(|a, b| a.0.total_cmp(&b.0));
    tables.into_iter().filter(|t| t.1.len() >= 3).filter_map(|t| build(page, &ls, t.1)).collect()
}

/// One table from its rows: the columns, the header and the groups.
fn build<'a>(page: usize, ls: &[Vec<&'a Word>], rows: Vec<Found<'a>>) -> Option<Lineup> {
    // columns: the centres of the cells, grouped where they lie close; a group with cells in fewer than a quarter of the
    // rows is no column (the rated voltage written once beside a group of rows), a column may be empty ("—") in most
    // rows (Nichicon UVR's leakage after 2 minutes, given up to 100 V only)
    let mut xs: Vec<(f32, f32, f32)> = rows.iter().flat_map(|r| r.2.iter().chain(r.1.iter()).map(|w| (center(w).0, w.rect.x0, w.rect.x1))).collect();
    xs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut groups: Vec<Vec<(f32, f32, f32)>> = vec![];
    for x in xs {
        match groups.last_mut() {
            Some(g) if x.0 - g.last().unwrap().0 < 8.0 => g.push(x),
            _ => groups.push(vec![x]),
        }
    }
    let need = rows.len().div_ceil(4).max(2);
    // (centre, left, right)
    let cols: Vec<(f32, f32, f32)> = groups
        .iter()
        .filter(|g| g.len() >= need)
        .map(|g| {
            let c = g.iter().map(|x| x.0).sum::<f32>() / g.len() as f32;
            (c, g.iter().map(|x| x.1).fold(f32::MAX, f32::min), g.iter().map(|x| x.2).fold(f32::MIN, f32::max))
        })
        .collect();
    if cols.len() < 3 {
        return None;
    }
    let col_of = |x: f32| -> Option<usize> {
        let (i, d) = cols.iter().enumerate().map(|(i, c)| (i, (c.0 - x).abs())).min_by(|a, b| a.1.total_cmp(&b.1))?;
        // a word between two columns or far outside the table is in none
        let half = cols[i].2 - cols[i].1;
        (d <= half / 2.0 + 10.0).then_some(i)
    };
    let (left, right) = (cols[0].1, cols[cols.len() - 1].2);
    // the header: the lines right above the first row (no gap of more than 20 points between them, 80 points at most),
    // inside the table's width
    let first = rows.iter().map(|r| r.0).min()?;
    let top_of = |l: &Vec<&Word>| l.iter().map(|w| w.rect.y0).fold(f32::MAX, f32::min);
    let bottom_of = |l: &Vec<&Word>| l.iter().map(|w| w.rect.y1).fold(f32::MIN, f32::max);
    let top = top_of(&ls[first]);
    let mut headers = vec![String::new(); cols.len()];
    let mut above = top;
    for l in ls[..first].iter().rev() {
        if above - bottom_of(l) > 20.0 || top - top_of(l) > 80.0 {
            break;
        }
        above = top_of(l);
        // bands: halfway between the columns' centres, the outer ones 20 points beyond the cells
        let mut on_line: Vec<(usize, &Word)> = vec![];
        for w in l {
            let x = center(w).0;
            if x < left - 20.0 || x > right + 20.0 {
                continue;
            }
            let i = (0..cols.len()).find(|&i| i + 1 == cols.len() || x < (cols[i].0 + cols[i + 1].0) / 2.0).unwrap_or(0);
            on_line.push((i, w));
        }
        // the lines are read bottom up: put this line's words before what is there
        for (i, h) in headers.iter_mut().enumerate() {
            let words: Vec<&str> = on_line.iter().filter(|(c, _)| *c == i).map(|(_, w)| w.text.trim()).collect();
            if !words.is_empty() {
                *h = if h.is_empty() { words.join(" ") } else { format!("{} {h}", words.join(" ")) };
            }
        }
    }
    let mut rows: Vec<(f32, LineupRow)> = rows
        .iter()
        .map(|(_, part, values, mark)| {
            let mut cells = vec![String::new(); cols.len()];
            // two words in one cell (a figure of a drawing beside the table on about the same line, Bourns's "2.5"): the
            // one nearest the row's height (its part number's, else the middle of its values)
            let mut ys: Vec<f32> = values.iter().map(|w| center(w).1).collect();
            ys.sort_by(|a, b| a.total_cmp(b));
            let row_y = part.map_or(ys[ys.len() / 2], |p| center(p).1);
            let mut off = vec![f32::MAX; cols.len()];
            for w in values.iter().chain(part.iter()) {
                if let Some(i) = col_of(center(w).0) {
                    let d = (center(w).1 - row_y).abs();
                    if d < off[i] {
                        off[i] = d;
                        cells[i] = w.text.trim().to_string();
                    }
                }
            }
            (center(values[0]).1, LineupRow { part: part.map_or(String::new(), |p| p.text.trim().to_string()), cells, group: String::new(), mark: mark.clone() })
        })
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    // a cell written once for two rows, on a line of its own between them (Panasonic FK's capacitance "33" of two rows of
    // other cases): the rows next to it (within 6 points) that have nothing in that column take it
    let row_lines: std::collections::HashSet<*const Word> = ls.iter().flatten().filter(|w| rows.iter().any(|(y, _)| (center(w).1 - y).abs() < 2.0)).map(|w| *w as *const Word).collect();
    for w in ls.iter().flatten().filter(|w| number(&w.text).is_some() && !row_lines.contains(&(**w as *const Word))) {
        let Some(i) = col_of(center(w).0) else { continue };
        let y = center(w).1;
        for (ry, r) in rows.iter_mut() {
            if (*ry - y).abs() < 6.0 && r.cells[i].is_empty() {
                r.cells[i] = w.text.trim().to_string();
            }
        }
    }
    // groups: the first column (the capacitance) goes up within a group and starts again at the next; the number
    // written left of the table (up to 60 points) within a group's height names it
    let labels: Vec<(f32, &str)> = ls
        .iter()
        .flatten()
        .filter(|w| {
            let x = center(w).0;
            x < left - 3.0 && x > left - 60.0 && number(&w.text).is_some()
        })
        .map(|w| (center(w).1, w.text.trim()))
        .collect();
    let mut start = 0;
    for i in 1..=rows.len() {
        let restart = i == rows.len() || number(&rows[i].1.cells[0]).zip(number(&rows[i - 1].1.cells[0])).is_some_and(|(a, b)| a < b);
        if restart {
            let (y0, y1) = (rows[start].0 - 4.0, rows[i - 1].0 + 4.0);
            if let Some(l) = labels.iter().find(|l| l.0 >= y0 && l.0 <= y1) {
                for r in &mut rows[start..i] {
                    r.1.group = l.1.to_string();
                }
            }
            start = i;
        }
    }
    Some(Lineup { page, headers, rows: rows.into_iter().map(|r| r.1).collect() })
}

/// The lineup tables of all pages. A page without a header (the table runs on) takes the one before it when it has as
/// many columns.
pub fn lineups(pages: &[&[Word]]) -> Vec<Lineup> {
    let mut out: Vec<Lineup> = vec![];
    for (p, words) in pages.iter().enumerate() {
        for mut l in lineups_on(p, words) {
            if l.headers.iter().all(|h| h.is_empty())
                && let Some(prev) = out.last()
                && prev.headers.len() == l.headers.len()
            {
                l.headers = prev.headers.clone();
            }
            out.push(l);
        }
    }
    out
}

/// One aluminium electrolytic capacitor of a lineup table.
#[derive(Clone, Debug, PartialEq)]
pub struct ElcapRow {
    pub page: usize,
    pub part: String,
    /// The mark printed in the row (`LineupRow::mark`): a different part number (an option) of the same values.
    pub mark: String,
    pub cap_uf: f64,
    /// Rated voltage: from a column, else the number beside the row's group, else from the part number (the EIA code
    /// "1C" = 16 V, or Rubycon's leading "16").
    pub volts: Option<f64>,
    /// Case diameter and length (mm).
    pub d_mm: f64,
    pub l_mm: f64,
    pub tan_d: Option<f64>,
    pub leak_ua: Option<f64>,
    /// (temperature in °C, frequency in Hz, impedance or ESR in Ω), as many as the table has.
    pub impedance: Vec<(f64, f64, f64)>,
    /// Rated ripple current (A rms) and the frequency and temperature it is given at.
    pub ripple_a: Option<f64>,
    pub ripple_freq_hz: f64,
    pub ripple_temp_c: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
    Cap,
    Volts,
    Case,
    TanD,
    Leak,
    /// (temperature, frequency)
    Z(f64, f64),
    /// (in mA, frequency, temperature)
    Ripple(bool, f64, f64),
    Other,
}

fn squash(s: &str) -> String {
    crate::text::normalize(s).to_lowercase().replace([' ', '（', '）', '(', ')'], "")
}

/// The temperature in a header ("20℃/ 100kHz" → 20, "－10℃/" → −10).
pub fn temperature_in(h: &str) -> Option<f64> {
    let h: String = h.chars().map(|c| match c {
        '－' | '−' | '–' | '—' => '-',
        '˚' | '°' | 'º' => '℃',
        c => c,
    }).collect();
    let mut h = h.replace("℃c", "℃").replace("℃C", "℃");
    // the OCR reads the degree sign as an O: "20OC", "105oc"
    for oc in ["OC", "oc", "Oc", "oC"] {
        while let Some(i) = h.find(oc).filter(|&i| h[..i].ends_with(|c: char| c.is_ascii_digit())) {
            h.replace_range(i..i + 2, "℃");
        }
    }
    let at = h.find('℃')?;
    let before = &h[..at];
    let start = before.rfind(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+')).map(|i| i + before[i..].chars().next().unwrap().len_utf8()).unwrap_or(0);
    number(&before[start..])
}

/// The frequency in a header ("100kHz" → 100 000, "120Hz" → 120).
pub fn frequency_in(h: &str) -> Option<f64> {
    let low = h.to_lowercase().replace(' ', "");
    let at = low.find("hz")?;
    let (head, k) = match low[..at].strip_suffix('k') {
        Some(head) => (head, 1e3),
        None => match low[..at].strip_suffix('m') {
            Some(head) => (head, 1e6),
            None => (&low[..at], 1.0),
        },
    };
    let start = head.rfind(|c: char| !(c.is_ascii_digit() || c == '.')).map(|i| i + head[i..].chars().next().unwrap().len_utf8()).unwrap_or(0);
    number(&head[start..]).map(|v| v * k)
}

/// The frequency of a header that gives a range ("10 to 200kHz", read as 200 kHz): the usual 100 kHz when it is inside.
fn usual_in_range(header: &str, to: f64) -> f64 {
    let low = header.to_lowercase();
    let from = ["to", "~", "～", "〜"].iter().find_map(|s| {
        let before = &low[..low.rfind(s)?];
        let digits: String = before.trim_end().chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        number(&digits.chars().rev().collect::<String>())
    });
    let unit = if to >= 1e3 { 1e3 } else { 1.0 };
    if from.is_some_and(|a| a * unit <= 100e3) && to > 100e3 { 100e3 } else { to }
}

fn role(header: &str, cells: &[&str]) -> Role {
    let h = squash(header);
    let decimals = cells.iter().filter(|c| c.contains('.')).count() * 2 > cells.len();
    // the cells before the words: a caption over the whole table ("Rated Ripple Current (mA rms / 105 °C, 100 kHz)", Rubycon
    // ZLH) leaves one of its words over the case sizes
    if cells.iter().filter(|c| case_size(c).is_some()).count() * 2 > cells.len() {
        return Role::Case;
    }
    if h.contains("ripple") || h.contains("リップル") {
        // in mA when the header says so, or (its unit lost) when the values are what mA would be: a table's ripple
        // currents in A are below 20, in mA mostly above
        let mut vals: Vec<f64> = cells.iter().filter_map(|c| number(c)).collect();
        vals.sort_by(|a, b| a.total_cmp(b));
        let big = vals.get(vals.len() / 2).is_some_and(|m| *m >= 20.0);
        let ma = h.contains("ma") || (!h.contains("arms") && !h.contains("(a") && big);
        return Role::Ripple(ma, frequency_in(header).unwrap_or(100e3), temperature_in(header).unwrap_or(105.0));
    }
    if h.contains("leakage") || h.contains("漏れ") || h.contains("µa") || h.contains("μa") {
        return Role::Leak;
    }
    // (before tan δ: "capacitance" has "tan" in it)
    if h.contains("capacitance") || h.contains("µf") || h.contains("μf") || h.contains("容量") {
        return Role::Cap;
    }
    if h.contains("tan") {
        return Role::TanD;
    }
    if h.contains("impedance") || h.contains("esr") || h.contains("インピーダンス") || ((h.contains("khz") || h.contains('ω')) && decimals) {
        return Role::Z(temperature_in(header).unwrap_or(20.0), frequency_in(header).unwrap_or(100e3));
    }
    if h.contains("voltage") || h.contains("電圧") || h == "v" || h == "wv" {
        return Role::Volts;
    }
    Role::Other
}

/// One power inductor of a lineup table (Bourns SRN6045: part number, L, tolerance, Q, test frequency, SRF, DCR,
/// Irms, Isat).
#[derive(Clone, Debug, PartialEq)]
pub struct InductorRow {
    pub page: usize,
    pub part: String,
    pub l_uh: f64,
    /// Tolerance (± %).
    pub tol_pct: Option<f64>,
    /// DC resistance (Ω) and whether the table gives it as a maximum (else typical).
    pub dcr_ohm: Option<f64>,
    pub dcr_max: bool,
    /// The current that warms the part by the data sheet's rise (A rms).
    pub i_rms: Option<f64>,
    /// The current at which the inductance has fallen by the data sheet's drop (A).
    pub i_sat: Option<f64>,
    /// Self-resonant frequency (Hz).
    pub srf_hz: Option<f64>,
    /// Q and the frequency it is measured at (Hz; Bourns: "Q (Ref.)" and "Test Freq. (MHz)").
    pub q: Option<f64>,
    pub q_hz: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum IndRole {
    L,
    Tol,
    /// (in mΩ, a maximum)
    Dcr(bool, bool),
    Irms,
    Isat,
    /// in MHz
    Srf,
    Q,
    /// The test frequency of Q (in MHz unless the header says kHz)
    TestFreq(bool),
    Other,
}

fn ind_role(header: &str) -> IndRole {
    let h = squash(header);
    let words: Vec<String> = crate::text::normalize(header).split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string()).collect();
    let micro_h = h.contains("µh") || h.contains("μh") || h.contains("uh");
    // an inductance header that a two-line heading ran into the tolerance's ("L (μH) Tolerance", TDK VLS5045EX)
    if micro_h && !h.contains("freq") {
        return IndRole::L;
    }
    // TDK's "Measuring frequency Tolerance (MHz)": the frequency's column, the tolerance's word from the line above
    if h.contains("tol") && !h.contains("freq") {
        return IndRole::Tol;
    }
    if h.contains("isat") || h.contains("saturation") || h.contains("飽和") {
        return IndRole::Isat;
    }
    if h.contains("irms") || (h.contains("ir") && h.contains("temp")) || h.contains("heat") || h.contains("温度上昇") || h.contains("rated current") || h.contains("ratedcurrent") || h.contains("idc") || h.contains("itemp") {
        return IndRole::Irms;
    }
    if h.contains("dcr") || h.contains("rdc") || h.contains("resistance") || h.contains("直流抵抗") {
        // "(mW)": the Ω drawn from a symbol font whose letter is W (Bourns SRR1260); a resistance is never in watts
        return IndRole::Dcr(h.contains("mω") || h.contains("mohm") || h.ends_with("mw") || h.contains("mwmax") || h.contains("maxmw"), h.contains("max"));
    }
    if h.contains("srf") || h.contains("self-resonant") || h.contains("selfresonant") {
        return IndRole::Srf;
    }
    if words.iter().any(|w| w.eq_ignore_ascii_case("q")) {
        return IndRole::Q;
    }
    if h.contains("freq") && !h.contains("inductance") {
        return IndRole::TestFreq(h.contains("khz"));
    }
    if h.contains("test") || h.contains("freq") {
        return IndRole::Other;
    }
    if h.contains("inductance") || micro_h || words.iter().any(|w| w == "l") {
        return IndRole::L;
    }
    IndRole::Other
}

/// The power inductors of the lineup tables: rows with an inductance column.
pub fn inductor(tables: &[Lineup]) -> Vec<InductorRow> {
    let mut out = vec![];
    for t in tables {
        let roles: Vec<IndRole> = t.headers.iter().map(|h| ind_role(h)).collect();
        // a current given as max. and typ. (TDK: "Isat (A)max." then "Isat (A)typ."): the max., the rating the maker holds to
        let max_col: Vec<bool> = t.headers.iter().map(|h| squash(h).contains("max")).collect();
        let Some(l_col) = roles.iter().position(|r| *r == IndRole::L) else { continue };
        for r in &t.rows {
            let (mut isat_max, mut irms_max) = (false, false);
            let Some(l_uh) = number(&r.cells[l_col]) else { continue };
            let mut row = InductorRow { page: t.page, part: r.part.clone(), l_uh, tol_pct: None, dcr_ohm: None, dcr_max: false, i_rms: None, i_sat: None, srf_hz: None, q: None, q_hz: None };
            for (i, role) in roles.iter().enumerate() {
                let Some(v) = number(&r.cells[i]) else { continue };
                match *role {
                    IndRole::Tol => row.tol_pct = Some(v),
                    IndRole::Dcr(milli, max) => {
                        row.dcr_ohm = Some(if milli { v / 1000.0 } else { v });
                        row.dcr_max = max;
                    }
                    IndRole::Irms if !irms_max => {
                        row.i_rms = Some(v);
                        irms_max = max_col[i];
                    }
                    IndRole::Isat if !isat_max => {
                        row.i_sat = Some(v);
                        isat_max = max_col[i];
                    }
                    IndRole::Srf => row.srf_hz = Some(v * 1e6),
                    IndRole::Q => row.q = Some(v),
                    IndRole::TestFreq(khz) => row.q_hz = Some(v * if khz { 1e3 } else { 1e6 }),
                    _ => {}
                }
            }
            out.push(row);
        }
    }
    out
}

/// Rated voltage from a capacitor's part number: the EIA code after the series letters (Nichicon "UHE1C331MPD",
/// Panasonic "EEUFR1C101": "1C" = 16 V), or the number it starts with (Rubycon "16ZLH1000MEFC").
pub fn volts_of_part(part: &str) -> Option<f64> {
    const EIA: &[(&str, f64)] = &[
        ("0G", 4.0), ("0J", 6.3), ("1A", 10.0), ("1C", 16.0), ("1E", 25.0), ("1V", 35.0), ("1H", 50.0), ("1J", 63.0), ("1K", 80.0),
        ("2A", 100.0), ("2C", 160.0), ("2D", 200.0), ("2E", 250.0), ("2V", 350.0), ("2G", 400.0), ("2W", 450.0), ("2H", 500.0),
    ];
    let p = part.trim().to_ascii_uppercase();
    let lead: String = p.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    if !lead.is_empty() {
        return number(&lead);
    }
    let letters = p.chars().take_while(|c| c.is_ascii_alphabetic()).count();
    let code = p.get(letters..letters + 2)?;
    EIA.iter().find(|e| e.0 == code).map(|e| e.1)
}

/// The aluminium electrolytic capacitors of the lineup tables: rows with a capacitance and a case size.
pub fn electrolytic(tables: &[Lineup]) -> Vec<ElcapRow> {
    let mut out = vec![];
    for t in tables {
        let mut roles: Vec<Role> = (0..t.headers.len())
            .map(|i| {
                let cells: Vec<&str> = t.rows.iter().map(|r| r.cells[i].as_str()).filter(|c| !c.is_empty()).collect();
                if t.rows.iter().all(|r| r.cells[i].is_empty() || r.cells[i] == r.part) && !cells.is_empty() {
                    return Role::Other;
                }
                role(&t.headers[i], &cells)
            })
            .collect();
        // "Rated Ripple (mArms)" written once over two columns lands on one of them (Nichicon UPM: "105℃/ 10 to 200kHz" and
        // "105℃/ 120Hz"): the other, beside it with a frequency and a temperature of its own, is a ripple current too
        for i in 0..roles.len() {
            let beside = [i.checked_sub(1), Some(i + 1)].into_iter().flatten().find_map(|k| match roles.get(k) {
                Some(Role::Ripple(ma, ..)) => Some(*ma),
                _ => None,
            });
            if let (Role::Other, Some(ma), Some(f), Some(temp)) = (roles[i], beside, frequency_in(&t.headers[i]), temperature_in(&t.headers[i])) {
                roles[i] = Role::Ripple(ma, usual_in_range(&t.headers[i], f), temp);
            }
        }
        // no capacitance header: the first number column left of the case size
        let cap_col = roles.iter().position(|r| *r == Role::Cap).or_else(|| {
            let case = roles.iter().position(|r| *r == Role::Case)?;
            (0..case).rev().find(|&i| roles[i] == Role::Other && t.rows.iter().any(|r| number(&r.cells[i]).is_some()))
        });
        // the case: one column "8×11.5", or a diameter column "øD" and the length column right of it (Panasonic FK)
        let case_col = roles.iter().position(|r| *r == Role::Case);
        let d_col = t.headers.iter().position(|h| matches!(squash(h).as_str(), "ød" | "φd" | "ϕd" | "d"));
        let (Some(cap_col), true) = (cap_col, case_col.is_some() || d_col.is_some()) else { continue };
        for r in &t.rows {
            let case = match (case_col, d_col) {
                (Some(c), _) => case_size(&r.cells[c]),
                (None, Some(d)) => number(&r.cells[d]).zip(r.cells.get(d + 1).and_then(|l| number(l))),
                _ => None,
            };
            let (Some(cap_uf), Some((d, l))) = (number(&r.cells[cap_col]), case) else { continue };
            let mut row = ElcapRow {
                page: t.page,
                part: r.part.clone(),
                mark: r.mark.clone(),
                cap_uf,
                volts: None,
                d_mm: d,
                l_mm: l,
                tan_d: None,
                leak_ua: None,
                impedance: vec![],
                ripple_a: None,
                ripple_freq_hz: 100e3,
                ripple_temp_c: 105.0,
            };
            for (i, role) in roles.iter().enumerate() {
                let Some(v) = number(&r.cells[i]) else { continue };
                match *role {
                    Role::Volts => row.volts = Some(v),
                    Role::TanD => row.tan_d = Some(v),
                    Role::Leak => row.leak_ua = Some(v),
                    Role::Z(t, f) => row.impedance.push((t, f, v)),
                    // two columns (Nichicon UPM: "10 to 200 kHz" and "120 Hz"): the higher frequency's, the one the series'
                    // coefficients are 1 at
                    Role::Ripple(ma, f, t) if row.ripple_a.is_none() || f > row.ripple_freq_hz => {
                        row.ripple_a = Some(if ma { v / 1000.0 } else { v });
                        row.ripple_freq_hz = f;
                        row.ripple_temp_c = t;
                    }
                    _ => {}
                }
            }
            if row.volts.is_none() {
                row.volts = number(&r.group).or_else(|| volts_of_part(&row.part));
            }
            out.push(row);
        }
    }
    out
}

/// One zener diode of a lineup table (Vishay 1N4728A to 1N4761A: VZ, IZT1, IZT2, IR at VR, ZZT, ZZK, the surge and
/// the regulator currents). Volts, amperes and ohms.
#[derive(Clone, Debug, PartialEq)]
pub struct ZenerRow {
    pub page: usize,
    pub part: String,
    /// The nominal zener voltage (the middle of min and max when the table has no nominal column).
    pub vz: f64,
    /// The test current of VZ and ZZT.
    pub izt: Option<f64>,
    /// The knee's test current, of ZZK (Vishay's IZT2, onsemi's IZK).
    pub izk: Option<f64>,
    pub zzt: Option<f64>,
    /// The table's ZZT is typical (Vishay), else a maximum (onsemi, Diodes).
    pub zzt_typ: bool,
    pub zzk: Option<f64>,
    /// The reverse leakage (max) at VR.
    pub ir: Option<f64>,
    pub vr: Option<f64>,
    /// The most current that keeps within the power rating (IZM).
    pub izm: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ZRole {
    /// (which of min, nom, max: −1, 0, 1)
    Vz(i8),
    Izt,
    Izk,
    Zzt,
    Zzk,
    Ir,
    Vr,
    Izm,
    Other,
}

/// A zener table's column: the first symbol of its header that is not a condition ("ZZT at IZT1": ZZT), and the
/// divisor of its unit (a header without one takes the usual unit of the symbol: mA for the currents, µA for IR).
fn zener_role(header: &str) -> (ZRole, f64) {
    let low = crate::text::normalize(header).to_lowercase();
    if low.contains("surge") {
        return (ZRole::Other, 1.0);
    }
    let raw: Vec<&str> = low.split_whitespace().collect();
    let words: Vec<String> = raw.iter().map(|w| w.trim_matches(|c: char| !(c.is_alphanumeric() || c == 'µ' || c == 'μ' || c == 'ω')).to_string()).collect();
    let mut role = ZRole::Other;
    // the word after "at" or "@" is a condition ("ZZT at IZT1", "IR @ VR", "@IZT")
    let mut after_at = false;
    let mut cond = None;
    for (w, raw) in words.iter().zip(&raw) {
        if w == "at" || *raw == "@" {
            after_at = true;
            continue;
        }
        if raw.starts_with('@') {
            after_at = true;
        }
        let r = match w.as_str() {
            "vz" => ZRole::Vz(0),
            "izt" | "izt1" => ZRole::Izt,
            "izk" | "izt2" => ZRole::Izk,
            "zzt" | "zz" => ZRole::Zzt,
            "zzk" => ZRole::Zzk,
            "ir" | "irm" => ZRole::Ir,
            "vr" => ZRole::Vr,
            "izm" => ZRole::Izm,
            _ => {
                after_at = false;
                continue;
            }
        };
        if !after_at {
            role = r;
            break;
        }
        // a header that is only the condition ("@ IZT mA" over onsemi's test currents) is that symbol's column
        cond.get_or_insert(r);
        after_at = false;
    }
    if role == ZRole::Other && let Some(r) = cond {
        role = r;
    }
    let has = |u: &str| words.iter().any(|w| w == u);
    if let ZRole::Vz(_) = role {
        role = ZRole::Vz(if has("min") { -1 } else if has("max") && !has("nom") { 1 } else { 0 });
    }
    // the divisor of the unit (mA: 1000), so the volts and amperes come out as the table prints them ("0.0045")
    let per = if has("ma") {
        1e3
    } else if has("µa") || has("μa") || has("ua") {
        1e6
    } else if has("na") {
        1e9
    } else if has("a") || has("v") || has("volts") || has("ω") || has("ohm") || has("ohms") {
        1.0
    } else {
        match role {
            ZRole::Izt | ZRole::Izk | ZRole::Izm => 1e3,
            ZRole::Ir => 1e6,
            _ => 1.0,
        }
    };
    (role, per)
}

/// The zener diodes of the lineup tables: rows with a VZ column. A column whose header is only "Min", "Nom" or "Max"
/// is VZ's when it stands right of a VZ column (onsemi's three columns under one "VZ (Volts)").
pub fn zener(tables: &[Lineup]) -> Vec<ZenerRow> {
    let mut out = vec![];
    for t in tables {
        let mut cols: Vec<(ZRole, f64)> = t.headers.iter().map(|h| zener_role(h)).collect();
        for i in 1..cols.len() {
            let h = crate::text::normalize(&t.headers[i]).to_lowercase();
            let w = h.trim().trim_end_matches('.');
            if cols[i].0 == ZRole::Other && matches!(cols[i - 1].0, ZRole::Vz(_)) && matches!(w, "min" | "nom" | "max" | "typ") {
                cols[i] = (ZRole::Vz(match w { "min" => -1, "max" => 1, _ => 0 }), cols[i - 1].1);
            }
        }
        if !cols.iter().any(|c| matches!(c.0, ZRole::Vz(_))) {
            continue;
        }
        let zzt_typ = t.headers.iter().zip(&cols).any(|(h, c)| c.0 == ZRole::Zzt && crate::text::normalize(h).to_lowercase().split_whitespace().any(|w| w.trim_matches('.') == "typ"));
        for r in &t.rows {
            let mut row = ZenerRow { page: t.page, part: r.part.clone(), vz: f64::NAN, izt: None, izk: None, zzt: None, zzt_typ, zzk: None, ir: None, vr: None, izm: None };
            let (mut nom, mut lo, mut hi) = (None, None, None);
            for (i, (role, k)) in cols.iter().enumerate() {
                let Some(v) = number(&r.cells[i]) else { continue };
                let v = v / k;
                match role {
                    ZRole::Vz(0) => nom = nom.or(Some(v)),
                    ZRole::Vz(-1) => lo = Some(v),
                    ZRole::Vz(_) => hi = Some(v),
                    ZRole::Izt => row.izt = row.izt.or(Some(v)),
                    ZRole::Izk => row.izk = Some(v),
                    ZRole::Zzt => row.zzt = Some(v),
                    ZRole::Zzk => row.zzk = Some(v),
                    ZRole::Ir => row.ir = row.ir.or(Some(v)),
                    ZRole::Vr => row.vr = Some(v),
                    ZRole::Izm => row.izm = Some(v),
                    ZRole::Other => {}
                }
            }
            let Some(vz) = nom.or(lo.zip(hi).map(|(a, b)| (a + b) / 2.0)) else { continue };
            row.vz = vz;
            out.push(row);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words of one line at height `y`: (left, text) pairs, 6 points per character.
    fn line(y: f32, cells: &[(f32, &str)]) -> Vec<Word> {
        cells.iter().map(|(x, t)| Word::for_test(t, *x, y - 7.0, *x + 5.0 * t.chars().count() as f32, y)).collect()
    }

    /// Nichicon UHE's Dimensions table (page 3 of e-uhe.pdf, CAT.8100M) as its words lie: the header over two columns
    /// of impedance, the rated voltage written once beside its group of rows (and on a row's line).
    fn uhe_page() -> Vec<Word> {
        let mut w = vec![];
        w.extend(line(102.0, &[(337.0, "Impedance（Ω）"), (280.0, "Leakage"), (303.0, "Current")]));
        w.extend(line(108.0, &[(125.0, "Rated"), (410.0, "Rated"), (431.0, "Ripple"), (49.0, "Rated"), (70.0, "Voltage")]));
        w.extend(line(111.0, &[(354.0, "max."), (189.0, "Case"), (207.0, "Size"), (289.0, "（µA）")]));
        w.extend(line(116.0, &[(250.0, "tan"), (262.0, "δ"), (115.0, "Capacitance"), (413.0, "（mArms）"), (488.0, "Part"), (503.0, "Number")]));
        w.extend(line(121.0, &[(186.0, "φD×L（mm）"), (284.0, "at"), (291.0, "20℃"), (335.0, "20℃/"), (368.0, "－10℃/")]));
        w.extend(line(125.0, &[(123.0, "（µF）"), (401.0, "（105℃/100kHz）")]));
        w.extend(line(128.5, &[(331.0, "100kHz"), (368.0, "100kHz")]));
        let rows = [
            (142.9, ["330", "8×11.5", "0.16", "52.8", "0.13", "0.52", "640", "UHE1C331MPD"]),
            (156.3, ["470", "8×15", "0.16", "75.2", "0.087", "0.35", "840", "UHE1C471MPD"]),
            (169.7, ["1000", "10×20", "0.16", "160", "0.046", "0.18", "1400", "UHE1C102MPD"]),
            (183.0, ["2200", "12.5×25", "0.18", "352", "0.027", "0.089", "2230", "UHE1C222MHD"]),
            (196.4, ["2200", "18×15", "0.18", "352", "0.043", "0.11", "2210", "UHE1C222MHD6"]),
        ];
        let xs = [127.0, 192.0, 252.0, 293.0, 334.0, 371.0, 423.0, 481.0];
        for (y, cells) in rows {
            let c: Vec<(f32, &str)> = xs.iter().copied().zip(cells.iter().copied()).collect();
            w.extend(line(y, &c));
        }
        // the group's voltage, once, on a row's line and under it
        w.extend(line(196.4, &[(67.0, "16")]));
        w.extend(line(207.4, &[(60.0, "（1C）")]));
        // the table's title (left of the columns) and the page's, well above
        w.extend(line(87.5, &[(52.0, "Dimensions")]));
        w.extend(line(58.1, &[(42.0, "UHE"), (300.0, "ELECTROLYTIC")]));
        w
    }

    /// The column headers of Bourns' inductor tables: SRR1260 writes the DC resistance "RDC Max. (mW)" (its Ω drawn in a
    /// symbol font whose letter is W) and Q as "Q (Typ.)"; SRN4018 "DCR (Ω) Max.".
    #[test]
    fn the_inductor_headers_of_bourns_tables() {
        assert_eq!(ind_role("RDC Max. (mW)"), IndRole::Dcr(true, true));
        assert_eq!(ind_role("DCR (Ω) Max."), IndRole::Dcr(false, true));
        assert_eq!(ind_role("Q (Typ.)"), IndRole::Q);
        assert_eq!(ind_role("Test Freq. (MHz)"), IndRole::TestFreq(false));
        assert_eq!(ind_role("I sat Typ. (A)"), IndRole::Isat);
        // TDK VLS: headings of two lines run together
        assert_eq!(ind_role("L (μH) Tolerance"), IndRole::L);
        assert_eq!(ind_role("CHARACTERISTICS Measuring frequency Tolerance (MHz)"), IndRole::TestFreq(false));
        assert_eq!(ind_role("Itemp (A)max."), IndRole::Irms);
        assert_eq!(ind_role("current \u{f02a} Isat (A)typ."), IndRole::Isat);
    }

    #[test]
    fn the_rows_and_columns_of_a_capacitor_lineup() {
        let page = uhe_page();
        let l = lineup_on(2, &page).unwrap();
        assert_eq!(l.rows.len(), 5, "{l:?}");
        assert_eq!(l.headers.len(), 8, "{:?}", l.headers);
        assert!(l.headers[0].contains("Capacitance") && l.headers[1].contains("Case"), "{:?}", l.headers);
        assert!(l.headers[6].contains("Ripple") && l.headers[6].contains("100kHz"), "{:?}", l.headers);
        assert!(l.headers[5].contains("－10℃"), "{:?}", l.headers);
        assert_eq!(l.rows[4].part, "UHE1C222MHD6");
        assert_eq!(l.rows[4].cells[0], "2200", "the voltage beside the group is not a cell: {:?}", l.rows[4]);
    }

    #[test]
    fn electrolytic_values_from_the_lineup() {
        let page = uhe_page();
        let rows = electrolytic(&lineups(&[&[], &[], &page]));
        assert_eq!(rows.len(), 5);
        let r = &rows[2];
        assert_eq!((r.part.as_str(), r.cap_uf, r.volts, r.d_mm, r.l_mm), ("UHE1C102MPD", 1000.0, Some(16.0), 10.0, 20.0));
        assert_eq!((r.tan_d, r.leak_ua, r.ripple_a), (Some(0.16), Some(160.0), Some(1.4)));
        assert_eq!(r.impedance, vec![(20.0, 100e3, 0.046), (-10.0, 100e3, 0.18)]);
        assert_eq!((r.ripple_freq_hz, r.ripple_temp_c, r.page), (100e3, 105.0, 2));
    }

    #[test]
    fn rated_voltage_from_the_part_number() {
        assert_eq!(volts_of_part("UHE1C331MPD"), Some(16.0));
        assert_eq!(volts_of_part("EEUFR1H101"), Some(50.0));
        assert_eq!(volts_of_part("UHE0J681MPD"), Some(6.3));
        assert_eq!(volts_of_part("16ZLH1000MEFC10X16"), Some(16.0));
        assert_eq!(volts_of_part("ABC"), None);
    }

    /// A zener table's columns by the first symbol of the header that is not a condition: Vishay's headers as the lineup
    /// reads them, and onsemi's and Diodes' ways ("@ IZT", three columns under one "VZ (Volts)").
    #[test]
    fn zener_columns_by_their_symbols() {
        let vishay = ["PART NUMBER", "ZENER VOLTAGE RANGE (1) VZ at IZT1 V NOM.", "TEST IZT1 mA", "CURRENT IZT2 mA", "REVERSE CURRENT IR at μA MAX.", "LEAKAGE VR V", "DYNAMIC RESISTANCE f = 1 ZZT at IZT1 Ω TYP.", "kHz ZZK at IZT2 MAX.", "SURGE CURRENT (3) IR mA", "REGULATOR CURRENT (2) IZM mA MAX."];
        let roles: Vec<(ZRole, f64)> = vishay.iter().map(|h| zener_role(h)).collect();
        use ZRole::*;
        assert_eq!(roles, vec![(Other, 1.0), (Vz(0), 1.0), (Izt, 1e3), (Izk, 1e3), (Ir, 1e6), (Vr, 1.0), (Zzt, 1.0), (Zzk, 1.0), (Other, 1.0), (Izm, 1e3)]);
        assert_eq!(zener_role("ZZK @ IZK Ω"), (Zzk, 1.0));
        assert_eq!(zener_role("IR @ VR μA"), (Ir, 1e6));
        assert_eq!(zener_role("Zener Voltage VZ (Volts) Min"), (Vz(-1), 1.0));
        // onsemi: "VZ (Volts)" over Min, Nom, Max; the row's VZ is the nominal one
        let t = Lineup {
            page: 0,
            headers: ["Device", "VZ (Volts) Min", "Nom", "Max", "@ IZT mA", "ZZT @ IZT Ω"].map(String::from).to_vec(),
            rows: vec![LineupRow { part: "1N4733A".into(), cells: ["1N4733A", "4.85", "5.1", "5.36", "49", "7"].map(String::from).to_vec(), group: String::new(), mark: String::new() }],
        };
        let z = zener(&[t]);
        assert_eq!((z[0].vz, z[0].izt, z[0].zzt, z[0].zzt_typ), (5.1, Some(0.049), Some(7.0), false));
    }

    /// Nichicon UPM's two ripple currents under one heading: the 10 to 200 kHz column, not the 120 Hz one right of it. Rubycon
    /// ZLH's caption over the table leaves "Ripple" over the case sizes: they stay the case.
    #[test]
    fn two_ripple_columns_and_a_caption_over_the_table() {
        let row = |part: &str, cells: &[&str]| LineupRow { part: part.into(), cells: cells.iter().map(|c| c.to_string()).collect(), group: String::new(), mark: String::new() };
        let headers = |h: &[&str]| h.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let upm = Lineup {
            page: 1,
            headers: headers(&["Capacitance （µF）", "Case Size φD×L（mm）", "tan δ", "Impedance 20℃/ 100kHz", "105℃/ 10 to 200kHz", "Rated Ripple （mArms） 105℃/ 120Hz", "Part Number"]),
            rows: vec![row("UPM0J471MPD", &["470", "8×15", "0.22", "0.14", "550", "440", "UPM0J471MPD"]), row("UPM0J102MPD", &["1000", "10×20", "0.22", "0.075", "950", "820", "UPM0J102MPD"])],
        };
        let r = electrolytic(&[upm]);
        assert_eq!(r.iter().map(|r| (r.ripple_a, r.ripple_freq_hz, r.ripple_temp_c)).collect::<Vec<_>>(), [(Some(0.55), 100e3, 105.0), (Some(0.95), 100e3, 105.0)]);
        let zlh = Lineup {
            page: 1,
            headers: headers(&["静電容量 (μF)", "Ripple φD×L (mm)", "Current（mA 定格リプル Rated Ripple", "r.m.s./105℃, 20℃, 100kHz"]),
            rows: vec![row("", &["68", "5×11", "345", "0.220"]), row("", &["150", "6.3×11", "540", "0.094"])],
        };
        let r = electrolytic(&[zlh]);
        assert_eq!((r.len(), r[1].d_mm, r[1].ripple_a), (2, 6.3, Some(0.54)));
        assert_eq!((usual_in_range("120Hz", 120.0), usual_in_range("10 to 50kHz", 50e3), usual_in_range("10～200kHz", 200e3)), (120.0, 50e3, 100e3));
    }

    #[test]
    fn temperatures_and_frequencies_in_headers() {
        assert_eq!(temperature_in("－10℃/ 100kHz"), Some(-10.0));
        assert_eq!(temperature_in("（105℃/100kHz）"), Some(105.0));
        assert_eq!(temperature_in("at 20˚C"), Some(20.0));
        assert_eq!(frequency_in("（105℃/100kHz）"), Some(100e3));
        assert_eq!(frequency_in("120Hz"), Some(120.0));
    }
}

#[cfg(test)]
mod real_pdf {
    /// Vishay 1N4728A to 1N4761A (1n4728a.pdf, document 85816; skipped without the file in microohm-meter/): every row,
    /// the knee's current from the IZT2 column, the surge current's "IR" column left out.
    #[test]
    fn vishay_1n47xx_zeners() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/1n4728a.pdf");
        let Ok(ds) = crate::Datasheet::open_file(&path) else { return };
        let rows = ds.zener_rows();
        assert_eq!(rows.len(), 34);
        let r = rows.iter().find(|r| r.part == "1N4735A").unwrap();
        assert_eq!((r.vz, r.izt, r.izk, r.zzt, r.zzt_typ, r.zzk), (6.2, Some(0.041), Some(0.001), Some(2.0), true, Some(700.0)));
        assert_eq!((r.ir, r.vr, r.izm), (Some(10e-6), Some(3.0), Some(0.146)));
    }

    /// Nichicon UHE (e-uhe.pdf, CAT.8100M; skipped without the file in microohm-meter/): every row of its six pages.
    #[test]
    fn nichicon_uhe() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/e-uhe.pdf");
        let Ok(ds) = crate::Datasheet::open_file(&path) else { return };
        let rows = ds.electrolytic_rows();
        assert_eq!(rows.len(), 212);
        let r = rows.iter().find(|r| r.part == "UHE1H471MPD").unwrap();
        assert_eq!((r.cap_uf, r.volts, r.d_mm, r.l_mm, r.ripple_a), (470.0, Some(50.0), 10.0, 30.5, Some(1.69)));
        assert_eq!(r.impedance, vec![(20.0, 100e3, 0.043), (-10.0, 100e3, 0.17)]);
        // the leakage column says 0.01 CV in every row
        for r in &rows {
            let cv = 0.01 * r.cap_uf * r.volts.unwrap();
            assert!((r.leak_ua.unwrap() - cv).abs() < 0.06, "{r:?}");
        }
    }
}
