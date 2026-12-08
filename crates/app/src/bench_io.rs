//! The real bench over a cable (candidate N4 and the board's serial monitor): the "シリアルモニタ" window, which talks to a board or
//! an instrument on a serial port (what comes in, with the time if asked; a line to send), and the "計器" setup, which reads a value
//! from a DMM (SCPI over a serial port or the LAN, the Ladder Lab DMM, or a device that sends numbers by itself) into the bench tab's
//! "実測" column. The connection work is `bench_io` (the crate); the settings are kept in `bench_io.json` next to the app's settings
//! (they belong to this computer's ports, not to a design).
//!
//! A board being loaded ("ビルドと書き込み") needs its port: the monitor lets go of it while the tool runs and takes it back after.

use bench_io::{Endpoint, Field, Link, MeterSetup, PortInfo};
use eframe::egui;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The most text the monitor keeps (characters); the oldest goes first.
const KEEP: usize = 200_000;
/// How long a reading may take.
const READ_TIMEOUT: Duration = Duration::from_secs(3);

/// What is put after a line sent from the monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    None,
    Lf,
    Cr,
    CrLf,
}

impl Ending {
    const ALL: [(Ending, &'static str, &'static str); 4] = [
        (Ending::Lf, "LF", "改行 (\\n) を付けます。Arduino の IDE の「改行のみ (Newline)」と同じで、多くのスケッチと SCPI の機器はこれ"),
        (Ending::CrLf, "CR+LF", "\\r\\n を付けます。Arduino の IDE の「CR および LF の両方」"),
        (Ending::Cr, "CR", "\\r だけを付けます"),
        (Ending::None, "なし", "何も付けずに送ります (1 文字ずつ読むスケッチ用)"),
    ];

    fn text(self) -> &'static str {
        match self {
            Ending::None => "",
            Ending::Lf => "\n",
            Ending::Cr => "\r",
            Ending::CrLf => "\r\n",
        }
    }

    fn key(self) -> &'static str {
        Self::ALL.iter().find(|e| e.0 == self).map_or("LF", |e| e.1)
    }
}

/// The monitor, the meter and their settings.
pub struct BenchIo {
    pub open: bool,
    pub port: String,
    pub baud: u32,
    pub ending: Ending,
    /// Each line starts with the seconds since the port was opened ("[  12.345] ").
    pub stamps: bool,
    /// When the port was opened (the stamps count from it).
    since: Instant,
    link: Option<Link>,
    text: String,
    /// The next character starts a line (for the time stamps).
    at_line_start: bool,
    input: String,
    /// Lines sent before (↑ / ↓ in the box), newest last.
    sent: Vec<String>,
    sent_pos: Option<usize>,
    error: Option<String>,
    /// Let go of the port for a load; take it back when the load is over.
    paused: bool,
    // the meter
    pub meter_open: bool,
    pub meter_addr: String,
    pub meter_baud: u32,
    pub meter_query: String,
    pub meter_field: String,
    pub meter_sd: String,
    meter_link: Option<Link>,
    /// The last reading of the setup's "試しに読む": the value and its spread, or why not.
    pub last: Option<Result<(f64, Option<f64>), String>>,
    file: Option<PathBuf>,
}

impl Default for BenchIo {
    fn default() -> Self {
        Self {
            open: false,
            port: String::new(),
            baud: 9600,
            ending: Ending::Lf,
            stamps: false,
            since: Instant::now(),
            link: None,
            text: String::new(),
            at_line_start: true,
            input: String::new(),
            sent: vec![],
            sent_pos: None,
            error: None,
            paused: false,
            meter_open: false,
            meter_addr: String::new(),
            meter_baud: 115200,
            meter_query: bench_io::PRESETS[0].1.into(),
            meter_field: String::new(),
            meter_sd: String::new(),
            meter_link: None,
            last: None,
            file: None,
        }
    }
}

impl BenchIo {
    pub fn default_file() -> PathBuf {
        crate::prefs::Prefs::default_file().with_file_name("bench_io.json")
    }

