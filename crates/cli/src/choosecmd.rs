//! `choose`: library parts that meet a need, the closest fit first (`part_lib::choose`).

use crate::session::{obj, opt, options, Session};
use crate::Res;
use part_lib::choose::{cells, columns, find, kind, one_per_series, Field, Mount, Need, KINDS};
use serde_json::{json, Value};

/// What a field is, for the list and for a wrong key.
fn field_json(f: &Field) -> Value {
    json!({"key": f.key, "what": f.label, "unit": f.unit, "example": f.example, "optional": f.optional, "help": f.tip})
}

impl Session {
    /// `choose` lists the kinds; `choose KIND key=value ... [pick=N] [mount=smd|tht] [top=10] [all=1]`.
    pub fn choose(&self, args: &[String]) -> Res {
        let (pos, kv) = options(args);
        let Some(id) = pos.first() else {
            let kinds: Vec<Value> = KINDS.iter().map(|k| json!({"kind": k.id, "name": k.name, "fields": k.fields.iter().map(field_json).collect::<Vec<_>>(), "pick": k.picks})).collect();
            return Ok(obj(json!({"kinds": kinds, "usage": "choose KIND key=value ... [pick=N] [mount=smd|tht] [top=10] [all=1]"})));
        };
        let k = kind(id).ok_or_else(|| format!("choose {id}: no such kind; one of {}", KINDS.iter().map(|k| k.id).collect::<Vec<_>>().join(", ")))?;
        if let Some(w) = pos.get(1) {
            return Err(format!("choose {}: '{w}' is not key=value; the fields are {}", k.id, k.fields.iter().map(|f| f.key).collect::<Vec<_>>().join(", ")));
        }
        let keys = || k.fields.iter().map(|f| f.key).chain(["pick", "mount", "top", "all"]).collect::<Vec<_>>().join(", ");
        if let Some((bad, _)) = kv.iter().find(|(key, _)| !k.fields.iter().any(|f| f.key == key) && !["pick", "mount", "top", "all"].contains(&key.as_str())) {
            return Err(format!("choose {}: no field '{bad}'; one of {}", k.id, keys()));
        }
        let values = k
            .fields
            .iter()
            .map(|f| opt(&kv, f.key).map(|s| sim_core::parse_value(s).ok_or_else(|| format!("{}={s}: a number (write 100u, 4.7k, 0.5 ...)", f.key))).transpose())
            .collect::<Result<Vec<_>, _>>()?;
        // the variant by its number from 1 or by the start of its name
        let pick = match opt(&kv, "pick") {
            None => 0,
            Some(p) => p.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).filter(|n| *n < k.picks.len()).or_else(|| k.picks.iter().position(|x| x.to_lowercase().starts_with(&p.to_lowercase()))).ok_or_else(|| format!("pick={p}: 1 to {} ({})", k.picks.len(), k.picks.join(", ")))?,
        };
        let mount = match opt(&kv, "mount") {
            None | Some("any") => Mount::Any,
            Some("smd") => Mount::Smd,
            Some("tht") => Mount::Leaded,
            Some(m) => return Err(format!("mount={m}: smd or tht")),
        };
        let top = opt(&kv, "top").map_or(Ok(10), |t| t.parse::<usize>().map_err(|_| format!("top={t}: a whole number")))?;
        let a = find(k, &Need { values, pick, mount }, &self.lib).map_err(|e| format!("choose {}: {e} (fields: {})", k.id, keys()))?;
        let found: Vec<_> = a.found.iter().collect();
        let found = if opt(&kv, "all").is_some_and(|x| x != "0") { found } else { one_per_series(found) };
        let rows: Vec<Value> = found
            .iter()
            .take(top)
            .map(|f| {
                let mut o = json!({"part": f.name});
                for (c, v) in columns(k).into_iter().zip(cells(f)) {
                    o[c] = json!(v);
                }
                if let Some(c) = &f.caution {
                    o["caution"] = json!(c);
                }
                o
            })
            .collect();
        Ok(obj(json!({"kind": k.id, "count": found.len(), "parts": rows, "left_out_without_data": a.unknown, "note": "the closest fit first; one part of each series (all=1: every value). Check the data sheet before ordering"})))
    }
}

#[cfg(test)]
mod tests {
    use crate::session::Session;

    fn run(s: &Session, line: &str) -> Result<serde_json::Value, String> {
        s.choose(&line.split(' ').map(String::from).collect::<Vec<_>>()).map(serde_json::Value::Object)
    }

    /// Every field can be written as key=value (`options` takes letters only), and a wrong word is refused, not passed over.
    #[test]
    fn a_need_in_words_gives_parts() {
        let s = Session::with_library(std::env::temp_dir(), part_lib::tables::modelled_parts(), vec![]);
        for k in part_lib::choose::KINDS {
            assert!(k.fields.iter().all(|f| f.key.chars().all(|c| c.is_ascii_alphabetic())), "{}", k.id);
            let line = k.fields.iter().filter(|f| !f.optional).map(|f| format!(" {}={}", f.key, f.example)).collect::<String>();
            let a = run(&s, &format!("{}{line} top=2", k.id)).unwrap();
            assert!((1..=2).contains(&a["parts"].as_array().unwrap().len()), "{}: {a}", k.id);
        }
        let a = run(&s, "fuse i=1.5 v=12 surge=0.48 over=10").unwrap();
        assert!(a["parts"].as_array().unwrap().iter().any(|p| p["part"] == "5ST2-R") && !a.to_string().contains("SF-1206F200"), "{a}");
        assert!(run(&s, "diode v=24 i=1 pick=ショットキー mount=smd").unwrap()["count"].as_u64().unwrap() > 3);
        for (bad, says) in [("fuse 1.5", "key=value"), ("fuse x=1", "no field"), ("resistor", "no such kind"), ("coil l=100u i=abc", "a number"), ("coil l=0", "インダクタンス")] {
            assert!(run(&s, bad).unwrap_err().contains(says), "{bad}");
        }
    }
}
