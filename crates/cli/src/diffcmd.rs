//! `diff OLD NEW`: two versions of a schematic, a board or a project compared (J14). Also `ccad diff OLD NEW` straight from the shell,
//! which prints the changes as lines: for `git difftool -x "ccad diff"`.

use crate::session::{obj, options, Session};
use crate::Res;
use pcb_core::Board;
use sch_core::Schematic;
use serde_json::{json, Value};

const USAGE: &str = "diff OLD NEW [drawing=0]   (two files: .schjson, .pcbjson or .ccproj; `now` for the session's own circuit and board; drawing=0 leaves out what is only drawn otherwise)";

type Sides = (Option<Schematic>, Option<Board>);

/// What a file holds. Of a project of several boards: the one that was open.
fn load(f: &str) -> Result<Sides, String> {
    // (git gives the empty side of a new or a deleted file as the null device)
    if f == "/dev/null" || f.eq_ignore_ascii_case("nul") {
        return Ok((None, None));
    }
    let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
    let mut v: Value = serde_json::from_str(&text).map_err(|e| format!("{f}: {e}"))?;
    let k = v.get("active").and_then(Value::as_u64).unwrap_or(0) as usize;
    if let Some(d) = v.get_mut("designs").and_then(Value::as_array_mut) {
        let k = k.min(d.len().saturating_sub(1));
        v = d.get_mut(k).map(Value::take).ok_or_else(|| format!("{f}: the project has no boards"))?;
    }
    let bad = |what: &str, e: serde_json::Error| format!("{f}: the {what} could not be read: {e}");
    let (mut sch, mut board) = (None, None);
    if v.get("schematic").is_some() {
        sch = Some(serde_json::from_value(v["schematic"].take()).map_err(|e| bad("schematic", e))?);
        board = v.get("board").filter(|b| !b.is_null()).cloned().map(serde_json::from_value).transpose().map_err(|e| bad("board", e))?;
    } else if v.get("components").is_some() {
        sch = Some(serde_json::from_value(v).map_err(|e| bad("schematic", e))?);
    } else if v.get("outline").is_some() {
        board = Some(serde_json::from_value(v).map_err(|e| bad("board", e))?);
    } else {
        return Err(format!("{f}: neither a schematic, a board nor a project of circuitCad"));
    }
    if let Some(b) = board.as_mut() {
        Board::migrate_finish_exclude(b);
    }
    Ok((sch, board))
}

/// The changes as (is it the circuit's, its text, the place), of the schematics and of the boards; `None` where one side has none.
struct Found {
    sch: Option<Vec<sch_core::diff::Change>>,
    board: Option<Vec<pcb_core::diff::Change>>,
}

fn compare(a: &Sides, b: &Sides, drawing: bool) -> Found {
    let sch = a.0.as_ref().zip(b.0.as_ref()).map(|(a, b)| sch_core::diff::diff(a, b).into_iter().filter(|c| drawing || c.electrical()).collect());
    Found { sch, board: a.1.as_ref().zip(b.1.as_ref()).map(|(a, b)| pcb_core::diff::diff(a, b)) }
}

/// `ccad diff OLD NEW`: the changes as lines of text.
pub fn lines(old: &str, new: &str) -> Result<String, String> {
    let (a, b) = (load(old)?, load(new)?);
    let f = compare(&a, &b, true);
    let mut out = format!("{old} → {new}\n");
    let mut part = |title: &str, list: Option<Vec<String>>, had: bool, has: bool| match list {
        Some(l) if l.is_empty() => out += &format!("{title}: 違いなし\n"),
        Some(l) => {
            out += &format!("{title}: {} 件\n", l.len());
            l.iter().for_each(|t| out += &format!("  {t}\n"));
        }
        None if had => out += &format!("{title}: 新しい版にはありません\n"),
        None if has => out += &format!("{title}: 前の版にはありません\n"),
        None => {}
    };
    part("回路図", f.sch.map(|l| l.iter().map(|c| c.text()).collect()), a.0.is_some(), b.0.is_some());
    part("基板", f.board.map(|l| l.iter().map(|c| c.text()).collect()), a.1.is_some(), b.1.is_some());
    Ok(out)
}

impl Session {
    pub(crate) fn diff(&mut self, args: &[String]) -> Res {
        let (pos, kv) = options(args);
        let (Some(old), Some(new)) = (pos.first(), pos.get(1)) else { return Err(USAGE.into()) };
        let side = |f: &str| if f == "now" { Ok((Some(self.sch.clone()), self.board.clone())) } else { load(f) };
        let (a, b) = (side(old)?, side(new)?);
        let drawing = !kv.iter().any(|(k, v)| k == "drawing" && v == "0");
        let f = compare(&a, &b, drawing);
        if f.sch.is_none() && f.board.is_none() {
            return Err(format!("{old} and {new} have nothing in common to compare (a schematic with a board?)"));
        }
        let mut m = serde_json::Map::new();
        m.insert("same".into(), json!(f.sch.as_ref().is_none_or(Vec::is_empty) && f.board.as_ref().is_none_or(Vec::is_empty)));
        if let Some(l) = f.sch {
            m.insert("schematic".into(), json!(l.iter().map(|c| json!({"what": c.text(), "circuit": c.electrical()})).collect::<Vec<_>>()));
        }
        if let Some(l) = f.board {
            m.insert("board".into(), json!(l.iter().map(|c| json!({"what": c.text(), "at": c.at().map(|p| [p.x, p.y])})).collect::<Vec<_>>()));
        }
        Ok(obj(Value::Object(m)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_file_and_with_the_session() {
        let f = format!("{}/../../docs/examples/class_gaps.ccproj", env!("CARGO_MANIFEST_DIR"));
        let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut s = Session::new(None);
        s.run(&words(&["open", &f])).unwrap();
        let same = s.diff(&words(&[&f, "now"])).unwrap();
        assert_eq!(same["same"], true, "{same:?}");
        s.sch.part_mut("R4").unwrap().value = "22k".into();
        s.board.as_mut().unwrap().set_class_gap("高電圧", "信号", None);
        let d = s.diff(&words(&[&f, "now"])).unwrap();
        assert!(d["schematic"][0]["what"] == "R4 の値 15k → 22k" && d["board"][0]["what"] == "ネットクラスが変わった", "{d:?}");
        let t = lines(&f, &f).unwrap();
        assert!(t.contains("回路図: 違いなし") && t.contains("基板: 違いなし"), "{t}");
        assert!(lines("/dev/null", &f).unwrap().contains("前の版にはありません"));
        assert!(s.diff(&words(&[&f])).is_err() && lines(&f, "no.schjson").is_err());
    }
}
