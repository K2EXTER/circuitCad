//! The makers' recommended lands of the common packages (`lands.json`), to measure a part's pads against: a pin in the wrong place (a
//! footprint drawn from below: about ninety bundled parts once were) and a wrong pitch, row distance or pad size. A part may lie
//! turned by quarter turns, not turned over, and pad sizes differ between makers, so only the gross ones are said.
//!
//! The numbers are the drawings' **dimensions**, never lengths measured on the picture: a land drawing need not be to scale (onsemi's
//! SOT-89, CASE 528AG, writes a 1.50 mm pitch and draws 1.70 mm by its own 2.00 mm). Where the two differ the dimension holds.

use crate::PartDef;
use serde::Deserialize;

/// One pad: its pin ("*": either end of a part without a pin 1, a diode's), centre and size (mm, y up).
type Pad = (String, f64, f64, f64, f64);

#[derive(Clone, Debug, Deserialize)]
pub struct Land {
    /// "SOT-23".
    pub package: String,
    /// The footprint names of the parts in it.
    pub footprints: Vec<String>,
    /// Whose drawing it is.
    pub from: String,
    #[serde(default)]
    pub pads: Vec<Pad>,
    /// Instead of `pads`, two rows: pins, pitch, the rows' centre distance, the pads' length across and width along the rows.
    #[serde(default)]
    pub dual: Option<(usize, f64, f64, f64, f64)>,
}

impl Land {
    fn pads(&self) -> Vec<Pad> {
        let Some((n, pitch, rows, len, width)) = self.dual else { return self.pads.clone() };
        let half = n / 2;
        let top = (half as f64 - 1.0) * pitch / 2.0;
        (0..n)
            .map(|i| {
                // pin 1 at the top left, down that side and up the other
                let (x, k) = if i < half { (-rows / 2.0, i) } else { (rows / 2.0, n - 1 - i) };
                ((i + 1).to_string(), x, top - k as f64 * pitch, len, width)
            })
            .collect()
    }
}

/// The lands on file.
pub fn all() -> &'static [Land] {
    static LANDS: std::sync::OnceLock<Vec<Land>> = std::sync::OnceLock::new();
    LANDS.get_or_init(|| serde_json::from_str(include_str!("../lands.json")).unwrap_or_default())
}

/// How far a pad's centre may be from the maker's (mm), and how much smaller or larger it may be than the maker's.
const OFF: f64 = 0.45;
const SIZE: (f64, f64) = (0.5, 2.0);

/// What is wrong with `part`'s pads beside the maker's land of its package; None: no land of that footprint's name is on file.
/// Pads the land does not have (an exposed pad under the body) are left alone. The land comes back with its `pads` turned as the part lies.
pub fn check(part: &PartDef) -> Option<(Land, Vec<String>)> {
    let name = part.footprint_name();
    let land = all().iter().find(|l| l.footprints.contains(&name))?.clone();
    let fp = match part.footprint() {
        Ok(f) => f,
        Err(e) => return Some((land, vec![e])),
    };
    let mine: Vec<Pad> = fp.pads.iter().map(|p| {
        let (w, h) = p.shape.size();
        (p.pin.clone(), p.pos.x, p.pos.y, w, h)
    }).collect();
    let theirs = land.pads();
    // both about the middle of the pads the land has: the part's may be drawn from a pin or with a pad more
    let best = (0..4)
        .map(|q| {
            let turned: Vec<Pad> = theirs.iter().map(|(n, x, y, w, h)| {
                let (mut p, mut s) = ((*x, *y), (*w, *h));
                for _ in 0..q {
                    p = (-p.1, p.0);
                    s = (s.1, s.0);
                }
                (n.clone(), p.0, p.1, s.0, s.1)
            }).collect();
            (compare(&mine, &turned), turned)
        })
        .min_by_key(|(wrong, _)| wrong.len())
        .unwrap_or_default();
    Some((Land { pads: best.1, dual: None, ..land }, best.0))
}

