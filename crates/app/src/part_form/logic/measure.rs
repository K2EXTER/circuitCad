//! M3: the logic model made from the expressions, run and compared with them: the inputs stepped through their combinations (a
//! flip-flop's clock rising in the middle of each step), the outputs read as High or Low against the expressions, and the time from
//! an input or a clock to an output against the delay typed in.

use super::super::measure_model::CompareRow;
use super::*;
use sim_core::{Circuit, Element, TranSettings, Waveform};

/// The most steps run (the combinations of up to 6 inputs, all of them).
const STEPS: usize = 64;
const VCC: f64 = 5.0;

impl Logic {
    /// Whether an asynchronous input is acting.
    fn acts(pin: Option<(usize, bool)>, v: &[bool]) -> bool {
        pin.is_some_and(|(i, low)| v[i] != low)
    }

    /// The inputs of each step (the clocks low), and whether these are all the combinations there are.
    fn steps(&self) -> (Vec<Vec<bool>>, bool) {
        let clocks: Vec<usize> = self.outputs.iter().filter_map(|o| o.clock).collect();
        let data: Vec<usize> = (0..self.inputs.len()).filter(|i| !clocks.contains(i)).collect();
        if clocks.is_empty() && data.len() <= 6 {
            let all = (0..1usize << data.len()).map(|a| (0..data.len()).map(|k| a >> k & 1 == 1).collect()).collect();
            return (all, true);
        }
        // a fixed shuffled sequence; a clear or a set acts in the first step and then one step in eight, so that the rest can count
        let mut x = 0x2545_f491_u32;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x >> 8
        };
        let steps = (0..STEPS)
            .map(|s| {
                let mut v = vec![false; self.inputs.len()];
                for &i in &data {
                    v[i] = next() & 1 == 1;
                }
                for o in &self.outputs {
                    for (first, pin) in [(true, o.clear), (false, o.set)] {
                        if let Some((i, low)) = pin {
                            let act = if s == 0 { first } else { next() % 8 == 0 };
                            v[i] = act != low;
                        }
                    }
                }
                v
            })
            .collect();
        (steps, false)
    }

    /// The model `text` (as `subckt` writes it) run: one row for the outputs against the expressions, one per output for its delay.
    pub(in crate::part_form) fn compare(&self, name: &str, text: &str, delay_ns: f64) -> Result<Vec<CompareRow>, String> {
        let (steps, all) = self.steps();
        let td = delay_ns * 1e-9;
        // a step long enough for a clock's edge and two delays after it
        let slot = (10.0 * td).max(40e-9);
        let edge = slot / 1000.0;
        let mut c = Circuit::new();
        let nodes: Vec<usize> = self.inputs.iter().chain(self.outputs.iter().map(|o| &o.name)).map(|n| c.node(&n.to_ascii_lowercase())).collect();
        let vcc = c.node("vcc_pin");
        let mut pins = nodes.clone();
        pins.extend([0, vcc]);
        sim_core::add_subckt_instance(&mut c, "U1", name, text, &pins)?;
        c.add(Element::vdc("VCC_SUPPLY", vcc, 0, VCC));
        let volts = |b: bool| if b { VCC } else { 0.0 };
        let is_clock = |i: usize| self.outputs.iter().any(|o| o.clock == Some(i));
        for (i, n) in self.inputs.iter().enumerate() {
            let mut pts = vec![(0.0, if is_clock(i) { 0.0 } else { volts(steps[0][i]) })];
            for (s, v) in steps.iter().enumerate() {
                let t = s as f64 * slot;
                if is_clock(i) {
                    // (down again just before the next step, so that the inputs change with the clock low)
                    pts.extend([(t + slot / 2.0, 0.0), (t + slot / 2.0 + edge, VCC), (t + slot - 2.0 * edge, VCC), (t + slot - edge, 0.0)]);
                } else if s > 0 && v[i] != steps[s - 1][i] {
                    pts.extend([(t, volts(steps[s - 1][i])), (t + edge, volts(v[i]))]);
                }
            }
            c.add(Element::VSource { name: format!("V{n}"), p: nodes[i], n: 0, wave: Waveform::Pwl(pts), ac: None });
        }
        for (o, n) in self.outputs.iter().zip(&nodes[self.inputs.len()..]) {
            c.add(Element::Resistor { name: format!("R{}", o.name), a: *n, b: 0, r: 100e3 });
        }
        let r = sim_core::transient(&c, &TranSettings { tstop: steps.len() as f64 * slot, tstep: slot / 200.0, uic: false }).map_err(|e| e.to_string())?;
        let waves: Vec<&[f64]> = self
            .outputs
            .iter()
            .map(|o| r.signal(&format!("V({})", o.name.to_ascii_lowercase())).map(|s| s.values.as_slice()).ok_or_else(|| i18n::trf!("出力 {} の波形がありません", o.name)))
            .collect::<Result<_, _>>()?;
        let high = |o: usize, t: f64| waves[o][r.time.partition_point(|x| *x < t).min(r.time.len() - 1)] > VCC / 2.0;
        // the flip-flops' state as the expressions have it; at power-on it is whatever the model starts in
        let regs: Vec<usize> = (0..self.outputs.len()).filter(|&k| self.outputs[k].clock.is_some()).collect();
        let mut state: Vec<bool> = regs.iter().map(|&k| high(k, slot * 0.45)).collect();
        let (mut right, mut checked, mut wrong) = (0, 0, None);
        for (s, ins) in steps.iter().enumerate() {
            let vars = |clock: bool, state: &[bool]| -> Vec<bool> { ins.iter().enumerate().map(|(i, b)| if is_clock(i) { clock } else { *b }).chain(state.iter().copied()).collect() };
            for (clocked, at) in [(false, 0.45), (true, 0.95)] {
                if clocked && regs.is_empty() {
                    continue;
                }
                // the flip-flops: set and clear first, then the value from before the clock's edge
                let before = vars(false, &state);
                let next: Vec<bool> = regs
                    .iter()
                    .zip(&state)
                    .map(|(&k, &old)| {
                        let o = &self.outputs[k];
                        match (Self::acts(o.set, &before), Self::acts(o.clear, &before)) {
                            (true, true) => old,
                            (true, false) => true,
                            (false, true) => false,
                            _ if clocked => o.ex.eval(&before),
                            _ => old,
                        }
                    })
                    .collect();
                state = next;
                let v = vars(clocked, &state);
                let want: Vec<bool> = self.outputs.iter().enumerate().map(|(k, o)| regs.iter().position(|&x| x == k).map_or_else(|| o.ex.eval(&v), |q| state[q])).collect();
                checked += 1;
                match (0..want.len()).find(|&k| high(k, (s as f64 + at) * slot) != want[k]) {
                    None => right += 1,
                    Some(k) => {
                        wrong.get_or_insert_with(|| {
                            let ins: Vec<String> = self.inputs.iter().zip(&v).map(|(n, b)| format!("{n}={}", u8::from(*b))).collect();
                            i18n::trf!("最初の違い: {} で {} は {} のはず", ins.join(" "), self.outputs[k].name, u8::from(want[k]))
                        });
                    }
                }
            }
        }
        let mut how = if all { i18n::trf!("入力の組み合わせ {} 通り全部", steps.len()) } else { i18n::trf!("入力を {} 回変えて", steps.len()) };
        if !regs.is_empty() {
            how += i18n::tr("、クロックの立ち上がりの前と後");
        }
        if let Some(w) = wrong {
            how += &format!("。{w}");
        }
        let mut rows = vec![CompareRow { item: "式と合う出力".into(), datasheet: checked as f64, model: right as f64, unit: " 回", condition: how }];
        if delay_ns <= 0.0 {
            return Ok(rows);
        }
        for (k, o) in self.outputs.iter().enumerate() {
            // (an output that reads a flip-flop waits for two delays)
            if o.clock.is_none() && o.reads.iter().any(|i| *i >= self.inputs.len()) {
                continue;
            }
            let mut d: Vec<f64> = (1..r.time.len())
                .filter(|&j| (waves[k][j - 1] > VCC / 2.0) != (waves[k][j] > VCC / 2.0))
                .map(|j| {
                    let (v0, v1) = (waves[k][j - 1], waves[k][j]);
                    let t = r.time[j - 1] + (VCC / 2.0 - v0) / (v1 - v0) * (r.time[j] - r.time[j - 1]);
                    // from the last moment something changed: the start of the step, or its middle (the clock)
                    t - (t / (slot / 2.0)).floor() * slot / 2.0 - edge / 2.0
                })
                .collect();
            d.sort_by(f64::total_cmp);
            if let Some(v) = d.get(d.len() / 2) {
                let from = o.clock.map_or_else(|| i18n::tr("入力").to_string(), |i| self.inputs[i].clone());
                rows.push(CompareRow { item: i18n::trf!("遅延 ({} → {})", from, o.name), datasheet: td, model: *v, unit: "s", condition: i18n::trf!("電源 {} V、電源の半分を横切る時刻の差、{} 回のまん中の値", VCC, d.len()) });
            }
        }
        Ok(rows)
    }
}

