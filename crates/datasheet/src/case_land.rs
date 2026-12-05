//! The board lands of a surface-mount aluminium electrolytic capacitor by case (候補 Q3): Panasonic's "Table of board land
//! size vs. capacitor size" (a row per case code: "D8 (ø6.3x7.7L)  1.8  3.2  1.6", the lands' gap `a`, length `b` and
//! width `c`), with each case's size and base plate from the dimensions table ("Size code  øD  L  A, B  H …"). The
//! vibration-proof products' table (upper-case "A B C … H": lands of another shape) is not read.

use crate::text::Word;

/// One case's lands, mm.
#[derive(Clone, Debug, PartialEq)]
pub struct CaseLand {
    pub page: usize,
    /// The case code ("D8"); the first of a row that names two ("K16, K21").
    pub code: String,
    /// The diameter and, if the table or the dimensions table says, the length.
    pub d: f64,
    pub l: Option<f64>,
    /// The gap between the lands, their length (along the line through the two) and width.
    pub a: f64,
    pub b: f64,
    pub c: f64,
    /// The base plate's side ("A, B" of the dimensions table).
    pub base: Option<f64>,
}

/// The words grouped into lines (by their middle, 3 points), top to bottom, each left to right.
fn lines(words: &[Word]) -> Vec<Vec<&Word>> {
    let mid = |w: &Word| (w.rect.y0 + w.rect.y1) / 2.0;
    let mut ws: Vec<&Word> = words.iter().collect();
    ws.sort_by(|a, b| mid(a).total_cmp(&mid(b)));
    let mut out: Vec<Vec<&Word>> = vec![];
    let mut last = f32::MIN;
    for w in ws {
        if mid(w) - last > 3.0 || out.is_empty() {
            out.push(vec![]);
            last = mid(w);
        }
        out.last_mut().unwrap().push(w);
    }
    for l in &mut out {
        l.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
    }
    out
}

fn centre(w: &Word) -> f32 {
    (w.rect.x0 + w.rect.x1) / 2.0
}

/// A case code: a capital and up to three digits ("D", "D8", "H13"), with a comma when another follows.
fn is_code(t: &str) -> bool {
    let t = t.trim_end_matches(',');
    let mut c = t.chars();
    c.next().is_some_and(|f| f.is_ascii_uppercase()) && t.len() <= 4 && c.all(|d| d.is_ascii_digit())
}

/// "5.8±0.3" → 5.8, "10.0" → 10.
fn number(t: &str) -> Option<f64> {
    let t = t.split('±').next()?.trim();
    t.parse().ok().filter(|v: &f64| *v > 0.0)
}

/// "(ø6.3x7.7L)", "(ø6.3xL6.1）", "(ø18)" → (6.3, Some(7.7)), (6.3, Some(6.1)), (18, None).
fn size(t: &str) -> Option<(f64, Option<f64>)> {
    let t: String = t.chars().filter(|c| !"()（）øØφΦϕ".contains(*c)).collect::<String>().to_lowercase();
    let mut parts = t.split('x');
    let d = number(parts.next()?)?;
    let l = parts.next().and_then(|l| number(l.trim_matches('l')));
    Some((d, l))
}

/// The column of a value: the header word nearest its middle.
fn column<'a>(heads: &[(&'a str, f32)], w: &Word) -> Option<&'a str> {
    heads.iter().min_by(|a, b| (a.1 - centre(w)).abs().total_cmp(&(b.1 - centre(w)).abs())).map(|h| h.0)
}

