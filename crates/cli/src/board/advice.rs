//! `board advice`: what makes noise and what cracks, from the shapes of the board (`pcb_core::advice`).

use super::*;
use pcb_core::advice::{check, AdviceSettings};

impl Session {
    pub(super) fn board_advice(&mut self, rest: &[String]) -> Res {
        let usage = "board advice [topic=emc|crack] [vcut=1|0]   (vcut=0: the board is milled out, not broken along V grooves)";
        let (pos, kv) = options(rest);
        let topic = opt(&kv, "topic");
        if !pos.is_empty() || topic.is_some_and(|t| !matches!(t, "emc" | "crack")) {
            return Err(usage.into());
        }
        let board = self.board.as_ref().ok_or("no board: make one first (board new / board import / board open)")?;
        let s = AdviceSettings { v_cut: opt(&kv, "vcut") != Some("0") };
        let r2 = |v: f64| (v * 100.0).round() / 100.0;
        let found: Vec<Value> = check(board, &s)
            .into_iter()
            .filter(|a| topic.is_none_or(|t| t == a.topic.key()))
            .map(|a| json!({"topic": a.topic.key(), "kind": a.kind, "what": a.what, "why": a.why, "fix": a.fix, "at": [r2(a.at.x), r2(a.at.y)]}))
            .collect();
        Ok(obj(json!({"findings": found, "note": "none of these stops an order: they are what goes wrong later, in the field or at an EMC test"})))
    }
}
