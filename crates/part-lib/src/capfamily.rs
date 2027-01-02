//! The bundled capacitor series made from their tables (`elcap::bundled_parts`, `tantalum::bundled_parts`,
//! `mlcc::bundled_parts`, `leadcap::bundled_parts`, `film::bundled_parts`): each series (a ceramic one by its temperature characteristic) as a family of part numbers by rated
//! voltage, capacitance and case, for the library list to show as one row and pick from.

use crate::{elcap, film, leadcap, mlcc, tantalum};
use std::collections::HashMap;
use std::sync::OnceLock;

/// One part number of a family.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub name: String,
    pub volts: f64,
    pub cap_uf: f64,
    /// The case as the list shows it ("φ8 × 11.5", "B (3528)"; a film's lead spacing and box "5: 2.5×6.5×7.2").
    pub size: String,
}

/// A bundled capacitor series.
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub maker: String,
    pub series: String,
    /// "電解", "高分子", "タンタル", "フィルム" or "積層セラミック" (the capacitor families of the parts list).
    pub kind: &'static str,
    /// What the series is ("小形・低インピーダンス").
    pub feature: String,
    /// The part shown for the series until another is picked: its first bundled part number.
    pub default: String,
    /// By rated voltage, then capacitance, then case.
    pub members: Vec<Member>,
}

impl Family {
    /// The rated voltages, low to high.
    pub fn voltages(&self) -> Vec<f64> {
        let mut v: Vec<f64> = self.members.iter().map(|m| m.volts).collect();
        v.dedup();
        v
    }

    /// The capacitances made at a rated voltage, small to large.
    pub fn caps(&self, volts: f64) -> Vec<f64> {
        let mut c: Vec<f64> = self.members.iter().filter(|m| m.volts == volts).map(|m| m.cap_uf).collect();
        c.dedup();
        c
    }

    /// Every capacitance of the family at any voltage, smallest first.
    pub fn all_caps(&self) -> Vec<f64> {
        let mut c: Vec<f64> = self.members.iter().map(|m| m.cap_uf).collect();
        c.sort_by(f64::total_cmp);
        c.dedup();
        c
    }

    /// The part numbers of a rated voltage and capacitance (one per case).
    pub fn cases(&self, volts: f64, cap_uf: f64) -> Vec<&Member> {
        self.members.iter().filter(|m| m.volts == volts && m.cap_uf == cap_uf).collect()
    }

    /// Every case of the family, smallest first (by the numbers in the size: the metric code in brackets, else φD × L).
    pub fn all_sizes(&self) -> Vec<String> {
        let mut s: Vec<&str> = self.members.iter().map(|m| m.size.as_str()).collect();
        s.sort_by(|a, b| size_order(a, b));
        s.dedup();
        s.into_iter().map(String::from).collect()
    }

    /// The part at the voltage and capacitance nearest to the asked ones, in the same case if it has one (for a turn of the
    /// voltage that the capacitance does not come in).
    pub fn nearest(&self, volts: f64, cap_uf: f64, size: &str) -> Option<&Member> {
        let caps = self.caps(volts);
        let c = caps.iter().copied().min_by(|a, b| (a / cap_uf).ln().abs().total_cmp(&(b / cap_uf).ln().abs()))?;
        let cases = self.cases(volts, c);
        cases.iter().find(|m| m.size == size).or(cases.first()).copied()
    }
}

