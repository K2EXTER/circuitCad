//! `lib` (the part library folder: look at it, read it again) and `part import` (a maker's SPICE subcircuit becomes a library part).

use crate::session::{obj, opt, options, Session};
use crate::Res;
use part_lib::{PartDef, PinDef};
use sch_core::{PinSide, SimKind, SimModel};
use serde_json::json;

/// The text of a vendor model, or why it cannot be used. LTspice's encrypted models are binary files that start with `<Binary File>`.
fn read_model(path: &str) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(64)]).to_ascii_lowercase();
    let controls = bytes.iter().filter(|b| **b < 9 || (**b > 13 && **b < 32)).count();
    if head.contains("<binary file>") || controls * 20 > bytes.len().max(1) {
        return Err(format!("{path} is an encrypted (binary) model: only the maker's program can read it. Look on the maker's site for a plain-text SPICE model (often a separate .cir / .lib for ngspice), or build the part from the data sheet. このモデルは暗号化されていて読めません"));
    }
    let text = sim_core::decode_spice_text(&bytes);
    let low = text.to_ascii_lowercase();
    if low.contains("encrypted file") || low.contains("$encrypted_lib") || low.contains("begin:encrypted") {
        return Err(format!("{path} is an encrypted model (cannot be read by ccad). このモデルは暗号化されていて読めません"));
    }
    Ok(text)
}

/// The logical lines of a maker's file: a `+` line continues the one before; comments and blank lines are dropped.
fn logical(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    for raw in text.lines() {
        let t = raw.trim();
        if t.is_empty() || t.starts_with('*') {
            continue;
        }
        if let Some(rest) = t.strip_prefix('+')
            && let Some(last) = lines.last_mut()
        {
            last.push(' ');
            last.push_str(rest.trim());
            continue;
        }
        lines.push(t.to_string());
    }
    lines
}

/// The part's own `.subckt` (`body`) with the helper `.subckt` blocks it calls (`X... name`, and what those call, down the chain) and the
/// `.model` / `.param` / `.func` lines outside every block: a maker keeps those next to the subcircuit that is the part.
fn with_dependencies(text: &str, main: &str, body: String) -> String {
    use std::collections::{HashMap, HashSet};
    let mut blocks: Vec<(String, Vec<String>)> = vec![];
    let mut globals: Vec<String> = vec![];
    let mut open: Option<(String, Vec<String>)> = None;
    for l in logical(text) {
        let low = l.to_ascii_lowercase();
        if low.starts_with(".subckt") {
            let name = l.split_whitespace().nth(1).unwrap_or("").to_ascii_lowercase();
            open = Some((name, vec![l]));
        } else if let Some((name, lines)) = open.as_mut() {
            let ends = low.starts_with(".ends");
            lines.push(l);
            if ends {
                blocks.push((std::mem::take(name), std::mem::take(lines)));
                open = None;
            }
        } else if low.starts_with(".model") || low.starts_with(".param") || low.starts_with(".func") {
            globals.push(l);
        }
    }
    let index: HashMap<&str, usize> = blocks.iter().enumerate().map(|(i, (n, _))| (n.as_str(), i)).collect();
    // the name a line `Xname nodes... subckt [params:] k=v` calls
    let calls = |lines: &[String]| -> Vec<String> {
        lines
            .iter()
            .filter(|l| l.starts_with(['x', 'X']))
            .filter_map(|l| l.split_whitespace().skip(1).take_while(|w| !w.contains('=') && !w.eq_ignore_ascii_case("params:")).last().map(|w| w.to_ascii_lowercase()))
            .collect()
    };
    let mut seen: HashSet<String> = HashSet::from([main.to_ascii_lowercase()]);
    let mut order: Vec<usize> = vec![];
    let mut queue: Vec<String> = calls(&logical(&body));
    while let Some(name) = queue.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        if let Some(&i) = index.get(name.as_str()) {
            order.push(i);
            queue.extend(calls(&blocks[i].1));
        }
    }
    let mut out = body;
    for g in globals {
        out.push('\n');
        out.push_str(&g);
    }
    for i in order {
        for l in &blocks[i].1 {
            out.push('\n');
            out.push_str(l);
        }
    }
    out
}

