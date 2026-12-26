//! Several analyses one after another, for the report ("まとめて回す" in its window): which ones make sense for this circuit, which have
//! no result or an old one, and the queue that starts the next when the one before is done.

use super::*;

/// How an analysis stands for the report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunState {
    /// Never run on this circuit.
    Missing,
    /// Run before the circuit was changed.
    Old,
    Done,
}

/// An analysis the report can have run.
#[derive(Clone, Debug)]
pub(crate) struct BatchItem {
    pub key: &'static str,
    pub title: &'static str,
    pub state: RunState,
    /// It takes long, or only some designs need it: not ticked by itself.
    pub heavy: bool,
}

/// What is left to run.
#[derive(Default)]
pub(crate) struct Batch {
    todo: std::collections::VecDeque<&'static str>,
    pub(crate) total: usize,
}

impl Batch {
    /// How many have been started, while some are left or running.
    pub(crate) fn started(&self) -> usize {
        self.total - self.todo.len()
    }
}

/// In the order they are run: what an analysis reads from another comes after it (the SOA and the supply's noise read the transient
/// run, which "電源の効率と損失" replaces with its own last periods).
const ORDER: &[(&str, bool)] = &[
    ("dc", false),
    ("selfheat", false),
    ("budget", false),
    ("misuse", false),
    ("inrush", false),
    ("battery", false),
    ("ac", false),
    ("loopgain", true),
    ("psrr", false),
    ("cmrr", false),
    ("polezero", false),
    ("impedance", false),
    ("noise", false),
    ("sweep", false),
    ("param", false),
    ("rootlocus", false),
    ("mc", false),
    ("sens", false),
    ("antires", false),
    ("supplyplan", true),
    ("settle", true),
    ("tran", false),
    ("soa", false),
    ("supplynoise", false),
    ("filterres", false),
    ("leak", true),
    ("fault", true),
];

impl SchEditor {
    /// How the analysis `key` stands for the circuit `now` (`circuit_key`).
    pub(super) fn run_state(&self, key: &str, now: u64) -> RunState {
        if let Some((_, made)) = self.ac_kept.get(key) {
            return if made.circuit == now { RunState::Done } else { RunState::Old };
        }
        let has = match key {
            "mc" => self.mc.is_some(),
            "sens" => self.sens.is_some(),
            k => self.analysis_has_result(k),
        };
        // (the loop gain, the PSRR ... are shown by the AC viewer)
        let mark = if AC_KINDS.contains(&key) { "ac" } else { key };
        match self.made.get(mark).filter(|_| has) {
            None => RunState::Missing,
            Some(m) if m.circuit == now => RunState::Done,
            Some(_) => RunState::Old,
        }
    }

    /// The analyses to offer: the ones that fit the circuit as it is, and any that was run before (its boxes are filled in).
    pub(crate) fn batch_items(&self) -> Vec<BatchItem> {
        if self.sch.components.is_empty() {
            return vec![];
        }
        let (flat, now) = (self.sch.flat(), self.circuit_key());
        let any = |f: &dyn Fn(&sch_core::Component) -> bool| flat.components.iter().any(f);
        // a supply: a source with a plain voltage, not a signal
        let source = any(&|c| c.kind == Kind::VSource && c.value.split_whitespace().find(|w| !w.eq_ignore_ascii_case("DC")).and_then(parse_value).is_some_and(|v| v != 0.0));
        let ac_source = any(&|c| matches!(c.kind, Kind::VSource | Kind::ISource) && c.value.split_whitespace().any(|w| w.eq_ignore_ascii_case("AC")));
        let converter = sim_core::fra::has_switching_supply(&self.sch);
        let transistor = any(&|c| c.kind == Kind::Npn || (c.kind == Kind::Custom && c.refdes.starts_with('Q')));
        let fits = |key: &str| match key {
            "dc" | "selfheat" => true,
            "tran" => self.tran_times().is_some(),
            "budget" | "misuse" | "inrush" => source,
            "battery" => !sim_core::battery::batteries(&flat).is_empty(),
            "ac" => ac_source,
            "loopgain" | "settle" | "supplyplan" => converter,
            "soa" | "leak" => transistor,
            "antires" => flat.components.iter().filter(|c| c.kind == Kind::Capacitor).count() > 1,
            "filterres" => !sim_core::filterres::find_filters(&self.sch).is_empty(),
            "fault" => true,
            // the others need a net or a part to be named first
            _ => false,
        };
        let title = |key: &str| match key {
            "mc" => i18n::tr("ばらつき"),
            "sens" => i18n::tr("感度"),
            k => panel::analysis_sections().iter().find(|s| s.0 == k).map_or("", |s| i18n::tr(s.1).split(" (").next().unwrap_or_default()),
        };
        ORDER
            .iter()
            .filter_map(|(key, heavy)| {
                let state = self.run_state(key, now);
                (state != RunState::Missing || fits(key)).then(|| BatchItem { key, title: title(key), state, heavy: *heavy })
            })
            .collect()
    }

    /// Queues the analyses `keys` (in the order they have to be run); `poll_batch` starts them.
    pub(crate) fn start_batch(&mut self, keys: &std::collections::BTreeSet<&'static str>) {
        self.batch.todo = ORDER.iter().map(|o| o.0).filter(|k| keys.contains(k)).collect();
        self.batch.total = self.batch.todo.len();
    }

    /// Whether the queue is still at work.
    pub(crate) fn batch_busy(&self) -> bool {
        self.batch.total > 0
    }