/// The bundled capacitor families.
pub fn bundled() -> &'static [Family] {
    static FAMILIES: OnceLock<Vec<Family>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let mut out = vec![];
        for s in elcap::Series::bundled().into_iter().filter(|s| !s.rows.is_empty()) {
            let members = s.rows.iter().map(|r| Member { name: r.part.to_ascii_uppercase(), volts: r.volts, cap_uf: r.cap_uf, size: format!("φ{} × {}", num(r.d_mm), num(r.l_mm)) }).collect();
            out.push(family(&s.maker, &s.series, if s.polymer { "高分子" } else { "電解" }, &s.feature, &s.bundle, members));
        }
        for s in tantalum::Series::bundled() {
            let eia: HashMap<&str, &str> = s.cases.iter().map(|c| (c.code.as_str(), c.eia.as_str())).collect();
            // a case without its size and land in the series' file makes no part (T491 holds A to D so far)
            let members = s.rows().iter().filter(|r| eia.contains_key(r.case.as_str())).map(|r| Member { name: s.part_number(r, 'K'), volts: r.volts, cap_uf: r.cap_uf, size: format!("{} ({})", r.case, eia.get(r.case.as_str()).unwrap_or(&"")) }).collect();
            out.push(family(&s.maker, &s.series, "タンタル", &s.feature, &s.bundle, members));
        }
        for s in mlcc::Series::bundled() {
            for ds in &s.families {
                // a row of a size without its lands makes no part
                let members: Vec<Member> = s.rows.iter().filter(|r| ds.contains(&r.diel) && s.land(r).is_some()).map(|r| Member { name: r.part.clone(), volts: r.volts, cap_uf: r.cap_uf(), size: s.size(&r.size).map_or(r.size.clone(), |z| format!("{} ({})", z.code, z.metric)) }).collect();
                if !members.is_empty() {
                    let names = ds.join("・");
                    let texts: Vec<String> = ds.iter().map(|d| format!("{d}: {}", s.dielectric_text(d))).collect();
                    out.push(family(&s.maker, &format!("{} {names}", s.series), "積層セラミック", &format!("{} ({})", s.feature, texts.join("、")), &s.bundle, members));
                }
            }
        }
        for s in leadcap::bundled() {
            for ds in &s.families {
                let members = s.rows.iter().filter(|r| ds.contains(&r.4)).map(|r| Member { name: r.0.clone(), volts: r.3, cap_uf: r.cap_uf(), size: r.size() }).collect();
                let texts: Vec<String> = ds.iter().map(|d| format!("{d}: {}", s.dielectric_text(d))).collect();
                out.push(family(&s.maker, &format!("{} {}", s.series, ds.join("・")), "積層セラミック", &format!("{} ({})", s.feature, texts.join("、")), &s.bundle, members));
            }
        }
        for s in film::bundled() {
            let members = s.rows().iter().map(|r| Member { name: r.part.to_ascii_uppercase(), volts: s.list_volts(r), cap_uf: r.cap_uf, size: r.size() }).collect();
            out.push(family(&s.maker, &s.series, "フィルム", &format!("{} {}", s.dielectric, s.feature), std::slice::from_ref(&s.default), members));
        }
        out
    })
}

fn family(maker: &str, series: &str, kind: &'static str, feature: &str, bundle: &[String], mut members: Vec<Member>) -> Family {
    members.sort_by(|a, b| a.volts.total_cmp(&b.volts).then(a.cap_uf.total_cmp(&b.cap_uf)).then_with(|| size_order(&a.size, &b.size)));
    members.dedup_by(|a, b| a.name == b.name);
    let default = bundle.iter().map(|b| b.to_ascii_uppercase()).find(|b| members.iter().any(|m| &m.name == b)).or_else(|| members.get(members.len() / 2).map(|m| m.name.clone())).unwrap_or_default();
    Family { maker: maker.into(), series: series.into(), kind, feature: feature.into(), default, members }
}

/// The family and member a part name belongs to.
pub fn member(name: &str) -> Option<(&'static Family, &'static Member)> {
    static INDEX: OnceLock<HashMap<String, (usize, usize)>> = OnceLock::new();
    let index = INDEX.get_or_init(|| bundled().iter().enumerate().flat_map(|(f, x)| x.members.iter().enumerate().map(move |(m, y)| (y.name.clone(), (f, m)))).collect());
    let &(f, m) = index.get(&name.to_ascii_uppercase())?;
    Some((&bundled()[f], &bundled()[f].members[m]))
}

/// A capacitance as the list shows it ("1000µF", "0.47µF", and below 0.01 µF in pF: "4700pF", "10pF").
pub fn cap_text(uf: f64) -> String {
    if uf < 0.00999 { format!("{}pF", num(uf * 1e6)) } else { format!("{}µF", num(uf)) }
}

/// A voltage ("6.3V", "16V").
pub fn volt_text(v: f64) -> String {
    format!("{}V", num(v))
}

/// The numbers a case is ordered by: those in brackets ("0603 (1608)" → 1608, "B (3528)" → 3528), else all ("φ8 × 11.5" → 8, 11.5).
fn size_key(size: &str) -> Vec<f64> {
    let inner = size.split_once('(').map_or(size, |(_, r)| r);
    inner.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|t| t.parse().ok()).collect()
}

