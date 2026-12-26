//! `fitvalues`: part values that meet the goals (`sim_core::valuefit`); `asbuilt`: the measured values, the generator's output
//! resistance and the room's temperature in every analysis (`sim_core::asbuilt`); `antires`: the bypass capacitors' parallel
//! resonances (`sim_core::antires`); `settle`: a switching supply measured once it has settled, and its efficiency against the load
//! (`sim_core::settle`); `supplyplan`: a supply through all it has to stand, judged (`sim_core::supplyplan`);
//! `soa`: the transistors against their safe operating area (`sim_core::soa`).

use crate::session::{obj, opt, options, Session};
use crate::Res;
use serde_json::{json, Value};
use sim_core::settle::{EfficiencySettings, SettleReading, SettleSettings};
use sim_core::supplyplan::{supply_plan, PlanLimits, PlanSettings};
use sim_core::valuefit::{fit_values, FitPart, FitSettings, Series};
use sim_core::{Spec, SpecEval, SpecKind};

fn number(s: &str, what: &str) -> Result<f64, String> {
    sim_core::parse_value(s).filter(|v| v.is_finite()).ok_or_else(|| format!("{what}: '{s}' is not a number (write 4.7k, 100n, 1Meg)"))
}

/// `KIND TARGET LO HI [HZ]`, as the words of `spec`.
fn goal(text: &str) -> Result<Spec, String> {
    let w: Vec<&str> = text.split_whitespace().collect();
    let usage = || format!("goal '{text}': write it as for 'spec': \"goal=dc_voltage OUT 3.2 3.4\" (LO or HI may be '-'; a fifth word is the frequency of ac_gain_at)");
    if !(4..=5).contains(&w.len()) {
        return Err(usage());
    }
    let kind = SpecKind::from_key(&w[0].to_ascii_lowercase()).ok_or_else(|| format!("goal: unknown kind '{}' (run 'spec' to list them)", w[0]))?;
    let bound = |s: &str| if s == "-" { Ok(None) } else { number(s, "goal").map(Some) };
    Ok(Spec { kind, target: w[1].to_string(), lo: bound(w[2])?, hi: bound(w[3])?, at: w.get(4).map_or(Ok(0.0), |s| number(s, "goal"))? })
}

