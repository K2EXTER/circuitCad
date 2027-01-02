//! A part's model as a drawing (候補 Q32): the elements of a model as parts to place, a model read back into a drawing, the pins that are its
//! terminals, and the pins of each further unit for a model of one (候補 Q6). The part form and `ccad` share these.

use crate::{PartDef, PinDef};
use sch_core::{PinSide, SimKind};

/// The elements only a model has (`sch_core::model_sheet::ELEMENTS`) as parts to place in a drawing of a model.
pub fn model_elements() -> &'static [PartDef] {
    static ALL: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let elements = sch_core::model_sheet::ELEMENTS.iter().filter_map(|e| {
            let pins: Vec<serde_json::Value> = e.pins.iter().map(|(number, name, side)| serde_json::json!({ "number": number, "name": name, "side": side })).collect();
            serde_json::from_value(serde_json::json!({
                "name": e.id, "category": "モデルの素子", "description": format!("{}。{}", e.label, e.tip), "prefix": e.prefix, "value": e.value, "glyph": e.glyph, "pins": pins, "symbol_art": e.art(),
                "package": { "type": "chip2", "pitch": 1.0, "pad_len": 0.5, "pad_width": 0.5 },
            })).ok()
        });
        elements.collect()
    })
}

impl PartDef {
    /// The model as a drawing to go on with: the one it was drawn as, or the text read back (`sch_core::model_read`). Err: why not.
    pub fn model_drawing(&self) -> Result<sch_core::model_sheet::ModelSheet, Vec<String>> {
        if let Some(s) = &self.model_sheet {
            return Ok(s.clone());
        }
        let m = self.sim.as_ref().ok_or_else(|| vec!["部品にモデルがありません".to_string()])?;
        let pins: Vec<&str> = m.pins.iter().map(String::as_str).collect();
        let named = |n: &str| self.pins.iter().find(|p| p.number == n).map_or(n.to_string(), |p| p.name.clone());
        let t: Vec<_> = pins.iter().map(|n| sch_core::model_sheet::Terminal { number: n.to_string(), name: named(n) }).collect();
        let d = if m.kind == SimKind::Model { sch_core::model_read::from_model(&m.text, &m.element, &t)? } else { sch_core::model_read::from_subckt(&m.text, &m.name, &t)? };
        Ok(sch_core::model_sheet::ModelSheet { sch: d.sch, values: d.values, unit: !m.units.is_empty() })
    }

    /// The pins a drawn model has a terminal for: those that are connected, of unit A (with the shared ones) for a model of one unit.
    pub fn model_terminals(&self, unit: bool) -> Vec<(sch_core::model_sheet::Terminal, PinSide)> {
        model_terminals(&self.pins, unit)
    }
}

/// [`PartDef::model_terminals`] of a list of pins.
pub fn model_terminals(pins: &[PinDef], unit: bool) -> Vec<(sch_core::model_sheet::Terminal, PinSide)> {
    let half = pins.len().div_ceil(2);
    pins.iter()
        .enumerate()
        .filter(|(_, p)| !(unit && p.unit > 0) && p.kind.or_else(|| sch_core::PinKind::guess_from_name(&p.name)) != Some(sch_core::PinKind::Nc))
        .map(|(i, p)| (sch_core::model_sheet::Terminal { number: p.number.clone(), name: p.name.clone() }, p.side.unwrap_or(if i < half { PinSide::Left } else { PinSide::Right })))
        .collect()
}

/// A pin's name without the unit's mark: the leading channel number ("1OUT", "2IN-") or a trailing channel letter ("OUTA",
/// "-INB"), upper case.
fn bare(name: &str) -> String {
    let n = name.trim().to_ascii_uppercase();
    let n = n.trim_start_matches(|c: char| c.is_ascii_digit());
    let n = match n.strip_suffix(['A', 'B', 'C', 'D']) {
        Some(rest) if rest.len() >= 2 => rest,
        _ => n,
    };
    n.trim_end_matches(|c: char| c.is_ascii_digit()).to_string()
}

/// Each unit's pins in the model's node order, unit A's first (from `a`, the model's pins), for every unit the pin list has.
pub fn infer_units(pins: &[PinDef], a: &[String]) -> Result<Vec<Vec<String>>, String> {
    let last = pins.iter().map(|p| p.unit).max().unwrap_or(0);
    if last == 0 {
        return Err("ピン表にユニット B 以降のピンがありません。「③ ピン」でピンに unit=B などを付けてから作ります".into());
    }
    let of = |n: &str| pins.iter().find(|p| p.number == n);
    let own_a: Vec<&PinDef> = pins.iter().filter(|p| p.unit == 0).collect();
    let mut out = vec![a.to_vec()];
    for u in 1..=last {
        let theirs: Vec<&PinDef> = pins.iter().filter(|p| p.unit == u).collect();
        let mut row = vec![];
        for n in a {
            let p = of(n).ok_or_else(|| format!("モデルの端子のピン {n} がピン表にありません"))?;
            // the units' shared pins (supply, ground): the same pin for every unit. A pin of A whose name no other unit has, when
            // A has more pins than the unit: shared
            let key = bare(&p.name);
            let by_name: Vec<&&PinDef> = theirs.iter().filter(|q| bare(&q.name) == key).collect();
            let got = match by_name.as_slice() {
                [q] => q.number.clone(),
                _ => {
                    let place = own_a.iter().position(|q| q.number == p.number);
                    match place.and_then(|k| theirs.get(k)) {
                        Some(q) if own_a.len() == theirs.len() => q.number.clone(),
                        _ => p.number.clone(),
                    }
                }
            };
            row.push(got);
        }
        out.push(row);
    }
    Ok(out)
}