/// The `.subckt NAME nodes... [params]` block called `want` (the first one when `want` is empty): (name, nodes, the block without comment lines).
fn find_subckt(text: &str, want: &str) -> Result<(String, Vec<String>, String), String> {
    let mut found: Option<(String, Vec<String>, Vec<String>)> = None;
    let mut names = vec![];
    for line in text.lines() {
        let t = line.trim();
        let low = t.to_ascii_lowercase();
        if let Some((n, nodes, body)) = found.as_mut() {
            if t.starts_with('*') || t.is_empty() {
                continue;
            }
            body.push(t.to_string());
            if low.starts_with(".ends") {
                let _ = (n, nodes);
                break;
            }
        } else if low.starts_with(".subckt") {
            let mut words = t.split_whitespace().skip(1);
            let Some(name) = words.next() else { continue };
            names.push(name.to_string());
            if !want.is_empty() && !name.eq_ignore_ascii_case(want) {
                continue;
            }
            let nodes: Vec<String> = words.take_while(|w| !w.contains('=') && !w.eq_ignore_ascii_case("params:")).map(str::to_string).collect();
            found = Some((name.to_string(), nodes, vec![t.to_string()]));
        }
    }
    match found {
        Some((n, nodes, body)) if body.last().is_some_and(|l| l.to_ascii_lowercase().starts_with(".ends")) => {
            let body = body.join("\n");
            let text = with_dependencies(text, &n, body);
            Ok((n, nodes, text))
        }
        Some((n, _, _)) => Err(format!("the .subckt {n} has no .ends line")),
        None if names.is_empty() => Err("no .subckt block in the file (only .subckt models can be imported; a single .model card needs a hand-written part)".into()),
        None => Err(format!("no .subckt called '{want}' (the file has: {})", names.join(", "))),
    }
}

/// Which side of the symbol a pin goes to, from its name (inputs left, outputs right, supplies top and bottom).
fn side_for(name: &str) -> Option<PinSide> {
    let n = name.to_ascii_uppercase();
    if n.contains("VCC") || n.contains("VDD") || n.contains("V+") || n == "VP" || n == "99" || n.contains("VPOS") || n.starts_with("+V") {
        Some(PinSide::Top)
    } else if n.contains("VSS") || n.contains("VEE") || n.contains("V-") || n == "VN" || n.contains("GND") || n == "50" || n.contains("VNEG") {
        Some(PinSide::Bottom)
    } else if n.contains("OUT") || n == "Q" || n == "45" {
        Some(PinSide::Right)
    } else if n.contains("IN") || n.contains('+') || n.contains('-') {
        Some(PinSide::Left)
    } else {
        None
    }
}

impl Session {
    /// `lib` shows the folder; `lib reload` reads it again (a part file written while ccad was running becomes visible).
    pub fn lib_cmd(&mut self, args: &[String]) -> Res {
        let reload = match args.first().map(|a| a.to_ascii_lowercase()) {
            None => false,
            Some(a) if a == "reload" => true,
            Some(_) => return Err("lib [reload]".into()),
        };
        let before = self.lib.len();
        if reload {
            let (lib, errors) = part_lib::load_library(&self.lib_dir);
            self.lib = lib.into();
            self.lib_errors = errors;
        }
        Ok(obj(json!({"dir": self.lib_dir.display().to_string(), "parts": self.lib.len(), "before": before, "reloaded": reload, "errors": self.lib_errors})))
    }