impl Session {
    /// `fitvalues REF[=LO:HI] .. "goal=KIND TARGET LO HI" .. [series=E24] [tran=10m[:STEP]] [uic] [ac=10:1Meg] [tol_r=1] [tol_c=10] [tol_l=10] [tol_v=0] [apply=1]`.
    pub fn fitvalues(&mut self, args: &[String]) -> Res {
        let usage = "fitvalues REF[=LO:HI] [REF ..] \"goal=KIND TARGET LO HI\" [\"goal=..\"] [series=E6|E12|E24|E96] [tran=10m[:10u]] [uic] [ac=10:1Meg] [tol_r=1] [tol_c=10] [tol_l=10] [tol_v=0] [temp=27] [apply=1]   (the parts are moved inside their ranges, 1/10 to 10 times the value without one, until the goals are met, then rounded to the series; apply=1 puts the values in)";
        let (pos, kv) = options(args);
        let uic = pos.iter().any(|w| w.eq_ignore_ascii_case("uic"));
        let series = match opt(&kv, "series") {
            Some(s) => Series::from_label(s).ok_or_else(|| format!("series={s}: E6, E12, E24 or E96"))?,
            None => Series::E24,
        };
        let mut parts = vec![];
        for w in pos.iter().filter(|w| !w.eq_ignore_ascii_case("uic")) {
            let (r, range) = w.split_once('=').map_or((w.as_str(), None), |(r, x)| (r, Some(x)));
            let c = self.sch.components.iter().find(|c| c.refdes.eq_ignore_ascii_case(r)).ok_or_else(|| format!("no part {r}"))?;
            let now = sim_core::valuefit::movable(c).ok_or_else(|| format!("{r}: its value '{}' cannot be moved (a resistor, capacitor, coil or DC source with a plain number)", c.value))?;
            let (lo, hi) = match range {
                Some(x) => {
                    let (a, b) = x.split_once(':').ok_or_else(|| format!("{w}: write the range as {r}=1k:100k"))?;
                    (number(a, r)?, number(b, r)?)
                }
                None => (now / 10.0, now * 10.0),
            };
            parts.push(FitPart { refdes: c.refdes.clone(), lo, hi, series });
        }
        let nets: Vec<String> = sch_core::extract(&self.sch.flat()).into_iter().map(|n| n.name).collect();
        let mut goals = vec![];
        for (_, v) in kv.iter().filter(|(k, _)| k == "goal") {
            let mut g = goal(v)?;
            // the names as the results spell them: OUT in the operating point, V(OUT) in the waveforms
            let bare = g.target.trim().trim_start_matches(['V', 'v']).trim_start_matches('(').trim_end_matches(')').to_string();
            let net = nets.iter().find(|n| n.eq_ignore_ascii_case(&g.target) || (g.target.contains('(') && n.eq_ignore_ascii_case(&bare)));
            g.target = match (net, g.kind) {
                (Some(n), SpecKind::DcVoltage | SpecKind::DcVoltageWorst | SpecKind::AcCutoffWorst) => n.clone(),
                (Some(n), k) if !k.target_is_part() => format!("V({n})"),
                _ => g.target,
            };
            goals.push(g);
        }
        if parts.is_empty() || goals.is_empty() {
            return Err(usage.into());
        }
        let pct = |key: &str, default: f64| -> Result<f64, String> { opt(&kv, key).map_or(Ok(default), |s| s.parse::<f64>().ok().filter(|v| (0.0..100.0).contains(v)).ok_or_else(|| format!("{key}={s}: a percentage from 0 to 100"))).map(|v| v / 100.0) };
        let (stop, step) = opt(&kv, "tran").map_or(("10m", None), |t| t.split_once(':').map_or((t, None), |(a, b)| (a, Some(b))));
        let tstop = number(stop, "tran")?;
        let tstep = step.map(|s| number(s, "tran")).transpose()?.unwrap_or_else(|| sim_core::auto_tstep(tstop));
        let (f0, f1) = opt(&kv, "ac").unwrap_or("10:1Meg").split_once(':').ok_or("ac=10:1Meg: two frequencies with a colon")?;
        let s = FitSettings {
            parts,
            goals,
            tran: sim_core::TranSettings { tstop, tstep, uic },
            ac: sim_core::AcSettings { fstart: number(f0, "ac")?, fstop: number(f1, "ac")?, sweep: sim_core::AcSweep::Decade(30) },
            tol: [pct("tol_r", 1.0)?, pct("tol_c", 10.0)?, pct("tol_l", 10.0)?, pct("tol_v", 0.0)?],
        };
        let temp = opt(&kv, "temp").map(|t| number(t, "temp")).transpose()?;
        let (wiring, couplings) = self.layout_parts();
        let asbuilt = self.asbuilt.clone();
        let build = |sch: &sch_core::Schematic| -> Result<sim_core::Circuit, String> {
            let c = sim_core::from_schematic_with_layout(sch, &wiring, &couplings).map_err(|es| es.first().map(|e| format!("{}: {}", e.refdes, e.message)).unwrap_or_default())?;
            let (c, _) = asbuilt.apply(c, sch);
            Ok(match temp.or(asbuilt.room_c) {
                Some(t) => c.at_temperature(t),
                None => c,
            })
        };
        let r = fit_values(&self.sch, &s, &build)?;
        let apply = opt(&kv, "apply").is_some_and(|v| v != "0");
        if apply {
            for p in &r.parts {
                if let Some(c) = self.sch.components.iter_mut().find(|c| c.refdes == p.refdes) {
                    c.value = sim_core::with_number(&c.value, p.rounded);
                }
            }
            (self.last_dc, self.last_tran, self.last_ac, self.last_leak) = (None, None, None, None);
        }
        let e = |e: &SpecEval| json!({"value": e.value, "pass": e.pass, "note": e.note});
        Ok(obj(json!({
            "parts": r.parts.iter().map(|p| json!({"part": p.refdes, "before": p.before, "exact": p.exact, "value": p.rounded, "text": sim_core::format_value(p.rounded), "at_limit": p.at_limit})).collect::<Vec<Value>>(),
            "goals": r.goals.iter().map(|g| json!({"kind": g.spec.kind.key(), "target": g.spec.target, "lo": g.spec.lo, "hi": g.spec.hi, "unit": g.spec.kind.unit(), "before": e(&g.before), "exact": e(&g.exact), "after": e(&g.rounded)})).collect::<Vec<Value>>(),
            "met": r.rounded_ok(), "met_exact": r.exact_ok(), "summary": r.summary(), "runs": r.runs, "applied": apply,
        })))
    }