    pub(super) fn stop_batch(&mut self) {
        self.batch = Batch::default();
    }

    /// Starts the next analysis when nothing runs (every frame). Returns true in the frame the last one has come in.
    pub(crate) fn poll_batch(&mut self, ctx: &egui::Context) -> bool {
        if !self.batch_busy() || self.running().is_some() {
            return false;
        }
        ctx.request_repaint();
        match self.batch.todo.pop_front() {
            Some(key) => {
                self.start_analysis(key);
                false
            }
            None => {
                self.status = i18n::trf!("解析を {} 件回しました", self.batch.total);
                self.batch = Batch::default();
                true
            }
        }
    }

    /// Every queued analysis at once, on this thread's time (the command line).
    pub(crate) fn finish_batch(&mut self) {
        let ctx = egui::Context::default();
        while self.batch_busy() {
            self.poll_jobs(&ctx);
            self.poll_batch(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn start_analysis(&mut self, key: &'static str) {
        match key {
            "dc" => self.run_dc(),
            "selfheat" => {
                let v = self.run_self_heat();
                self.heat.view = Some(v);
            }
            "budget" => self.run_budget(),
            "misuse" => self.start_misuse(),
            "inrush" => self.start_inrush(),
            "battery" => self.start_battery(),
            "ac" => self.start_ac(),
            "loopgain" => self.run_loop(),
            "psrr" => self.run_psrr(),
            "cmrr" => self.run_cmrr(),
            "polezero" => self.run_pz(),
            "impedance" => self.run_z(),
            "noise" => self.start_noise(),
            "sweep" if self.sweep.as_ref().is_some_and(|s| s.temp) => self.start_temp_sweep(),
            "sweep" => self.start_sweep(),
            "param" => self.start_param(),
            "rootlocus" => self.run_locus(),
            "mc" => self.start_mc(),
            "sens" => self.run_sens(),
            "antires" => self.run_antires(None),
            "supplyplan" => self.run_supply_plan(true),
            "settle" => self.run_settle(true),
            // (asked for with the others: no second question about a long one)
            "tran" => self.start_tran_as(tran_estimate::TranStart::All),
            "soa" => self.run_soa(),
            "supplynoise" => self.run_supply_noise(),
            "filterres" => self.run_filter_res(),
            "leak" => self.start_leak(),
            "fault" => self.start_fault_scan(),
            _ => {}
        }
    }
}

/// The analyses that share the AC viewer: one is on the screen at a time.
const AC_KINDS: [&str; 5] = ["ac", "loopgain", "polezero", "psrr", "cmrr"];

impl AcView {
    /// Which analysis it is.
    pub(super) fn kind(&self) -> &'static str {
        match (self.loop_run, self.pz_run, self.psrr_run, self.cmrr_run) {
            (true, ..) => "loopgain",
            (_, true, ..) => "polezero",
            (_, _, true, _) => "psrr",
            (.., true) => "cmrr",
            _ => "ac",
        }
    }
}

impl SchEditor {
    /// Puts a result into the AC viewer. The one of another kind that was there is kept for the report.
    pub(super) fn show_ac(&mut self, v: AcView) {
        let kind = v.kind();
        if let (Some(old), Some(made)) = (self.ac.take(), self.made.get("ac"))
            && old.kind() != kind
        {
            self.ac_kept.insert(old.kind(), (old, made.clone()));
        }
        self.ac_kept.remove(kind);
        self.ac = Some(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(name: &str) -> SchEditor {
        let mut e = SchEditor::default();
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples").join(name));
        e
    }

    #[test]
    fn what_fits_the_circuit_is_offered_and_run_in_order() {
        let mut e = open("rc_lowpass_measured.schjson");
        let keys = |e: &SchEditor| e.batch_items().iter().map(|i| i.key).collect::<Vec<_>>();
        let k = keys(&e);
        assert!(k.contains(&"ac") && k.contains(&"tran") && !k.contains(&"battery") && !k.contains(&"inrush") && !k.contains(&"supplyplan") && !k.contains(&"noise"), "{k:?}");
        e.start_batch(&["tran", "dc", "ac"].into());
        assert!(e.batch_busy());
        e.finish_batch();
        assert!(e.dc.is_some() && e.tran.is_some() && e.ac.is_some() && !e.batch_busy());
        let state = |e: &SchEditor, k: &str| e.batch_items().iter().find(|i| i.key == k).unwrap().state;
        assert_eq!((state(&e, "dc"), state(&e, "fault")), (RunState::Done, RunState::Missing));
        e.sch.components.iter_mut().find(|c| c.refdes == "R1").unwrap().value = "2k".into();
        assert_eq!(state(&e, "dc"), RunState::Old);
    }

    #[test]
    fn the_ac_analysis_stays_in_the_report_beside_the_loop_gain() {
        let mut e = open("loop_cap_load.schjson");
        e.sch.components.iter_mut().find(|c| c.refdes == "V1").unwrap().value = "9 AC 1".into();
        e.run_ac();
        e.set_loop_settings("R3", "");
        e.run_loop();
        let v = e.report_sections();
        assert!(v.iter().any(|s| s.key == "ac") && v.iter().any(|s| s.key == "loopgain") && v.iter().all(|s| !s.stale));
        // the results of a file that was open before are not this one's
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/rc_lowpass_measured.schjson"));
        assert!(e.report_sections().iter().all(|s| s.key != "ac" && s.key != "loopgain"));
    }
}
