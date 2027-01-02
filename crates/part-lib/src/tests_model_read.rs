//! Every bundled part's model read into a drawing (`sch_core::model_read`) and made a model again: the same elements on the same nodes.

use crate::PartDef;
use sch_core::model_read::{from_model, from_subckt, Drawn};
use sch_core::model_sheet::{own_values, to_subckt, with_ports, Terminal};
use sch_core::SimKind;
use std::collections::HashMap;

fn terminals(d: &PartDef, pins: &[String]) -> Vec<Terminal> {
    pins.iter().map(|n| Terminal { number: n.clone(), name: d.pins.iter().find(|p| p.number == *n).map_or(n.clone(), |p| p.name.clone()) }).collect()
}

/// The element lines of a text, each as its words: the element's letter, the nodes marked with `@`, the rest as written; the `.model`
/// a line names in place of its name.
fn lines(text: &str) -> Vec<Vec<String>> {
    let joined = text.replace("\n+", " ");
    let rows: Vec<&str> = joined.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('*')).collect();
    let models: HashMap<String, String> = rows
        .iter()
        .filter(|l| l.to_ascii_lowercase().starts_with(".model"))
        .map(|l| {
            let w: Vec<&str> = l.splitn(3, char::is_whitespace).collect();
            (w[1].to_ascii_lowercase(), w[2].split(|c: char| c.is_whitespace() || "()".contains(c)).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" "))
        })
        .collect();
    // V(a,b) in an expression: its nodes marked too
    let marked = |e: &str| -> Vec<String> {
        let mut out = vec![];
        let (mut word, mut inside) = (String::new(), false);
        for c in e.chars().chain([' ']) {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '.') {
                word.push(c);
                continue;
            }
            if !word.is_empty() {
                let v = c == '(' && word.eq_ignore_ascii_case("v");
                out.push(if inside { format!("@{word}") } else { word.clone() });
                inside |= v;
                word.clear();
            }
            inside &= c != ')';
            if !c.is_whitespace() {
                out.push(c.to_string());
            }
        }
        out
    };
    let node = |n: &str| format!("@{n}");
    rows.iter()
        .filter(|l| !l.starts_with('.') && !(l.starts_with('R') && ["0", "1u", "1m", "10m", "0.001", "0.01"].contains(&l.rsplit(' ').next().unwrap())))
        .map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            let tail = |n: usize| w[n..].join(" ");
            let letter = w[0][..1].to_ascii_uppercase();
            let n = match letter.as_str() {
                "D" => 2,
                "Q" | "J" => 3,
                "M" | "S" => 4,
                "E" | "G" => {
                    let read = if w[4] == "0" { format!("V({})", w[3]) } else { format!("V({},{})", w[3], w[4]) };
                    let kind = if letter == "E" { "V" } else { "I" };
                    return [vec!["B".into(), node(w[1]), node(w[2])], marked(&format!("{kind}={}*{read}", w[5]))].concat();
                }
                "Y" => {
                    let one = |(i, x): (usize, &&str)| match x.split_once('=') {
                        _ if (2..=5).contains(&i) => vec![node(x)],
                        _ if i <= 10 => vec![x.to_string()],
                        Some((k, v)) if matches!(k, "oe" | "we" | "outs" | "dins") => v.split(',').map(node).collect(),
                        Some(_) => vec![x.to_string()],
                        None => vec![node(x)],
                    };
                    return w.iter().enumerate().skip(1).map(|(i, x)| if i == 1 { vec!["Y".into(), x.to_string()] } else { one((i, x)) }).collect::<Vec<_>>().concat();
                }
                _ => {
                    // a source's "DC 0" and "0" are one
                    let value = tail(3);
                    let value = value.strip_prefix("DC ").unwrap_or(&value).to_string();
                    return [vec![letter, node(w[1]), node(w[2])], marked(&value)].concat();
                }
            };
            [vec![letter], w[1..=n].iter().map(|x| node(x)).collect(), vec![models[&w[n + 1].to_ascii_lowercase()].clone()]].concat()
        })
        .collect()
}