    /// `asbuilt [R1=9.97k ..] [rs=V1:50,V2:50] [room=18] | asbuilt off`: in every analysis that follows; no argument shows them.
    pub fn asbuilt(&mut self, args: &[String]) -> Res {
        let (pos, kv) = options(args);
        if pos.first().is_some_and(|w| w.eq_ignore_ascii_case("off")) {
            self.asbuilt = Default::default();
        } else {
            let mut next = self.asbuilt.clone();
            for (r, v) in sim_core::asbuilt::read_pairs(&pos.join(" "))? {
                next.actual.retain(|(q, _)| !q.eq_ignore_ascii_case(&r));
                next.actual.push((r, v));
            }
            if let Some(t) = opt(&kv, "rs") {
                next.source_ohm = sim_core::asbuilt::read_pairs(t)?;
            }
            if let Some(t) = opt(&kv, "room") {
                next.room_c = Some(number(t, "room")?);
            }
            // tried on the circuit at once: a wrong part number is told here, not in the middle of a run
            if !next.is_empty() {
                let (wiring, couplings) = self.layout_parts();
                if let Ok(c) = sim_core::from_schematic_with_layout(&self.sch, &wiring, &couplings) {
                    let (_, notes) = next.apply(c, &self.sch);
                    if !notes.is_empty() {
                        return Err(notes.join(" / "));
                    }
                }
            }
            self.asbuilt = next;
        }
        if !args.is_empty() {
            (self.last_dc, self.last_tran, self.last_ac, self.last_leak) = (None, None, None, None);
        }
        let pairs = |l: &[(String, f64)]| l.iter().map(|(r, v)| (r.clone(), json!(v))).collect::<serde_json::Map<_, _>>();
        Ok(obj(json!({"room_c": self.asbuilt.room_c, "source_ohm": pairs(&self.asbuilt.source_ohm), "actual": pairs(&self.asbuilt.actual), "on": !self.asbuilt.is_empty()})))
    }

    /// `antires [target=0.5] [mount=1n]`.
    pub fn antires(&mut self, args: &[String]) -> Res {
        let (_, kv) = options(args);
        let mut s = sim_core::antires::AntiresSettings::default();
        if let Some(t) = opt(&kv, "target") {
            s.target = number(t, "target").ok().filter(|v| *v > 0.0).ok_or("target=0.5: the impedance no peak should pass, in ohms")?;
        }
        if let Some(t) = opt(&kv, "mount") {
            s.mount = number(t, "mount").ok().filter(|v| *v >= 0.0).ok_or("mount=1n: the inductance of each capacitor's pads and vias")?;
        }
        let c = self.circuit()?;
        let dc = sim_core::dc_op(&c).ok();
        let r = sim_core::antires::bypass_check(&self.sch, &c, dc.as_ref(), &s)?;
        let nets: Vec<Value> = r
            .checks
            .iter()
            .map(|k| {
                json!({
                    "net": k.net, "caps": k.caps.iter().map(|c| json!({"part": c.refdes, "f": c.farad, "esr_guess": c.esr_guess, "esl_guess": c.esl_guess})).collect::<Vec<_>>(),
                    "peaks": k.peaks.iter().map(|p| json!({"hz": p.freq, "ohm": p.ohm, "q": p.q, "coil": p.coil, "cap": p.cap, "over": p.over})).collect::<Vec<_>>(),
                    "over": k.worst().is_some(), "remedies": k.remedies.iter().map(|x| json!({"do": x.label, "peak_ohm": x.peak})).collect::<Vec<_>>(),
                    "summary": k.summary, "hint": k.hint,
                })
            })
            .collect();
        Ok(obj(json!({"target_ohm": s.target, "nets": nets, "notes": r.notes})))
    }