    /// The settings of `file` (missing ones: the defaults); they are written back there when changed.
    pub fn load(file: PathBuf) -> Self {
        let json = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
        let s = |k: &str| json.as_ref().and_then(|v| v.get(k)).and_then(|x| x.as_str()).map(String::from);
        let n = |k: &str| json.as_ref().and_then(|v| v.get(k)).and_then(|x| x.as_u64()).filter(|b| *b > 0 && *b <= 10_000_000).map(|b| b as u32);
        let d = Self::default();
        Self {
            port: s("port").unwrap_or_default(),
            baud: n("baud").unwrap_or(d.baud),
            ending: s("ending").and_then(|k| Ending::ALL.iter().find(|e| e.1 == k).map(|e| e.0)).unwrap_or(d.ending),
            stamps: json.as_ref().and_then(|v| v.get("stamps")).and_then(|b| b.as_bool()).unwrap_or(false),
            meter_addr: s("meter_addr").unwrap_or_default(),
            meter_baud: n("meter_baud").unwrap_or(d.meter_baud),
            meter_query: s("meter_query").unwrap_or(d.meter_query.clone()),
            meter_field: s("meter_field").unwrap_or_default(),
            meter_sd: s("meter_sd").unwrap_or_default(),
            file: Some(file),
            ..d
        }
    }

