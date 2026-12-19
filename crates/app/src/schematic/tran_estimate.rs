//! "長い過渡解析の前の見積もり" (candidate Z7): before a transient run from the screen, how long it may take and how much memory its
//! waveforms need, from the speed of the last run. A run that looks long asks first ("そのまま解く" / "見ている信号だけ残して解く" /
//! "やめる"), and the line under the run button shows the estimate. The transient run records every accepted step of every signal, so
//! the memory is (points) × (signals + the time) × 8 bytes, and the points are the end time over the step, times how many more the last
//! run took (the steps get smaller at the corners of the sources and in fast changes).

use super::*;

/// A run that takes longer than this (seconds) asks before it starts.
const ASK_SECONDS: f64 = 20.0;
/// A run whose waveforms take more than this (bytes) asks before it starts.
const ASK_BYTES: f64 = 500e6;

/// What the last finished run showed: how fast it was, for the next estimate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TranSpeed {
    /// The circuit's nodes and elements (a bigger circuit takes longer a point).
    pub nodes: usize,
    /// Recorded points over the nominal ones (end time / step).
    pub ratio: f64,
    /// Seconds each recorded point took.
    pub secs_per_point: f64,
    /// Signals kept by a run that kept them all.
    pub signals: usize,
}

/// The estimate of one run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TranEstimate {
    pub points: f64,
    pub signals: usize,
    pub bytes: f64,
    /// Unknown before the first run.
    pub secs: Option<f64>,
}

impl TranEstimate {
    /// Long enough to ask first.
    pub fn is_long(&self) -> bool {
        self.secs.is_some_and(|s| s > ASK_SECONDS) || self.bytes > ASK_BYTES
    }

    /// The same run keeping only `signals` signals.
    pub fn keeping(&self, signals: usize) -> TranEstimate {
        TranEstimate { signals, bytes: bytes(self.points, signals), ..*self }
    }

    /// "約 40 秒・約 120 MB" (the time left out before the first run).
    pub fn text(&self) -> String {
        match self.secs {
            Some(s) => i18n::trf!("約 {}・約 {}", secs_text(s), bytes_text(self.bytes)),
            None => i18n::trf!("約 {}", bytes_text(self.bytes)),
        }
    }
}

fn bytes(points: f64, signals: usize) -> f64 {
    points * (signals as f64 + 1.0) * 8.0
}

/// The estimate for a run to `tstop` with the largest step `tstep`, of a circuit of `nodes` nodes and `signals` signals at most.
pub(super) fn estimate(speed: Option<&TranSpeed>, tstop: f64, tstep: f64, nodes: Option<usize>, signals: usize) -> TranEstimate {
    let nominal = (tstop / tstep).max(1.0) + 1.0;
    match speed {
        Some(sp) => {
            // another size of circuit: the time a point and the signals scale with it
            let scale = match nodes {
                Some(n) if sp.nodes > 0 => n as f64 / sp.nodes as f64,
                _ => 1.0,
            };
            let points = nominal * sp.ratio.max(1.0);
            let signals = ((sp.signals as f64 * scale).round() as usize).max(1);
            TranEstimate { points, signals, bytes: bytes(points, signals), secs: Some(points * sp.secs_per_point * scale) }
        }
        None => TranEstimate { points: nominal, signals, bytes: bytes(nominal, signals), secs: None },
    }
}

/// "約 40 秒", "約 3 分", "約 1.5 時間".
pub(super) fn secs_text(s: f64) -> String {
    if s < 1.0 {
        i18n::tr("1 秒未満").to_string()
    } else if s < 90.0 {
        i18n::trf!("{:.0} 秒", s)
    } else if s < 5400.0 {
        i18n::trf!("{:.0} 分", s / 60.0)
    } else {
        i18n::trf!("{:.1} 時間", s / 3600.0)
    }
}

/// "120 MB", "1.6 GB".
fn bytes_text(b: f64) -> String {
    if b < 1e6 {
        "1 MB 未満".into()
    } else if b < 1e9 {
        format!("{:.0} MB", b / 1e6)
    } else {
        format!("{:.1} GB", b / 1e9)
    }
}

/// How a transient run from the screen starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TranStart {
    /// Asks first when it looks long.
    Ask,
    /// Every signal, without asking.
    All,
    /// Only the signals of the viewer (or the nets' voltages when none is picked), without asking.
    Watched,
}

impl SchEditor {
    /// The signals a "見ている信号だけ" run keeps: those picked in the viewer (empty: the voltages of the nets).
    pub(super) fn watched_signals(&self) -> Vec<String> {
        self.tran.as_ref().map(|v| v.selected.iter().cloned().collect()).unwrap_or_default()
    }