    /// `settle [step=50n] [limit=50m] [tol=0.1] [load=R3] [from=zero|dc] [amps=0.1,0.5,1|auto] [vin=V1:9,12,24]`.
    pub fn settle(&mut self, args: &[String]) -> Res {
        let (pos, kv) = options(args);
        if let Some(w) = pos.first() {
            return Err(format!("settle: '{w}'? write settle [step=50n] [limit=50m] [tol=0.1] [load=R3] [from=zero|dc] [amps=auto|0.1,0.5,1] [vin=V1:9,12,24]"));
        }
        let positive = |key: &str, default: f64| -> Result<f64, String> { opt(&kv, key).map_or(Ok(default), |s| number(s, key).ok().filter(|v| *v > 0.0).ok_or_else(|| format!("{key}={s}: a number above 0"))) };
        let list = |key: &str, t: &str| -> Result<Vec<f64>, String> { t.split(',').map(|x| number(x.trim(), key).ok().filter(|v| *v > 0.0).ok_or_else(|| format!("{key}: '{x}' is not a number above 0"))).collect() };
        let base = SettleSettings {
            tstep: positive("step", 50e-9)?,
            limit: positive("limit", 50e-3)?,
            tol: positive("tol", 0.1)? / 100.0,
            uic: match opt(&kv, "from") {
                None | Some("zero") => true,
                Some("dc") => false,
                Some(x) => return Err(format!("from={x}: zero (the capacitors empty) or dc (the operating point)")),
            },
            loads: opt(&kv, "load").map(|l| l.split(',').map(|x| x.trim().to_string()).collect()).unwrap_or_default(),
        };
        let c = self.circuit()?;
        let reading = |r: &SettleReading| {
            json!({
                "settled": r.settled, "settled_at_s": r.settled_at, "solved_s": r.solved, "drift_pct": 100.0 * r.drift, "drift_of": r.drift_of,
                "freq_hz": (r.freq > 0.0).then_some(r.freq), "regular": r.regular,
                "inputs": r.inputs.iter().map(|(p, w)| json!({"part": p, "w": w})).collect::<Vec<Value>>(), "p_in_w": r.p_in,
                "loads": r.loads.iter().map(|l| json!({"part": l.part, "net": l.net, "v": l.volts, "a": l.amps, "w": l.watts, "ripple_pp_v": l.ripple})).collect::<Vec<Value>>(), "p_out_w": r.p_out,
                "efficiency_pct": r.efficiency.map(|e| 100.0 * e),
                "losses": r.losses.iter().map(|(p, w)| json!({"part": p, "w": w})).collect::<Vec<Value>>(),
            })
        };
        if opt(&kv, "amps").is_none() && opt(&kv, "vin").is_none() {
            let (r, w) = sim_core::settle::settle(&c, &base, None).map_err(|e| e.to_string())?;
            // the settled periods are what 'thd', 'spec' and the ripple checks read from now on
            self.last_tran = Some(w);
            return Ok(obj(reading(&r)));
        }
        let amps = match opt(&kv, "amps") {
            None | Some("auto") => vec![],
            Some(t) => list("amps", t)?,
        };
        let input = match opt(&kv, "vin") {
            Some(t) => {
                let (name, v) = t.split_once(':').ok_or("vin=V1:9,12,24: the source, a colon and its voltages")?;
                Some((name.to_string(), list("vin", v)?))
            }
            None => None,
        };
        let r = sim_core::settle::efficiency_sweep(&c, &EfficiencySettings { base, amps, input }, None).map_err(|e| e.to_string())?;
        let curves: Vec<Value> = r
            .curves
            .iter()
            .map(|k| {
                let points: Vec<Value> = k
                    .points
                    .iter()
                    .map(|(a, p)| match p {
                        Ok(p) => {
                            let mut v = reading(p);
                            v["amps"] = json!(a);
                            v
                        }
                        Err(e) => json!({"amps": a, "error": e}),
                    })
                    .collect();
                json!({"vin": k.vin, "points": points})
            })
            .collect();
        Ok(obj(json!({"load": r.load, "curves": curves})))
    }