    fn save(&self) {
        let Some(f) = &self.file else { return };
        let json = serde_json::json!({ "version": 1, "port": self.port, "baud": self.baud, "ending": self.ending.key(), "stamps": self.stamps,
            "meter_addr": self.meter_addr, "meter_baud": self.meter_baud, "meter_query": self.meter_query, "meter_field": self.meter_field, "meter_sd": self.meter_sd });
        let _ = f.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(f, serde_json::to_string_pretty(&json).unwrap_or_default()));
    }

    #[cfg(test)]
    pub fn connected(&self) -> bool {
        self.link.is_some()
    }

    /// Opens the monitor on `port` (when given) and connects.
    pub fn show(&mut self, port: Option<&str>) {
        self.open = true;
        if let Some(p) = port.filter(|p| !p.trim().is_empty()) {
            if self.port != p {
                self.disconnect();
                self.port = p.trim().to_string();
            }
            if self.link.is_none() {
                self.connect();
            }
        }
    }

    pub fn connect(&mut self) {
        self.link = None;
        match Endpoint::parse(&self.port, self.baud).and_then(|e| Link::open(&e)) {
            Ok(l) => {
                self.error = None;
                self.note(&format!("── {} につなぎました ──", l.endpoint().text()));
                self.link = Some(l);
                self.since = Instant::now();
                self.save();
            }
            Err(e) => self.error = Some(e),
        }
    }

    pub fn disconnect(&mut self) {
        if let Some(l) = self.link.take() {
            self.note(&format!("── {} を切りました ──", l.endpoint().text()));
        }
    }

    /// A line of the app's own in the text ("── COM5 につなぎました ──").
    fn note(&mut self, s: &str) {
        if !self.at_line_start {
            self.text.push('\n');
        }
        self.text.push_str(&i18n::tr_dyn(s));
        self.text.push('\n');
        self.at_line_start = true;
    }

    /// Takes in what came (every frame, whether the window shows or not, so nothing piles up in the cable).
    pub fn poll(&mut self) {
        let Some(l) = self.link.as_mut() else { return };
        let (got, closed) = l.poll();
        self.take_in(&got);
        if let Some(why) = closed {
            self.link = None;
            let msg = why.unwrap_or_else(|| "接続が閉じました".into());
            self.note(&format!("── {msg} ──"));
            self.error = Some(msg);
        }
    }

    fn take_in(&mut self, got: &str) {
        if got.is_empty() {
            return;
        }
        if !self.stamps {
            self.text.push_str(got);
            self.at_line_start = got.ends_with(['\n', '\r']);
        } else {
            let now = format!("[{:8.3}]", self.since.elapsed().as_secs_f64());
            for c in got.chars() {
                if self.at_line_start && c != '\n' && c != '\r' {
                    self.text.push_str(&now);
                    self.text.push(' ');
                    self.at_line_start = false;
                }
                self.text.push(c);
                if c == '\n' {
                    self.at_line_start = true;
                }
            }
        }
        if self.text.len() > KEEP {
            let cut = self.text.len() - KEEP * 3 / 4;
            let cut = (cut..self.text.len()).find(|&i| self.text.is_char_boundary(i)).unwrap_or(0);
            self.text.drain(..cut);
        }
    }

    /// While `flash_port` is being loaded, let go of it; take it back after (called every frame by the App).
    pub fn follow_load(&mut self, flash_port: Option<&str>) {
        let same = |p: &str| p.trim().eq_ignore_ascii_case(self.port.trim());
        match flash_port {
            Some(p) if same(p) && self.link.is_some() => {
                self.note("── 書き込みのあいだ、ポートを空けます ──");
                self.link = None;
                self.paused = true;
            }
            None if self.paused => {
                self.paused = false;
                // the board restarts after the load: wait a little for its USB to come back
                std::thread::sleep(Duration::from_millis(300));
                self.connect();
            }
            _ => {}
        }
        // a meter on that port lets go too
        if flash_port.is_some_and(|p| self.meter_link.as_ref().is_some_and(|l| matches!(l.endpoint(), Endpoint::Serial { port, .. } if port.eq_ignore_ascii_case(p)))) {
            self.meter_link = None;
        }
    }

    fn setup(&self) -> MeterSetup {
        MeterSetup { query: self.meter_query.clone(), field: Field::parse(&self.meter_field), sd: (!self.meter_sd.trim().is_empty()).then(|| Field::parse(&self.meter_sd)) }
    }

    /// Reads the meter once: through the monitor when it is connected to the same port (the monitor shows the exchange), otherwise
    /// over the meter's own connection (kept open for the next reading). Waits for the answer (up to 3 seconds).
    pub fn read_meter(&mut self) -> Result<(f64, Option<f64>), String> {
        let want = Endpoint::parse(&self.meter_addr, self.meter_baud)?;
        let setup = self.setup();
        let r = if self.link.as_ref().is_some_and(|l| same_place(l.endpoint(), &want)) {
            let r = self.link.as_mut().unwrap().read(&setup, READ_TIMEOUT);
            self.poll();
            r
        } else {
            if self.meter_link.as_ref().is_none_or(|l| l.endpoint() != &want) {
                self.meter_link = Some(Link::open(&want)?);
                // a board on USB restarts when its port opens: give it a moment before the question
                if matches!(want, Endpoint::Serial { .. }) {
                    std::thread::sleep(Duration::from_millis(1500));
                }
            }
            let r = self.meter_link.as_mut().unwrap().read(&setup, READ_TIMEOUT);
            if r.is_err() {
                self.meter_link = None;
            }
            r
        };
        self.save();
        r
    }

    /// The window (drawn every frame by the App).
    pub fn window(&mut self, ctx: &egui::Context) {
        self.poll();
        if self.link.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if self.meter_open {
            let mut open = true;
            egui::Window::new(i18n::tr("計器から読む")).open(&mut open).default_pos([460.0, 80.0]).default_width(440.0).resizable(false).show(ctx, |ui| self.meter_ui(ui));
            self.meter_open &= open;
        }
        if !self.open {
            return;
        }
        let mut open = true;
        egui::Window::new(i18n::tr("シリアルモニタ (実機)")).open(&mut open).default_pos([960.0, 80.0]).default_size([640.0, 420.0]).resizable(true).show(ctx, |ui| self.monitor_ui(ui));
        if !open {
            self.open = false;
        }
    }

    fn monitor_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(i18n::tr("ポート"));
            let before = self.port.clone();
            port_picker(ui, "monitor_port", &mut self.port);
            if self.port != before && self.link.is_some() {
                self.connect();
            }
            ui.label(i18n::tr("速さ"));
            let before = self.baud;
            baud_picker(ui, "monitor_baud", &mut self.baud);
            if self.baud != before && self.link.is_some() {
                self.connect();
            }
            if self.link.is_some() {
                if ui.button(i18n::tr("切る")).on_hover_text(i18n::tr("ポートを閉じます。ほかのソフト (Arduino IDE・書き込みのツール) が使えるようになります")).clicked() {
                    self.disconnect();
                }
            } else if ui.button(i18n::tr("つなぐ")).on_hover_text(i18n::tr("ポートを開きます。Arduino は開いたときにリセットされ、スケッチが最初から動きます")).clicked() {
                self.connect();
            }
            if ui.checkbox(&mut self.stamps, i18n::tr("時刻")).on_hover_text(i18n::tr("来た行の頭に、つないでからの秒 (ミリ秒まで) を付けます。送ってくる間隔や、いつ何が起きたかが分かります")).changed() {
                self.save();
            }
            if ui.button(i18n::tr("クリア")).on_hover_text(i18n::tr("ここまでの出力を消します")).clicked() {
                self.text.clear();
                self.at_line_start = true;
            }
            if ui.button(i18n::tr("保存…")).on_hover_text(i18n::tr("ここまでの出力をテキストのファイルに保存します (CSV の行なら「時間の記録」で読めます)")).clicked()
                && let Some(f) = rfd::FileDialog::new().set_file_name("serial.txt").add_filter("text", &["txt", "csv", "log"]).save_file()
            {
                if let Err(e) = std::fs::write(&f, &self.text) {
                    self.error = Some(format!("保存できませんでした: {e}"));
                }
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
        } else if self.paused {
            ui.colored_label(crate::theme::warn(), i18n::tr("書き込みのあいだ、ポートを空けています。終わったら、つなぎ直します"));
        }
        // the send row at the bottom, the text above it
        let send_h = ui.spacing().interact_size.y + 8.0;
        let text_h = (ui.available_height() - send_h).max(260.0);
        crate::breadboard::sketch_ui::terminal_text(ui, "bench_monitor", &self.text, text_h, true, true);
        ui.horizontal(|ui| {
            let can = self.link.is_some();
            let why_not = (!can).then_some("先に「つなぐ」でポートを開いてください");
            let w = ui.available_width() - 150.0;
            let resp = crate::widgets::unless(ui, why_not, egui::TextEdit::singleline(&mut self.input).desired_width(w.max(80.0)).hint_text(i18n::tr("送る文字 (Enter で送る、↑ で前に送った行)")).font(egui::TextStyle::Monospace));
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if resp.has_focus() {
                self.history_keys(ui);
            }
            egui::ComboBox::from_id_salt("monitor_ending").width(60.0).selected_text(self.ending.key()).show_ui(ui, |ui| {
                for (e, name, tip) in Ending::ALL {
                    if ui.selectable_label(self.ending == e, name).on_hover_text(i18n::tr(tip)).clicked() {
                        self.ending = e;
                        self.save();
                    }
                }
            })
            .response
            .on_hover_text(i18n::tr("送る行の終わりに付ける文字"));
            let click = crate::widgets::unless(ui, why_not, egui::Button::new(i18n::tr("送る"))).on_hover_text(i18n::tr("入れた文字をボードに送ります (スケッチは Serial.read で受け取ります)")).clicked();
            if (enter || click) && can {
                let line = std::mem::take(&mut self.input);
                let r = self.link.as_mut().map(|l| l.send(&format!("{line}{}", self.ending.text())));
                if let Some(Err(e)) = r {
                    self.error = Some(e);
                }
                if !line.is_empty() && self.sent.last() != Some(&line) {
                    self.sent.push(line);
                }
                self.sent_pos = None;
                // the box keeps the keyboard for the next line
                resp.request_focus();
            }
        });
    }

    /// ↑ / ↓ in the send box: the lines sent before.
    fn history_keys(&mut self, ui: &egui::Ui) {
        if self.sent.is_empty() {
            return;
        }
        let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
        if up {
            let k = self.sent_pos.map_or(self.sent.len() - 1, |k| k.saturating_sub(1));
            self.sent_pos = Some(k);
            self.input = self.sent[k].clone();
        } else if down && let Some(k) = self.sent_pos {
            if k + 1 < self.sent.len() {
                self.sent_pos = Some(k + 1);
                self.input = self.sent[k + 1].clone();
            } else {
                self.sent_pos = None;
                self.input.clear();
            }
        }
    }

    /// The setup of the meter: where, what to ask, which number; "試しに読む".
    pub fn meter_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new(i18n::tr("DMM などの計器から値を読み、実機のタブの「実測」に入れます。読むだけで、レンジやモードは計器の側で合わせてください")).small().color(crate::learn::NOTE));
        egui::Grid::new("meter_grid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label(i18n::tr("計器"));
            egui::ComboBox::from_id_salt("meter_preset").selected_text(i18n::tr("ひな形を選ぶ")).width(240.0).show_ui(ui, |ui| {
                for (name, q, f, sd, tip) in bench_io::PRESETS {
                    if ui.selectable_label(false, i18n::tr(name)).on_hover_text(i18n::tr(tip)).clicked() {
                        self.meter_query = q.into();
                        self.meter_field = f.into();
                        self.meter_sd = sd.into();
                        if name.contains("Ladder") {
                            self.meter_baud = 115200;
                        }
                    }
                }
            })
            .response
            .on_hover_text(i18n::tr("よく使う計器の命令と、答えの読み方を入れます"));
            ui.end_row();
            ui.label(i18n::tr("つなぐ先"));
            ui.horizontal(|ui| {
                port_picker(ui, "meter_port", &mut self.meter_addr);
                ui.label(egui::RichText::new(i18n::tr("か LAN の IP")).small().weak());
            })
            .response
            .on_hover_text(i18n::tr("シリアルポート (COM5 など) か、LAN の計測器の IP アドレス (192.168.1.20。ポートは 5025)。シリアルモニタと同じポートなら、モニタの接続を使います"));
            ui.end_row();
            ui.label(i18n::tr("速さ"));
            baud_picker(ui, "meter_baud", &mut self.meter_baud);
            ui.end_row();
            ui.label(i18n::tr("命令"));
            ui.add(egui::TextEdit::singleline(&mut self.meter_query).desired_width(200.0).hint_text(i18n::tr("(なし: 送ってくる行を読む)")).font(egui::TextStyle::Monospace))
                .on_hover_text(i18n::tr("値を聞く命令 (1 行)。SCPI の DMM は MEAS:VOLT:DC?。空なら命令を送らず、次に来た行を読みます"));
            ui.end_row();
            ui.label(i18n::tr("値"));
            ui.add(egui::TextEdit::singleline(&mut self.meter_field).desired_width(80.0).hint_text(i18n::tr("最後の数"))).on_hover_text(i18n::tr(
                "答えの行のどの数が値か。空なら最後の数。数字なら何番目の欄 (0 が最初、コンマ・空白で区切る)。文字なら「名前=値」の名前 (例: value)",
            ));
            ui.end_row();
            ui.label(i18n::tr("揺れ"));
            ui.add(egui::TextEdit::singleline(&mut self.meter_sd).desired_width(80.0).hint_text(i18n::tr("なし"))).on_hover_text(i18n::tr("計器が値の揺れ (標準偏差) も送るなら、その欄 (例: sd)。実測の「±」に入ります。空なら入れません"));
            ui.end_row();
        });
        ui.horizontal(|ui| {
            if ui.button(i18n::tr("試しに読む")).on_hover_text(i18n::tr("計器に聞いて、答えを 1 回読みます (3 秒まで待ちます)")).clicked() {
                self.last = Some(self.read_meter());
            }
            match &self.last {
                Some(Ok((v, sd))) => {
                    ui.label(egui::RichText::new(reading_text(*v, *sd)).strong().color(crate::theme::ok()));
                }
                Some(Err(e)) => {
                    ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
                }
                None => {}
            }
        });
    }
}

