//! Reading the SPICE text that library parts carry: `.model` cards and flat `.subckt` bodies.
//! Supported elements: R C L V I E G D Q M S B. Anything else is reported, never silently ignored.

use crate::expr::Expr;
use crate::circuit::{BjtModel, Circuit, DiodeModel, Element, IdealDiode, MosModel, SwitchModel};
use crate::value::parse_value;
use crate::waveform::parse_source_full;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub enum Model {
    Diode(DiodeModel),
    Bjt(BjtModel),
    Mos(MosModel),
    Switch(SwitchModel),
}

/// The text of a SPICE file: UTF-8 when it is, otherwise Latin-1 / Windows-1252 (vendor files write the micro sign and
/// the ohm sign as single bytes, which would turn `10µ` into an unreadable number).
pub fn decode_spice_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| if b == 0xB5 { 'u' } else { b as char }).collect(),
    }
}

/// Join continuation lines (`+`), drop comments and blank lines.
pub(crate) fn logical_lines(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for raw in text.lines() {
        let line = raw.split(';').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('*') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('+')
            && let Some(last) = out.last_mut() {
                last.push(' ');
                last.push_str(rest.trim());
                // `+ IS = 9.79E-015` on a continuation line: the blanks around the `=` go as well
                *last = squash_equals(last);
                continue;
            }
        // `.params` is accepted by LTspice as `.param`
        let line = match line.get(..8) {
            Some(h) if h.eq_ignore_ascii_case(".params ") => format!(".param {}", &line[8..]),
            _ => line.to_string(),
        };
        out.push(squash_equals(&space_before_paren(&line)));
    }
    out
}

