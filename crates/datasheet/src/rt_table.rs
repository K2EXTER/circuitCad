//! An NTC thermistor's resistance against temperature, from the table of its data sheet (候補 Q1): Vishay's "Resistance values at
//! intermediate temperatures", a row per temperature and a column per part, with the coefficient and the tolerance columns among
//! them.
//!
//! A column is known by what is in it rather than by its heading: the temperatures go up a step at a time, and a thermistor's
//! resistance falls at every one of them by the few per cent a kelvin an NTC has. The coefficient column (negative) and the
//! tolerance one (falls to 0 at 25 °C and rises again) are not like that.

use crate::figures::lines;
use crate::text::{Word, normalize};

/// One part's resistances.
#[derive(Clone, Debug, PartialEq)]
pub struct RtColumn {
    pub page: usize,
    /// The part number over the column as printed ("NTCLE100E3338***"), if there is one.
    pub part: Option<String>,
    /// (°C, Ω), the temperatures rising.
    pub points: Vec<(f64, f64)>,
}

impl RtColumn {
    pub fn at(&self, t: f64) -> Option<f64> {
        self.points.iter().find(|p| (p.0 - t).abs() < 0.01).map(|p| p.1)
    }

    /// The resistance at 25 °C.
    pub fn r25(&self) -> Option<f64> {
        self.at(25.0)
    }

    /// The B constant between two of the table's temperatures (K).
    pub fn b(&self, t1: f64, t2: f64) -> Option<f64> {
        let (r1, r2) = (self.at(t1)?, self.at(t2)?);
        Some((r1 / r2).ln() / (1.0 / (t1 + 273.15) - 1.0 / (t2 + 273.15)))
    }

    /// Whether the column is the part `name`'s: the printed number's fixed letters begin it ("NTCLE100E3103***" for
    /// NTCLE100E3103JB0).
    pub fn is_for(&self, name: &str) -> bool {
        let up = |t: &str| normalize(t).to_uppercase();
        self.part.as_deref().map(|p| up(p.trim_end_matches(['*', '.']))).is_some_and(|p| p.len() >= 5 && up(name).starts_with(&p))
    }
}

/// A number of a row: its value and where it stands.
struct Cell {
    v: f64,
    x0: f32,
    x1: f32,
}

/// The numbers of a line, a thousand printed in two words ("10 305") joined; None when it has another word than a number.
fn cells(line: &[&Word]) -> Option<Vec<Cell>> {
    let mut out: Vec<(String, f32, f32)> = vec![];
    for w in line {
        for t in w.text.split_whitespace() {
            let t = t.replace(['−', '–'], "-").replace(',', "");
            t.parse::<f64>().ok()?;
            match out.last_mut() {
                Some(l) if t.len() == 3 && t.bytes().all(|c| c.is_ascii_digit()) && w.rect.x0 - l.2 < 3.5 && !l.0.contains('.') && l.0.trim_start_matches('-').len() <= 3 => {
                    l.0 += &t;
                    l.2 = w.rect.x1;
                }
                _ => out.push((t, w.rect.x0, w.rect.x1)),
            }
        }
    }
    out.into_iter().map(|(t, x0, x1)| t.parse().ok().map(|v| Cell { v, x0, x1 })).collect()
}

/// The resistance columns of the tables of one page.
pub fn read(page: usize, words: &[Word]) -> Vec<RtColumn> {
    let lines = lines(words);
    let rows: Vec<Option<Vec<Cell>>> = lines.iter().map(|l| cells(l).filter(|c| c.len() >= 2)).collect();
    let mut out = vec![];
    let mut i = 0;
    while i < rows.len() {
        // a table: rows with as many numbers, the first of each going up
        let Some(first) = &rows[i] else {
            i += 1;
            continue;
        };
        let mut end = i + 1;
        while let Some(Some(r)) = rows.get(end) {
            let before = rows[end - 1].as_ref().map_or(f64::MAX, |b| b[0].v);
            if r.len() != first.len() || r[0].v <= before {
                break;
            }
            end += 1;
        }
        let table: Vec<&Vec<Cell>> = rows[i..end].iter().flatten().collect();
        if table.len() >= 5 && table[0][0].v >= -100.0 && table[table.len() - 1][0].v <= 400.0 && table.iter().any(|r| r[0].v == 25.0) {
            for k in 1..first.len() {
                let points: Vec<(f64, f64)> = table.iter().map(|r| (r[0].v, r[k].v)).collect();
                // 0.5 to 12 % less a kelvin, everywhere
                let ntc = points.iter().all(|p| p.1 > 0.0) && points.windows(2).all(|w| (0.005..0.12).contains(&((w[0].1 / w[1].1).ln() / (w[1].0 - w[0].0))));
                if !ntc {
                    continue;
                }
                let (x0, x1) = table.iter().fold((f32::MAX, f32::MIN), |a, r| (a.0.min(r[k].x0), a.1.max(r[k].x1)));
                let mid = (x0 + x1) / 2.0;
                // the headings: over the column, down to the table's first row
                let top = lines[i][0].baseline();
                let over: Vec<&Word> = words.iter().filter(|w| w.baseline() < top - 2.0 && w.baseline() > top - 75.0 && w.rect.x0 < mid && w.rect.x1 > mid).collect();
                let kilo = over.iter().any(|w| matches!(normalize(&w.text).trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']')), "kω" | "kohm" | "kohms"));
                let numbered = |w: &&&Word| w.text.chars().any(|c| c.is_ascii_digit()) && w.text.chars().any(|c| c.is_ascii_alphabetic()) && w.text.chars().count() >= 6;
                // (a part number spans its coefficient and tolerance columns too: the nearest one)
                let part = over.iter().filter(numbered).max_by(|a, b| a.baseline().total_cmp(&b.baseline())).copied().or_else(|| {
                    let near = |w: &&Word| w.baseline() < top - 2.0 && w.baseline() > top - 75.0 && numbered(&w) && w.rect.x1 > x0 - 90.0 && w.rect.x0 < x1 + 90.0;
                    words.iter().filter(near).min_by(|a, b| ((a.rect.x0 + a.rect.x1) / 2.0 - mid).abs().total_cmp(&((b.rect.x0 + b.rect.x1) / 2.0 - mid).abs()))
                });
                let part = part.map(|w| w.text.trim());
                // the number's end alone over the column ("333***"), its beginning once over several
                let end = over.iter().map(|w| w.text.trim()).find(|t| t.ends_with('*') && !t.contains(|c: char| c.is_ascii_alphabetic()));
                let part = match end {
                    Some(e) => words.iter().filter(|w| w.baseline() < top - 2.0 && w.text.starts_with(|c: char| c.is_ascii_alphabetic()) && numbered(&&w)).max_by(|a, b| a.baseline().total_cmp(&b.baseline())).map(|w| format!("{}{e}", w.text.trim())),
                    None => part.map(str::to_string),
                };
                // (22.6 kΩ × 1000 to the last digit printed)
                let ohms = |r: f64| if kilo { (r * 1e9).round() / 1e6 } else { r };
                out.push(RtColumn { page, part, points: points.into_iter().map(|(t, r)| (t, ohms(r))).collect() });
            }
        }
        i = end;
    }
    out
}

