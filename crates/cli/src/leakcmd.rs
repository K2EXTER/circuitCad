//! `leak`: how small a leak (dirt, moisture) between a high-voltage net and a transistor's gate or base breaks the circuit
//! (`sim_core::leakage`).

use crate::session::{obj, opt, options, Session};
use crate::Res;
use serde_json::{json, Value};

impl Session {
    /// `leak TSTOP [TSTEP] [from=HV,BUS] [to=G1,G2] [uic]`.
    pub fn leak(&mut self, args: &[String]) -> Res {
        let (pos, kv) = options(args);
        if pos.is_empty() {
            return Err("leak TSTOP [TSTEP] [from=NET,..] [to=NET,..] [uic]   (a transient of TSTOP per try: give the run that shows the circuit's normal switching)".into());
        }
        let num = |s: &str| sim_core::parse_value(s).filter(|v| *v > 0.0).ok_or_else(|| format!("'{s}' is not a positive number (write 100m, 20u ...)"));
        let tstop = num(&pos[0])?;
        let has_step = pos.get(1).is_some_and(|w| !w.eq_ignore_ascii_case("uic"));
        let tstep = if has_step { num(&pos[1])? } else { sim_core::auto_tstep(tstop) };
        let uic = pos.iter().skip(1).any(|w| w.eq_ignore_ascii_case("uic"));
        let list = |k: &str| opt(&kv, k).map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default();
        let settings = sim_core::leakage::LeakSettings { tran: sim_core::TranSettings { tstop, tstep, uic }, from: list("from"), to: list("to") };
        let c = self.circuit()?;
        let r = sim_core::leakage::leak_check(&self.sch, &c, &settings)?;
        let paths: Vec<Value> = r
            .paths
            .iter()
            .map(|p| {
                json!({"from": p.from, "from_volts": p.from_volts, "to": p.to, "part": p.part, "breaks_below_ohms": p.threshold, "leak_current_a": p.current(),
                       "broken": p.broken, "finding": p.finding, "failed_runs": p.failed_runs})
            })
            .collect();
        let out = obj(json!({"paths": paths, "already": r.baseline, "ladder_ohms": sim_core::leakage::LADDER, "note": "breaks_below_ohms: the largest leak resistance (10 MΩ … 1 kΩ) that makes a new over-the-limit finding; null = not even 1 kΩ. 'board leakmap' then finds how dirty the board's surface must get for that leak"}));
        self.last_leak = Some(r);
        Ok(out)
    }
}
