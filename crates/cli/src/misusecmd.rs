//! `misuse`: mistakes of the user (`sim_core::misuse`): a supply reversed, a supply too high, an output shorted at its connector. Each
//! against the part ratings, what was not already over when healthy.

use crate::session::{obj, opt, options, Session};
use crate::Res;
use serde_json::{json, Value};
use sim_core::misuse::{check_misuse, usual_misuses, Misuse, MisuseSettings};

impl Session {
    /// `misuse [reverse=V1] [over=V1:12] [short=OUT] [r=0.1] [tstop=1]`: the named mistakes, or the usual ones of the sheet when none
    /// is named.
    pub fn misuse(&mut self, args: &[String]) -> Res {
        let (_, kv) = options(args);
        let num = |k: &str, d: f64| opt(&kv, k).map_or(Ok(d), |s| sim_core::parse_value(s).ok_or_else(|| format!("{k}={s}: a number")));
        let settings = MisuseSettings { r_source: num("r", 0.1)?, tstop: num("tstop", 1.0)? };
        let c = self.circuit()?;
        let mut list = vec![];
        if let Some(s) = opt(&kv, "reverse") {
            list.push(Misuse::Reverse(s.to_string()));
        }
        if let Some(s) = opt(&kv, "over") {
            let (src, v) = s.split_once(':').ok_or("over=V1:12: the supply and the voltage")?;
            list.push(Misuse::Over(src.to_string(), sim_core::parse_value(v).ok_or_else(|| format!("over={s}: a voltage"))?));
        }
        if let Some(s) = opt(&kv, "short") {
            list.push(Misuse::Short(s.to_string()));
        }
        if list.is_empty() {
            list = usual_misuses(&self.sch, &c);
        }
        if list.is_empty() {
            return Err("誤りを入れる所がありません (電源: − が GND の直流の電圧源、コネクタ: J・P・CN の部品かピンヘッダ)".into());
        }
        let mut rows: Vec<Value> = vec![];
        for m in &list {
            let r = check_misuse(&self.sch, &c, m, &settings)?;
            rows.push(json!({
                "misuse": m.title(), "level": format!("{:?}", r.level), "unsolvable": r.unsolvable,
                "blown": r.blown.iter().map(|b| json!({"fuse": b.fuse, "at_s": b.at})).collect::<Vec<_>>(),
                "supply_before_a": r.supply_before, "supply_after_a": r.supply_after,
                "issues": r.issues.iter().map(|i| json!({"part": i.refdes, "over": i.level == sim_core::RatingLevel::Over, "message": i.message})).collect::<Vec<_>>(),
                "advice": r.advice,
            }));
        }
        Ok(obj(json!({"misuses": rows})))
    }
}
