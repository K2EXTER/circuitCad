//! `budget`: the power budget of the sheet's supply rails at the DC point (`sim_core::budget`): per rail what feeds it, its current and
//! loads, the rated current, how much more it could give and what stops it, and a regulator's heat, temperature and efficiency.
//! `supplynoise`: the noise budget of the supply chain into a load (`sim_core::supplynoise`).
//! `filterres`: the resonance check of the supply filters (`sim_core::filterres`).

use crate::session::{obj, opt, options, Session};
use crate::Res;
use serde_json::{json, Value};

impl Session {
    /// `budget [temp=25]`.
    pub fn budget(&mut self, args: &[String]) -> Res {
        let (_, kv) = options(args);
        let ambient = match opt(&kv, "temp") {
            Some(t) => t.parse::<f64>().map_err(|_| format!("temp={t}: the surroundings' temperature in °C, for example 25"))?,
            None => 25.0,
        };
        let c = self.circuit()?;
        let dc = sim_core::dc_op(&c).map_err(|e| e.to_string())?;
        let rails = sim_core::budget::power_budget(&self.sch, &c, &dc, ambient);
        let rows: Vec<Value> = rails
            .iter()
            .map(|r| {
                json!({
                    "net": r.net, "volts": r.volts, "source": r.source, "regulator": r.regulator, "amps": r.amps,
                    "parent": r.parent.map(|p| rails[p].net.clone()), "depth": r.depth, "rated_a": r.rated,
                    "headroom_a": r.headroom.map(|(h, _)| h), "limited_by": r.headroom.map(|(_, w)| w.label()),
                    "input_v": r.input.map(|(v, _)| v), "input_a": r.input.map(|(_, i)| i),
                    "heat_w": r.heat_w, "temp_c": r.temp_c, "t_max_c": r.t_max, "efficiency": r.efficiency, "tight": r.tight(),
                    "loads": r.loads.iter().map(|l| json!({"part": l.part, "amps": l.amps, "feeds_rail": l.feeds_rail})).collect::<Vec<_>>(),
                })
            })
            .collect();
        Ok(obj(json!({"rails": rows})))
    }

    /// `supplynoise LOAD [band=10-1Meg] [temp=27]`: from the last `tran`.
    pub fn supplynoise(&mut self, args: &[String]) -> Res {
        let (pos, kv) = options(args);
        let usage = "supplynoise LOAD [band=10-1Meg] [temp=27]: the noise budget of the supply chain into the net LOAD (source → DC-DC → filter → LDO), from the last 'tran' (run it with every net recorded, long enough for the second half to be settled: a few hundred switching periods)";
        let load = pos.first().ok_or(usage)?;
        let (f_lo, f_hi) = match opt(&kv, "band") {
            Some(b) => {
                let (a, z) = b.split_once('-').ok_or(format!("band={b}: write it as 10-1Meg"))?;
                let v = |x: &str| sim_core::parse_value(x).ok_or(format!("band={b}: '{x}' is not a frequency"));
                (v(a)?, v(z)?)
            }
            None => (10.0, 1e6),
        };
        let temp = match opt(&kv, "temp") {
            Some(t) => t.parse::<f64>().map_err(|_| format!("temp={t}: °C"))?,
            None => 27.0,
        };
        let tr = self.last_tran.clone().ok_or("supplynoise: run 'tran' first (the ripple is read from its waveforms)")?;
        let c = self.circuit()?;
        let b = sim_core::supplynoise::supply_noise(&self.sch, &c, &tr, load, f_lo, f_hi, temp)?;
        let hops: Vec<Value> = b
            .hops
            .iter()
            .map(|h| {
                json!({
                    "net": h.net, "stage": h.stage.label(), "volts": h.volts, "ripple_rms_v": h.ripple_rms, "line_v": h.line, "pp_v": h.pp,
                    "noise_rms_v": h.noise_rms, "noise_top": h.noise_top, "total_rms_v": h.total_rms, "atten_db": h.atten_db,
                    "peaking": h.peaking.map(|(f, g)| json!({"hz": f, "db": g})), "hint": h.hint,
                })
            })
            .collect();
        Ok(obj(json!({"load": b.load, "band_hz": [b.f_lo, b.f_hi], "fsw_hz": b.fsw, "hops": hops, "verdict": b.verdict, "notes": b.notes})))
    }

    /// `filterres`: every LC or bead filter's peak, its dampings and (with the last `tran`) Middlebrook's condition.
    pub fn filterres(&mut self, _args: &[String]) -> Res {
        let c = self.circuit()?;
        let r = sim_core::filterres::filter_resonance(&self.sch, &c, self.last_tran.as_ref())?;
        let checks: Vec<Value> = r
            .checks
            .iter()
            .map(|k| {
                json!({
                    "part": k.filter.part, "input": k.filter.input, "output": k.filter.output, "caps": k.filter.caps, "feeds": k.filter.feeds,
                    "f0_hz": k.f0, "peak_db": k.peak_db, "q": k.q, "z0_ohm": k.z0, "l_h": k.l, "c_f": k.c, "zout_peak_ohm": k.zout_peak,
                    "gain_at_10f0_db": k.hf_db, "rings": k.rings(),
                    "damping": k.damping.iter().map(|d| json!({"add": d.label, "r_ohm": d.r, "c_f": d.c, "peak_db": d.peak_db, "zout_peak_ohm": d.zout_peak, "gain_at_10f0_db": d.hf_db})).collect::<Vec<_>>(),
                    "middlebrook": k.middlebrook.as_ref().map(|m| json!({
                        "converter": m.converter, "vin_v": m.vin, "pin_w": m.pin, "rin_ohm": m.rin, "margin_db": m.margin_db,
                        "damped_margin_db": m.damped_margin_db, "c_needed_f": m.c_needed,
                    })),
                    "summary": k.summary, "hint": k.hint,
                })
            })
            .collect();
        Ok(obj(json!({"filters": checks, "notes": r.notes})))
    }
}