/// "4.9821 ±0.00031" as the bench tab's "実測" box takes it: every digit the meter gave (a DMM's sixth digit is the point of it),
/// the spread to two significant digits.
pub fn reading_text(v: f64, sd: Option<f64>) -> String {
    match sd.filter(|s| *s > 0.0 && s.is_finite()) {
        Some(s) => {
            let places = (1.0 - s.log10().floor()).clamp(0.0, 12.0) as usize;
            format!("{v} ±{s:.places$}")
        }
        None => format!("{v}"),
    }
}

/// The same instrument (a serial port is the same whatever its speed is set to).
fn same_place(a: &Endpoint, b: &Endpoint) -> bool {
    match (a, b) {
        (Endpoint::Serial { port: p, baud: x }, Endpoint::Serial { port: q, baud: y }) => p.eq_ignore_ascii_case(q) && x == y,
        _ => a == b,
    }
}

/// The serial ports, read again at most every 2 seconds (asking the system each frame of an open list is slow).
fn port_list(ctx: &egui::Context, refresh: bool) -> Vec<PortInfo> {
    let id = egui::Id::new("bench_io_ports");
    let cached: Option<(f64, Vec<(String, String)>)> = ctx.data(|d| d.get_temp(id));
    let now = ctx.input(|i| i.time);
    if !refresh && let Some((t, v)) = &cached && now - t < 2.0 {
        return v.iter().map(|(n, l)| PortInfo { name: n.clone(), label: l.clone() }).collect();
    }
    let v = bench_io::ports();
    ctx.data_mut(|d| d.insert_temp(id, (now, v.iter().map(|p| (p.name.clone(), p.label.clone())).collect::<Vec<_>>())));
    v
}

