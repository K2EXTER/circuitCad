//! `board leakmap`: how dirty the board's surface must get before the leak the last `leak` check found breaking a gate comes over
//! the copper by itself (`pcb_core::surfleak`), or before more than a given current leaks into a given net (`net=` `current=`).

use super::*;

/// The circuit's leak check as the board's input: the net voltages, the gates that broke with the leak current, their drive nets.
pub fn leak_input(r: &sim_core::leakage::LeakReport) -> pcb_core::surfleak::LeakInput {
    let broken = r.paths.iter().filter_map(|p| p.current().map(|a| (p.to.clone(), p.part.clone(), a)));
    pcb_core::surfleak::LeakInput::from_check(r.peaks.clone(), broken, &r.drive_nets, &r.gate_volts)
}

impl Session {
    pub(super) fn board_leakmap(&mut self, rest: &[String]) -> Res {
        let usage = "board leakmap [net=NET current=AMPS] [map=file.csv]   (net= and current= after 'tran': the net to keep the leak out of (a meter's input) and the leak current it can take, the other copper at its largest voltage difference from that net in the run; without them, after 'leak': the board's surface as a film of ρs Ω/□ round each gate that broke, the copper at each net's highest voltage of the run, GND and the other held nets at 0 V (a guard); answers per gate the current at 1 Ω/□, the surface resistance below which it breaks (rho_break_ohm_sq) and the dirt that is (level), the nets it comes from with the narrowest gap, and where it enters)";
        let (_, kv) = options(rest);
        let input = match (opt(&kv, "net"), opt(&kv, "current")) {
            (Some(net), Some(a)) => {
                let amps = sim_core::parse_value(a).filter(|x| *x > 0.0).ok_or_else(|| format!("current={a}: a current above 0 (A, e.g. 10p)\n{usage}"))?;
                let tr = self.last_tran.as_ref().ok_or_else(|| format!("no transient run yet: run 'tran TSTOP' first (it gives each net's voltage)\n{usage}"))?;
                pcb_core::surfleak::LeakInput::for_net(net, amps, &super::creepage::creep_input(tr))?
            }
            (None, None) => leak_input(self.last_leak.as_ref().ok_or_else(|| format!("no leak check yet: run 'leak TSTOP' first (it finds which gates break and at what leak), or give net= and current=\n{usage}"))?),
            _ => return Err(format!("give both net= and current=\n{usage}")),
        };
        let board = self.board.as_ref().ok_or("no board: make one first (board new / board import / board open)")?;
        let m = pcb_core::surfleak::leak_map(board, &input)?;
        let r2 = |v: f64| (v * 100.0).round() / 100.0;
        let gates: Vec<Value> = m
            .victims
            .iter()
            .map(|v| {
                let level = v.level().map(|k| pcb_core::surfleak::DIRT_LEVELS[k]);
                json!({"net": v.net, "part": v.part, "breaks_at_a": v.breaks_at, "current_at_1_ohm_sq_a": v.current_at_1, "rho_break_ohm_sq": v.rho_break,
                       "level": level.map(|l| l.1), "level_where": level.map(|l| l.2), "at": [r2(v.at.x), r2(v.at.y)],
                       "sources": v.sources.iter().map(|s| json!({"net": s.net, "volts": s.volts, "share": s.current_at_1 / v.current_at_1.max(1e-300), "gap_mm": r2(s.gap_mm), "at": [r2(s.at.x), r2(s.at.y)]})).collect::<Vec<_>>()})
            })
            .collect();
        if let Some(f) = opt(&kv, "map") {
            let mut s = "x_mm,y_mm,db\n".to_string();
            for (c, v) in m.db.iter().enumerate() {
                if v.is_finite() {
                    s += &format!("{:.2},{:.2},{:.1}\n", m.x0 + ((c % m.w) as f64 + 0.5) * m.d, m.y0 + ((c / m.w) as f64 + 0.5) * m.d, v);
                }
            }
            std::fs::write(f, s).map_err(|e| format!("{f}: {e}"))?;
        }
        let levels: Vec<Value> = pcb_core::surfleak::DIRT_LEVELS.iter().map(|l| json!({"ohm_sq": l.0, "name": l.1, "where": l.2})).collect();
        Ok(obj(json!({"gates": gates, "not_on_board": m.missing, "dirt_levels": levels,
            "note": "a gate breaks once the surface's resistance falls under rho_break_ohm_sq; level = the cleanest of dirt_levels that already does (null: not even a water film). A GND or source track between the high-voltage copper and the gate (a guard) takes the leak away"})))
    }
}