/// The land table of a page: the header line "Size code  a  b  c" (lower-case letters), then a row per case until a line
/// in the table's columns that is not one.
pub fn land_table(page: usize, words: &[Word]) -> Vec<CaseLand> {
    let lines = lines(words);
    for (i, line) in lines.iter().enumerate() {
        let find = |t: &str| line.iter().find(|w| w.text == t);
        let (Some(code), Some(a), Some(b), Some(c)) = (line.iter().find(|w| w.text.eq_ignore_ascii_case("code")), find("a"), find("b"), find("c")) else { continue };
        if !(code.rect.x1 < a.rect.x0 && a.rect.x0 < b.rect.x0 && b.rect.x0 < c.rect.x0) {
            continue;
        }
        // the code column starts at "Size" (or "code"); words left of it are the figure beside the table
        let left = line.iter().rev().find(|w| w.rect.x1 <= code.rect.x0 + 1.0 && w.text.eq_ignore_ascii_case("size")).map_or(code.rect.x0, |s| s.rect.x0) - 30.0;
        let heads = [("a", centre(a)), ("b", centre(b)), ("c", centre(c))];
        let mut out = vec![];
        for row in &lines[i + 1..] {
            let cells: Vec<&&Word> = row.iter().filter(|w| w.rect.x0 >= left && w.rect.x1 <= c.rect.x1 + 20.0).collect();
            if cells.is_empty() {
                continue;
            }
            let codes: Vec<&str> = cells.iter().take_while(|w| is_code(&w.text)).map(|w| w.text.trim_end_matches(',')).collect();
            let sz = cells.iter().find_map(|w| w.text.starts_with(['(', '（']).then(|| size(&w.text)).flatten());
            let mut v = [None; 3];
            for w in cells.iter().filter(|w| w.rect.x0 > a.rect.x0 - 25.0) {
                if let (Some(n), Some(col)) = (number(&w.text), column(&heads, w)) {
                    v["abc".find(col).unwrap()] = Some(n);
                }
            }
            match (codes.first(), sz, v) {
                (Some(code), Some((d, l)), [Some(a), Some(b), Some(c)]) => out.push(CaseLand { page, code: code.to_string(), d, l, a, b, c, base: None }),
                _ if out.is_empty() => continue,
                _ => break,
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    vec![]
}

/// The dimensions table of a page: (code, øD, L, the base plate "A, B"), from the header "Size code  øD  L  A, B …".
pub fn case_sizes(words: &[Word]) -> Vec<(String, f64, f64, Option<f64>)> {
    let lines = lines(words);
    for (i, line) in lines.iter().enumerate() {
        let Some(code) = line.iter().find(|w| w.text.eq_ignore_ascii_case("code")) else { continue };
        let is = |w: &&&Word, f: &dyn Fn(&str) -> bool| w.rect.x0 > code.rect.x1 && f(&w.text);
        let Some(dh) = line.iter().find(|w| is(w, &|t| t.ends_with('D') && t.chars().count() == 2 && !t.starts_with(|c: char| c.is_ascii_alphanumeric()))) else { continue };
        let Some(lh) = line.iter().find(|w| is(w, &|t| t == "L")) else { continue };
        let base = line.iter().position(|w| is(&w, &|t| t == "A," || t == "A,B"));
        let mut heads: Vec<(&str, f32)> = line.iter().filter(|w| w.rect.x0 > code.rect.x1).map(|w| (w.text.as_str(), centre(w))).collect();
        heads.push(("code", centre(code)));
        if let Some(k) = base {
            // "A," and "B" are one column
            let x = line.get(k + 1).filter(|w| w.text == "B").map_or(centre(line[k]), |b| (line[k].rect.x0 + b.rect.x1) / 2.0);
            heads.retain(|h| h.0 != "A," && h.0 != "A,B" && h.0 != "B");
            heads.push(("A,B", x));
        }
        let left = line.iter().rev().find(|w| w.rect.x1 <= code.rect.x0 + 1.0 && w.text.eq_ignore_ascii_case("size")).map_or(code.rect.x0, |s| s.rect.x0) - 30.0;
        let mut out = vec![];
        for row in &lines[i + 1..] {
            let cells: Vec<&&Word> = row.iter().filter(|w| w.rect.x0 >= left).collect();
            let Some(first) = cells.first().filter(|w| is_code(&w.text) && w.rect.x0 < dh.rect.x0 - 5.0) else {
                if out.is_empty() {
                    continue;
                }
                // a line of the tolerances ("+0.15 / −0.20") between rows: no code, no columns of ours
                if cells.iter().any(|w| matches!(column(&heads, w), Some(c) if c == dh.text || c == lh.text)) {
                    break;
                }
                continue;
            };
            let at = |name: &str| cells.iter().skip(1).filter(|w| column(&heads, w) == Some(name)).find_map(|w| number(&w.text));
            let (Some(d), Some(l)) = (at(&dh.text), at(&lh.text)) else { break };
            out.push((first.text.trim_end_matches(',').to_string(), d, l, base.and_then(|_| at("A,B"))));
        }
        if !out.is_empty() {
            return out;
        }
    }
    vec![]
}

impl crate::Datasheet {
    /// The land table's cases (the first page that has one), each with its length and base plate from the sheet's first
    /// dimensions table that names its code.
    pub fn case_lands(&self) -> Vec<CaseLand> {
        let Some(mut lands) = (0..self.page_count()).map(|p| land_table(p, self.words(p))).find(|l| !l.is_empty()) else { return vec![] };
        let sizes: Vec<_> = (0..self.page_count()).flat_map(|p| case_sizes(self.words(p))).collect();
        for c in &mut lands {
            if let Some((_, d, l, base)) = sizes.iter().find(|s| s.0 == c.code && (s.1 - c.d).abs() < 0.05) {
                (c.l, c.base) = (Some(*l).or(c.l), base.or(c.base));
                c.d = *d;
            }
        }
        lands
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(t: &str, x: f32, y: f32) -> Word {
        Word::for_test(t, x, y, x + 4.0 * t.chars().count() as f32, y + 7.0)
    }

    /// Panasonic FK's land table (ABA0000C1181, p.2): the figure's letters beside it are not cells, a row's size with or
    /// without the length, two codes in one row ("K16, K21"); the vibration-proof table under it (upper-case) is not read.
    #[test]
    fn panasonic_land_table() {
        let words = vec![
            w("Size", 349.0, 410.0), w("code", 369.0, 410.0), w("a", 435.0, 410.0), w("b", 484.0, 410.0), w("c", 533.0, 410.0), w("●", 50.0, 410.0), w("Standard", 63.0, 410.0),
            w("c", 111.0, 417.0),
            w("B", 330.0, 420.0), w("(ø4)", 338.0, 420.0), w("1.0", 432.0, 420.0), w("2.5", 481.0, 420.0), w("1.6", 530.0, 420.0),
            w("b", 162.0, 441.0),
            w("D8", 330.0, 448.0), w("(ø6.3x7.7L)", 343.0, 448.0), w("1.8", 432.0, 448.0), w("3.2", 481.0, 448.0), w("1.6", 530.0, 448.0),
            w("Land", 224.0, 456.0), w("space", 242.0, 456.0), w("E", 330.0, 456.0), w("(ø8x6.2L)", 338.0, 456.0), w("2.2", 432.0, 456.0), w("4.0", 481.0, 456.0), w("1.6", 530.0, 456.0),
            w("K16,", 330.0, 504.0), w("K21", 349.0, 504.0), w("(ø18)", 366.0, 504.0), w("6.0", 432.0, 504.0), w("7.9", 481.0, 504.0), w("2.5", 530.0, 504.0),
            w("Larger", 325.0, 518.0), w("dimension", 345.0, 518.0),
            w("Size", 344.0, 558.0), w("code", 364.0, 558.0), w("A", 410.0, 558.0), w("B", 429.0, 558.0), w("C", 449.0, 558.0),
            w("D", 330.0, 568.0), w("(ø6.3xL6.1）", 338.0, 568.0), w("1.2", 407.0, 568.0), w("3.6", 427.0, 568.0), w("3.2", 447.0, 568.0),
        ];
        let t = land_table(1, &words);
        let got: Vec<_> = t.iter().map(|c| (c.code.as_str(), c.d, c.l, c.a, c.b, c.c)).collect();
        assert_eq!(got, vec![("B", 4.0, None, 1.0, 2.5, 1.6), ("D8", 6.3, Some(7.7), 1.8, 3.2, 1.6), ("E", 8.0, Some(6.2), 2.2, 4.0, 1.6), ("K16", 18.0, None, 6.0, 7.9, 2.5)]);
    }

    /// Panasonic FK's dimensions table (p.1): the part number figure left of it, tolerance lines between rows, "A, B" as two
    /// words over one column.
    #[test]
    fn panasonic_dimensions_table() {
        let words = vec![
            w("Size", 272.0, 682.0), w("code", 285.0, 682.0), w("øD", 306.0, 682.0), w("L", 340.0, 682.0), w("A,", 367.0, 682.0), w("B", 376.0, 682.0), w("H", 402.0, 682.0), w("I", 435.0, 682.0),
            w("+0.15", 531.0, 690.0),
            w("D", 282.0, 712.0), w("6.3", 306.0, 712.0), w("5.8±0.3", 330.0, 712.0), w("6.6", 369.0, 712.0), w("7.8", 390.0, 712.0), w("max.", 403.0, 712.0), w("2.6", 431.0, 712.0),
            w("ー0.20", 531.0, 715.0),
            w("j", 70.0, 742.0), w("6.3", 108.0, 742.0), w("F", 283.0, 742.0), w("8.0", 306.0, 742.0), w("10.2±0.3", 328.0, 742.0), w("8.3", 369.0, 742.0), w("10.0", 388.0, 742.0), w("max.", 405.0, 742.0), w("3.4", 431.0, 742.0),
            w("・The", 270.0, 790.0), w("dimensions", 283.0, 790.0),
        ];
        assert_eq!(case_sizes(&words), vec![("D".to_string(), 6.3, 5.8, Some(6.6)), ("F".to_string(), 8.0, 10.2, Some(8.3))]);
    }

    /// The whole sheet (ABA0000C1181.pdf; skipped without the file in microohm-meter/): the ten cases of the bundled
    /// FK series' table (`crates/part-lib/elcaps/FK.elcap.json`), with the lengths and base plates of page 1.
    #[test]
    fn panasonic_fk_sheet() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/ABA0000C1181.pdf");
        let Ok(ds) = crate::Datasheet::open_file(&path) else { return };
        let got: Vec<_> = ds.case_lands().into_iter().map(|c| (c.code, c.d, c.l, c.a, c.b, c.c, c.base)).collect();
        let want = [
            ("B", 4.0, 5.8, 1.0, 2.5, 1.6, 4.3),
            ("C", 5.0, 5.8, 1.5, 2.8, 1.6, 5.3),
            ("D", 6.3, 5.8, 1.8, 3.2, 1.6, 6.6),
            ("D8", 6.3, 7.7, 1.8, 3.2, 1.6, 6.6),
            ("E", 8.0, 6.2, 2.2, 4.0, 1.6, 8.3),
            ("F", 8.0, 10.2, 3.1, 4.0, 2.0, 8.3),
            ("G", 10.0, 10.2, 4.6, 4.1, 2.0, 10.3),
            ("H13", 12.5, 13.5, 3.9, 6.2, 2.0, 13.5),
            ("J16", 16.0, 16.5, 6.0, 6.9, 2.5, 17.0),
            ("K16", 18.0, 16.5, 6.0, 7.9, 2.5, 19.0),
        ];
        let want: Vec<_> = want.iter().map(|&(c, d, l, a, b, cc, base)| (c.to_string(), d, Some(l), a, b, cc, Some(base))).collect();
        assert_eq!(got, want);
    }
}