impl crate::Datasheet {
    /// The resistance-temperature columns of the whole sheet ([`read`]).
    pub fn rt_columns(&self) -> Vec<RtColumn> {
        (0..self.page_count()).flat_map(|p| read(p, self.words(p))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t: &str, x: f32, y: f32) -> Word {
        Word::for_test(t, x, y, x + 4.0 * t.chars().count() as f32, y + 8.0)
    }

    #[test]
    fn the_resistance_columns_are_told_from_the_others() {
        // Vishay's: two parts, the coefficient and the tolerance; a thousand with a space
        let mut w = vec![at("NTCLE100E3471***", 90.0, 60.0), at("NTCLE100E3681***", 190.0, 60.0), at("(Ω)", 112.0, 80.0), at("(Ω)", 212.0, 80.0)];
        let rows = [("-40", ["10 305", "14 910", "-5.75", "4.99"]), ("0", ["1330", "1925", "-4.6", "1.5"]), ("25", ["470.0", "680.0", "-4.0", "0.00"]), ("50", ["193.0", "279.2", "-3.6", "1.2"]), ("85", ["67.6", "97.8", "-3.0", "2.7"])];
        for (k, (t, v)) in rows.iter().enumerate() {
            let y = 100.0 + 12.0 * k as f32;
            w.push(at(t, 50.0, y));
            for (c, v) in v.iter().enumerate() {
                let mut x = 105.0 + 100.0 * c as f32;
                for part in v.split(' ') {
                    w.push(at(part, x, y));
                    x += 4.0 * part.len() as f32 + 2.0;
                }
            }
        }
        let c = read(0, &w);
        assert_eq!(c.len(), 2, "{c:?}");
        assert_eq!((c[0].at(-40.0), c[1].at(-40.0), c[0].r25()), (Some(10305.0), Some(14910.0), Some(470.0)));
        assert!(c[1].is_for("NTCLE100E3681JB0") && !c[0].is_for("NTCLE100E3681JB0"), "{c:?}");
        assert!((c[0].b(25.0, 85.0).unwrap() - 3450.0).abs() < 10.0, "{:?}", c[0].b(25.0, 85.0));
        // no 25 °C row, or a falling column that is no thermistor's
        assert!(read(0, &w.iter().filter(|w| w.rect.y0 != 124.0).cloned().collect::<Vec<_>>()).is_empty());
    }

    /// Vishay's NTCLE100E3 (`microohm-meter/`, not in the repository): every part's B from the table is the B25/85 of its
    /// material (3977 K for the 10 kΩ one).
    #[test]
    #[ignore]
    fn vishays_tables() {
        let f = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/ntcle100.pdf");
        let Ok(ds) = crate::Datasheet::open_file(&f) else { return };
        let all = ds.rt_columns();
        let ten: Vec<&RtColumn> = all.iter().filter(|c| c.is_for("NTCLE100E3103JB0")).collect();
        assert_eq!((ten.len(), all.len()), (1, 37));
        assert_eq!(all.iter().filter(|c| c.is_for("NTCLE100E3104JB0")).map(|c| c.r25()).collect::<Vec<_>>(), [Some(100e3)], "a number in two lines");
        assert!(ten[0].points.len() == 39 && ten[0].r25() == Some(10000.0) && (ten[0].b(25.0, 85.0).unwrap() - 3977.0).abs() < 3.0, "{:?}", ten[0]);
    }
}