fn compare(mine: &[Pad], theirs: &[Pad]) -> Vec<String> {
    let mut out = vec![];
    for (n, x, y, w, h) in theirs {
        let near = mine.iter().min_by(|a, b| (a.1 - x).hypot(a.2 - y).total_cmp(&(b.1 - x).hypot(b.2 - y)));
        let Some(p) = near else { return vec!["パッドがありません".into()] };
        let d = (p.1 - x).hypot(p.2 - y);
        if d > OFF {
            out.push(format!("ピン {n} の場所 ({x:.2}, {y:.2}) にパッドがありません (いちばん近いのはピン {} の {d:.2} mm 先)", p.0));
            continue;
        }
        // another number there is a mistake when that pin is somewhere else (pins that share a number in the part, as a power pin's
        // legs, are not)
        if n != "*" && p.0 != *n && mine.iter().any(|q| q.0 == *n) {
            out.push(format!("ピン {n} の場所 ({x:.2}, {y:.2}) にピン {} があります", p.0));
        }
        for (what, a, b) in [("幅", p.3, *w), ("高さ", p.4, *h)] {
            if !(SIZE.0 * b..=SIZE.1 * b).contains(&a) {
                out.push(format!("ピン {} のパッドの{what}が {a:.2} mm (メーカーの図は {b:.2} mm)", p.0));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every bundled part in a package on file has its pins where the maker's land has them.
    #[test]
    fn the_bundled_parts_fit_their_makers_lands() {
        let mut n = 0;
        let (parts, _) = crate::load_library(std::path::Path::new("no such folder"));
        let files = crate::EXAMPLES.iter().filter_map(|(_, t)| serde_json::from_str::<PartDef>(t).ok());
        let mut wrong = vec![];
        for p in files.chain(parts) {
            if let Some((land, w)) = check(&p) {
                n += 1;
                wrong.extend(w.into_iter().map(|m| format!("{} ({}, {}): {m}", p.name, p.footprint_name(), land.package)));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        assert!(n > 350, "{n}");
    }

    /// A SOT-23 drawn from below, a SOIC with its rows a millimetre too close, and one turned a quarter round (which is no mistake).
    #[test]
    fn a_mirrored_and_a_narrow_footprint_are_said() {
        let part = |text: &str| serde_json::from_str::<PartDef>(text).unwrap();
        let sot = |pads: &str| part(&format!(r#"{{"name":"X","category":"c","prefix":"Q","footprint_name":"SOT-23","pins":[{{"number":"1","name":"B","side":"left"}},{{"number":"2","name":"E","side":"left"}},{{"number":"3","name":"C","side":"right"}}],"package":{{"type":"explicit","pads":[{pads}]}}}}"#));
        let pad = |n: &str, x: f64, y: f64| format!(r#"{{"pin":"{n}","x":{x},"y":{y},"shape":"rect","w":0.8,"h":0.9}}"#);
        let right = sot(&[pad("1", -0.95, -1.0), pad("2", 0.95, -1.0), pad("3", 0.0, 1.0)].join(","));
        assert!(check(&right).unwrap().1.is_empty());
        let turned = sot(&[pad("1", -1.0, 0.95), pad("2", -1.0, -0.95), pad("3", 1.0, 0.0)].join(","));
        assert!(check(&turned).unwrap().1.is_empty(), "{:?}", check(&turned));
        let mirrored = sot(&[pad("1", 0.95, -1.0), pad("2", -0.95, -1.0), pad("3", 0.0, 1.0)].join(","));
        assert!(!check(&mirrored).unwrap().1.is_empty());
        let mut narrow = part(crate::EXAMPLES.iter().find(|(n, _)| *n == "LM358_SOIC-8").unwrap().1);
        assert!(check(&narrow).unwrap().1.is_empty());
        if let crate::PackageSpec::Dual { row_spacing, .. } = &mut narrow.package {
            *row_spacing -= 1.0;
        }
        assert!(check(&narrow).unwrap().1.iter().any(|m| m.contains("パッドがありません")));
    }
}
