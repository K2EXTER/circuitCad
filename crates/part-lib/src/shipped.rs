//! Which copies in a user's library are bundled parts that nobody edited, in whatever version they were given: the upgrade steps of
//! `install_examples` each know one kind of change, and a copy that missed a step (or got only one of two) stayed old for ever.
//!
//! `shipped_fields.json` holds, for each bundled part, the fingerprints of every value a field has had in the git history, for the
//! fields that ever changed. A copy each of whose fields is one of those values was never edited: it may be replaced by the current
//! part. By field and not by whole file, as an upgrade that only took the new model leaves a file that mixes two versions.
//! `cargo test -p part-lib write_shipped_fields -- --ignored` makes the table again (after bundled parts changed, before a release).

use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

/// Part (example name) -> field -> the fingerprints of its values.
pub type Table = BTreeMap<String, BTreeMap<String, Vec<String>>>;

const SHIPPED: &str = include_str!("../shipped_fields.json");

pub fn table() -> Table {
    serde_json::from_str(SHIPPED).unwrap_or_default()
}

/// A value written so that two ways of writing the same part agree: keys in order, what a part leaves out by default dropped, numbers
/// as the part keeps them (a 3D model's corners are `f32`).
fn canonical(v: &Value, out: &mut String) {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.iter().filter(|(_, x)| !is_default(x)).map(|(k, _)| k).collect();
            keys.sort();
            out.push('{');
            for k in keys {
                out.push_str(k);
                out.push(':');
                canonical(&m[k], out);
                out.push(',');
            }
            out.push('}');
        }
        Value::Array(a) => {
            out.push('[');
            for x in a {
                canonical(x, out);
                out.push(',');
            }
            out.push(']');
        }
        Value::Number(n) => out.push_str(&format!("{:e}", n.as_f64().unwrap_or_default() as f32)),
        Value::String(s) => out.push_str(&serde_json::to_string(&s.replace("\r\n", "\n")).unwrap_or_default()),
        other => out.push_str(&other.to_string()),
    }
}

fn is_default(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(false) => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(m) => m.values().all(is_default),
        Value::Number(n) => n.as_f64() == Some(0.0),
        Value::Bool(true) => false,
    }
}

/// Half of the text fingerprint: a field is compared with a handful of values, so 32 bits are plenty.
fn short(v: &Value) -> String {
    let mut s = String::new();
    canonical(v, &mut s);
    crate::model_checks::fingerprint(&s)[..8].to_string()
}

/// The fields of a part file with their fingerprints; the model's own fields apart (`sim.text`). Where a model comes from
/// (`sim.origin`) is not looked at: older copies do not have it.
fn fields(part: &Value) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for (k, v) in part.as_object().into_iter().flatten() {
        match v.as_object().filter(|_| k == "sim") {
            Some(sim) => out.extend(sim.iter().filter(|(q, x)| *q != "origin" && !is_default(x)).map(|(q, x)| (format!("sim.{q}"), short(x)))),
            None if !is_default(v) => {
                out.insert(k.clone(), short(v));
            }
            None => {}
        }
    }
    out
}

/// The mark for a field that is not there.
const ABSENT: &str = "-";