    /// `part import FILE [name=NAME] [subckt=SUB] [pins=IN+,IN-,OUT,V+,V-] [map=3,2,1,8,4] [package=PART]`: write a library part from a
    /// maker's `.subckt`, so that the next `add NAME` simulates with the maker's own model.
    pub fn part_import(&mut self, args: &[String]) -> Res {
        let (pos, kv) = options(args);
        let Some(file) = pos.first() else {
            return Err("part import FILE [name=NAME] [subckt=SUB] [pins=A,B,..] [map=1,2,..] [package=PART]   (pins: the symbol's pin names in the subcircuit's node order; map: their pin numbers; package: a library part whose footprint to borrow, default TL072 = SOIC-8)".into());
        };
        let ext = std::path::Path::new(file).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if matches!(ext.as_str(), "json" | "kicad_sym" | "lib" | "kicad_mod" | "zip")
            && let Some(answer) = self.part_from_drawing(file, &ext, &kv)?
        {
            return Ok(answer);
        }
        let text = read_model(file)?;
        let (sub, nodes, body) = find_subckt(&text, opt(&kv, "subckt").unwrap_or(""))?;
        let list = |key: &str| opt(&kv, key).map(|s| s.split(',').map(|x| x.trim().to_string()).collect::<Vec<_>>());
        let names = list("pins").unwrap_or_else(|| nodes.clone());
        let numbers = list("map").unwrap_or_else(|| (1..=nodes.len()).map(|i| i.to_string()).collect());
        if names.len() != nodes.len() || numbers.len() != nodes.len() {
            return Err(format!("the subcircuit {sub} has {} nodes ({}): pins= and map= need one entry for each, in this order", nodes.len(), nodes.join(" ")));
        }
        let name = opt(&kv, "name").map(str::to_string).unwrap_or_else(|| sub.clone());
        let donor_name = opt(&kv, "package").unwrap_or("TL072");
        let donor = self.lib.iter().find(|p| p.name.eq_ignore_ascii_case(donor_name)).cloned().ok_or_else(|| format!("package=: no library part '{donor_name}' to borrow the footprint from (see 'parts')"))?;
        let donor_footprint = donor.footprint_name.clone().unwrap_or_default();
        // the model must load in the simulator before it is offered as a part
        let mut probe = sim_core::Circuit::new();
        let ids: Vec<usize> = (0..nodes.len()).map(|i| probe.node(&format!("n{i}"))).collect();
        sim_core::add_subckt_instance(&mut probe, "X1", &sub, &body, &ids).map_err(|e| format!("ccad cannot read this model: {e}"))?;
        let mut pins = vec![];
        let mut seen = std::collections::HashSet::new();
        for (n, num) in names.iter().zip(&numbers) {
            if !seen.insert(num.clone()) {
                return Err(format!("map= lists pin {num} twice"));
            }
            pins.push(PinDef { unit: 0, number: num.clone(), name: n.clone(), side: side_for(n), sim_only: false, gap: 0, kind: None });
        }
        let part = PartDef {
            silk: vec![],
            symbol_art: None,
            model_sheet: None,
            name: name.clone(),
            category: opt(&kv, "category").unwrap_or("取り込み").to_string(),
            description: format!("メーカーのモデル {} (.subckt {sub}) をそのまま使う部品。取り込んだ人の手元の部品で、再配布できないことがあります。ピンの位置・パッケージは取り込み時の仮のもの", std::path::Path::new(file).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()),
            datasheet: String::new(),
            prefix: "U".into(),
            value: None,
            pins,
            package: donor.package.clone(),
            footprint_name: donor.footprint_name.clone(),
            height: None,
            sim: Some(SimModel { units: vec![], kind: SimKind::Subckt, element: String::new(), name: sub.clone(), text: body, pins: numbers.clone(), params: Default::default(), limits: vec!["メーカーのモデルをそのまま使っています。モデルが扱う範囲・温度条件はメーカーの資料で確かめてください。".into()], origin: Some(sch_core::ModelOrigin::new(sch_core::OriginKind::Vendor, std::path::Path::new(file).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default())) }),
            ratings: None,
            glyph: String::new(),
            body: None,
            shops: Default::default(),
            land_unverified: true,
            model3d: None,
            model3d_src: None,
            swap: None,
            programming: vec![],
            companions: vec![],
            sheet: None,
        };
        let path = self.keep_part(&part)?;
        let todo = vec![
            format!("footprint: borrowed from {} ({}): check the pads against the data sheet", donor.name, donor_footprint),
            "pin numbers: check 'map' against the data sheet's pin out (the node order of the subcircuit is not the package's pin order)".to_string(),
        ];
        Ok(obj(json!({"saved": path.display().to_string(), "name": name, "subckt": sub, "nodes": nodes, "pins": names, "numbers": numbers, "todo": todo, "hint": format!("add {name} as=U1")})))
    }

    /// `part draw NAME`: the part's model as the current circuit, each pin a net of its name.
    pub fn part_draw(&mut self, args: &[String]) -> Res {
        let name = args.first().ok_or("part draw NAME   (the part's model as a circuit in place of the current one)")?;
        let d = self.find_part(name)?.clone();
        let m = d.model_drawing().map_err(|e| format!("{}: {}", d.name, e.join(" / ")))?;
        let pins: Vec<String> = d.model_terminals(m.unit).into_iter().map(|t| format!("{} {}", t.0.number, t.0.name)).collect();
        self.sch = m.sch;
        // the pins are the nets of their names here: the desk of the app puts its own ports
        self.sch.ports.iter().for_each(|p| self.sch.labels.push(sch_core::Label { pos: p.pos, text: p.name.clone() }));
        self.sch.ports.clear();
        self.extras.clear();
        self.cursor = self.cursor_below();
        (self.last_dc, self.last_tran, self.last_ac, self.last_leak) = (None, None, None, None);
        let values: Vec<String> = m.values.lines().map(|l| l.replace(' ', "")).filter(|l| !l.is_empty()).collect();
        Ok(obj(json!({"part": d.name, "elements": self.sch.components.iter().filter(|c| !c.kind.is_power_symbol()).count(), "pins": pins, "values": values, "unit": m.unit,
            "hint": format!("part model {} as=NEW{}{}", d.name, if values.is_empty() { String::new() } else { format!(" values={}", values.join(",")) }, if m.unit { " unit=1" } else { "" })})))
    }

