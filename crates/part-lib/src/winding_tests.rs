//! The pads of a surface-mount package are numbered counter-clockwise seen from the top (the data sheets' and KiCad's order). A
//! mirrored land swaps two pins of a three-lead package (base and emitter, gate and source) and nothing else shows it.

use std::path::Path;

/// Twice the signed area of the polygon the pads make in the order of their numbers (positive: counter-clockwise, y up).
fn winding(pads: &[(f64, f64)]) -> f64 {
    (0..pads.len()).map(|i| (pads[i], pads[(i + 1) % pads.len()])).map(|((x0, y0), (x1, y1))| x0 * y1 - x1 * y0).sum()
}

/// Small-outline names the rule holds for (connectors, relays and modules number their pads their own way).
fn outline(name: &str) -> bool {
    ["SOT-", "SOIC-", "TSSOP-", "SSOP-", "MSOP-", "HTSSOP-", "TQFP-", "LQFP-", "LFQFP-", "QFN-", "VQFN-", "LGA-", "ESOP-", "DIP-", "TO-269", "Diode_Bridge"].iter().any(|k| name.starts_with(k))
}

#[test]
fn small_outlines_are_numbered_counter_clockwise() {
    let (parts, _) = crate::load_library(Path::new("no such folder"));
    let bundled = crate::EXAMPLES.iter().filter_map(|(_, t)| serde_json::from_str::<crate::PartDef>(t).ok());
    let mut feet: Vec<(String, pcb_core::footprints::Footprint)> = parts.into_iter().chain(bundled).filter_map(|p| Some((p.name.clone(), p.footprint().ok()?))).collect();
    feet.extend(["SOT-23", "SOT-23-3", "SOT-23-5", "SOT-23-6", "SOT-223"].iter().map(|n| (format!("built-in {n}"), pcb_core::footprints::get(n).unwrap())));
    let mut wrong = vec![];
    let mut n = 0;
    // (the BME280 and the BMP280 are numbered clockwise: their data sheets say so, section 7.1 and figure 19)
    for (name, f) in feet.iter().filter(|(_, f)| outline(&f.name) && !["LGA-8_BME280", "LGA-8_BMP280"].contains(&f.name.as_str())) {
        // the built-in transistor names its pads by the leads: B, E, C are 1, 2, 3
        let num = |p: &str| match p { "B" => Some(1), "E" => Some(2), "C" => Some(3), _ => p.parse::<u32>().ok() };
        let mut pads: Vec<(u32, (f64, f64))> = vec![];
        for p in &f.pads {
            if let Some(k) = num(&p.pin)
                && pads.iter().all(|(q, _)| *q != k)
            {
                pads.push((k, (p.pos.x, p.pos.y)));
            }
        }
        pads.sort_by_key(|p| p.0);
        let xy: Vec<(f64, f64)> = pads.iter().map(|p| p.1).collect();
        n += 1;
        // a tab numbered as the middle lead (SOT-223, SOT-89) is on the leads' other side: with the tab on the right the leads go down
        let turn = if f.name.starts_with("SOT-223") || f.name.starts_with("SOT-89") { xy[0].1 - xy[2].1 } else { winding(&xy) };
        if xy.len() >= 3 && turn < -1e-6 {
            wrong.push(format!("{name} ({})", f.name));
        }
    }
    assert!(n > 60, "{n}");
    assert!(wrong.is_empty(), "clockwise (mirrored): {wrong:?}");
}