/// A box for a serial port with the list of the computer's ports beside it (also used by "ビルドと書き込み").
pub fn port_picker(ui: &mut egui::Ui, id: &str, port: &mut String) -> egui::Response {
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(port).desired_width(110.0).hint_text("COM3")).on_hover_text(i18n::tr("シリアルポート (Windows は COM3 など)。右の ▼ で、いまつながっているポートから選べます"));
        egui::ComboBox::from_id_salt(id).width(18.0).selected_text("").show_ui(ui, |ui| {
            let list = port_list(ui.ctx(), false);
            if list.is_empty() {
                ui.label(egui::RichText::new(i18n::tr("シリアルポートがありません。ボードを USB でつなぎ、データの線がある USB ケーブルか確かめてください")).small().weak());
            }
            for p in list {
                let text = if p.label.is_empty() { p.name.clone() } else { format!("{}  {}", p.name, p.label) };
                if ui.selectable_label(*port == p.name, text).clicked() {
                    *port = p.name.clone();
                }
            }
            if ui.small_button(i18n::tr("一覧を更新")).clicked() {
                port_list(ui.ctx(), true);
            }
        })
        .response
        .on_hover_text(i18n::tr("いまパソコンにつながっているシリアルポートの一覧"));
        r
    })
    .inner
}