fn num(x: f64) -> String {
    let s = format!("{x:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Cases from small to large by their numbers, then by name.
fn size_order(a: &str, b: &str) -> std::cmp::Ordering {
    let (ka, kb) = (size_key(a), size_key(b));
    ka.iter().zip(&kb).map(|(x, y)| x.total_cmp(y)).find(|o| o.is_ne()).unwrap_or(ka.len().cmp(&kb.len())).then(a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stored_row_is_a_part_and_a_member() {
        let parts: Vec<&crate::PartDef> = elcap::bundled_parts().iter().chain(tantalum::bundled_parts()).chain(crate::mlcc::bundled_parts()).chain(leadcap::bundled_parts()).chain(film::bundled_parts()).collect();
        let members: usize = bundled().iter().map(|f| f.members.len()).sum();
        let cased = |s: &tantalum::Series| s.rows.iter().filter(|r| s.cases.iter().any(|c| c.code == r.2)).count();
        let rows: usize = elcap::Series::bundled().iter().map(|s| s.rows.len()).sum::<usize>() + tantalum::Series::bundled().iter().map(cased).sum::<usize>()
            + crate::mlcc::Series::bundled().iter().map(|s| s.rows.iter().filter(|r| s.land(r).is_some()).count()).sum::<usize>()
            + leadcap::bundled().iter().map(|s| s.rows.len()).sum::<usize>()
            + film::bundled().iter().map(|s| s.rows.len()).sum::<usize>();
        assert_eq!(parts.len(), rows, "a stored row could not be made");
        assert_eq!(members, rows, "a part number twice");
        for p in parts {
            let (f, _) = member(&p.name).unwrap_or_else(|| panic!("{} in no family", p.name));
            // a ceramic family is named by series and dielectric ("GRM C0G・CH"): its first word is in the description
            assert!(p.description.contains(f.series.split(' ').next().unwrap()), "{}", p.name);
            assert!(p.sim.is_some(), "{} has its model", p.name);
        }
        for f in bundled() {
            assert!(member(&f.default).is_some(), "{} default {}", f.series, f.default);
        }
    }

    #[test]
    fn each_voltage_has_its_e6_values_and_cases_to_pick_from() {
        let t = bundled().iter().find(|f| f.series == "T491").expect("T491");
        assert_eq!(t.caps(16.0), [1.0, 1.5, 2.2, 3.3, 4.7, 6.8, 10.0, 15.0, 22.0, 33.0, 47.0, 68.0, 100.0, 150.0, 220.0]);
        assert!(t.cases(16.0, 10.0).len() >= 2, "10 µF 16 V comes in more than one case");
        // a voltage the capacitance is not made at: the nearest capacitance there
        assert_eq!(t.nearest(50.0, 100.0, "").map(|m| m.cap_uf), Some(22.0), "the largest of 50 V (the X case)");
        for f in bundled() {
            for m in &f.members {
                assert!(elcap::is_e6(m.cap_uf) || matches!(f.kind, "タンタル" | "フィルム" | "高分子") || elcap::Series::named(&f.series).is_some_and(|s| s.bundle.iter().any(|b| b.eq_ignore_ascii_case(&m.name))), "{} {}", m.name, m.cap_uf);
            }
        }
    }

    #[test]
    fn sizes_go_from_small_to_large() {
        for (shuffled, sorted) in [
            (vec!["φ10 × 12.5", "φ8 × 11.5", "φ8 × 10.5"], vec!["φ8 × 10.5", "φ8 × 11.5", "φ10 × 12.5"]),
            (vec!["1206 (3216)", "0603 (1608)", "0402 (1005)"], vec!["0402 (1005)", "0603 (1608)", "1206 (3216)"]),
            (vec!["B (3528)", "A (3216)", "D (7343)"], vec!["A (3216)", "B (3528)", "D (7343)"]),
        ] {
            let members = shuffled.iter().map(|s| Member { name: s.to_string(), volts: 16.0, cap_uf: 1.0, size: s.to_string() }).collect();
            let f = Family { maker: String::new(), series: String::new(), kind: "電解", feature: String::new(), default: String::new(), members };
            assert_eq!(f.all_sizes(), sorted);
        }
        for f in bundled() {
            let s = f.all_sizes();
            assert!(f.members.iter().all(|m| s.contains(&m.size)), "{}", f.series);
        }
    }

    #[test]
    fn e6_values() {
        for c in [1.0, 1.5, 2.2, 3.3, 4.7, 6.8, 10.0, 0.47, 15_000.0, 0.15] {
            assert!(elcap::is_e6(c), "{c}");
        }
        for c in [1.2, 2.7, 3.9, 5.6, 8.2, 820.0, 390.0, 0.0] {
            assert!(!elcap::is_e6(c), "{c}");
        }
    }
}
