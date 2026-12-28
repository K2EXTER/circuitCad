//! The Japanese texts the bundled parts bring to the screen (descriptions, model limits and sources, rating rows, companions),
//! for the English tables `crates/i18n/en/parts_*.tsv` (docs/code-notes/i18n.md).
//!
//!   cargo run -p cli --example part_texts -- OUT.jsonl            every text once: {"kind", "part", "text"}
//!   cargo run -p cli --example part_texts -- OUT.jsonl --missing  only those the English screen would still show in Japanese
//!   cargo run -p cli --example part_texts -- OUT.jsonl --english  every text with its English beside it ("en"), to read through
use std::collections::HashSet;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(out) = args.first() else {
        eprintln!("part_texts OUT.jsonl [--missing | --english]");
        std::process::exit(2);
    };
    let missing = args.iter().any(|a| a == "--missing");
    let english = args.iter().any(|a| a == "--english");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../part-lib/examples");
    let (parts, errors) = part_lib::load_library(&dir);
    assert!(errors.is_empty(), "{errors:?}");
    if missing || english {
        i18n::set_lang(i18n::Lang::En);
    }
    let japanese = |s: &str| s.chars().any(|c| matches!(c, '\u{3001}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}'));
    let mut seen = HashSet::new();
    let mut lines = String::new();
    let mut slowest = (std::time::Duration::ZERO, String::new());
    let mut add = |kind: &str, part: &str, text: &str| {
        if text.is_empty() || !japanese(text) || !seen.insert((kind.to_string(), text.to_string())) {
            return;
        }
        if missing {
            let t0 = std::time::Instant::now();
            let en = i18n::tr_dyn(text);
            if t0.elapsed() > slowest.0 {
                slowest = (t0.elapsed(), text.to_string());
            }
            if !japanese(&en) {
                return;
            }
        }
        let mut line = serde_json::json!({ "kind": kind, "part": part, "text": text });
        if english {
            line["en"] = i18n::tr_dyn(text).into();
        }
        lines += &line.to_string();
        lines.push('\n');
    };
    for p in &parts {
        add("description", &p.name, &p.description);
        add("category", &p.name, p.category.as_str());
        if let Some(m) = &p.sim {
            m.limits.iter().for_each(|l| add("limit", &p.name, l));
            if let Some(o) = &m.origin {
                add("source", &p.name, &o.source);
            }
        }
        if let Some(r) = &p.ratings {
            for row in &r.rows {
                add("rating name", &p.name, &row.name);
                add("rating value", &p.name, &row.value);
                add("rating condition", &p.name, &row.condition);
            }
            if let Some(s) = &r.soa {
                add("soa", &p.name, &s.from);
            }
        }
        p.companions.iter().for_each(|c| add("companion", &p.name, &c.note));
        p.programming.iter().for_each(|c| add("programming", &p.name, &c.name));
    }
    for s in part_lib::series::bundled() {
        for t in [&s.maker, &s.summary, &s.checked].into_iter().chain(&s.quality) {
            add("series", &s.series, t);
        }
    }
    for f in part_lib::capfamily::bundled() {
        for t in [f.maker.as_str(), f.kind, f.feature.as_str()] {
            add("family", &f.series, t);
        }
    }
    for (name, c) in part_lib::model_checks::all() {
        for r in &c.rows {
            add("check", name, &r.item);
            add("check value", name, if r.target.is_empty() { &r.datasheet } else { &r.target });
        }
    }
    println!("{} parts, {} texts", parts.len(), lines.lines().count());
    if missing {
        println!("slowest {:?}: {}", slowest.0, slowest.1.chars().take(80).collect::<String>());
    }
    std::fs::write(out, lines).unwrap();
}
