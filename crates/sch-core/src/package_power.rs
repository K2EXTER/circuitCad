//! What a package can shed by its name alone, for a part whose data sheet does not say (here so that part-lib can choose parts by their
//! heat; `sim_core` re-exports it).

/// Typical continuous power (W) a footprint can shed without a heat sink; `None` if unknown.
pub fn package_power_limit(footprint: &str) -> Option<f64> {
    let f = footprint.to_ascii_uppercase();
    let table: &[(&str, f64)] = &[
        ("0201", 0.05),
        ("0402", 0.0625),
        ("0603", 0.1),
        ("0805", 0.125),
        ("1206", 0.25),
        ("1210", 0.5),
        ("2010", 0.75),
        ("2512", 1.0),
        ("SOT-23", 0.25),
        ("SOT-223", 1.0),
        ("TO-92", 0.5),
        ("TO-220", 2.0),
        ("SOIC", 0.5),
        ("AXIAL", 0.25),
        ("SMA", 1.0),
        ("DO-41", 1.0),
        ("DO-35", 0.4),
        ("DIP", 1.0),
        // a small potentiometer for a board (9 mm, carbon track): 0.05 W over the whole track
        ("POT", 0.05),
    ];
    // SOT-23-5 etc. share the SOT-23 prefix; longer keys first so SOT-223 wins over SOT-23
    let mut keys: Vec<_> = table.iter().collect();
    keys.sort_by_key(|(k, _)| std::cmp::Reverse(k.len()));
    keys.into_iter().find(|(k, _)| f.contains(k)).map(|(_, w)| *w)
}
