//! `board noisemap`: the board's magnetic noise map (`pcb_core::noisemap`) from the last transient run's currents.

use super::*;

impl Session {
    pub(super) fn board_noisemap(&mut self, rest: &[String]) -> Res {
        let usage = "board noisemap [band=150k-30M] [h=3] [bottom] [cell=MM] [from=0.5] [limit=dB] [map=file.csv]   (the magnetic field the switching currents make near the board, from the last 'tran' run (run one first, long enough for some periods): each part's current into each net runs along the copper from the net's supply pad; a pour of another net on another layer carries the return right under a track, and round a slit (a cut in it) when the track crosses one. band = the frequencies (Hz), h = height over the face (mm), bottom = under the board, from = the part of the run used (0.5 = the second half, past the start-up). Answers the strongest field (dBµA/m) and where, the nets by their own field with how far it reaches (range_mm: the farthest the field is at limit= dBµA/m or over from their copper; 20 dB under the strongest by default, give the same limit= to compare layouts; area_mm2: the board's area at it or over), the tracks crossing a slit and the way round, and the quiet nets (sense, analog, FB, REF) and the field over them; map= writes the map (x, y, dB))";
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
        let (dt, parts) = sim_core::part_net_currents_tran(&c, &tr, from, 0);
        let input = pcb_core::noisemap::NoiseInput { dt, parts: parts.into_iter().map(|(refdes, net, i)| pcb_core::noisemap::PartCurrent { refdes, net, i }).collect() };
        let board = self.board.as_ref().ok_or("no board: make one first (board new / board import / board open)")?;
        let m = pcb_core::noisemap::noise_map(board, &input, &spec)?;
        if let Some(f) = opt(&kv, "map") {
            let mut s = String::from("x_mm,y_mm,dBuA_per_m\n");
            for (c, v) in m.db.iter().enumerate() {
                if v.is_finite() {
                    s += &format!("{:.2},{:.2},{:.1}\n", m.x0 + ((c % m.w) as f64 + 0.5) * m.d, m.y0 + ((c / m.w) as f64 + 0.5) * m.d, v);
                }
            }
            std::fs::write(f, s).map_err(|e| format!("{f}: {e}"))?;
        }
        let r1 = |v: f64| (v * 10.0).round() / 10.0;
        Ok(obj(json!({
            "max_dbua_m": r1(m.max_db),
            "at": [r1(m.at.x), r1(m.at.y)],
            "limit_dbua_m": r1(m.limit_db),
            "area_mm2": r1(m.area_mm2),
            "cell_mm": m.d,
            "freqs_hz": [m.freqs.iter().cloned().fold(f64::INFINITY, f64::min), m.freqs.iter().cloned().fold(0.0, f64::max)],
            "bins": m.freqs.len(),
            "nets": m.sources.iter().map(|s| json!({"net": s.net, "peak_dbua_m": r1(s.peak_db), "at": [r1(s.at.x), r1(s.at.y)], "range_mm": r1(s.range_mm), "amps_rms": (s.amps * 1e4).round() / 1e4, "length_mm": r1(s.length_mm), "over_plane": (s.over_plane * 100.0).round() / 100.0, "hint": s.hint})).collect::<Vec<_>>(),
            "slits": m.slits.iter().map(|s| json!({"net": s.net, "at": [r1(s.at.x), r1(s.at.y)], "gap_mm": r1(s.gap_mm), "detour_mm": s.detour_mm.map(r1)})).collect::<Vec<_>>(),
            "quiet_nets": m.victims.iter().map(|v| json!({"net": v.net, "dbua_m": r1(v.db), "at": [r1(v.at.x), r1(v.at.y)], "below_peak_db": r1(v.below_peak_db)})).collect::<Vec<_>>(),
        })))
    }
}