    /// `supplyplan vin=V1:9,12,24 [load=] [full=] [step=] [limit=] [short=] [nominal=] [volts=] [ripple=] [eff=] [overshoot=] [jump=] [back=]`.
    pub fn supplyplan(&mut self, args: &[String]) -> Res {
        let (pos, kv) = options(args);
        let usage = "supplyplan vin=V1:9,12,24 [load=I1] [full=2] [step=50n] [limit=20m] [short=1|0] [nominal=5] [volts=3] [ripple=1] [eff=80] [overshoot=5] [jump=5] [back=500u]";
        let (input, volts) = opt(&kv, "vin").and_then(|t| t.split_once(':')).filter(|_| pos.is_empty()).ok_or(usage)?;
        let volts: Vec<f64> = volts.split(',').map(|x| number(x.trim(), "vin")).collect::<Result<_, _>>()?;
        let may = |key: &str| opt(&kv, key).map(|s| number(s, key)).transpose();
        let d = PlanLimits::default();
        let limits = PlanLimits {
            nominal: may("nominal")?,
            volts_pct: may("volts")?.unwrap_or(d.volts_pct),
            ripple_pct: may("ripple")?.unwrap_or(d.ripple_pct),
            efficiency_pct: may("eff")?,
            overshoot_pct: may("overshoot")?.unwrap_or(d.overshoot_pct),
            step_pct: may("jump")?.unwrap_or(d.step_pct),
            recovery: may("back")?.unwrap_or(d.recovery),
        };
        let base = SettleSettings {
            tstep: may("step")?.filter(|v| *v > 0.0).unwrap_or(50e-9),
            limit: may("limit")?.filter(|v| *v > 0.0).unwrap_or(20e-3),
            loads: opt(&kv, "load").map(|l| vec![l.to_string()]).unwrap_or_default(),
            ..Default::default()
        };
        let s = PlanSettings { base, input: input.to_string(), volts, full: may("full")?, short: opt(&kv, "short") != Some("0"), short_for: 200e-6 };
        let r = supply_plan(&self.circuit()?, &s, None).map_err(|e| e.to_string())?;
        let rows: Vec<Value> = r
            .table(&limits)
            .iter()
            .map(|row| {
                let cells: Vec<Value> = row.cells.iter().map(|c| c.as_ref().map_or(Value::Null, |c| json!({"value": c.value, "unit": c.unit, "pass": c.pass, "at": c.at}))).collect();
                json!({"test": row.test.key(), "limit": row.limit, "cells": cells})
            })
            .collect();
        let errors: Vec<Value> = r.runs.iter().flat_map(|x| x.errors.iter().map(|(t, e)| json!({"vin": x.vin, "from": t.key(), "error": e}))).collect();
        Ok(obj(json!({"load": r.load, "net": r.net, "full_a": r.full, "nominal_v": r.nominal(&limits), "vin": s.volts, "tests": rows, "failures": r.failures(&limits), "errors": errors})))
    }