impl PartForm {
    /// The model in ② as the box made it, run against the box's expressions.
    pub(in crate::part_form) fn logic_measure(&mut self) {
        let name = self.name.trim().replace(' ', "_");
        self.logic_measured = Some(self.logic.read().and_then(|g| {
            let text = g.subckt(&name, self.logic.delay_ns);
            if self.sim_text != text {
                return Err(i18n::tr("欄とモデルが違います。先に「ピンとモデルを作る」を押してください").to_string());
            }
            g.compare(&name, &text, self.logic.delay_ns)
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compared(ins: &str, outs: &str) -> Vec<CompareRow> {
        let g = LogicInput { inputs: ins.into(), outputs: outs.into(), ..Default::default() }.read().unwrap();
        g.compare("X", &g.subckt("X", 10.0), 10.0).unwrap()
    }

    #[test]
    fn a_made_logic_model_follows_its_expressions_and_its_delay() {
        for (ins, outs, checked, rows) in [
            ("A B", "S = A ^ B\nC = A & B", 4.0, 3),
            ("A B C D E F G H", "Y = (A | B) & (C | D) & !(E & F & G & H)", 64.0, 2),
            // a counter with a clear, an output that reads its bits, and a flip-flop with a set of its own
            ("CLK RST PRE", "Q0 = !Q0 @ CLK clear !RST\nQ1 = Q1 ^ Q0 @ CLK clear !RST\nT = Q0 & Q1\nQ2 = Q1 @ CLK set PRE", 128.0, 4),
        ] {
            let r = compared(ins, outs);
            assert_eq!((r[0].datasheet, r[0].model), (checked, checked), "{outs}: {r:?}");
            assert_eq!(r.len(), rows, "{r:?}");
            assert!(r[1..].iter().all(|x| (x.model / x.datasheet - 1.0).abs() < 0.05), "{r:?}");
        }
    }

    #[test]
    fn a_wrong_model_is_told_with_the_inputs_it_is_wrong_at() {
        let read = |o: &str| LogicInput { inputs: "A B".into(), outputs: o.into(), ..Default::default() }.read().unwrap();
        let r = read("Y = A & B").compare("X", &read("Y = A | B").subckt("X", 10.0), 10.0).unwrap();
        assert_eq!((r[0].datasheet, r[0].model), (4.0, 2.0));
        assert!(r[0].condition.contains("A=1 B=0") && r[0].condition.contains('Y'), "{}", r[0].condition);
    }
}