/// `POLY (2)` and `TABLE (` are written with a blank before the parenthesis by some vendors.
fn space_before_paren(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let low = line.to_ascii_lowercase();
    let mut i = 0;
    while i < line.len() {
        let rest = &low[i..];
        // `POLY 3 a b ...` (no parentheses): the count is the number after the word
        if rest.starts_with("poly") && rest[4..].starts_with(char::is_whitespace) && !line[..i].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            let after = rest[4..].trim_start();
            let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() && after[digits.len()..].starts_with(char::is_whitespace) {
                out.push_str(&format!("{}({digits})", &line[i..i + 4]));
                i += 4 + (rest[4..].len() - after.len()) + digits.len();
                continue;
            }
        }
        let word = ["poly", "table"].iter().find(|w| rest.starts_with(**w) && rest[w.len()..].starts_with(char::is_whitespace));
        match word {
            Some(w) if rest[w.len()..].trim_start().starts_with('(') && !line[..i].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_') => {
                out.push_str(&line[i..i + w.len()]);
                i += w.len() + (rest[w.len()..].len() - rest[w.len()..].trim_start().len());
            }
            _ => {
                let ch = line[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    out
}

/// `KP= {X}` and `W = 1u` become `KP={X}` and `W=1u` (vendors put blanks around the `=` of a parameter); comparison
/// operators (`==`, `<=`, `>=`, `!=`) are left alone.
pub(crate) fn squash_equals_pub(line: &str) -> String {
    squash_equals(line)
}

fn squash_equals(line: &str) -> String {
    let ch: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < ch.len() {
        let c = ch[i];
        if c.is_whitespace() {
            let mut j = i;
            while j < ch.len() && ch[j].is_whitespace() {
                j += 1;
            }
            let single_eq = |k: usize| ch.get(k) == Some(&'=') && ch.get(k + 1) != Some(&'=') && !matches!(out.chars().last(), Some('<' | '>' | '!' | '='));
            if !single_eq(j) {
                out.push(' ');
            }
            i = j;
        } else if c == '=' && ch.get(i + 1) != Some(&'=') && !matches!(out.chars().last(), Some('<' | '>' | '!' | '=')) {
            out.push('=');
            i += 1;
            while i < ch.len() && ch[i].is_whitespace() {
                i += 1;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// `NAME(K=V K=V)` / `NAME K=V K=V` parameter list.
fn params(s: &str) -> Result<HashMap<String, f64>, String> {
    let cleaned = s.replace(['(', ')', ','], " ");
    let mut m = HashMap::new();
    for tok in cleaned.split_whitespace() {
        // a bare word is a flag (`noiseless`): not used
        let Some((k, val)) = tok.split_once('=') else { continue };
        // descriptive text some vendors put in a model card (`mfg=Rohm type=LED`): not a number, not used
        if matches!(k.to_ascii_lowercase().as_str(), "mfg" | "type" | "source" | "vendor" | "manufacturer" | "package" | "desc" | "description") {
            continue;
        }
        let x = parse_value(val).ok_or_else(|| format!("パラメータ値 {val} を数値にできません"))?;
        m.insert(k.to_ascii_uppercase(), x);
    }
    Ok(m)
}

/// Parse one `.model NAME TYPE(params)` line.
pub fn parse_model(line: &str) -> Result<(String, Model), String> {
    let mut it = line.split_whitespace();
    it.next(); // .model
    let name = it.next().ok_or(".model に名前がありません")?.to_string();
    let rest_all: Vec<&str> = it.collect();
    let rest = rest_all.join(" ");
    let (ty, plist) = match rest.find('(') {
        Some(i) => (rest[..i].trim().to_string(), rest[i..].to_string()),
        None => {
            let mut sp = rest.splitn(2, ' ');
            (sp.next().unwrap_or("").to_string(), sp.next().unwrap_or("").to_string())
        }
    };
    let p = params(&plist)?;
    let get = |k: &str, d: f64| p.get(k).copied().unwrap_or(d);
    match ty.to_ascii_uppercase().as_str() {
        "D" => Ok((
            name,
            Model::Diode(DiodeModel {
                is: get("IS", 1e-14),
                n: get("N", 1.0),
                rs: get("RS", 0.0),
                bv: get("BV", f64::INFINITY),
                ibv: get("IBV", 1e-3),
                nbv: get("NBV", 0.0).max(0.0),
                cj0: p.get("CJO").or(p.get("CJ0")).or(p.get("CJ")).copied().filter(|v| *v > 0.0).unwrap_or(0.0),
                vj: p.get("VJ").copied().filter(|v| *v > 0.0).unwrap_or(1.0),
                m: p.get("M").copied().filter(|v| *v > 0.0 && *v < 0.95).unwrap_or(0.5),
                fc: get("FC", 0.5).clamp(0.0, 0.95),
                tt: get("TT", 0.0),
                isr: get("ISR", 0.0),
                nr: get("NR", 2.0),
                eg: p.get("EG").copied().filter(|v| *v > 0.0).unwrap_or(1.11),
                xti: get("XTI", 3.0),
                ideal: (p.contains_key("VFWD") || p.contains_key("RON")).then(|| {
                    let ron = get("RON", 1.0).max(1e-9);
                    IdealDiode {
                        ron,
                        roff: get("ROFF", 1e12).max(1e-9),
                        vfwd: get("VFWD", 0.0),
                        epsilon: get("EPSILON", 0.0).max(1e-3),
                        vrev: p.get("VREV").copied().filter(|v| *v > 0.0).unwrap_or(f64::INFINITY),
                        rrev: get("RREV", ron).max(1e-9),
                        revepsilon: get("REVEPSILON", 0.0).max(1e-3),
                    }
                }),
                kf: get("KF", 0.0).max(0.0),
                af: p.get("AF").copied().filter(|v| *v > 0.0).unwrap_or(1.0),
            }),
        )),
        t @ ("NMOS" | "PMOS") => Ok((
            name,
            Model::Mos(MosModel {
                kp: get("KP", 2e-5),
                vto: get("VTO", if t == "NMOS" { 1.0 } else { -1.0 }),
                lambda: get("LAMBDA", 0.0),
                pmos: t == "PMOS",
                cgs: get("CGS", 0.0),
                cgd: get("CGD", 0.0),
                cgso: get("CGSO", 0.0),
                cgdo: get("CGDO", 0.0),
                jfet: false,
                rd: get("RD", 0.0),
                rs: get("RS", 0.0),
                kf: get("KF", 0.0).max(0.0),
                af: p.get("AF").copied().filter(|v| *v > 0.0).unwrap_or(1.0),
            }),
        )),
        t @ ("NPN" | "PNP" | "LPNP") => Ok((
            name,
            Model::Bjt(BjtModel {
                is: get("IS", 1e-16),
                bf: get("BF", 100.0),
                br: get("BR", 1.0),
                nf: get("NF", 1.0),
                nr: get("NR", 1.0),
                rb: get("RB", 0.0),
                rc: get("RC", 0.0),
                re: get("RE", 0.0),
                vaf: p.get("VAF").or(p.get("VA")).copied().filter(|v| *v > 0.0).unwrap_or(f64::INFINITY),
                var: p.get("VAR").or(p.get("VB")).copied().filter(|v| *v > 0.0).unwrap_or(f64::INFINITY),
                cje: get("CJE", 0.0),
                vje: p.get("VJE").or(p.get("PE")).copied().filter(|v| *v > 0.0).unwrap_or(0.75),
                mje: p.get("MJE").or(p.get("ME")).copied().filter(|v| *v > 0.0 && *v < 0.95).unwrap_or(0.33),
                cjc: get("CJC", 0.0),
                vjc: p.get("VJC").or(p.get("PC")).copied().filter(|v| *v > 0.0).unwrap_or(0.75),
                mjc: p.get("MJC").or(p.get("MC")).copied().filter(|v| *v > 0.0 && *v < 0.95).unwrap_or(0.33),
                fc: get("FC", 0.5).clamp(0.0, 0.95),
                tf: get("TF", 0.0),
                tr: get("TR", 0.0),
                ise: p.get("ISE").or(p.get("C2")).copied().filter(|v| *v > 0.0).unwrap_or(0.0),
                ne: p.get("NE").copied().filter(|v| *v > 0.0).unwrap_or(1.5),
                isc: p.get("ISC").or(p.get("C4")).copied().filter(|v| *v > 0.0).unwrap_or(0.0),
                nc: p.get("NC").copied().filter(|v| *v > 0.0).unwrap_or(2.0),
                ikf: p.get("IKF").or(p.get("IK")).copied().filter(|v| *v > 0.0).unwrap_or(f64::INFINITY),
                ikr: p.get("IKR").copied().filter(|v| *v > 0.0).unwrap_or(f64::INFINITY),
                eg: p.get("EG").copied().filter(|v| *v > 0.0).unwrap_or(1.11),
                xti: get("XTI", 3.0),
                xtb: get("XTB", 1.5),
                pnp: t != "NPN",
                kf: get("KF", 0.0).max(0.0),
                af: p.get("AF").copied().filter(|v| *v > 0.0).unwrap_or(1.0),
            }),
        )),
        // junction FET (level 1): the same square law as the MOSFET with kp = 2*beta; the pinch-off is always negative in
        // the n-channel orientation the solver works in
        t @ ("NJF" | "PJF") => Ok((
            name,
            Model::Mos(MosModel {
                kp: 2.0 * get("BETA", 1e-4),
                vto: -get("VTO", 2.0).abs(),
                lambda: get("LAMBDA", 0.0),
                pmos: t == "PJF",
                cgs: get("CGS", 0.0),
                cgd: get("CGD", 0.0),
                cgso: 0.0,
                cgdo: 0.0,
                jfet: true,
                rd: get("RD", 0.0),
                rs: get("RS", 0.0),
                kf: get("KF", 0.0).max(0.0),
                af: p.get("AF").copied().filter(|v| *v > 0.0).unwrap_or(1.0),
            }),
        )),
        // a power MOSFET (ngspice / LTspice VDMOS): the square law with the whole-device Kp and the series resistances RD / RS;
        // the body diode of the card is not modelled
        "VDMOS" => Ok((
            name,
            Model::Mos(MosModel {
                kp: get("KP", 1.0),
                vto: get("VTO", 0.0),
                lambda: get("LAMBDA", 0.0),
                pmos: plist.to_ascii_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "pchan"),
                cgs: get("CGS", 0.0),
                cgd: p.get("CGDMAX").or(p.get("CGD")).copied().unwrap_or(0.0),
                cgso: 0.0,
                cgdo: 0.0,
                jfet: false,
                rd: get("RD", 0.0),
                rs: get("RS", 0.0),
                kf: get("KF", 0.0).max(0.0),
                af: p.get("AF").copied().filter(|v| *v > 0.0).unwrap_or(1.0),
            }),
        )),
        "SW" => {
            let d = SwitchModel::default();
            Ok((name, Model::Switch(SwitchModel { ron: get("RON", d.ron), roff: get("ROFF", d.roff), vt: get("VT", d.vt), vw: get("VW", d.vw) })))
        }
        // LTspice's voltage-controlled switch: Von / Voff, or Vt with the hysteresis Vh
        "VSWITCH" => {
            let d = SwitchModel::default();
            let (vt, vw) = match (p.get("VON"), p.get("VOFF")) {
                (Some(on), Some(off)) => ((on + off) / 2.0, ((on - off).abs() / 2.0).max(1e-3) * if on < off { -1.0 } else { 1.0 }),
                _ => (get("VT", d.vt), get("VH", d.vw).abs().max(1e-3)),
            };
            Ok((name, Model::Switch(SwitchModel { ron: get("RON", d.ron), roff: get("ROFF", d.roff), vt, vw })))
        }
        other => Err(format!("未対応のモデル種別 {other} (D / NPN / PNP / NMOS / PMOS / SW / VSWITCH のみ)")),
    }
}

/// Collect every `.model` line in a text block.
pub fn parse_models(text: &str) -> Result<HashMap<String, Model>, String> {
    let mut m = HashMap::new();
    for l in logical_lines(text) {
        if l.to_ascii_lowercase().starts_with(".model") {
            match parse_model(&l) {
                Ok((n, model)) => {
                    m.insert(n.to_ascii_lowercase(), model);
                }
                // a card of a kind this simulator does not know (JFET, VDMOS ...) matters only if an element uses it
                Err(e) if e.contains("未対応のモデル種別") => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(m)
}

/// Like `parse_models`, but a `.model` card that cannot be read does not stop the others: a library file holds
/// dozens of unrelated cards, and only the ones an element uses matter. The unreadable ones come back with their error.
pub fn parse_models_lenient(text: &str) -> (HashMap<String, Model>, HashMap<String, String>) {
    let (mut m, mut bad) = (HashMap::new(), HashMap::new());
    for l in logical_lines(text) {
        if l.to_ascii_lowercase().starts_with(".model") {
            match parse_model(&l) {
                Ok((n, model)) => {
                    m.insert(n.to_ascii_lowercase(), model);
                }
                Err(e) if e.contains("未対応のモデル種別") => {}
                Err(e) => {
                    if let Some(n) = l.split_whitespace().nth(1) {
                        bad.insert(n.to_ascii_lowercase(), e);
                    }
                }
            }
        }
    }
    (m, bad)
}

/// The area factor of a diode / transistor line: `AREA=x` or a bare number after the model name (default 1).
fn area_of(words: &[&str]) -> f64 {
    words
        .iter()
        .find_map(|w| match w.to_ascii_uppercase().strip_prefix("AREA=") {
            Some(v) => parse_value(v),
            None => parse_value(w).filter(|_| !w.contains('=')),
        })
        .filter(|a| *a > 0.0)
        .unwrap_or(1.0)
}

/// `(W, L, M)` of a MOSFET line (`W=`, `L=`, `M=` words; W and L default to 100 um, M to 1).
fn mos_dims(words: &[&str]) -> (f64, f64, f64) {
    let find = |key: &str| words.iter().find_map(|w| w.to_ascii_uppercase().strip_prefix(key).and_then(parse_value)).filter(|v| *v > 0.0);
    (find("W=").unwrap_or(100e-6), find("L=").unwrap_or(100e-6), find("M=").unwrap_or(1.0))
}

/// Parameters on `.model` cards that this simulator does not use, by model name (the learner is told: the result
/// is then an approximation of the real part).
pub fn ignored_model_params(text: &str) -> Vec<(String, Vec<String>)> {
    let mut out = vec![];
    for l in logical_lines(text) {
        let mut it = l.split_whitespace();
        if !it.next().is_some_and(|d| d.eq_ignore_ascii_case(".model")) {
            continue;
        }
        let name = it.next().unwrap_or("").to_string();
        let rest: Vec<&str> = it.collect();
        let rest = rest.join(" ");
        let (ty, plist) = match rest.find('(') {
            Some(i) => (rest[..i].trim().to_ascii_uppercase(), rest[i..].to_string()),
            None => {
                let mut sp = rest.splitn(2, ' ');
                (sp.next().unwrap_or("").to_ascii_uppercase(), sp.next().unwrap_or("").to_string())
            }
        };
        let used: &[&str] = match ty.as_str() {
            "D" => &["IS", "N", "RS", "BV", "IBV", "NBV", "CJO", "CJ0", "CJ", "VJ", "M", "FC", "TT", "ISR", "NR", "EG", "XTI", "KF", "AF"],
            "NPN" | "PNP" | "LPNP" => &["IS", "BF", "BR", "NF", "NR", "RB", "RC", "RE", "VAF", "VA", "VAR", "VB", "CJE", "VJE", "PE", "MJE", "ME", "CJC", "VJC", "PC", "MJC", "MC", "FC", "TF", "TR", "ISE", "C2", "NE", "ISC", "C4", "NC", "IKF", "IK", "IKR", "EG", "XTI", "XTB", "KF", "AF"],
            "NMOS" | "PMOS" => &["KP", "VTO", "LAMBDA", "CGS", "CGD", "CGSO", "CGDO", "RD", "RS", "KF", "AF"],
            "NJF" | "PJF" => &["BETA", "VTO", "LAMBDA", "CGS", "CGD", "RD", "RS", "KF", "AF"],
            "SW" | "VSWITCH" => &["RON", "ROFF", "VT", "VW", "VH", "VON", "VOFF"],
            _ => continue,
        };
        let ignored: Vec<String> = plist
            .replace(['(', ')', ','], " ")
            .split_whitespace()
            .filter_map(|w| w.split_once('=').map(|(k, _)| k.to_ascii_uppercase()))
            .filter(|k| !used.contains(&k.as_str()))
            .collect();
        if !ignored.is_empty() {
            out.push((name, ignored));
        }
    }
    out
}

/// Instantiate one `.model` part (a bare diode/transistor model) on `nodes`.
pub fn add_model_instance(
    c: &mut Circuit,
    inst: &str,
    element: &str,
    model_name: &str,
    text: &str,
    nodes: &[usize],
) -> Result<(), String> {
    let models = parse_models(text)?;
    let m = models.get(&model_name.to_ascii_lowercase()).ok_or_else(|| format!("モデル {model_name} が見つかりません"))?;
    match (element.to_ascii_uppercase().as_str(), m) {
        ("D", Model::Diode(dm)) if nodes.len() == 2 => {
            c.add(Element::Diode { name: inst.into(), a: nodes[0], k: nodes[1], model: dm.clone() });
            Ok(())
        }
        ("Q", Model::Bjt(bm)) if nodes.len() == 3 => {
            c.add(Element::Bjt { name: inst.into(), c: nodes[0], b: nodes[1], e: nodes[2], model: bm.clone() });
            Ok(())
        }
        ("M", Model::Mos(mm)) if nodes.len() >= 3 => {
            // drain, gate, source (a fourth bulk node, if any, is ignored: bulk is tied to the source)
            c.add_mosfet(inst, nodes[0], nodes[1], nodes[2], mm.clone());
            Ok(())
        }
        ("S", Model::Switch(sm)) if nodes.len() == 4 => {
            // switch terminals a, b, then the control pair (+, -)
            c.add(Element::Switch { name: inst.into(), a: nodes[0], b: nodes[1], cp: nodes[2], cn: nodes[3], model: sm.clone() });
            Ok(())
        }
        (e, _) => Err(format!("{inst}: 素子記号 {e} とモデル {model_name} の組み合わせ/ピン数が未対応です")),
    }
}

/// Instantiate a `.subckt` on `nodes` (ordered like the subcircuit's ports). Internal nodes and
/// element names are prefixed with `inst.`.
pub fn add_subckt_instance(c: &mut Circuit, inst: &str, sub_name: &str, text: &str, nodes: &[usize]) -> Result<(), String> {
    let lines = logical_lines(text);
    // vendor-style text (.param, {expr}, nested X calls) is first turned into one plain .subckt
    if let Some(flat) = crate::spice_flat::flatten(text, sub_name, &lines)? {
        add_flat_subckt(c, inst, sub_name, &flat, nodes)?;
    } else {
        add_flat_subckt(c, inst, sub_name, text, nodes)?;
    }
    add_spreads(c, inst, text);
    add_flickers(c, inst, text);
    Ok(())
}

/// The `* flicker <resistor> <corner>` lines of a model: below the corner frequency the resistor's noise rises as 1/f (its density
/// is the white one times √(1 + corner / f)). A model's noise is a resistor's noise scaled, so this gives it the data sheet's
/// low-frequency rise. A comment to every other SPICE program (docs/part-format.md).
pub fn parse_flickers(text: &str) -> Vec<(String, f64)> {
    text.lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix('*')?.trim_start().strip_prefix("flicker")?;
            let t: Vec<&str> = rest.split_whitespace().collect();
            if !rest.starts_with(char::is_whitespace) || t.len() < 2 {
                return None;
            }
            Some((t[0].to_string(), parse_value(t[1]).filter(|f| *f > 0.0)?))
        })
        .collect()
}

fn add_flickers(c: &mut Circuit, inst: &str, text: &str) {
    for (el, fc) in parse_flickers(text) {
        let element = format!("{inst}.{el}");
        match c.elements.iter().find(|e| e.name().eq_ignore_ascii_case(&element)) {
            Some(e @ Element::Resistor { .. }) => {
                let name = e.name().to_string();
                c.flickers.push((name, fc));
            }
            Some(_) => c.warnings.push(format!("{inst}: モデルの「* flicker {el}」は抵抗ではありません。1/f 雑音は抵抗の雑音にだけ付けられます")),
            None => c.warnings.push(format!("{inst}: モデルの「* flicker {el}」の素子 {el} がモデルの中にありません")),
        }
    }
}

/// The `* spread <element> <min> <max> <what> [note]` lines of a model: how far one of its figures differs from part to part
/// (docs/part-format.md). A comment to every other SPICE program. A line that names no element of the model, or one whose
/// value cannot be set, becomes a warning.
pub fn parse_spreads(text: &str) -> Vec<(String, f64, f64, String)> {
    text.lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix('*')?.trim_start();
            let rest = rest.strip_prefix("spread")?;
            let t: Vec<&str> = rest.split_whitespace().collect();
            if !rest.starts_with(char::is_whitespace) || t.len() < 4 {
                return None;
            }
            let (lo, hi) = (parse_value(t[1])?, parse_value(t[2])?);
            Some((t[0].to_string(), lo.min(hi), lo.max(hi), t[3].to_string()))
        })
        .collect()
}

fn add_spreads(c: &mut Circuit, inst: &str, text: &str) {
    for (el, lo, hi, what) in parse_spreads(text) {
        let element = format!("{inst}.{el}");
        let settable = c.elements.iter().find(|e| e.name().eq_ignore_ascii_case(&element)).map(|e| {
            matches!(
                e,
                Element::Resistor { .. }
                    | Element::Capacitor { .. }
                    | Element::Inductor { .. }
                    | Element::VSource { wave: crate::waveform::Waveform::Dc(_), .. }
                    | Element::ISource { wave: crate::waveform::Waveform::Dc(_), .. }
            )
        });
        match settable {
            Some(true) => {
                // the element's own spelling, so that the analyses find it by name
                let element = c.elements.iter().find(|e| e.name().eq_ignore_ascii_case(&element)).map(|e| e.name().to_string()).unwrap_or(element);
                c.spreads.push(crate::circuit::Spread { element, lo, hi, what });
            }
            Some(false) => c.warnings.push(format!("{inst}: モデルの「* spread {el}」は、値を変えられない素子です (直流の電圧源・電流源、抵抗・コンデンサ・コイルだけ)。ばらつきの解析では使いません")),
            None => c.warnings.push(format!("{inst}: モデルの「* spread {el}」の素子 {el} がモデルの中にありません。ばらつきの解析では使いません")),
        }
    }
}

fn add_flat_subckt(c: &mut Circuit, inst: &str, sub_name: &str, text: &str, nodes: &[usize]) -> Result<(), String> {
    let lines = logical_lines(text);
    let (models, bad_models) = parse_models_lenient(text);
    let start = lines
        .iter()
        .position(|l| {
            let mut t = l.split_whitespace();
            t.next().is_some_and(|d| d.eq_ignore_ascii_case(".subckt")) && t.next().is_some_and(|n| n.eq_ignore_ascii_case(sub_name))
        })
        .ok_or_else(|| format!(".subckt {sub_name} が見つかりません"))?;
    let ports: Vec<&str> = lines[start]
        .split_whitespace()
        .skip(2)
        .take_while(|w| !w.contains('=') && !w.eq_ignore_ascii_case("params:") && !w.eq_ignore_ascii_case("optional:"))
        .collect();
    if ports.len() != nodes.len() {
        return Err(format!("{inst}: ポート数 {} と接続数 {} が一致しません", ports.len(), nodes.len()));
    }
    let port_node: HashMap<String, usize> = ports.iter().map(|p| p.to_ascii_lowercase()).zip(nodes.iter().copied()).collect();

    let local = |c: &mut Circuit, n: &str| -> usize {
        if n == "0" {
            return 0;
        }
        match port_node.get(&n.to_ascii_lowercase()) {
            Some(&i) => i,
            None => c.node(&format!("{inst}.{n}")),
        }
    };
    let val = |s: &str| parse_value(s).ok_or_else(|| format!("{inst}: 値 {s} を数値にできません"));
    let read_currents = current_refs(&lines[start + 1..]);

    for l in &lines[start + 1..] {
        let t: Vec<&str> = l.split_whitespace().collect();
        let head = t[0];
        if head.eq_ignore_ascii_case(".ends") || head.eq_ignore_ascii_case(".end") {
            return check_current_refs(c, inst);
        }
        if head.starts_with('.') {
            continue; // .model handled above, other dot-cards (.param, .options) ignored
        }
        let name = format!("{inst}.{head}");
        let need = |n: usize| if t.len() >= n { Ok(()) } else { Err(format!("{name}: 引数が足りません")) };
        match head.chars().next().unwrap().to_ascii_uppercase() {
            'C' if t.len() >= 4 && t[3].len() > 2 && t[3].get(..2).is_some_and(|p| p.eq_ignore_ascii_case("q=")) => {
                // charge-type capacitor: C1 a b Q=expr  (the whole rest of the line is the expression)
                let (a, b) = (local(c, t[1]), local(c, t[2]));
                let text = l.split_once('=').map_or("", |(_, e)| e).trim().to_string();
                let mut node_of = |nm: &str| local(c, nm);
                let branch_of = |nm: &str| format!("{inst}.{nm}");
                let q = Expr::parse(&text, &mut node_of, &branch_of).map_err(|e| format!("{name}: 電荷の式 Q= を読めません: {e}"))?;
                c.add(Element::ChargeCap { name, a, b, q });
            }
            'R' | 'C' | 'L' => {
                need(4)?;
                // `R1 a b MODEL 1k` (LTspice / PSpice model form): the value is the word after the model name
                let vi = if parse_value(t[3]).is_none() && t.len() >= 5 && parse_value(t[4]).is_some() { 4 } else { 3 };
                let (a, b, x) = (local(c, t[1]), local(c, t[2]), val(t[vi])?);
                if head.starts_with(['C', 'c']) {
                    // initial voltage: C1 a b 100u IC=3.2
                    if let Some(ic) = t[vi + 1..].iter().find_map(|w| w.to_ascii_uppercase().strip_prefix("IC=").map(str::to_string)) {
                        c.set_initial_voltage(&name, val(&ic)?);
                    }
                }
                // temperature coefficients: TC=a,b  or  TC1=a TC2=b (1/°C, 1/°C²)
                let (mut tc1, mut tc2) = (0.0, 0.0);
                for w in t[vi + 1..].iter() {
                    let up = w.to_ascii_uppercase();
                    if let Some(v) = up.strip_prefix("TC=") {
                        let mut it = v.split(',');
                        tc1 = it.next().and_then(parse_value).unwrap_or(0.0);
                        tc2 = it.next().and_then(parse_value).unwrap_or(0.0);
                    } else if let Some(v) = up.strip_prefix("TC1=") {
                        tc1 = parse_value(v).unwrap_or(0.0);
                    } else if let Some(v) = up.strip_prefix("TC2=") {
                        tc2 = parse_value(v).unwrap_or(0.0);
                    }
                }
                if tc1 != 0.0 || tc2 != 0.0 {
                    c.set_tempco(&name, tc1, tc2);
                }
                // saturation of an inductor: ISAT=<A> LDROP=<0..1>  (the inductance has fallen by LDROP at ISAT; default 0.3)
                if head.starts_with(['L', 'l']) {
                    let find = |key: &str| t[vi + 1..].iter().find_map(|w| w.to_ascii_uppercase().strip_prefix(key).and_then(parse_value));
                    if let Some(isat) = find("ISAT=") {
                        let drop = find("LDROP=").unwrap_or(0.3);
                        if !(isat > 0.0 && drop > 0.0 && drop < 1.0) {
                            return Err(format!("{name}: ISAT は 0 より大きい電流、LDROP は 0〜1 の間 (例: 0.3 = 30% 下がる) にしてください"));
                        }
                        c.set_saturation(&name, Circuit::saturation_scale(isat, drop));
                    }
                    // the data sheet's curve: LCURVE=<current>:<ratio>,... (takes the place of ISAT)
                    if let Some(text) = t[vi + 1..].iter().find_map(|w| (w.len() > 7 && w[..7].eq_ignore_ascii_case("LCURVE=")).then(|| &w[7..])) {
                        c.saturations.retain(|(n, _)| n != &name);
                        c.set_sat_curve(&name, crate::SatCurve::parse(text).map_err(|e| format!("{name}: {e}"))?);
                    }
                }
                c.add(match head.chars().next().unwrap().to_ascii_uppercase() {
                    'R' => Element::Resistor { name, a, b, r: x },
                    'C' => Element::Capacitor { name, a, b, c: x },
                    _ => Element::Inductor { name, a, b, l: x },
                });
            }
            'Z' => {
                // internal line written by the flattener: Z<name> kind q qb vlow vhigh vt vh set_low reset_low in...
                need(11)?;
                let kind = match t[1] {
                    "dff" => crate::SeqKind::Dff,
                    "tff" => crate::SeqKind::Tff,
                    "jkff" => crate::SeqKind::Jkff,
                    "srff" => crate::SeqKind::Srff,
                    "dlatch" => crate::SeqKind::Dlatch,
                    "srlatch" => crate::SeqKind::Srlatch,
                    "schmitt" => crate::SeqKind::Schmitt,
                    other => return Err(format!("{name}: 記憶つき部品の種類 {other} が分かりません")),
                };
                let (q, qb) = (local(c, t[2]), local(c, t[3]));
                let (vlow, vhigh, vt, vh) = (val(t[4])?, val(t[5])?, val(t[6])?, val(t[7])?);
                let levels = crate::SeqLevels { vlow, vhigh, vt, vh, set_low: t[8] == "1", reset_low: t[9] == "1" };
                let ins: Vec<usize> = t[10..].iter().map(|n| local(c, n)).collect();
                c.add(Element::Seq { name, kind, ins, q, qb, levels });
            }
            'Y' => {
                // a digital cell: Y<name> kind out outb vss vcc rout vt vh set_low reset_low in...
                // The levels are fractions of v(vcc) - v(vss); vt is the input threshold, vh the half-width of the hysteresis,
                // set_low / reset_low (0 or 1) make the set / reset inputs active low; out / outb are 0 when unused.
                need(11)?;
                use crate::CellKind as K;
                let kind = match t[1] {
                    "and" => K::And,
                    "nand" => K::Nand,
                    "or" => K::Or,
                    "nor" => K::Nor,
                    "xor" => K::Xor,
                    "xnor" => K::Xnor,
                    "buf" => K::Buf,
                    "inv" => K::Inv,
                    "dff" => K::Dff,
                    "tff" => K::Tff,
                    "jkff" => K::Jkff,
                    "srff" => K::Srff,
                    "dlatch" => K::Dlatch,
                    "srlatch" => K::Srlatch,
                    "schmitt" => K::Schmitt,
                    "lut" | "rom" => K::Lut,
                    "ram" => K::Ram,
                    other => return Err(format!("{name}: デジタルセルの種類 {other} が分かりません")),
                };
                let (out, outb, vss, vcc) = (local(c, t[2]), local(c, t[3]), local(c, t[4]), local(c, t[5]));
                // after reset_low: td=<s> tplh=<s> tphl=<s> (delays), tsu=<s> th=<s> (setup and hold of a flip-flop or latch), tw=<s> (the
                // shortest clock / enable pulse), ten=<s> tdis=<s> (how long the output takes to come on / let go after its enable),
                // any order, then the inputs
                // oe=<node> (output enable; oel=1: enables when low) and od=1 (open drain) as well
                let (mut tplh, mut tphl, mut tsu, mut th, mut tw, mut ten, mut tdis) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
                let (mut oe, mut oe_low, mut od) = (None, false, false);
                let mut ins: Vec<usize> = vec![];
                // lut / rom: outs=<node>,<node>,... (bit 0 first) and table=<hex>,<hex>,... (one word per address, bit k to output k)
                // ram: outs= the same, dins=<node>,... (the data to write, bit 0 first), we=<node> (high writes), table= what it holds
                // at the start (the rest of the words are 0, or all ones with fill=1)
                let (mut outs, mut words): (Vec<usize>, Option<Vec<u64>>) = (vec![], None);
                let (mut dins, mut we, mut fill): (Vec<usize>, Option<usize>, bool) = (vec![], None, false);
                for w in &t[11..] {
                    if let Some((key, value)) = w.split_once('=') {
                        match key.to_ascii_lowercase().as_str() {
                            "outs" => outs = value.split(',').map(|n| local(c, n)).collect(),
                            "dins" if kind == K::Ram => dins = value.split(',').map(|n| local(c, n)).collect(),
                            "we" if kind == K::Ram => we = Some(local(c, value)),
                            "fill" if kind == K::Ram => fill = value == "1",
                            "table" => {
                                let mut v = vec![];
                                for h in value.split(',') {
                                    v.push(u64::from_str_radix(h.trim_start_matches("0x"), 16).map_err(|_| format!("{name}: table= の {h} が 16 進数ではありません (例: table=0,1,1,0)"))?);
                                }
                                words = Some(v);
                            }
                            "oe" => oe = Some(local(c, value)),
                            "oel" => oe_low = value == "1",
                            "od" => od = value == "1",
                            "td" => (tplh, tphl) = (val(value)?, val(value)?),
                            "tplh" => tplh = val(value)?,
                            "tphl" => tphl = val(value)?,
                            "tsu" => tsu = val(value)?,
                            "th" => th = val(value)?,
                            "tw" => tw = val(value)?,
                            "ten" => ten = val(value)?,
                            "tdis" => tdis = val(value)?,
                            other => return Err(format!("{name}: デジタルセルのパラメータ {other} が分かりません (td・tplh・tphl・tsu・th・tw・ten・tdis・oe・oel・od・outs・table)")),
                        }
                    } else {
                        ins.push(local(c, w));
                    }
                }
                let sup = crate::CellSupply { vss, vcc, rout: val(t[6])?, vt: val(t[7])?, vh: val(t[8])?, set_low: t[9] == "1", reset_low: t[10] == "1", tplh, tphl, tsu, th, tw, ten, tdis, oe, oe_low, od };
                if !matches!(kind, K::Lut | K::Ram) {
                    if !outs.is_empty() || words.is_some() {
                        return Err(format!("{name}: outs= と table= が使えるのは lut / rom だけです"));
                    }
                    c.add(Element::Cell { name, kind, ins, out, outb, sup, table: None });
                } else {
                    // one cell per output bit, all reading the same address inputs
                    let (Some(we), true) = (we.or((kind == K::Lut).then_some(0)), kind == K::Lut || (!outs.is_empty() && dins.len() == outs.len())) else {
                        return Err(format!("{name}: ram には、outs= と同じ数の dins= (書き込むデータ) と we= (High で書き込む) が要ります"));
                    };
                    let words = if kind == K::Ram { Some(words.unwrap_or_default()) } else { words };
                    let words = words.ok_or_else(|| format!("{name}: lut / rom には table=<16 進数>,<16 進数>,... (アドレス順) が要ります"))?;
                    if ins.is_empty() || ins.len() > 16 {
                        return Err(format!("{name}: lut / rom のアドレス入力は 1〜16 本にしてください ({} 本)", ins.len()));
                    }
                    if words.len() > 1 << ins.len() {
                        return Err(format!("{name}: table= が {} 個ありますが、アドレス入力 {} 本では {} 個までです", words.len(), ins.len(), 1usize << ins.len()));
                    }
                    if outs.is_empty() {
                        outs.push(out);
                    }
                    if outs.len() > 64 {
                        return Err(format!("{name}: lut / rom の出力は 64 本までです"));
                    }
                    let many = outs.len() > 1;
                    for (k, o) in outs.iter().enumerate() {
                        let table: Vec<bool> = (0..1usize << ins.len()).map(|a| words.get(a).map_or(fill, |w| w >> k & 1 == 1)).collect();
                        let nm = if many { format!("{name}.{k}") } else { name.clone() };
                        let ins = if kind == K::Ram { ins.iter().copied().chain([dins[k], we]).collect() } else { ins.clone() };
                        c.add(Element::Cell { name: nm, kind, ins, out: *o, outb: 0, sup, table: Some(std::sync::Arc::new(table)) });
                    }
                }
            }
            'K' => {
                // K name L1 L2 k  (two coupled inductors; the names are those of this subcircuit)
                need(4)?;
                // `K1 L1 L2 L3 k`: every pair of the listed inductors is coupled with k
                let names: Vec<&str> = t[1..].iter().take_while(|w| parse_value(w).is_none() || w.chars().next().is_some_and(|c| c.is_ascii_alphabetic())).copied().collect();
                if names.len() > 2 {
                    let k = val(t[1 + names.len()])?;
                    if !(k != 0.0 && k.abs() <= 1.0) {
                        return Err(format!("{name}: 結合係数 {k} は 0 ではなく、絶対値が 1 以下にしてください"));
                    }
                    for i in 0..names.len() {
                        for j in i + 1..names.len() {
                            c.add(Element::Mutual { name: format!("{name}.{i}_{j}"), l1: format!("{inst}.{}", names[i]), l2: format!("{inst}.{}", names[j]), k });
                        }
                    }
                    continue;
                }
                let k = val(t[3])?;
                // a negative k only reverses the winding sense
                if !(k != 0.0 && k.abs() <= 1.0) {
                    return Err(format!("{name}: 結合係数 {k} は 0 ではなく、絶対値が 1 以下にしてください (負の値は巻き方向が逆)"));
                }
                c.add(Element::Mutual { name, l1: format!("{inst}.{}", t[1]), l2: format!("{inst}.{}", t[2]), k });
            }
            'V' | 'I' => {
                need(3)?;
                let (p, n) = (local(c, t[1]), local(c, t[2]));
                // `Rser=` (series resistance of a V source), `Rpar=` / `Cpar=` (parallel R / C of a source): LTspice options
                let opt_of = |key: &str| t[3.min(t.len())..].iter().find_map(|w| w.to_ascii_lowercase().strip_prefix(key).and_then(parse_value)).filter(|v| *v > 0.0);
                let is_opt = |w: &&str| {
                    let l = w.to_ascii_lowercase();
                    l.starts_with("rser=") || l.starts_with("rpar=") || l.starts_with("cpar=")
                };
                // (`load` after the value of an I source is an LTspice flag that changes nothing here)
                let words: Vec<&str> = t[3.min(t.len())..].iter().filter(|w| !is_opt(w) && !w.eq_ignore_ascii_case("load")).copied().collect();
                // `Vsense a b` with no value is a 0 V source (a current probe)
                let src = parse_source_full(&if !words.is_empty() { words.join(" ") } else { "0".to_string() }).map_err(|e| format!("{name}: {e}"))?;
                if head.to_ascii_uppercase().starts_with('V') {
                    let rser = opt_of("rser=");
                    let top = if rser.is_some() { c.node(&format!("{name}.ser")) } else { p };
                    if let Some(r) = rser {
                        c.add(Element::Resistor { name: format!("{name}.Rser"), a: top, b: p, r });
                    }
                    c.add(Element::VSource { name: name.clone(), p: top, n, wave: src.wave, ac: src.ac });
                } else {
                    c.add(Element::ISource { name: name.clone(), from: p, to: n, wave: src.wave, ac: src.ac });
                }
                if let Some(r) = opt_of("rpar=") {
                    c.add(Element::Resistor { name: format!("{name}.Rpar"), a: p, b: n, r });
                }
                if let Some(cp) = opt_of("cpar=") {
                    c.add(Element::Capacitor { name: format!("{name}.Cpar"), a: p, b: n, c: cp });
                }
            }
            'E' | 'G' => {
                need(6)?;
                let (p, n, cp, cn, g) = (local(c, t[1]), local(c, t[2]), local(c, t[3]), local(c, t[4]), val(t[5])?);
                c.add(if head.to_ascii_uppercase().starts_with('E') {
                    Element::Vcvs { name, p, n, cp, cn, gain: g }
                } else {
                    Element::Vccs { name, p, n, cp, cn, gm: g }
                });
            }
            'D' => {
                need(4)?;
                let (a, k) = (local(c, t[1]), local(c, t[2]));
                match models.get(&t[3].to_ascii_lowercase()) {
                    Some(Model::Diode(m)) => {
                        let mut m = m.clone();
                        let area = area_of(&t[4..]);
                        m.is *= area;
                        m.rs /= area;
                        m.cj0 *= area;
                        if let Some(id) = &m.ideal {
                            // LTspice's piecewise-linear diode as a behavioural current from the anode to the cathode
                            let top = if read_currents.contains(&t[0].to_ascii_lowercase()) {
                                let mid = c.node(&format!("{name}.i"));
                                c.add(Element::vdc(&name, a, mid, 0.0));
                                mid
                            } else {
                                a
                            };
                            let soft = |x: String, eps: f64| format!("(({x})+sqrt(({x})*({x})+{:e}))/2", eps * eps);
                            let mut text = format!("V(na,nk)/({:e})+{}/({:e})", id.roff, soft(format!("V(na,nk)-({:e})", id.vfwd), id.epsilon), id.ron);
                            if id.vrev.is_finite() {
                                text.push_str(&format!("-{}/({:e})", soft(format!("-V(na,nk)-({:e})", id.vrev), id.revepsilon), id.rrev));
                            }
                            let mut node_of = |nm: &str| if nm.eq_ignore_ascii_case("na") { top } else { k };
                            let expr = Expr::parse(&text, &mut node_of, &|nm| nm.to_string()).map_err(|e| format!("{name}: {e}"))?;
                            c.add(Element::BSource { name: format!("{name}.d"), p: top, n: k, voltage: false, expr });
                            continue;
                        }
                        if read_currents.contains(&t[0].to_ascii_lowercase()) {
                            // an expression reads I(D..): a 0 V source in series carries (and names) that current
                            let mid = c.node(&format!("{name}.i"));
                            c.add(Element::vdc(&name, a, mid, 0.0));
                            c.add(Element::Diode { name: format!("{name}.d"), a: mid, k, model: m })
                        } else {
                            c.add(Element::Diode { name, a, k, model: m })
                        }
                    }
                    _ => return Err(bad_models.get(&t[3].to_ascii_lowercase()).map_or_else(|| format!("{name}: ダイオードモデル {} が見つかりません", t[3]), |e| format!("{name}: モデル {} を読めません: {e}", t[3]))),
                }
            }
            'Q' => {
                need(5)?;
                let (cc, b, e) = (local(c, t[1]), local(c, t[2]), local(c, t[3]));
                // a fourth node (substrate) is ignored: the model name is then the sixth word
                let mi = if t.len() >= 6 && !models.contains_key(&t[4].to_ascii_lowercase()) && models.contains_key(&t[5].to_ascii_lowercase()) { 5 } else { 4 };
                match models.get(&t[mi].to_ascii_lowercase()) {
                    Some(Model::Bjt(m)) => {
                        let mut m = m.clone();
                        let area = area_of(&t[mi + 1..]);
                        m.is *= area;
                        m.rb /= area;
                        c.add(Element::Bjt { name, c: cc, b, e, model: m })
                    }
                    _ => return Err(bad_models.get(&t[mi].to_ascii_lowercase()).map_or_else(|| format!("{name}: トランジスタモデル {} が見つかりません (JFET や VDMOS など、未対応の種類のモデルかもしれません)", t[mi]), |e| format!("{name}: モデル {} を読めません: {e}", t[mi]))),
                }
            }
            'J' => {
                need(5)?;
                let (d, g, s) = (local(c, t[1]), local(c, t[2]), local(c, t[3]));
                match models.get(&t[4].to_ascii_lowercase()) {
                    Some(Model::Mos(m)) if m.jfet => {
                        let mut m = m.clone();
                        m.kp *= area_of(&t[5..]);
                        c.add_mosfet(&name, d, g, s, m);
                    }
                    _ => return Err(bad_models.get(&t[4].to_ascii_lowercase()).map_or_else(|| format!("{name}: JFET モデル {} が見つかりません (NJF / PJF の .model が要ります)", t[4]), |e| format!("{name}: モデル {} を読めません: {e}", t[4]))),
                }
            }
            'M' => {
                need(5)?;
                let (d, g, s) = (local(c, t[1]), local(c, t[2]), local(c, t[3]));
                // D G S model (no bulk: power MOSFET cards) or D G S B model
                let mi = if models.contains_key(&t[4].to_ascii_lowercase()) || bad_models.contains_key(&t[4].to_ascii_lowercase()) || t.len() < 6 { 4 } else { 5 };
                match models.get(&t[mi].to_ascii_lowercase()) {
                    Some(Model::Mos(m)) => {
                        // level-1 transconductance is KP * W / L (and M parallel devices); W and L default to 100 um
                        let mut m = m.clone();
                        let (w, l, mult) = mos_dims(&t[(mi + 1).min(t.len())..]);
                        m.kp *= mult * w / l;
                        // the overlap capacitances per metre of width become fixed gate capacitances
                        m.cgs = (m.cgs + m.cgso * w) * mult;
                        m.cgd = (m.cgd + m.cgdo * w) * mult;
                        c.add_mosfet(&name, d, g, s, m);
                    }
                    _ => return Err(bad_models.get(&t[mi].to_ascii_lowercase()).map_or_else(|| format!("{name}: MOSFETモデル {} が見つかりません", t[mi]), |e| format!("{name}: モデル {} を読めません: {e}", t[mi]))),
                }
            }
            'S' => {
                need(6)?;
                let (a, b, cp, cn) = (local(c, t[1]), local(c, t[2]), local(c, t[3]), local(c, t[4]));
                match models.get(&t[5].to_ascii_lowercase()) {
                    Some(Model::Switch(m)) => c.add(Element::Switch { name, a, b, cp, cn, model: m.clone() }),
                    _ => return Err(bad_models.get(&t[5].to_ascii_lowercase()).map_or_else(|| format!("{name}: スイッチモデル {} が見つかりません", t[5]), |e| format!("{name}: モデル {} を読めません: {e}", t[5]))),
                }
            }
            'B' => {
                need(4)?;
                let (p, n) = (local(c, t[1]), local(c, t[2]));
                // B1 out 0 V=expression   or   I=expression (the expression may contain spaces)
                // options after the expression (`Rpar=25k Cpar=50f tripdt=30n`): Rpar and Cpar are a resistor and a capacitor
                // across the source (a node fed only by a current source would float without Rpar); the others are not used
                let mut words: Vec<&str> = t[3..].to_vec();
                let mut opts: Vec<&str> = vec![];
                while words.len() > 1 && words.last().is_some_and(|w| w.eq_ignore_ascii_case("nojacob") || (w.contains('=') && !w.contains(['<', '>', '(', ')', '+', '*', '/']) && w.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))) {
                    opts.extend(words.pop());
                }
                let rest = words.join(" ");
                let (kind, text) = rest
                    .split_once('=')
                    .map(|(k, e)| (k.trim().to_ascii_uppercase(), e.trim().to_string()))
                    .ok_or_else(|| format!("{name}: B 素子は「B名前 ノード+ ノード- V=式」または「I=式」の形で書いてください"))?;
                if kind != "V" && kind != "I" {
                    return Err(format!("{name}: B 素子の「{kind}=」は使えません。V=式 (電圧) か I=式 (電流) にしてください"));
                }
                let mut node_of = |nm: &str| local(c, nm);
                let branch_of = |nm: &str| format!("{inst}.{nm}");
                let expr = Expr::parse(&text, &mut node_of, &branch_of).map_err(|e| format!("{name}: {e}"))?;
                let opt = |key: &str| opts.iter().find_map(|w| w.to_ascii_uppercase().strip_prefix(key).and_then(parse_value)).filter(|v| *v > 0.0);
                if let Some(r) = opt("RPAR=") {
                    c.add(Element::Resistor { name: format!("{name}.Rpar"), a: p, b: n, r });
                }
                if let Some(cp) = opt("CPAR=") {
                    c.add(Element::Capacitor { name: format!("{name}.Cpar"), a: p, b: n, c: cp });
                }
                c.add(Element::BSource { name, p, n, voltage: kind == "V", expr });
            }
            other => return Err(format!("{name}: 素子 {other} は未対応です (R C L V I E G F H D Q J M S B と X のみ。A は XSPICE の部品です)")),
        }
    }
    Err(format!(".subckt {sub_name} に .ends がありません"))
}

/// Lower-case names inside `I( ... )` anywhere in `lines` (the elements whose current an expression reads).
fn current_refs(lines: &[String]) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    for l in lines {
        let low = l.to_ascii_lowercase();
        let b = low.as_bytes();
        let mut i = 0;
        while let Some(p) = low[i..].find("i(") {
            let at = i + p;
            i = at + 2;
            if at > 0 && (b[at - 1].is_ascii_alphanumeric() || b[at - 1] == b'_') {
                continue;
            }
            if let Some(end) = low[i..].find(')') {
                out.insert(low[i..i + end].trim().to_string());
            }
        }
    }
    out
}

/// Every `I(name)` read by a B source of instance `inst` must name a V source, an inductor, an E
/// source or a voltage-type B source of the same instance.
fn check_current_refs(c: &Circuit, inst: &str) -> Result<(), String> {
    let prefix = format!("{inst}.");
    for e in c.elements.iter().filter(|e| e.name().starts_with(&prefix)) {
        if let Element::Mutual { name, l1, l2, .. } = e {
            for l in [l1, l2] {
                if !c.elements.iter().any(|x| matches!(x, Element::Inductor { name, .. } if name.eq_ignore_ascii_case(l))) {
                    return Err(format!("{name}: 結合するインダクタ {} がありません (K は同じ .subckt の中の L を 2 つ指します)", l.strip_prefix(&prefix).unwrap_or(l)));
                }
            }
        }
        let Element::BSource { name, expr, .. } = e else { continue };
        let mut refs = vec![];
        expr.branches(&mut refs);
        for r in refs {
            let ok = c.elements.iter().any(|x| {
                crate::expr::canon_branch(x.name()) == crate::expr::canon_branch(&r)
                    && matches!(x, Element::VSource { .. } | Element::Inductor { .. } | Element::Vcvs { .. } | Element::BSource { voltage: true, .. })
            });
            if !ok {
                let short = r.strip_prefix(&prefix).unwrap_or(&r);
                return Err(format!("{name}: 式の I({short}) は電流を読める素子ではありません。V 電源・コイル・E 素子・V=式の B 素子の名前を書いてください (R や G、I 電源は不可。電流を読みたいときは 0V の電圧源を直列に入れます)"));
            }
        }
    }
    Ok(())
}
