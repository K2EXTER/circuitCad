//! Every table the bundled parts are made from when the library is read, in one list: a new kind of part (`src/<name>.rs` with a
//! `bundled_parts()`) is entered here once, and the library (`load_library`), the parts list's rows with a drum (`drumfam`) and the
//! parts the tests simulate (`tables::modelled_parts`) take it from here. A test finds a module that was not entered.

use crate::PartDef;
use crate::drumfam::Family;

pub struct Source {
    /// The module's name.
    pub name: &'static str,
    /// Its parts, made once.
    pub parts: fn() -> &'static [PartDef],
    /// Its rows of the parts list with one drum; None for a kind the list shows in another way (the resistor series, the
    /// capacitor families of `capfamily`, single parts).
    pub families: Option<fn() -> Vec<Family>>,
    /// Its parts are checked one by one in the simulator's tests of all parts (miswired, against their table); not for the
    /// thousands of resistors and capacitors, which are all alike.
    pub each_tested: bool,
}

const fn source(name: &'static str, parts: fn() -> &'static [PartDef], families: Option<fn() -> Vec<Family>>, each_tested: bool) -> Source {
    Source { name, parts, families, each_tested }
}

/// In the library's order: of two parts with one name the first is kept.
pub const SOURCES: &[Source] = &[
    source("series", crate::series::bundled_parts, None, false),
    source("elcap", crate::elcap::bundled_parts, None, false),
    source("tantalum", crate::tantalum::bundled_parts, None, false),
    source("mlcc", crate::mlcc::bundled_parts, None, false),
    source("leadcap", crate::leadcap::bundled_parts, None, false),
    source("film", crate::film::bundled_parts, None, false),
    source("ptc", crate::ptc::bundled_parts, Some(crate::ptc::families), true),
    source("fuse", crate::fuse::bundled_parts, Some(crate::fuse::families), true),
    source("varistor", crate::varistor::bundled_parts, Some(crate::varistor::families), true),
    source("crd", crate::crd::bundled_parts, Some(crate::crd::families), true),
    source("relay", crate::relay::bundled_parts, Some(crate::relay::families), true),
    source("coil", crate::coil::bundled_parts, Some(crate::coil::families), false),
    source("crystal", crate::crystal::bundled_parts, Some(crate::crystal::families), true),
    source("bead", crate::bead::bundled_parts, Some(crate::bead::families), false),
    source("ntc", crate::ntc::bundled_parts, Some(crate::ntc::families), true),
    source("shuntref", crate::shuntref::bundled_parts, Some(crate::shuntref::families), true),
    source("supervisor", crate::supervisor::bundled_parts, Some(crate::supervisor::families), true),
    source("rarray", crate::rarray::bundled_parts, Some(crate::rarray::families), false),
    source("edlc", crate::edlc::bundled_parts, Some(crate::edlc::families), true),
    source("tvs", crate::tvs::bundled_parts, Some(crate::tvs::families), true),
    source("schottky", crate::schottky::bundled_parts, Some(crate::schottky::families), true),
    source("mosfet", crate::mosfet::bundled_parts, Some(crate::mosfet::families), true),
    source("digitr", crate::digitr::bundled_parts, None, true),
    source("jst", crate::jst::bundled_parts, None, false),
    source("fitfam", crate::fitfam::bundled_parts, Some(crate::fitfam::families), true),
    source("headers", crate::headers::bundled_parts, Some(crate::headers::families), false),
    source("shop_parts", crate::shop_parts::bundled_parts, Some(crate::shop_parts::families), false),
    source("esdarray", crate::esdarray::bundled_parts, None, true),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// A module of this crate that makes parts, or families with a drum, is in `SOURCES`.
    #[test]
    fn every_module_that_makes_parts_is_entered() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut n = 0;
        for f in std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "rs")) {
            let name = f.file_stem().unwrap().to_string_lossy().to_string();
            let text = std::fs::read_to_string(&f).unwrap();
            let entry = SOURCES.iter().find(|s| s.name == name);
            if text.contains("\npub fn bundled_parts() -> &'static [PartDef]") {
                n += 1;
                assert!(entry.is_some(), "{name}.rs makes parts (`bundled_parts`) but is not in `sources::SOURCES`: they would not be in the library");
            }
            if text.contains("\npub fn families() -> Vec<Family>") {
                assert!(entry.is_some_and(|s| s.families.is_some()), "{name}.rs makes families but `sources::SOURCES` does not name them: no row in the parts list");
            }
        }
        assert_eq!(n, SOURCES.len(), "an entry whose module does not make parts");
    }

    /// No part of a table is hidden by one of the same name in another table.
    #[test]
    fn the_tables_parts_have_names_of_their_own() {
        let mut seen: std::collections::HashMap<&str, &str> = Default::default();
        for s in SOURCES {
            for p in (s.parts)() {
                if let Some(other) = seen.insert(&p.name, s.name) {
                    panic!("{}: in {other} and in {}", p.name, s.name);
                }
            }
        }
    }
}
