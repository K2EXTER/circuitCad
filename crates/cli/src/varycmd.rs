//! `unnet`: pins taken off their nets (the rest of each net stays joined); `vary`: one command run for several values of a part.

use crate::session::{obj, Session};
use crate::Res;
use sch_core::{Kind, Label, Pt};
use serde_json::{json, Value};

impl Session {
    /// `unnet REF.PIN [REF.PIN ...]`: the labels and wire ends on the pins removed; the other pins of each net put back on it by name when
    /// the removed wire was what joined them.
    pub fn unnet(&mut self, args: &[String]) -> Res {
        if args.is_empty() {
            return Err("unnet REF.PIN [REF.PIN ...]   (takes the pins off their nets; the other pins of the net stay joined)".into());
        }
        let mut freed = vec![];
        for spec in args {
            let points = self.pin_points(spec)?;
            let nets = sch_core::extract(&self.sch);
            let (r, _) = spec.split_once('.').unwrap_or_default();
            // the pins at these points, and the nets they were on with every other pin there
            let comps: Vec<(String, String, Pt)> = self.sch.components.iter().flat_map(|c| c.pins().into_iter().map(move |(n, p)| (c.refdes.clone(), n, p))).collect();
            let mine: Vec<(String, String)> = comps.iter().filter(|(rr, _, p)| rr.eq_ignore_ascii_case(r) && points.contains(p)).map(|(rr, n, _)| (rr.clone(), n.clone())).collect();
            let old: Vec<(String, Vec<(String, String)>)> = nets
                .iter()
                .filter(|n| n.pins.iter().any(|q| mine.iter().any(|(rr, pp)| q.refdes == *rr && q.pin == *pp)))
                .map(|n| (n.name.clone(), n.pins.iter().filter(|q| !mine.iter().any(|(rr, pp)| q.refdes == *rr && q.pin == *pp)).map(|q| (q.refdes.clone(), q.pin.clone())).collect()))
                .collect();
            self.sch.labels.retain(|l| !points.contains(&l.pos));
            self.sch.wires.retain(|w| !points.contains(&w.a) && !points.contains(&w.b));
            self.sch.components.retain(|g| !(g.kind == Kind::Ground && points.contains(&g.pos)));
            // the rest of each net: a pin that is no longer on the net's name is labelled with it
            for (name, others) in &old {
                let now = sch_core::extract(&self.sch);
                for (rr, pp) in others {
                    let on = now.iter().find(|n| n.pins.iter().any(|q| q.refdes == *rr && q.pin == *pp)).map(|n| n.name.as_str());
                    if on != Some(name.as_str())
                        && let Some((_, _, at)) = comps.iter().find(|(a, b, _)| a == rr && b == pp)
                    {
                        self.sch.labels.push(Label { pos: *at, text: name.clone() });
                    }
                }
            }
            let now = sch_core::extract(&self.sch);
            let still: Vec<String> = mine
                .iter()
                .filter_map(|(rr, pp)| now.iter().find(|n| n.pins.len() > 1 && n.pins.iter().any(|q| q.refdes == *rr && q.pin == *pp)).map(|n| format!("{rr}.{pp} is still on {} (a wire passes over the pin)", n.name)))
                .collect();
            freed.push(json!({"pin": spec, "was_on": old.iter().map(|o| o.0.clone()).collect::<Vec<_>>(), "still": still}));
        }
        Ok(obj(json!({"freed": freed})))
    }

    /// `vary REF V1,V2,... COMMAND [ARGS]`: the command run once with each value of REF; REF gets its value back afterwards.
    pub fn vary(&mut self, args: &[String]) -> Res {
        if args.len() < 3 {
            return Err("vary REF V1,V2,... COMMAND [ARGS]   (for example: vary R5 1Meg,470k,220k tran 100m probe=P(Q1)); REF gets its value back".into());
        }
        let r = &args[0];
        let i = self.sch.components.iter().position(|c| !c.kind.is_power_symbol() && c.refdes.eq_ignore_ascii_case(r)).ok_or_else(|| format!("no part {r}"))?;
        let before = self.sch.components[i].value.clone();
        let values: Vec<String> = args[1].split(',').map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect();
        if args[2].eq_ignore_ascii_case("vary") {
            return Err("vary inside vary is not supported".into());
        }
        let mut runs: Vec<Value> = vec![];
        for v in &values {
            self.run(&["value".to_string(), r.clone(), v.clone()])?;
            let answer = self.run(&args[2..]);
            runs.push(match answer {
                Ok(o) => json!({"value": v, "ok": true, "answer": Value::Object(o)}),
                Err(e) => json!({"value": v, "ok": false, "error": e}),
            });
        }
        self.run(&["value".to_string(), r.clone(), before.clone()])?;
        Ok(obj(json!({"part": r, "values": values, "runs": runs, "value_restored": before})))
    }
}