    /// The estimate line under the run button, once a run has shown its speed.
    pub(super) fn tran_estimate_line(&self, ui: &mut egui::Ui) {
        let (Some(sp), Some((tstop, tstep))) = (self.tran_speed.as_ref(), self.tran_times()) else { return };
        let e = estimate(Some(sp), tstop, tstep, None, sp.signals);
        let c = if e.is_long() { crate::theme::warn() } else { ui.visuals().weak_text_color() };
        ui.label(egui::RichText::new(i18n::trf!("見積もり: {}", e.text())).small().color(c)).on_hover_text(i18n::trf!(
            "前の過渡解析の速さから出した目安です: {:.0} 点 × {} 信号。点は「終了 ÷ 刻み」に、前の解析で刻みが細かくなった分を掛けたもの。{} 秒か {} MB を超えそうなときは、始める前に聞きます",
            e.points,
            e.signals,
            ASK_SECONDS,
            ASK_BYTES / 1e6
        ));
    }

    /// The question before a long run (drawn every frame from the window, whatever tab is shown).
    pub fn tran_ask_window(&mut self, ctx: &egui::Context) {
        let Some(e) = self.tran_ask else { return };
        let watched = self.watched_signals();
        let kept = if watched.is_empty() { None } else { Some(e.keeping(watched.len())) };
        let mut go = None;
        let mut open = true;
        egui::Window::new(i18n::tr("長い過渡解析")).open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
            ui.label(i18n::trf!("この過渡解析は {} かかりそうです。", e.text()));
            ui.label(egui::RichText::new(i18n::trf!("{:.0} 点 × {} 信号 (前の解析の速さからの目安)", e.points, e.signals)).small().weak());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(i18n::tr("そのまま解く")).on_hover_text(i18n::tr("全部の信号を残して解きます。解いている間も、状態の行の「止める (Esc)」で止められます")).clicked() {
                    go = Some(TranStart::All);
                }
                let tip = match kept {
                    Some(k) => i18n::trf!("波形の窓で選んでいる {} 本の信号だけを残して解きます (約 {})。ほかのネットの波形は、あとで見られません。時間は同じくらいかかります", watched.len(), k.text()),
                    None => i18n::tr("ネットの電圧だけを残し、部品の電流と部品の中の点は残さずに解きます。時間は同じくらいかかります").to_string(),
                };
                if ui.button(i18n::tr("見ている信号だけ残して解く")).on_hover_text(tip).clicked() {
                    go = Some(TranStart::Watched);
                }
                if ui.button(i18n::tr("やめる")).on_hover_text(i18n::tr("解きません。終了時間を短くするか、刻みを粗くすると速くなります")).clicked() {
                    self.tran_ask = None;
                }
            });
        }));
        if !open {
            self.tran_ask = None;
        }
        if let Some(how) = go {
            self.tran_ask = None;
            self.start_tran_as(how);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_estimate_follows_the_last_run() {
        // before any run: the nominal points and no time
        let e = estimate(None, 10e-3, 10e-6, Some(20), 30);
        assert!((e.points - 1001.0).abs() < 1e-6);
        assert_eq!(e.secs, None);
        assert!((e.bytes - 1001.0 * 31.0 * 8.0).abs() < 1e-3);
        assert!(!e.is_long());
        // the last run took twice the nominal points at 1 ms a point: 100 times longer runs 200 000 points, 200 s
        let sp = TranSpeed { nodes: 20, ratio: 2.0, secs_per_point: 1e-3, signals: 30 };
        let e = estimate(Some(&sp), 1.0, 10e-6, Some(20), 999);
        assert!((e.points - 200_002.0).abs() < 1e-6);
        assert!((e.secs.unwrap() - 200.002).abs() < 1e-6);
        assert_eq!(e.signals, 30);
        assert!(e.is_long());
        // a circuit twice the size: twice the time a point and twice the signals
        let e2 = estimate(Some(&sp), 1.0, 10e-6, Some(40), 999);
        assert!((e2.secs.unwrap() - 2.0 * e.secs.unwrap()).abs() < 1e-6);
        assert_eq!(e2.signals, 60);
        // keeping 3 signals of them: a tenth of the memory and more
        assert!((e.keeping(3).bytes - e.points * 4.0 * 8.0).abs() < 1e-3);
        // memory alone can ask: a million points of 100 signals is 800 MB
        assert!(estimate(None, 1.0, 1e-6, None, 100).is_long());
    }

    #[test]
    fn the_texts() {
        assert_eq!(secs_text(40.0), "40 秒");
        assert_eq!(secs_text(180.0), "3 分");
        assert_eq!(bytes_text(1.6e9), "1.6 GB");
    }
}