/// `file` (a part file's text) holds the bundled part `now` (its text) in an earlier version, or in a mix of versions: never edited,
/// and not the current one.
pub fn is_unedited_earlier(file: &str, now: &str, seen: &BTreeMap<String, Vec<String>>) -> bool {
    let (Ok(old), Ok(new)) = (serde_json::from_str::<Value>(file), serde_json::from_str::<Value>(now)) else { return false };
    let (old, new) = (fields(&old), fields(&new));
    let mut keys: Vec<&String> = old.keys().chain(new.keys()).collect();
    keys.sort();
    keys.dedup();
    let at = |m: &HashMap<String, String>, k: &str| m.get(k).cloned().unwrap_or_else(|| ABSENT.into());
    let changed: Vec<(&String, String)> = keys.into_iter().map(|k| (k, at(&old, k))).filter(|(k, v)| *v != at(&new, k)).collect();
    !changed.is_empty() && changed.iter().all(|(k, v)| seen.get(*k).is_some_and(|s| s.contains(v)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table of a part from its versions (JSON texts).
    fn seen(versions: &[String]) -> BTreeMap<String, Vec<String>> {
        let all: Vec<HashMap<String, String>> = versions.iter().filter_map(|t| serde_json::from_str(t).ok()).map(|v| fields(&v)).collect();
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for k in all.iter().flat_map(|m| m.keys()) {
            let mut v: Vec<String> = all.iter().map(|m| m.get(k).cloned().unwrap_or_else(|| ABSENT.into())).collect();
            v.sort();
            v.dedup();
            if v.len() > 1 {
                out.insert(k.clone(), v);
            }
        }
        out
    }

    #[test]
    fn an_earlier_version_or_a_mix_is_unedited_and_a_changed_field_is_an_edit() {
        let v = |model: &str, note: &str, w: &str| format!(r#"{{"name": "X", "pins": [{{"number": "1", "unit": 0}}], "sim": {{"text": "{model}"}}, "description": "{note}", "w": {w}}}"#);
        let (a, b, now) = (v("m1", "n1", "1.0"), v("m2", "n1", "2"), v("m3", "n3", "2"));
        let t = seen(&[a.clone(), b.clone(), now.clone()]);
        assert!(is_unedited_earlier(&a, &now, &t) && is_unedited_earlier(&b, &now, &t));
        // the model of one version with the note of another; and written another way (defaults left out, 2.0 for 2)
        assert!(is_unedited_earlier(&v("m3", "n1", "2.0").replace(r#", "unit": 0"#, ""), &now, &t));
        assert!(!is_unedited_earlier(&now, &now, &t), "the current one is left alone");
        for edited in [v("mine", "n1", "1"), v("m1", "mine", "1"), v("m1", "n1", "3"), a.replace("\"1\"", "\"2\""), a.replace("\"name\"", "\"shops\": {\"digikey\": \"9\"}, \"name\"")] {
            assert!(!is_unedited_earlier(&edited, &now, &t), "{edited}");
        }
    }

    /// The table knows the real parts, and a copy given with an old release is brought up to date once.
    #[test]
    fn an_old_copy_in_a_library_is_replaced_and_an_edited_one_is_kept() {
        let dir = std::env::temp_dir().join(format!("circuitcad-shipped-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        crate::install_examples(&dir).unwrap();
        let t = table();
        // a part whose description changed since: its older text is not kept here, so the copy is made from a mark in the table
        assert!(t.len() > 100 && t.contains_key("LM358_SOIC-8"), "{}", t.len());
        let (name, now) = crate::EXAMPLES.iter().find(|(n, _)| t.get(*n).is_some_and(|f| f.get("companions").is_some_and(|v| v.iter().any(|x| x == ABSENT)))).expect("a part that got its companions later");
        let file = dir.join(format!("{name}{}", crate::FILE_SUFFIX));
        let mut old: Value = serde_json::from_str(now).unwrap();
        old.as_object_mut().unwrap().remove("companions");
        let marker = dir.join(".bundled");
        let without = |mark: &str| std::fs::read_to_string(&marker).unwrap().lines().filter(|l| !l.contains(mark)).collect::<Vec<_>>().join("\n");
        // a library from before the sweep, the copy without the companions
        std::fs::write(&marker, without("+fields-")).unwrap();
        std::fs::write(&file, serde_json::to_string(&old).unwrap()).unwrap();
        crate::install_examples(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), *now);
        // offered once: put back by hand, it stays
        std::fs::write(&file, serde_json::to_string(&old).unwrap()).unwrap();
        crate::install_examples(&dir).unwrap();
        assert_ne!(std::fs::read_to_string(&file).unwrap(), *now);
        // an edited copy is never touched
        old["description"] = "mine".into();
        std::fs::write(&marker, without("+fields-")).unwrap();
        std::fs::write(&file, serde_json::to_string(&old).unwrap()).unwrap();
        crate::install_examples(&dir).unwrap();
        assert!(std::fs::read_to_string(&file).unwrap().contains("mine"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Makes `shipped_fields.json` from the git history of `examples/` and the files as they are now.
    #[test]
    #[ignore]
    fn write_shipped_fields() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let list = Command::new("git").args(["rev-list", "--objects", "HEAD", "--", "examples"]).current_dir(root).output().unwrap();
        let blobs: Vec<(String, String)> = String::from_utf8(list.stdout)
            .unwrap()
            .lines()
            .filter_map(|l| l.split_once(' '))
            .filter_map(|(sha, path)| Some((sha.to_string(), path.rsplit('/').next()?.strip_suffix(crate::FILE_SUFFIX)?.to_string())))
            .collect();
        let mut git = Command::new("git").args(["cat-file", "--batch"]).current_dir(root).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut input = git.stdin.take().unwrap();
        let shas: String = blobs.iter().map(|b| format!("{}\n", b.0)).collect();
        let writer = std::thread::spawn(move || input.write_all(shas.as_bytes()).unwrap());
        let out = git.wait_with_output().unwrap().stdout;
        writer.join().unwrap();
        let mut versions: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut at = 0;
        for (_, name) in &blobs {
            let head = at + out[at..].iter().position(|b| *b == b'\n').unwrap();
            let size: usize = std::str::from_utf8(&out[at..head]).unwrap().rsplit(' ').next().unwrap().parse().unwrap();
            versions.entry(name.clone()).or_default().push(String::from_utf8_lossy(&out[head + 1..head + 1 + size]).into_owned());
            at = head + 1 + size + 1;
        }
        let mut t: Table = BTreeMap::new();
        for (name, now) in crate::EXAMPLES {
            let mut v = versions.remove(*name).unwrap_or_default();
            v.push(now.to_string());
            let s = seen(&v);
            if !s.is_empty() {
                t.insert(name.to_string(), s);
            }
        }
        // one part a line: a change of a part changes its line only
        let lines: Vec<String> = t.iter().map(|(k, v)| format!("{}:{}", serde_json::to_string(k).unwrap(), serde_json::to_string(v).unwrap())).collect();
        std::fs::write(root.join("shipped_fields.json"), format!("{{\n{}\n}}\n", lines.join(",\n"))).unwrap();
        println!("{} parts, {} blobs", t.len(), blobs.len());
    }
}