fn baud_picker(ui: &mut egui::Ui, id: &str, baud: &mut u32) {
    egui::ComboBox::from_id_salt(id).width(80.0).selected_text(baud.to_string()).show_ui(ui, |ui| {
        for b in bench_io::BAUDS {
            ui.selectable_value(baud, b, b.to_string());
        }
    })
    .response
    .on_hover_text(i18n::tr("通信の速さ (bps)。相手と同じ値に。Arduino はスケッチの Serial.begin(9600) の数"));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The monitor and the meter over a socket (an instrument on the LAN): what comes is kept with the time if asked, a line is
    /// sent with its ending, the meter reads through the monitor's connection, the settings come back from the file.
    #[test]
    fn monitor_and_meter_over_a_socket() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = server.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            s.write_all(b"hello\r\n").unwrap();
            let mut buf = [0u8; 64];
            let mut got = String::new();
            loop {
                let n = s.read(&mut buf).unwrap();
                if n == 0 {
                    return;
                }
                got.push_str(&String::from_utf8_lossy(&buf[..n]));
                while let Some(k) = got.find('\n') {
                    let line: String = got.drain(..=k).collect();
                    let reply = if line.trim() == "MEAS:VOLT:DC?" { "+4.98200E+00\n".to_string() } else { format!("echo {}\n", line.trim()) };
                    s.write_all(reply.as_bytes()).unwrap();
                }
            }
        });
        let file = std::env::temp_dir().join(format!("cc_bench_io_{}.json", std::process::id()));
        let mut io = BenchIo { file: Some(file.clone()), ..Default::default() };
        io.show(Some(&format!("tcp:{addr}")));
        assert!(io.connected(), "{:?}", io.error);
        let wait = |io: &mut BenchIo, what: &str| {
            for _ in 0..100 {
                io.poll();
                if io.text.contains(what) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("{what:?} did not come: {:?}", io.text);
        };
        wait(&mut io, "hello");
        io.link.as_mut().unwrap().send("ping\n").unwrap();
        wait(&mut io, "echo ping");
        // the meter on the same place reads through the monitor
        io.meter_addr = format!("tcp:{addr}");
        let (v, sd) = io.read_meter().unwrap();
        assert!((v - 4.982).abs() < 1e-9 && sd.is_none());
        assert!(io.meter_link.is_none(), "no second connection");
        assert!(io.text.contains("+4.98200E+00"), "the monitor shows the answer");
        assert_eq!(reading_text(4.982, Some(0.0003)), "4.982 ±0.00030");
        assert_eq!(reading_text(1.2345678, Some(0.0000123)), "1.2345678 ±0.000012");
        assert_eq!(crate::schematic::parse_reading("1.2345678 ±0.000012").map(|r| r.0), Some(1.2345678));
        // the settings come back
        let back = BenchIo::load(file.clone());
        assert_eq!((back.port.as_str(), back.meter_addr.as_str()), (io.port.as_str(), io.meter_addr.as_str()));
        // a load on another port leaves it; time stamps start each line
        io.follow_load(Some("COM99"));
        assert!(io.connected());
        io.stamps = true;
        io.take_in("a\nb");
        assert!(io.text.ends_with('b') && io.text.lines().last().unwrap().starts_with('['), "{:?}", io.text);
        let _ = std::fs::remove_file(file);
    }
}