    /// `soa [temp=27]`: of the last `tran`.
    pub fn soa(&mut self, args: &[String]) -> Res {
        let (_, kv) = options(args);
        let temp = opt(&kv, "temp").map(|t| number(t, "temp")).transpose()?.or(self.asbuilt.room_c).unwrap_or(sim_core::T_NOM_C);
        let tr = self.last_tran.as_ref().ok_or("soa: run 'tran' first (its waveforms are checked)")?;
        let r = sim_core::soa::soa_check(&self.sch, &self.circuit()?, tr, temp);
        let parts: Vec<Value> = r
            .parts
            .iter()
            .map(|p| {
                let worst = p.worst.map(|w| json!({"from_s": w.from, "to_s": w.to, "at_s": w.at, "v": w.v, "a": w.i, "allowed_s": w.allowed}));
                json!({"part": p.refdes, "what": p.what, "used": p.used(), "ok": p.used() <= 1.0, "worst": worst, "message": p.message(), "graph": p.rating.from})
            })
            .collect();
        Ok(obj(json!({"temp_c": temp, "parts": parts, "without": r.without, "hint": sim_core::soa::SOA_HINT})))
    }

    /// `loopsw PART [from=NET] [load=I1] [step=50n] [limit=50m] [fmin=] [fmax=] [points=30] [level=0.5]`: the loop gain of a supply while it
    /// switches (`sim_core::fra`).
    pub fn loopsw(&mut self, args: &[String]) -> Res {
        let (pos, kv) = options(args);
        let usage = "loopsw PART [from=NET] [load=I1] [step=50n] [limit=50m] [fmin=1k] [fmax=100k] [points=30] [level=0.5]   (PART: the resistor from the output to FB; level: the signal in % of the output voltage)";
        let c = self.circuit()?;
        let part = match pos.as_slice() {
            [p] => p.clone(),
            [] => sim_core::fra::cut_candidates(&c).into_iter().next().ok_or(usage)?,
            _ => return Err(usage.into()),
        };
        let may = |key: &str| opt(&kv, key).map(|s| number(s, key).ok().filter(|v| *v > 0.0).ok_or_else(|| format!("{key}={s}: a number above 0"))).transpose();
        let s = sim_core::fra::FraSettings {
            base: SettleSettings {
                tstep: may("step")?.unwrap_or(50e-9),
                limit: may("limit")?.unwrap_or(50e-3),
                loads: opt(&kv, "load").map(|l| vec![l.to_string()]).unwrap_or_default(),
                ..Default::default()
            },
            dir: sim_core::BreakDirection::from_net(&c, &part, opt(&kv, "from").unwrap_or(""))?,
            part,
            fmin: may("fmin")?,
            fmax: may("fmax")?,
            points: may("points")?.map_or(30, |v| v as usize),
            level: may("level")?.unwrap_or(0.5) / 100.0,
        };
        let r = sim_core::fra::loop_gain_switching(&c, &s, None).map_err(|e| e.to_string())?;
        let (db, ph) = (r.db(), r.phase_deg());
        let m = sim_core::loop_margins(&r.freq, &db, &ph);
        let points: Vec<Value> = (0..r.freq.len()).map(|k| json!({"hz": r.freq[k], "db": db[k], "phase_deg": ph[k], "spread_pct": 100.0 * r.spread[k]})).collect();
        Ok(obj(json!({
            "part": r.element, "signal_goes_from": r.from_net, "signal_goes_to": r.to_net, "switching_hz": (r.fsw > 0.0).then_some(r.fsw), "volts": r.volts, "signal_v_rms": r.signal, "solved_s": r.solved,
            "gain_crossover_hz": m.as_ref().and_then(|m| m.gain_crossover), "phase_margin_deg": m.as_ref().and_then(|m| m.phase_margin.filter(|_| m.gain_crossover.is_some())),
            "phase_crossover_hz": m.as_ref().and_then(|m| m.phase_crossover), "gain_margin_db": m.as_ref().and_then(|m| m.gain_margin.filter(|_| m.phase_crossover.is_some())),
            "points": points, "points_left_out": r.left_out, "warnings": r.warnings,
        })))
    }
}
