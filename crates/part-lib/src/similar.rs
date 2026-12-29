//! The parts of a library that are the same as a given one, or nearly (候補 Q21), so that one part is not made twice: the same
//! name, the same part number in the same or another package, or the same pins, pads and ratings under another number.

use crate::PartDef;
use pcb_core::footprints::Footprint;

/// How a library part is like the given one, the closest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Same {
    /// The same name: saving replaces it.
    Name,
    /// The same part number on the same pads, named another way.
    Part,
    /// The same part number in another package.
    OtherPackage,
    /// Another number with the same kind, pins, pads and ratings.
    Alike,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Similar {
    pub name: String,
    pub same: Same,
}

/// The part number in a library name, for comparing: "LM358_SOIC-8" and "lm-358" are LM358. A first piece without a digit is no
/// number ("NTC_10k_B3950"): then the whole name.
fn number_of(name: &str) -> String {
    let head = name.split('_').next().unwrap_or(name);
    let whole = if head.chars().any(|c| c.is_ascii_digit()) && head.len() >= 3 { head } else { name };
    whole.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_uppercase).collect()
}

/// The same pads: as many, each with one of the same pin within 0.05 mm, the sizes too.
fn same_pads(a: &Footprint, b: &Footprint) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() < 0.05;
    a.pads.len() == b.pads.len()
        && a.pads.iter().all(|p| {
            b.pads.iter().any(|q| p.pin == q.pin && near(p.pos.x, q.pos.x) && near(p.pos.y, q.pos.y) && near(p.shape.size().0, q.shape.size().0) && near(p.shape.size().1, q.shape.size().1))
        })
}

/// The same absolute maximum ratings, two of them at least given.
fn same_ratings(a: &PartDef, b: &PartDef) -> bool {
    let of = |d: &PartDef| d.ratings.as_ref().map(|r| [r.v_max, r.i_max, r.p_max]);
    matches!((of(a), of(b)), (Some(x), Some(y)) if x == y && x.iter().flatten().count() >= 2)
}

/// The parts of `library` like `def`, the closest first; `own` (the part being edited) is not one of them.
pub fn similar(def: &PartDef, library: &[PartDef], own: Option<&str>) -> Vec<Similar> {
    let name = def.name.trim();
    let number = number_of(name);
    let pads = def.footprint().ok();
    let on_same_pads = |d: &PartDef| matches!((&pads, d.footprint()), (Some(a), Ok(b)) if same_pads(a, &b));
    let same_pins = |d: &PartDef| !def.pins.is_empty() && def.pins.len() == d.pins.len() && def.pins.iter().zip(&d.pins).all(|(a, b)| a.number == b.number && a.name.eq_ignore_ascii_case(&b.name));
    let how = |d: &PartDef| {
        if !name.is_empty() && d.name.eq_ignore_ascii_case(name) {
            return Some(Same::Name);
        }
        if number.len() >= 3 && number_of(&d.name) == number {
            return Some(if on_same_pads(d) { Same::Part } else { Same::OtherPackage });
        }
        (d.category == def.category && same_pins(d) && same_ratings(def, d) && on_same_pads(d)).then_some(Same::Alike)
    };
    let mut out: Vec<Similar> = library.iter().filter(|d| own.is_none_or(|o| d.name != o)).filter_map(|d| how(d).map(|same| Similar { name: d.name.clone(), same })).collect();
    out.sort_by(|a, b| a.same.cmp(&b.same).then(a.name.cmp(&b.name)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled(name: &str) -> PartDef {
        crate::EXAMPLES.iter().map(|e| serde_json::from_str::<PartDef>(e.1).unwrap()).find(|d| d.name == name).unwrap_or_else(|| panic!("{name}"))
    }

    #[test]
    fn the_same_part_is_found_by_its_name_number_or_figures() {
        let lib = [bundled("LM358"), bundled("2N3904"), bundled("PN2222A")];
        let find = |d: &PartDef, own: Option<&str>| similar(d, &lib, own).into_iter().map(|s| (s.name, s.same)).collect::<Vec<_>>();
        let lm = lib[0].clone();
        assert_eq!(find(&PartDef { name: "lm358".into(), ..lm.clone() }, None), [("LM358".to_string(), Same::Name)]);
        assert_eq!(find(&PartDef { name: "LM358_SOIC-8".into(), ..lm.clone() }, None), [("LM358".to_string(), Same::Part)]);
        // the number on other pads; the part being edited is not its own double
        assert_eq!(find(&PartDef { name: "LM358_TO-92".into(), package: lib[1].package.clone(), ..lm.clone() }, None), [("LM358".to_string(), Same::OtherPackage)]);
        assert!(find(&lm, Some("LM358")).is_empty());
        // another number with the figures of a part that is there, and with other ratings
        let mut t = PartDef { name: "MYT1".into(), ..lib[1].clone() };
        assert_eq!(find(&t, None), [("2N3904".to_string(), Same::Alike)]);
        t.ratings.as_mut().unwrap().i_max = Some(9.0);
        assert!(find(&t, None).is_empty());
    }

    #[test]
    fn a_name_without_a_number_in_front_is_compared_whole() {
        assert_eq!((number_of("NTC_10k_B3950"), number_of("LM2596S-ADJ_TO-263-5"), number_of("2n-3904")), ("NTC10KB3950".into(), "LM2596SADJ".into(), "2N3904".into()));
    }
}