/// The two texts are one circuit: the same words, and the nodes of one are the nodes of the other, each to one.
fn same(name: &str, a: &str, b: &str) -> Result<(), String> {
    let (a, b) = (lines(a), lines(b));
    if a.len() != b.len() {
        return Err(format!("{name}: {} elements, {} again", a.len(), b.len()));
    }
    let (mut to, mut from) = (HashMap::new(), HashMap::new());
    for (x, y) in a.iter().zip(&b) {
        let ok = x.len() == y.len()
            && x.iter().zip(y).all(|(p, q)| match (p.strip_prefix('@'), q.strip_prefix('@')) {
                (Some(p), Some(q)) => {
                    let (p, q) = (p.to_ascii_lowercase(), q.to_ascii_lowercase());
                    (p == "0") == (q == "0") && *to.entry(p.clone()).or_insert_with(|| q.clone()) == q && *from.entry(q).or_insert_with(|| p.clone()) == p
                }
                (None, None) => p == q,
                _ => false,
            });
        if !ok {
            return Err(format!("{name}:\n  {}\n  {}", x.join(" "), y.join(" ")));
        }
    }
    Ok(())
}

fn again(d: &PartDef, drawn: &Drawn, t: &[Terminal]) -> Result<String, String> {
    let s = with_ports(&drawn.sch, &t.iter().map(|t| (t.clone(), sch_core::PinSide::Left)).collect::<Vec<_>>());
    let values = own_values(&drawn.values, |v| v.parse().ok())?;
    to_subckt(&s, "X1", t, &values).map(|m| m.text).map_err(|e| format!("{}: {}", d.name, e.join(" / ")))
}

#[test]
fn every_bundled_model_is_drawn_and_made_again() {
    let parts: Vec<PartDef> = crate::EXAMPLES.iter().map(|(_, t)| serde_json::from_str(t).unwrap()).collect();
    let all: Vec<&PartDef> = parts.iter().filter(|d| d.sim.is_some()).collect();
    let one = |d: &PartDef| -> Result<(), (bool, String)> {
        let m = d.sim.as_ref().unwrap();
        let t = terminals(d, &m.pins);
        let drawn = if m.kind == SimKind::Model { from_model(&m.text, &m.element, &t) } else { from_subckt(&m.text, &m.name, &t) };
        let drawn = drawn.map_err(|e| (false, format!("{}: {}", d.name, e.join(" / "))))?;
        let text = again(d, &drawn, &t).map_err(|e| (true, e))?;
        if m.kind == SimKind::Model {
            return Ok(());
        }
        same(&d.name, &m.text, &text).map_err(|e| (true, e))
    };
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    let out: Vec<Result<(), (bool, String)>> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..threads).map(|k| { let (all, one) = (&all, &one); s.spawn(move || all.iter().skip(k).step_by(threads).map(|d| one(d)).collect::<Vec<_>>()) }).collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    });
    let wrong: Vec<&String> = out.iter().filter_map(|r| r.as_ref().err()).filter(|e| e.0).map(|e| &e.1).collect();
    let refused: Vec<&String> = out.iter().filter_map(|r| r.as_ref().err()).filter(|e| !e.0).map(|e| &e.1).collect();
    assert!(wrong.is_empty(), "{} wrong of {}:\n{}", wrong.len(), all.len(), wrong.iter().take(12).map(|s| s.chars().take(500).collect::<String>()).collect::<Vec<_>>().join("\n"));
    // those that call another model or have coupled coils, and boards whose pins of one name are apart
    assert!(refused.len() <= 30, "{} refused:\n{}", refused.len(), refused.iter().map(|s| s.chars().take(160).collect::<String>()).collect::<Vec<_>>().join("\n"));
}
