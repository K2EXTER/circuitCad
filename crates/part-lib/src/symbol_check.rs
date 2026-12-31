//! Every bundled part is drawn as what it is: a diode, a transistor or a thyristor whose file names no symbol came out as a plain box
//! (57 leaded diodes, until 2026-12-31), and nothing told.

use crate::PartDef;

/// The categories whose parts have a symbol of their own, and the pin names that go with it (none of them: any part of the category).
const DRAWN: &[(&str, &[&str])] = &[
    ("整流ダイオード", &["A", "K"]),
    ("ショットキー", &["A", "K"]),
    ("ツェナー", &["A", "K"]),
    ("スイッチングダイオード", &["A", "K"]),
    ("ダイオード", &["A", "K"]),
    ("LED", &["A", "K"]),
    ("トランジスタ", &["B", "C", "E"]),
    ("MOSFET", &["G", "D", "S"]),
    ("JFET", &["G", "D", "S"]),
    ("トライアック", &["MT1", "MT2", "G"]),
    ("サイリスタ", &["A", "K", "G"]),
];

/// Why the part would be drawn as a plain box although its kind has a symbol; None when it is drawn right, or is a box on purpose.
fn plain_box(p: &PartDef) -> Option<String> {
    let (cat, pins) = DRAWN.iter().find(|d| d.0 == p.category)?;
    let names: Vec<&str> = p.pins.iter().map(|q| q.name.as_str()).collect();
    if names.len() != pins.len() || !pins.iter().all(|n| names.contains(n)) || p.glyph == "box" {
        return None;
    }
    sch_core::glyphs::body_glyph(&p.symbol()).is_none().then(|| format!("{} ({cat}): 記号がありません。部品のファイルに glyph を書いてください", p.name))
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_bundled_diode_transistor_and_thyristor_has_its_symbol() {
        let bad: Vec<String> = crate::EXAMPLES.iter().map(|(_, t)| serde_json::from_str(t).unwrap()).chain(crate::sources::SOURCES.iter().filter(|s| s.each_tested).flat_map(|s| (s.parts)().iter().cloned())).filter_map(|p| super::plain_box(&p)).collect();
        assert!(bad.is_empty(), "{} parts are drawn as a box:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
    }
}
