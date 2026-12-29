//! The parts in the shipped samples (`docs/examples`) kept up with the bundled library (`part_lib::placed`): a sample opened by a
//! new user must not say "ライブラリの部品が新しくなっています".

use part_lib::placed::{refresh_checked, stale};
use sch_core::{Component, Schematic};
use crate::{board_editor::BoardEditor, schematic::SchEditor};
use serde_json::{json, Value};

fn examples() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples")
}

/// The library a new user has.
fn library() -> Vec<part_lib::PartDef> {
    part_lib::load_library(&examples().join("../../crates/part-lib/examples")).0
}

/// Every schematic of the samples: (file, the JSON pointer to it in the file, the schematic).
fn schematics() -> Vec<(String, String, Schematic)> {
    let mut out = vec![];
    for e in std::fs::read_dir(examples()).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".schjson") && !name.ends_with(".ccproj") {
            continue;
        }
        let v: Value = serde_json::from_str(&std::fs::read_to_string(e.path()).unwrap()).unwrap();
        let mut at = vec![];
        if name.ends_with(".schjson") {
            at.push(String::new());
        } else if let Some(d) = v["designs"].as_array() {
            at.extend((0..d.len()).map(|i| format!("/designs/{i}/schematic")));
        } else {
            at.push("/schematic".to_string());
        }
        for p in at {
            let Some(s) = v.pointer(&p).filter(|s| !s.is_null()) else { continue };
            out.push((name.clone(), p, serde_json::from_value(s.clone()).unwrap()));
        }
    }
    out.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    out
}

fn placed(s: &Schematic) -> Vec<(String, &Component)> {
    let own = s.components.iter().enumerate().map(|(i, c)| (format!("/components/{i}"), c));
    own.chain(s.sheets.iter().enumerate().flat_map(|(k, x)| x.components.iter().enumerate().map(move |(i, c)| (format!("/sheets/{k}/components/{i}"), c)))).collect()
}

#[test]
fn the_samples_have_the_parts_of_the_library() {
    let lib = library();
    let old: Vec<String> = schematics().iter().flat_map(|(f, _, s)| stale(s, &lib).into_iter().map(move |x| format!("{f} {}: {} {:?}", x.refdes, x.part, x.changes))).collect();
    assert!(old.is_empty(), "run python tools/sync_samples.py, then compare the samples' results before and after:\n{}", old.join("\n"));
}

/// For `tools/sync_samples.py`: what to put into the sample files, as JSON (`SAMPLE_PARTS_OUT`): each changed part's place in its file,
/// its new symbol and footprint; and what could not be taken.
#[test]
#[ignore]
fn write_sample_parts() {
    let lib = library();
    let (mut changes, mut notes) = (vec![], vec![]);
    for (file, at, was) in schematics() {
        let mut s = was.clone();
        let old: Vec<String> = stale(&was, &lib).into_iter().map(|x| x.refdes).collect();
        if old.is_empty() {
            continue;
        }
        let r = refresh_checked(&mut s, &lib, &old);
        notes.extend(r.kept_shape.iter().map(|x| format!("{file} {x}: the old shape kept")));
        notes.extend(r.skipped.iter().map(|x| format!("{file} {x}: left as it was")));
        for ((p, new), (_, old)) in placed(&s).into_iter().zip(placed(&was)) {
            if new != old {
                changes.push(json!({"file": file, "at": format!("{at}{p}"), "refdes": new.refdes, "custom": serde_json::to_string(&new.custom).unwrap(), "footprint": new.footprint, "footprint_was": old.footprint}));
            }
        }
    }
    let out = std::env::var("SAMPLE_PARTS_OUT").expect("SAMPLE_PARTS_OUT");
    std::fs::write(out, serde_json::to_string(&json!({"changes": changes, "notes": notes})).unwrap()).unwrap();
}

/// Every board of the sample projects with its schematic: (file, the JSON pointer to the board, the editor of each).
fn boards(lib: &[part_lib::PartDef]) -> Vec<(String, String, SchEditor, BoardEditor)> {
    let mut out = vec![];
    for (file, at, s) in schematics().into_iter().filter(|(f, _, _)| f.ends_with(".ccproj")) {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(examples().join(&file)).unwrap()).unwrap();
        let at = at.replace("/schematic", "/board");
        let Some(b) = v.pointer(&at).filter(|b| !b.is_null()) else { continue };
        let mut sch = SchEditor::default();
        sch.library = lib.to_vec().into();
        sch.adopt(s, None);
        let mut ed = BoardEditor::default();
        ed.adopt(serde_json::from_value(b.clone()).unwrap(), None);
        out.push((file, at, sch, ed));
    }
    out
}

/// A board keeps its own copy of the footprints and 3D shapes: when a bundled part is corrected, a sample that is opened would say
/// that its board differs from the schematic.
#[test]
fn the_sample_boards_match_their_schematics() {
    let old: Vec<String> = boards(&library())
        .into_iter()
        .filter_map(|(file, at, sch, mut ed)| {
            let d = ed.schematic_diff(&sch);
            (!d.is_empty()).then(|| format!("{file} {at}: {}", d.summary()))
        })
        .collect();
    assert!(old.is_empty(), "run cargo test -p app write_sample_boards -- --ignored, then look at the boards:\n{}", old.join("\n"));
}

/// Takes the parts again on the sample boards that differ (where they are, their tracks as they are), unless that adds a violation or
/// an open connection.
#[test]
#[ignore]
fn write_sample_boards() {
    for (file, at, sch, mut ed) in boards(&library()) {
        let d = ed.schematic_diff(&sch);
        if d.is_empty() {
            continue;
        }
        let (what, blocking) = (d.summary(), d.blocking());
        let count = |b: &pcb_core::Board| (pcb_core::drc::check_final(b).len(), pcb_core::ratsnest::ratsnest(b).len());
        let before = count(&ed.board);
        ed.import_from_schematic(&sch);
        let after = count(&ed.board);
        let left = ed.schematic_diff(&sch).summary();
        println!("{file} {at}: {what}; (violations, open) {before:?} -> {after:?}; left: {left}; {}", ed.status);
        if blocking || after.0 > before.0 || after.1 > before.1 {
            println!("    NOT written");
            continue;
        }
        let path = examples().join(&file);
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        *v.pointer_mut(&at).unwrap() = serde_json::to_value(&ed.board).unwrap();
        std::fs::write(path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    }
}