    /// `part model NAME`: the current circuit as the model of that part's pins; `as=NEW` writes a part with it.
    pub fn part_model(&mut self, args: &[String]) -> Res {
        use sch_core::model_sheet::{own_values, to_subckt, with_ports, ModelSheet, Terminal};
        let (pos, kv) = options(args);
        let name = pos.first().ok_or("part model NAME [as=NEW] [values=RON=0.05,VT=2] [unit=1]   (the current circuit as a .subckt with the pins of library part NAME)")?;
        let mut d = self.find_part(name)?.clone();
        let unit = opt(&kv, "unit").is_some_and(|u| !matches!(u, "0" | "off"));
        if unit && !d.pins.iter().any(|p| p.unit > 0) {
            return Err(format!("unit=1: {} has one unit only", d.name));
        }
        let sides = d.model_terminals(unit);
        let sheet = with_ports(&self.sch, &sides);
        let terminals: Vec<Terminal> = sides.into_iter().map(|t| t.0).collect();
        let text = opt(&kv, "values").unwrap_or("").replace(',', "\n");
        let values = own_values(&text, sim_core::parse_value)?;
        let new = opt(&kv, "as").unwrap_or(&d.name).to_string();
        if opt(&kv, "as").is_some() && self.lib.iter().any(|p| p.name.eq_ignore_ascii_case(&new)) {
            return Err(format!("as={new}: the library has a part of this name already; give it another"));
        }
        let word: String = new.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c } else { '_' }).collect();
        let made = to_subckt(&sheet, &word, &terminals, &values).map_err(|e| e.join("\n"))?;
        let units = if unit { part_lib::model_draw::infer_units(&d.pins, &made.pins)? } else { vec![] };
        // the simulator must read it before it is offered
        let mut probe = sim_core::Circuit::new();
        let ids: Vec<usize> = (0..made.pins.len()).map(|i| probe.node(&format!("n{i}"))).collect();
        sim_core::add_subckt_instance(&mut probe, "X1", &word, &made.text, &ids).map_err(|e| format!("the simulator cannot read the model made: {e}"))?;
        let mut answer = json!({"name": new, "pins": made.pins, "units": units, "notes": made.notes, "used": made.used, "text": made.text});
        if opt(&kv, "as").is_some() {
            d.name = new.clone();
            d.sim = Some(SimModel {
                units,
                kind: SimKind::Subckt,
                element: String::new(),
                name: word,
                text: made.text,
                pins: made.pins,
                params: Default::default(),
                limits: vec!["自分で描いた等価回路のモデルです。図に入れた働きだけを表し、入れていないもの (温度・ばらつき・容量・電流の限界など) は計算に出ません".into()],
                origin: Some(sch_core::ModelOrigin::new(if made.vendor { sch_core::OriginKind::Vendor } else { sch_core::OriginKind::Equivalent }, "自分で描いた等価回路".to_string())),
            });
            d.model_sheet = Some(ModelSheet { sch: sheet, values: text, unit });
            answer["saved"] = self.keep_part(&d)?.display().to_string().into();
            answer["hint"] = format!("add {new} as=U1").into();
        }
        Ok(obj(answer))
    }

    /// Writes a part to the library folder and reads the library again.
    pub(crate) fn keep_part(&mut self, part: &PartDef) -> Result<std::path::PathBuf, String> {
        let path = part_lib::save(&self.lib_dir, part).map_err(|e| format!("cannot write the part file: {e}"))?;
        let (lib, errors) = part_lib::load_library(&self.lib_dir);
        self.lib = lib.into();
        self.lib_errors = errors;
        Ok(path)
    }

    /// `part import` of a symbol and a footprint drawn elsewhere: a file saved from EasyEDA, or KiCad's. None when the file is a SPICE
    /// library after all (a `.lib` or a zip of models).
    fn part_from_drawing(&mut self, file: &str, ext: &str, kv: &[(String, String)]) -> Result<Option<crate::Out>, String> {
        use part_lib::{easyeda, kicad};
        let read = |f: &str| std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"));
        let mut pkg = match ext {
            "json" => easyeda::read(&read(file)?)?,
            "kicad_mod" => kicad::KicadPackage { footprints: vec![kicad::parse_footprint(&read(file)?)?], ..Default::default() },
            "kicad_sym" => kicad::KicadPackage { symbols: kicad::parse_symbol_file(&read(file)?)?, ..Default::default() },
            "zip" => match kicad::read_package(std::path::Path::new(file)) {
                Ok(p) => p,
                Err(_) => return Ok(None),
            },
            _ => match std::fs::read(file).ok().and_then(|b| kicad::parse_symbol_file(&String::from_utf8_lossy(&b)).ok()) {
                Some(symbols) => kicad::KicadPackage { symbols, ..Default::default() },
                None => return Ok(None),
            },
        };
        if let Some(f) = opt(kv, "footprint") {
            pkg.footprints = vec![if f.to_ascii_lowercase().ends_with(".json") { easyeda::read_footprint(&read(f)?)? } else { kicad::parse_footprint(&read(f)?)? }];
        }
        if pkg.symbols.is_empty() {
            let alone = if ext == "json" { easyeda::alone } else { kicad::symbol_from_footprint };
            (pkg.symbols, pkg.footprints) = pkg.footprints.into_iter().map(alone).unzip();
        }
        let wanted = opt(kv, "symbol");
        let names = || pkg.symbols.iter().map(|s| s.name.clone()).collect::<Vec<_>>().join(", ");
        let sym = match wanted {
            Some(w) => pkg.symbols.iter().find(|s| s.name.eq_ignore_ascii_case(w)).ok_or_else(|| format!("symbol=: no '{w}' in the file ({})", names()))?,
            None if pkg.symbols.len() == 1 => &pkg.symbols[0],
            None => return Err(format!("the file has {} parts: choose one with symbol= ({})", pkg.symbols.len(), names())),
        };
        let fp = kicad::pick_footprint(sym, &pkg.footprints).map(|i| &pkg.footprints[i]);
        let mut part = kicad::to_part(sym, fp)?;
        if let Some(n) = opt(kv, "name") {
            part.name = n.to_string();
        }
        let path = self.keep_part(&part)?;
        let mut todo = vec![match fp {
            Some(f) => format!("footprint {}: check the pads against the data sheet's land pattern", f.name),
            None => "footprint: a stand-in (one row of 2.54 mm holes); give footprint=FILE before making a board".to_string(),
        }];
        todo.extend(fp.iter().flat_map(|f| f.warnings.iter().cloned()).chain(pkg.warnings.iter().cloned()));
        let pins: Vec<String> = part.pins.iter().map(|p| format!("{} {}", p.number, p.name)).collect();
        Ok(Some(obj(json!({"saved": path.display().to_string(), "name": part.name, "from": sym.source, "pins": pins, "drawing_kept": part.symbol_art.is_some(), "footprint": fp.map(|f| f.name.clone()), "lcsc": sym.lcsc, "todo": todo, "hint": format!("add {} as=U1", part.name)}))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A TI-style file: the part's `.subckt` has a `PARAMS:` header, calls a helper `.subckt` defined further down (which calls another one),
    /// and the `.model` / `.PARAM` lines sit outside every block, the `.PARAM` after the block that uses it.
    const TI_STYLE: &str = "* header\n.SUBCKT PART IN OUT GND PARAMS: STEADY=0\n+ FLAG=0\nX1 IN M GND HELP PARAMS: K=2\nR1 M OUT {rr}\n.ENDS PART\n\
                            .PARAM rr={2*kk} kk=1k\n.subckt HELP a b c params: K=1\nX2 a b DEEP\nD1 b c DX\n.ends HELP\n.subckt DEEP p q\nR9 p q 1\n.ends DEEP\n\
                            .subckt UNUSED z\nR8 z 0 1\n.ends UNUSED\n.model DX D(IS=1e-14)";

    #[test]
    fn the_nodes_stop_at_params_and_the_helper_blocks_come_along() {
        let (name, nodes, text) = find_subckt(TI_STYLE, "part").unwrap();
        assert_eq!(name, "PART");
        assert_eq!(nodes, ["IN", "OUT", "GND"], "PARAMS: is not a node");
        let low = text.to_ascii_lowercase();
        // the helpers it calls, and the ones those call, but not a block nobody calls
        assert!(low.contains(".subckt help") && low.contains(".subckt deep"), "{text}");
        assert!(!low.contains("unused"), "{text}");
        // the lines outside every block: the model card and the parameters
        assert!(low.contains(".model dx") && low.contains(".param rr"), "{text}");
        // and the block is complete enough for the simulator to read
        let mut c = sim_core::Circuit::new();
        let ids: Vec<usize> = (0..3).map(|i| c.node(&format!("n{i}"))).collect();
        sim_core::add_subckt_instance(&mut c, "X1", &name, &text, &ids).unwrap();
    }
}
