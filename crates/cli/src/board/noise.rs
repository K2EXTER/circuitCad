//! `board noisemap`: the board's magnetic noise map (`pcb_core::noisemap`) from the last transient run's currents, or with `field=e` its
//! electric one (`pcb_core::efield`) from the nets' voltages.

use super::*;

impl Session {
    pub(super) fn board_noisemap(&mut self, rest: &[String]) -> Res {
        let usage = "board noisemap [field=h|e] [band=150k-30M] [h=3] [bottom] [cell=MM] [from=0.5] [limit=dB] [map=file.csv]   (field=e: the electric field of the copper whose voltage swings, from each net's voltage in the last 'tran' run: the copper is cut into patches and their charges solved with every other copper at 0 V (a ground pour shields, FR-4 between the layers), in dBµV/m; answers the nets by their field with their copper area (copper_mm2) and band RMS voltage, and couplings: the capacitance from each swinging net to each quiet net (pF) and the noise current it drives into it (amps_rms). field=h (the default): the magnetic field the switching currents make near the board, from the last 'tran' run (run one first, long enough for some periods): each part's current into each net runs along the copper from the net's supply pad; a pour of another net on another layer carries the return right under a track, and round a slit (a cut in it) when the track crosses one. band = the frequencies (Hz), h = height over the face (mm), bottom = under the board, from = the part of the run used (0.5 = the second half, past the start-up). Answers the strongest field (dBµA/m) and where, the nets by their own field with how far it reaches (range_mm: the farthest the field is at limit= dBµA/m or over from their copper; 20 dB under the strongest by default, give the same limit= to compare layouts; area_mm2: the board's area at it or over), the tracks crossing a slit and the way round, and the quiet nets (sense, analog, FB, REF) and the field over them; map= writes the map (x, y, dB))";
        let (pos, kv) = options(rest);
        let Some(tr) = self.last_tran.clone() else { return Err(format!("no transient run yet: run 'tran' first (the map takes the currents from it)\n{usage}")) };
        let num = |k: &str, d: f64| opt(&kv, k).map_or(Ok(d), |s| sim_core::parse_value(s).filter(|x| x.is_finite() && *x >= 0.0).ok_or_else(|| format!("{k}={s} is not a number\n{usage}")));
        let mut spec = pcb_core::noisemap::NoiseSpec { height_mm: num("h", 3.0)?, cell_mm: num("cell", 0.0)?, bottom: pos.iter().any(|w| w.eq_ignore_ascii_case("bottom")), ..Default::default() };
        if let Some(b) = opt(&kv, "band") {
            let (lo, hi) = b.split_once('-').ok_or_else(|| format!("band={b}: write LOW-HIGH in Hz (150k-30M)\n{usage}"))?;
            let (lo, hi) = (sim_core::parse_value(lo.trim()), sim_core::parse_value(hi.trim()));
            match (lo, hi) {
                (Some(lo), Some(hi)) if lo > 0.0 && hi > lo => (spec.f_lo, spec.f_hi) = (lo, hi),
                _ => return Err(format!("band={b}: write LOW-HIGH in Hz, the low one first (150k-30M)\n{usage}")),
            }
        }
        let from = num("from", 0.5)?;
        if let Some(l) = opt(&kv, "limit") {
            spec.limit_db = Some(l.parse::<f64>().map_err(|_| format!("limit={l} is a level in dBµA/m (120 = 1 A/m)\n{usage}"))?);
        }
        let c = self.circuit()?;
        let board = self.board.as_ref().ok_or("no board: make one first (board new / board import / board open)")?;
        let r1 = |v: f64| (v * 10.0).round() / 10.0;
        let write_map = |db: &[f64], w: usize, x0: f64, y0: f64, d: f64, unit: &str| -> Result<(), String> {
            if let Some(f) = opt(&kv, "map") {
                let mut s = format!("x_mm,y_mm,{unit}\n");
                for (c, v) in db.iter().enumerate() {
                    if v.is_finite() {
                        s += &format!("{:.2},{:.2},{:.1}\n", x0 + ((c % w) as f64 + 0.5) * d, y0 + ((c / w) as f64 + 0.5) * d, v);
                    }
                }
                std::fs::write(f, s).map_err(|e| format!("{f}: {e}"))?;
            }
            Ok(())
        };
        match opt(&kv, "field").map(|f| f.to_ascii_lowercase()) {
            None => {}
            Some(f) if f == "h" || f == "magnetic" => {}
            Some(f) if f == "e" || f == "electric" => {
                let (dt, nets) = sim_core::net_voltages_tran(&c, &tr, from, 0);
                let input = pcb_core::efield::EInput { dt, nets: nets.into_iter().map(|(net, v)| pcb_core::efield::NetVoltage { net, v }).collect() };
                let m = pcb_core::efield::efield_map(board, &input, &spec)?;
                write_map(&m.db, m.w, m.x0, m.y0, m.d, "dBuV_per_m")?;
                return Ok(obj(json!({
                    "field": "electric",
                    "max_dbuv_m": r1(m.max_db),
                    "at": [r1(m.at.x), r1(m.at.y)],
                    "limit_dbuv_m": r1(m.limit_db),
                    "area_mm2": r1(m.area_mm2),
                    "cell_mm": m.d,
                    "patches": m.patches,
                    "patch_mm": (m.patch_mm * 100.0).round() / 100.0,
                    "bins": m.freqs.len(),
                    "nets": m.sources.iter().map(|s| json!({"net": s.net, "peak_dbuv_m": r1(s.peak_db), "at": [r1(s.at.x), r1(s.at.y)], "range_mm": r1(s.range_mm), "volts_rms": (s.volts * 1000.0).round() / 1000.0, "copper_mm2": r1(s.copper_mm2), "hint": s.hint})).collect::<Vec<_>>(),
                    "couplings": m.couplings.iter().map(|c| json!({"from": c.from, "to": c.to, "pf": (c.pf * 1000.0).round() / 1000.0, "amps_rms": c.amps, "at": [r1(c.at.x), r1(c.at.y)], "hint": c.hint})).collect::<Vec<_>>(),
                })));
            }
            Some(f) => return Err(format!("field={f}: h (magnetic) or e (electric)\n{usage}")),
        }
        let (dt, parts) = sim_core::part_net_currents_tran(&c, &tr, from, 0);
        let input = pcb_core::noisemap::NoiseInput { dt, parts: parts.into_iter().map(|(refdes, net, i)| pcb_core::noisemap::PartCurrent { refdes, net, i }).collect() };
        let m = pcb_core::noisemap::noise_map(board, &input, &spec)?;
        write_map(&m.db, m.w, m.x0, m.y0, m.d, "dBuA_per_m")?;
        Ok(obj(json!({
            "field": "magnetic",
            "max_dbua_m": r1(m.max_db),
            "at": [r1(m.at.x), r1(m.at.y)],
            "limit_dbua_m": r1(m.limit_db),
            "area_mm2": r1(m.area_mm2),
            "cell_mm": m.d,
            "freqs_hz": [m.freqs.iter().cloned().fold(f64::INFINITY, f64::min), m.freqs.iter().cloned().fold(0.0, f64::max)],
            "bins": m.freqs.len(),
            "nets": m.sources.iter().map(|s| json!({"net": s.net, "peak_dbua_m": r1(s.peak_db), "at": [r1(s.at.x), r1(s.at.y)], "range_mm": r1(s.range_mm), "amps_rms": (s.amps * 1e4).round() / 1e4, "length_mm": r1(s.length_mm), "pour_mm2": r1(s.pour_mm2), "over_plane": (s.over_plane * 100.0).round() / 100.0, "hint": s.hint})).collect::<Vec<_>>(),
            "slits": m.slits.iter().map(|s| json!({"net": s.net, "at": [r1(s.at.x), r1(s.at.y)], "gap_mm": r1(s.gap_mm), "detour_mm": s.detour_mm.map(r1)})).collect::<Vec<_>>(),
            "quiet_nets": m.victims.iter().map(|v| json!({"net": v.net, "dbua_m": r1(v.db), "at": [r1(v.at.x), r1(v.at.y)], "below_peak_db": r1(v.below_peak_db)})).collect::<Vec<_>>(),
        })))
    }
}
