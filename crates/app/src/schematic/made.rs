//! What each analysis result was made from: the circuit (as a hash) and the settings it ran with. The report asks it whether a result
//! is still of the circuit as drawn, and writes the conditions beside the numbers. (`report.rs`)

use super::*;
use std::hash::{Hash, Hasher};

/// The circuit and the boxes of the analysis tab when a run started.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Made {
    pub circuit: u64,
    /// "回路の温度", as the runs take it; None when the box does not read.
    pub temp: Option<f64>,
    pub tran: Option<(f64, f64)>,
    pub uic: bool,
    pub tran_heat: bool,
    /// The tolerances (%) of R, C, L and the supplies, as typed.
    pub tol: [String; 4],
}

impl SchEditor {
    /// The circuit as the analyses see it: a sheet being looked at, the title block, the notes and the requirements are not part of it
    /// (unlike `signature`, which the drawing of the voltages needs to change with the sheet shown).
    pub(super) fn circuit_key(&self) -> u64 {
        let mut s = self.sch.clone();
        s.switch_sheet(0);
        (s.title_block, s.notes, s.requirements) = Default::default();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(&s).unwrap_or_default().hash(&mut h);
        for w in &self.wiring {
            format!("{}.{}={}/{}", w.refdes, w.pin, w.ohm, w.henry).hash(&mut h);
        }
        for k in &self.couplings {
            format!("{:?}~{:?}={}", k.a, k.b, k.k).hash(&mut h);
        }
        format!("{:?}", self.bench.cond.active()).hash(&mut h);
        h.finish()
    }

    pub(super) fn made_now(&self) -> Made {
        let m = &self.mc_in;
        Made {
            circuit: self.circuit_key(),
            temp: self.sim_temp().ok(),
            tran: self.tran_times(),
            uic: self.tran_uic,
            tran_heat: self.tran_heat,
            tol: [&m.tol_r, &m.tol_c, &m.tol_l, &m.tol_v].map(|t| t.trim().to_string()),
        }
    }

    /// The result `key` was just stored. A run on another thread is of the circuit it started with, not of the one edited meanwhile.
    pub(super) fn mark_made(&mut self, key: &'static str) {
        let m = self.job_made.clone().unwrap_or_else(|| self.made_now());
        self.made.insert(key, m);
        self.made_count += 1;
    }
}
