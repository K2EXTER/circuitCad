//! `board creepage`: the pairs of nets whose copper is closer over the board's surface than the voltage between them in the last
//! `tran` run needs (`pcb_core::creepage`, IEC 60664-1 Table F.4).

use super::*;
use pcb_core::creepage::{CreepInput, CreepSettings, Material};

/// The settings from `pd=`, `group=` and `printed=`.
pub fn creep_settings(kv: &[(String, String)]) -> Result<CreepSettings, String> {
    let mut s = CreepSettings::default();
    if let Some(v) = opt(kv, "pd") {
        s.pollution = v.parse().ok().filter(|p| (1..=3).contains(p)).ok_or_else(|| format!("pd={v}: the pollution degree is 1, 2 or 3"))?;
    }
    if let Some(v) = opt(kv, "group") {
        s.material = Material::parse(v).ok_or_else(|| format!("group={v}: the material group is I, II, IIIa or IIIb"))?;
    }
    if let Some(v) = opt(kv, "min_v") {
        s.min_volts = sim_core::parse_value(v).filter(|x| *x >= 0.0).ok_or_else(|| format!("min_v={v}: a voltage (V), 0 or more"))?;
    }
    if let Some(v) = opt(kv, "printed") {
        s.printed = matches!(v, "1" | "yes" | "true");
    }
    Ok(s)
}

/// Each net's voltage of a transient run, for the check.
pub fn creep_input(tr: &sim_core::TranResult) -> CreepInput {
    CreepInput::from_signals(tr.signals.iter().map(|s| (s.name.as_str(), s.values.as_slice())))
}

impl Session {
    pub(super) fn board_creepage(&mut self, rest: &[String]) -> Res {
        let usage = "board creepage [pd=1|2|3] [group=I|II|IIIa|IIIb] [printed=1] [min_v=50]   (after 'tran': the pairs of nets on the outer faces closer over the surface than the largest voltage between them in the run needs by IEC 60664-1 Table F.4; pd = pollution degree (1 dry or coated, 2 indoors with occasional condensation (default), 3 outdoors / conductive dust), group = the material group by CTI (FR-4 is IIIa, the default), printed=1 the printed-wiring columns, min_v = only pairs above this voltage (default 50 V: tracking is a matter of mains and bus voltages))";
        let (_, kv) = options(rest);
        let s = creep_settings(&kv).map_err(|e| format!("{e}\n{usage}"))?;
        let tr = self.last_tran.as_ref().ok_or_else(|| format!("no transient run yet: run 'tran TSTOP' first (it gives the voltage between the nets)\n{usage}"))?;
        let board = self.board.as_ref().ok_or("no board: make one first (board new / board import / board open)")?;
        let r = pcb_core::creepage::check(board, &creep_input(tr), &s)?;
        let r2 = |v: f64| (v * 100.0).round() / 100.0;
        let findings: Vec<Value> = r
            .findings
            .iter()
            .map(|f| {
                json!({"side": if f.both_sides { "both" } else if f.side == pcb_core::model::Side::Bottom { "bottom" } else { "top" }, "a": f.a, "b": f.b, "volts": r2(f.volts),
                       "need_mm": r2(f.need_mm), "gap_mm": r2(f.gap_mm), "around_slot": f.around_slot, "same_part": f.same_part,
                       "beyond_table": f.beyond_table, "at": [r2(f.at.x), r2(f.at.y)], "message": f.message(&s)})
            })
            .collect();
        Ok(obj(json!({"settings": s.label(), "findings": findings, "pairs_checked": r.pairs_checked, "nets_without_voltage": r.unknown,
            "groove_mm": pcb_core::creepage::groove_mm(s.pollution),
            "note": "volts = the largest |Va − Vb| of the run (the standard's r.m.s. working voltage is the same for DC, the peak is on the safe side for AC); gap_mm = the path over the surface, round a slot at least groove_mm wide when one is across it (around_slot); same_part = both are pads of one part (its footprint fixes the gap: a slot or a conformal coating, pd=1). Pairs needing no more than the clearance rule are left to 'board drc'"})))
    }
}
