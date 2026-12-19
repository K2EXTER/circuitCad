//! The "ノイズの地図" window: the magnetic field the switching currents make near the board (`pcb_core::noisemap`), or the electric field
//! of the copper whose voltage swings (`pcb_core::efield`), from the schematic's transient run, coloured over the board with a line where
//! it reaches the chosen level. Magnetic: the nets that make it with how far it reaches, the tracks crossing a slit in the plane under
//! them, the quiet nets in it. Electric: the swinging nets with their copper area, and the capacitance and noise current from them into
//! the quiet nets. The App hands the currents and voltages over when the window asks for them (`take_noise_request`, `run_noise_map`).
//! The third map is the leak over a dirty surface (`pcb_core::surfleak`): from the schematic's leak check (which gates break at what
//! leak current), how dirty the surface may get before the high-voltage copper leaks that much into each gate by itself, the way it
//! comes coloured over the board (`run_leak_map`).

use super::*;
use pcb_core::efield::{EFieldMap, EInput};
use pcb_core::noisemap::{NoiseInput, NoiseMap, NoiseSpec};

/// The bands to choose from: (name, low Hz, high Hz, what it is).
const BANDS: [(&str, f64, f64, &str); 3] = [
    ("150 kHz 〜 30 MHz", 150e3, 30e6, "電源線を伝わる雑音の規格 (伝導妨害) の帯。スイッチング電源の基本波と高調波が入ります"),
    ("10 kHz 〜 1 MHz", 10e3, 1e6, "スイッチングの基本波の付近。低い周波数ほど磁界の雑音が近くの部品やコイルに入りやすい帯です"),
    ("30 MHz 〜 300 MHz", 30e6, 300e6, "放射の規格の低い側。スイッチの立ち上がりの速さで決まります。過渡解析の刻みを細かく (1 ns 程度) しないと出ません"),
];

pub struct NoiseView {
    pub open: bool,
    /// Colour the board in the editor.
    pub overlay: bool,
    pub band: usize,
    pub spec: NoiseSpec,
    /// The electric field instead of the magnetic one.
    pub electric: bool,
    /// The leak over a dirty surface instead of either field.
    pub leak: bool,
    pub result_l: Option<Result<pcb_core::surfleak::LeakMap, String>>,
    /// The leak into a net given by hand (`leak_net`, at most `leak_amps`) instead of the gates the schematic's leak check broke.
    pub leak_custom: bool,
    pub leak_net: String,
    pub leak_amps: String,
    /// The current the last map was found for (for the words of the answers), when it was given by hand.
    leak_custom_used: bool,
    /// Measure the reach to `limit` (dBµA/m) or `limit_e` (dBµV/m) instead of 20 dB under the strongest field.
    pub fixed_limit: bool,
    pub limit: f64,
    pub limit_e: f64,
    pub result: Option<Result<NoiseMap, String>>,
    pub result_e: Option<Result<EFieldMap, String>>,
    request: bool,
    texture: Option<egui::TextureHandle>,
    pub took_ms: f64,
}

impl Default for NoiseView {
    fn default() -> Self {
        Self { open: false, overlay: true, band: 0, spec: NoiseSpec::default(), electric: false, leak: false, result_l: None, leak_custom: false, leak_net: String::new(), leak_amps: "1p".into(), leak_custom_used: false, fixed_limit: false, limit: 120.0, limit_e: 150.0, result: None, result_e: None, request: false, texture: None, took_ms: 0.0 }
    }
}

impl BoardEditor {
    pub fn open_noise_view(&mut self) {
        self.noise.open = true;
    }

    /// Whether the window asked for a map (the App then takes the currents and voltages from the schematic's transient run).
    pub(crate) fn take_noise_request(&mut self) -> bool {
        !self.noise.leak && std::mem::take(&mut self.noise.request)
    }

    /// Whether the window asked for the leak map (the App then takes the schematic's leak check).
    pub(crate) fn take_leak_request(&mut self) -> bool {
        self.noise.leak && std::mem::take(&mut self.noise.request)
    }

    /// The window on the leak map, asking for it at once (the schematic's "基板で確かめる").
    pub fn open_leak_map(&mut self) {
        self.noise.open = true;
        self.noise.leak = true;
        self.noise.texture = None;
        self.noise.request = true;
    }

    /// The input of the leak map when the net and the current are given by hand, from each net's voltage over the schematic's run.
    pub(crate) fn custom_leak_input(&self, waves: &pcb_core::creepage::CreepInput) -> Result<pcb_core::surfleak::LeakInput, String> {
        let net = self.noise.leak_net.trim();
        if net.is_empty() {
            return Err("守るネットを選んでください (例: ADC の入力)".into());
        }
        let amps = sim_core::parse_value(&self.noise.leak_amps).filter(|a| *a > 0.0).ok_or("許せる漏れの電流を 0 より大きい値で入れてください (例: 1p = 1 pA)")?;
        pcb_core::surfleak::LeakInput::for_net(net, amps, waves)
    }

    /// The leak map for the schematic's leak check, or for the net and current given by hand (or why there is none).
    pub(crate) fn run_leak_map(&mut self, input: Result<pcb_core::surfleak::LeakInput, String>) {
        self.noise.leak_custom_used = self.noise.leak_custom;
        let t0 = std::time::Instant::now();
        self.noise.texture = None;
        self.noise.result_l = Some(input.and_then(|i| pcb_core::surfleak::leak_map(&self.board, &i)));
        self.noise.took_ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.noise.overlay = true;
    }

    /// The map of the chosen field with these currents and voltages (or why there are none).
    pub(crate) fn run_noise_map(&mut self, input: Result<(NoiseInput, EInput), String>) {
        let t0 = std::time::Instant::now();
        self.noise.texture = None;
        let (lo, hi) = (BANDS[self.noise.band].1, BANDS[self.noise.band].2);
        let limit = if self.noise.electric { self.noise.limit_e } else { self.noise.limit };
        let spec = NoiseSpec { f_lo: lo, f_hi: hi, limit_db: self.noise.fixed_limit.then_some(limit), ..self.noise.spec };
        if self.noise.electric {
            self.noise.result_e = Some(input.and_then(|(_, v)| pcb_core::efield::efield_map(&self.board, &v, &spec)));
        } else {
            self.noise.result = Some(input.and_then(|(i, _)| pcb_core::noisemap::noise_map(&self.board, &i, &spec)));
        }
        self.noise.took_ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.noise.overlay = true;
    }

    /// What the board is painted with: the shown field's map.
    fn shown_noise(&self) -> Option<Shown> {
        if self.noise.leak {
            let Some(Ok(m)) = &self.noise.result_l else { return None };
            let marks = m.victims.iter().map(|v| (v.at, i18n::trf!("{} のゲート ← {}", v.part, v.sources.first().map_or("", |s| s.net.as_str())))).collect();
            return Some(Shown { x0: m.x0, y0: m.y0, d: m.d, w: m.w, h: m.h, db: m.db.clone(), max_db: 0.0, limit_db: -20.0, unit: "dB", kind: 2, marks });
        }
        if self.noise.electric {
            let Some(Ok(m)) = &self.noise.result_e else { return None };
            let marks = m.couplings.iter().take(3).map(|c| (c.at, format!("{} ← {}", c.to, c.from))).collect();
            Some(Shown { x0: m.x0, y0: m.y0, d: m.d, w: m.w, h: m.h, db: m.db.clone(), max_db: m.max_db, limit_db: m.limit_db, unit: "dBµV/m", kind: 1, marks })
        } else {
            let Some(Ok(m)) = &self.noise.result else { return None };
            let marks = m.slits.iter().map(|s| (s.at, i18n::tr("スリット").to_string())).collect();
            Some(Shown { x0: m.x0, y0: m.y0, d: m.d, w: m.w, h: m.h, db: m.db.clone(), max_db: m.max_db, limit_db: m.limit_db, unit: "dBµA/m", kind: 0, marks })
        }
    }

    /// The map over the board (after the copper), with the line where it reaches the level and the marks (slits, couplings).
    pub(super) fn draw_noise(&mut self, painter: &egui::Painter, rect: Rect) {
        if !self.noise.overlay || !self.noise.open {
            return;
        }
        let Some(m) = self.shown_noise() else { return };
        // colours from 40 dB under the strongest to the strongest
        let (lo, hi) = (m.max_db - 40.0, m.max_db);
        if self.noise.texture.is_none() {
            let mut img = egui::ColorImage::new([m.w, m.h], vec![Color32::TRANSPARENT; m.w * m.h]);
            for (c, v) in m.db.iter().enumerate() {
                if v.is_finite() && *v > lo {
                    let [r, g, b] = noise_color((v - lo) / (hi - lo), m.kind);
                    let (i, j) = (c % m.w, m.h - 1 - c / m.w);
                    img.pixels[j * m.w + i] = Color32::from_rgba_unmultiplied(r, g, b, 160);
                }
            }
            self.noise.texture = Some(painter.ctx().load_texture("noise_map", img, egui::TextureOptions::LINEAR));
        }
        let Some(tex) = &self.noise.texture else { return };
        let a = self.to_screen(rect, Point::new(m.x0, m.y0 + m.h as f64 * m.d));
        let b = self.to_screen(rect, Point::new(m.x0 + m.w as f64 * m.d, m.y0));
        painter.image(tex.id(), Rect::from_two_pos(a, b), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        // the line where the field reaches the level: the cell edges between one at it or over and one under it
        let stroke = egui::Stroke::new(1.5, LINE);
        let over = |i: usize, j: usize| m.db[j * m.w + i] >= m.limit_db;
        for j in 0..m.h {
            for i in 0..m.w {
                if !m.db[j * m.w + i].is_finite() {
                    continue;
                }
                let (x0, y0) = (m.x0 + i as f64 * m.d, m.y0 + j as f64 * m.d);
                if i + 1 < m.w && m.db[j * m.w + i + 1].is_finite() && over(i, j) != over(i + 1, j) {
                    painter.line_segment([self.to_screen(rect, Point::new(x0 + m.d, y0)), self.to_screen(rect, Point::new(x0 + m.d, y0 + m.d))], stroke);
                }
                if j + 1 < m.h && m.db[(j + 1) * m.w + i].is_finite() && over(i, j) != over(i, j + 1) {
                    painter.line_segment([self.to_screen(rect, Point::new(x0, y0 + m.d)), self.to_screen(rect, Point::new(x0 + m.d, y0 + m.d))], stroke);
                }
            }
        }
        let font = crate::theme::canvas_font(painter, 13.0);
        // magenta on the blues, mint green on the purples
        let mark = match m.kind {
            1 => Color32::from_rgb(90, 255, 170),
            2 => Color32::from_rgb(255, 90, 90),
            _ => Color32::from_rgb(255, 80, 200),
        };
        for (at, text) in &m.marks {
            let p = self.to_screen(rect, *at);
            painter.circle_stroke(p, 9.0, egui::Stroke::new(2.0, mark));
            painter.text(p + egui::vec2(11.0, -11.0), egui::Align2::LEFT_BOTTOM, text, font.clone(), mark);
        }
        // the scale, at the canvas's bottom left
        let bar = Rect::from_min_size(Pos2::new(rect.left() + 56.0, rect.bottom() - 34.0), egui::vec2(160.0, 10.0));
        for k in 0..32 {
            let [r, g, b] = noise_color(k as f64 / 31.0, m.kind);
            let x0 = bar.left() + bar.width() * k as f32 / 32.0;
            painter.rect_filled(Rect::from_min_size(Pos2::new(x0, bar.top()), egui::vec2(bar.width() / 32.0 + 0.5, bar.height())), 0.0, Color32::from_rgb(r, g, b));
        }
        painter.text(Pos2::new(bar.left(), bar.top() - 2.0), egui::Align2::LEFT_BOTTOM, format!("{lo:.0}"), font.clone(), Color32::WHITE);
        painter.text(Pos2::new(bar.right(), bar.top() - 2.0), egui::Align2::RIGHT_BOTTOM, format!("{hi:.0} {}", m.unit), font.clone(), Color32::WHITE);
        let label = match m.kind {
            2 => i18n::tr("汚れの漏れの電流 (いちばん多い所から)・黄色い線 = 1/10").to_string(),
            1 => i18n::trf!("ノイズの地図 (電界)・黄色い線 = {:.0} dBµV/m", m.limit_db),
            _ => i18n::trf!("ノイズの地図 (磁界)・黄色い線 = {:.0} dBµA/m", m.limit_db),
        };
        painter.text(Pos2::new(bar.right() + 8.0, bar.center().y), egui::Align2::LEFT_CENTER, label, font, Color32::WHITE);
    }

    pub fn noise_window(&mut self, ctx: &egui::Context) {
        if !self.noise.open {
            return;
        }
        let mut open = true;
        egui::Window::new(i18n::tr("ノイズの地図")).id(egui::Id::new("noise_window")).open(&mut open).default_width(500.0).default_pos([(ctx.content_rect().right() - 540.0).max(420.0), 120.0]).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
            let now = if self.noise.leak { 2 } else { self.noise.electric as usize };
            let bar = crate::widgets::segment_bar(ui, &[("磁界 (電流の輪)", None), ("電界 (電圧の変わる銅)", None), ("汚れの漏れ (表面)", None)], Some(now));
            for (k, b) in bar.iter().enumerate() {
                if b.clicked() && k != now {
                    self.noise.electric = k == 1;
                    self.noise.leak = k == 2;
                    self.noise.texture = None;
                }
            }
            bar[2].clone().on_hover_text(i18n::tr("ほこり・湿気・塩分・虫で基板の表面に電気が少し通るようになったとき、高い電圧の銅からトランジスタのゲート・ベースへ表面を伝って入る漏れの電流。回路図の「汚れの漏れの点検」の答え (どれだけの漏れで壊れるか) と合わせて、どこまで汚れると壊れるかを出します"));
            if self.noise.leak {
                self.leak_results(ui);
                return;
            }
            bar[0].clone().on_hover_text(i18n::tr("電流が速く変わる所 (スイッチ・ダイオード・入力のコンデンサの輪) の磁界。近くのコイル・配線の輪に雑音の電圧を作ります"));
            bar[1].clone().on_hover_text(i18n::tr("電圧が速く変わる銅 (スイッチの出力・ヒートシンクのタブ) の電界。近くのインピーダンスの高い線 (帰還・アナログの入力) に、容量を通して雑音の電流を入れます"));
            let about = if self.noise.electric {
                "回路図の過渡解析のネットの電圧で、電圧の変わる銅が作る電界を、基板の上の高さで計算します。銅を小さく分け、GND の銅とベタは 0 V として電荷を解くので、ベタは電界を止め、間の GND の線は盾になります。雑音を拾いやすいネット (帰還・基準・アナログ) へは、結合の容量 (pF) と入る雑音の電流も出します"
            } else {
                "回路図の過渡解析の電流が、基板の配線を流れて作る磁界を、基板の上の高さで計算します。電流の輪が大きいほど、磁界は強く遠くまで届きます。隣の層のベタ (GND) は配線の真下に戻りの電流を流して輪を小さくし、ベタの切れ目 (スリット) をまたぐと戻りの電流が回り道をして輪が大きくなります"
            };
            ui.label(egui::RichText::new(i18n::tr_dyn(about)).small());
            ui.horizontal(|ui| {
                ui.label(i18n::tr("帯"));
                egui::ComboBox::from_id_salt("noise_band").selected_text(BANDS[self.noise.band].0).show_ui(ui, |ui| {
                    for (k, b) in BANDS.iter().enumerate() {
                        ui.selectable_value(&mut self.noise.band, k, b.0).on_hover_text(i18n::tr_dyn(b.3));
                    }
                });
                ui.label(i18n::tr("高さ"));
                ui.add(egui::DragValue::new(&mut self.noise.spec.height_mm).range(0.5..=50.0).speed(0.1).suffix(" mm"))
                    .on_hover_text(i18n::tr("基板の面から測る高さ。近くで測るプローブを、基板の上に持つ高さです。近いほど配線 1 本ずつの形が、遠いほど電流の輪や銅の広さが効きます"));
                ui.checkbox(&mut self.noise.spec.bottom, i18n::tr("裏面の側")).on_hover_text(i18n::tr("基板の裏面の下で計算します。ベタの層は、その向こうの配線の磁界や電界を隠します"));
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.noise.fixed_limit, i18n::tr("届く範囲の目安"))
                    .on_hover_text(i18n::tr("黄色い線と「届く範囲」を、この強さで測ります。違う基板や配置を比べるときは、同じ値にします。切ると、いちばん強い所より 20 dB 弱い所までを範囲にします"));
                let why_not = (!self.noise.fixed_limit).then_some("左のチェックを入れると、自分で決めた強さで測れます");
                if self.noise.electric {
                    crate::widgets::unless(ui, why_not, egui::DragValue::new(&mut self.noise.limit_e).range(60.0..=240.0).speed(0.5).suffix(" dBµV/m"))
                        .on_hover_text(i18n::tr("120 dBµV/m は 1 V/m、160 dBµV/m は 100 V/m"));
                } else {
                    crate::widgets::unless(ui, why_not, egui::DragValue::new(&mut self.noise.limit).range(40.0..=200.0).speed(0.5).suffix(" dBµA/m"))
                        .on_hover_text(i18n::tr("120 dBµA/m は 1 A/m"));
                }
            });
            ui.horizontal(|ui| {
                if ui.button(i18n::tr("計算する")).on_hover_text(i18n::tr("回路図の最後の過渡解析の、後ろ半分 (立ち上がりのあと) の電流と電圧を使います。無いか回路図が変わっていれば先に実行します。過渡解析の長さは、スイッチングの周期が何十回か入るようにしてください")).clicked() {
                    self.noise.request = true;
                }
                ui.checkbox(&mut self.noise.overlay, i18n::tr("基板に重ねる")).on_hover_text(i18n::tr("強さを色で、届く範囲を黄色い線で基板に重ねます"));
            });
            if self.noise.electric {
                self.efield_results(ui);
                return;
            }
            match &self.noise.result {
                None => {
                    ui.label(egui::RichText::new(i18n::tr("「計算する」を押すと、回路図の過渡解析の電流から地図を作ります")).weak());
                }
                Some(Err(e)) => {
                    ui.colored_label(crate::theme::error(), e.as_str());
                }
                Some(Ok(m)) => {
                    let (flo, fhi) = (m.freqs.iter().cloned().fold(f64::INFINITY, f64::min), m.freqs.iter().cloned().fold(0.0, f64::max));
                    ui.label(i18n::trf!(
                        "いちばん強い所: {:.0} dBµA/m ({:.1}, {:.1} mm)・{:.0} dBµA/m 以上の面積 {:.0} mm²・周波数 {} 〜 {} の {} 本・{:.0} ms",
                        m.max_db,
                        m.at.x,
                        m.at.y,
                        m.limit_db,
                        m.area_mm2,
                        fmt_hz(flo),
                        fmt_hz(fhi),
                        m.freqs.len(),
                        self.noise.took_ms
                    ));
                    let mut go: Option<Point> = None;
                    ui.add_space(4.0);
                    ui.strong(i18n::tr("磁界を作るネット"));
                    egui::Grid::new("noise_nets").striped(true).show(ui, |ui| {
                        for h in ["ネット", "強さ", "届く範囲", "電流", "ベタの上", ""] {
                            ui.label(egui::RichText::new(i18n::tr_dyn(h)).small());
                        }
                        ui.end_row();
                        for s in &m.sources {
                            ui.label(&s.net).on_hover_text(i18n::tr_dyn(&s.hint));
                            ui.label(format!("{:.0} dB", s.peak_db));
                            ui.label(format!("{:.1} mm", s.range_mm)).on_hover_text(i18n::tr("このネットの配線から、磁界が目安の強さ以上のまま届くいちばん遠い距離"));
                            ui.label(format!("{}A", sim_core::format_value(s.amps))).on_hover_text(i18n::tr("帯の中の電流の実効値 (いちばん多く流れる配線)"));
                            ui.label(format!("{:.0} %", s.over_plane * 100.0)).on_hover_text(i18n::tr("配線の長さのうち、隣の層のベタの上を通る割合。ベタの上なら戻りの電流が真下を流れます"));
                            if ui.small_button(i18n::tr("見る")).on_hover_text(i18n::tr("いちばん強い所へ移ります")).clicked() {
                                go = Some(s.at);
                            }
                            ui.end_row();
                        }
                    });
                    if let Some(s) = m.sources.first() {
                        ui.label(egui::RichText::new(i18n::trf!("{}: {}", s.net, i18n::tr_dyn(&s.hint))).small());
                    }
                    if !m.slits.is_empty() {
                        ui.add_space(4.0);
                        ui.strong(i18n::tr("ベタの切れ目 (スリット) をまたぐ配線"));
                        for (k, s) in m.slits.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let way = match s.detour_mm {
                                    Some(d) => i18n::trf!("戻りの電流は {:.0} mm 回り道", d),
                                    None => i18n::tr("ベタが切れていて戻る道がありません").to_string(),
                                };
                                ui.label(i18n::trf!("{} が幅 {:.1} mm の切れ目をまたぐ ({:.1}, {:.1})・{}", s.net, s.gap_mm, s.at.x, s.at.y, way));
                                if ui.small_button(i18n::tr("見る")).on_hover_text(i18n::tr("そこへ移ります")).clicked() {
                                    go = Some(m.slits[k].at);
                                }
                            });
                        }
                    }
                    if !m.victims.is_empty() {
                        ui.add_space(4.0);
                        ui.strong(i18n::tr("雑音を拾いやすいネット"));
                        for v in &m.victims {
                            ui.horizontal(|ui| {
                                ui.label(i18n::trf!("{}: {:.0} dBµA/m (いちばん強い所より {:.0} dB 弱い)", v.net, v.db, v.below_peak_db))
                                    .on_hover_text(i18n::tr("帰還 (FB)・基準 (REF)・センサーやアナログの入力のネットの上の、いちばん強い磁界。強い所を通るなら、配線を離すか、ベタの上を短く通します"));
                                if ui.small_button(i18n::tr("見る")).clicked() {
                                    go = Some(v.at);
                                }
                            });
                        }
                    }
                    ui.label(egui::RichText::new(i18n::tr("目安です: 近くの磁界だけで、コイルの漏れ磁束・ケース・ケーブルは入りません (部品の中は本体の高さの半分を通る 1 本の道で見積もります)。同じ回路で配置や配線を変えたときの比べに使います")).small().weak());
                    if let Some(p) = go {
                        self.pan = Vec2::new(p.x as f32, p.y as f32);
                        self.zoom = self.zoom.max(12.0);
                    }
                }
            }
        }));
        if !open {
            self.noise.open = false;
        }
    }

    /// The leak map's controls and answers: per gate, how dirty the surface may get, the nets the leak comes from and where.
    fn leak_results(&mut self, ui: &mut egui::Ui) {
        use pcb_core::surfleak::DIRT_LEVELS;
        let now = self.noise.leak_custom as usize;
        let bar = crate::widgets::segment_bar(ui, &[("壊れたゲートから", None), ("ネットと電流を指定", None)], Some(now));
        if bar[0].clone().on_hover_text(i18n::tr("回路図の「汚れの漏れの点検」で壊れたゲート・ベースと、壊れる漏れの電流を使います")).clicked() {
            self.noise.leak_custom = false;
        }
        if bar[1].clone().on_hover_text(i18n::tr("漏れを入れたくないネット (計器の入力・高い抵抗の節) と、許せる漏れの電流を自分で決めます。許せる電流 = 許せる読みのずれ ÷ その節のインピーダンス (1 µV ÷ 1 MΩ = 1 pA)")).clicked() {
            self.noise.leak_custom = true;
        }
        if self.noise.leak_custom {
            ui.label(egui::RichText::new(i18n::tr("選んだネットのまわりの基板の表面を、汚れで電気が少し通る膜として解きます。ほかのネットの銅は、回路図の過渡解析でそのネットとの電圧の差がいちばん大きいときの電圧で漏れを押し込みます。同じ電圧に駆動したガード (ドリブンガード) は差が 0 なので漏れを入れません")).small());
            ui.horizontal(|ui| {
                ui.label(i18n::tr("守るネット"));
                let mut nets: Vec<String> = self.board.pads.iter().map(|p| p.net.clone()).filter(|n| !n.is_empty()).collect();
                nets.sort();
                nets.dedup();
                let shown = if self.noise.leak_net.is_empty() { i18n::tr("選ぶ").to_string() } else { self.noise.leak_net.clone() };
                egui::ComboBox::from_id_salt("leak_net").selected_text(shown).show_ui(ui, |ui| {
                    for n in nets {
                        let label = n.clone();
                        ui.selectable_value(&mut self.noise.leak_net, n, label);
                    }
                })
                .response
                .on_hover_text(i18n::tr("漏れを入れたくないネット。計器の入力・ADC の入力・高い抵抗でつながる節など"));
                ui.label(i18n::tr("許せる漏れ"));
                ui.add(egui::TextEdit::singleline(&mut self.noise.leak_amps).desired_width(60.0)).on_hover_text(i18n::tr("このネットに入ってよい漏れの電流 (A)。1p = 1 pA。許せる読みのずれ ÷ 節のインピーダンス"));
                ui.label("A");
            });
        } else {
            ui.label(egui::RichText::new(i18n::tr("回路図の「汚れの漏れの点検」で壊れたゲート・ベースのまわりの基板の表面を、汚れで電気が少し通る膜として解きます。銅は回路のいちばん高い電圧 (そのトランジスタのソース・エミッタから見て)、GND やソースなどほかのネットの銅は漏れを受け止めます (ガード)。ゲートへ入る漏れが、回路を壊す電流に届く汚れの程度を出します")).small());
        }
        ui.horizontal(|ui| {
            let why = if self.noise.leak_custom { "回路図の過渡解析 (まだなら実行します) の電圧を使います" } else { "回路図の最後の「汚れの漏れの点検」の答えを使います。まだなら、回路図の解析の「壊れたとき」で先に実行してください" };
            if ui.button(i18n::tr("計算する")).on_hover_text(i18n::tr_dyn(why)).clicked() {
                self.noise.request = true;
            }
            ui.checkbox(&mut self.noise.overlay, i18n::tr("基板に重ねる")).on_hover_text(i18n::tr("漏れの電流の通り道を色で、いちばん多い所の 1/10 を黄色い線で基板に重ねます"));
        });
        match &self.noise.result_l {
            None => {
                ui.label(egui::RichText::new(i18n::tr("「計算する」を押すと、地図を作ります")).weak());
            }
            Some(Err(e)) => {
                ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
            }
            Some(Ok(m)) => {
                let mut go: Option<Point> = None;
                let custom = self.noise.leak_custom_used;
                let heads = if custom { ["守るネット", "電流を超える表面の抵抗", "その汚れ", "多く漏れ込むネット"] } else { ["ゲート", "壊れ始める表面の抵抗", "その汚れ", "多く漏れ込むネット"] };
                egui::Grid::new("leak_map_rows").num_columns(4).striped(true).spacing([10.0, 2.0]).show(ui, |ui| {
                    for h in heads {
                        ui.label(egui::RichText::new(i18n::tr_dyn(h)).small().strong());
                    }
                    ui.end_row();
                    for v in &m.victims {
                        if v.part.is_empty() {
                            ui.label(v.net.as_str());
                        } else {
                            ui.label(format!("{} ({})", v.net, v.part));
                        }
                        if v.current_at_1 <= 0.0 {
                            ui.label(egui::RichText::new(i18n::tr("届かない")).color(crate::theme::ok()))
                                .on_hover_text(i18n::tr("高い電圧の銅からゲートへの表面の道が、ガード (GND やソースの銅) で全部さえぎられています"));
                            ui.label("");
                        } else {
                            let tip = if custom {
                                i18n::trf!(
                                    "表面の抵抗がこれより下がると、{} へ {}A より多く漏れ込みます。表面の抵抗が 1Ω/□ なら {}A、きれいな基板 (1 TΩ/□) で {}A (抵抗に反比例)",
                                    v.net,
                                    sim_core::format_value(v.breaks_at),
                                    sim_core::format_value(v.current_at_1),
                                    sim_core::format_value(v.current_at_1 / 1e12)
                                )
                            } else {
                                i18n::trf!(
                                    "表面の抵抗がこれより下がると、ゲートへ {}A より多く漏れ込み、回路の点検で壊れた漏れに届きます。表面の抵抗が 1Ω/□ なら {}A (抵抗に反比例)",
                                    sim_core::format_value(v.breaks_at),
                                    sim_core::format_value(v.current_at_1)
                                )
                            };
                            ui.label(format!("{}Ω/□", si(v.rho_break))).on_hover_text(tip);
                            match v.level() {
                                Some(k) => {
                                    let color = if k <= 2 { crate::theme::error() } else { crate::theme::warn() };
                                    let name = if custom && k == 0 { i18n::tr("きれいでも超える").to_string() } else { i18n::tr_dyn(DIRT_LEVELS[k].1) };
                                    let label = ui.label(egui::RichText::new(name).color(color));
                                    if custom {
                                        label.on_hover_text(i18n::trf!(
                                            "{} (表面の抵抗 {}Ω/□ 程度) で、許せる漏れを超えます。{}",
                                            i18n::tr_dyn(DIRT_LEVELS[k].2),
                                            si(DIRT_LEVELS[k].0),
                                            if k == 0 { "新しいきれいな基板でも超えます。このネットを同じ電圧に駆動したガードの銅 (ドリブンガード) で囲む・離す・スリットを入れる・コーティングで湿気を防ぐ。部品自身の足どうし (分圧の抵抗など) の表面はガードで防げないので、大きいサイズの部品にする" } else { "ガードで囲む・離す・コーティングで、汚れに強くできます" }
                                        ));
                                    } else {
                                        label.on_hover_text(i18n::trf!(
                                        "{} (表面の抵抗 {}Ω/□ 程度) で壊れます。{}",
                                        i18n::tr_dyn(DIRT_LEVELS[k].2),
                                        si(DIRT_LEVELS[k].0),
                                        if k <= 2 { "ふつうに起こる汚れで壊れる弱い所です。高い電圧の銅とゲートの間に GND やソースの線 (ガード) を通す、離す、スリットを入れる、ゲートを下げる抵抗を小さくする" } else { "水の膜や塩分まで汚れないと壊れません" }
                                    ));
                                    }
                                }
                                None => {
                                    ui.label(egui::RichText::new(i18n::tr("水の膜でも大丈夫")).color(crate::theme::ok()));
                                }
                            }
                        }
                        ui.horizontal(|ui| {
                            let total = v.current_at_1.max(1e-300);
                            let list: Vec<String> = v.sources.iter().take(2).map(|s| i18n::trf!("{} {:.0}% (隙間 {:.1} mm)", s.net, 100.0 * s.current_at_1 / total, s.gap_mm)).collect();
                            ui.label(list.join("・"));
                            if v.current_at_1 > 0.0 && ui.small_button(i18n::tr("見る")).on_hover_text(i18n::tr("漏れがいちばん多く入る所へ移ります")).clicked() {
                                go = Some(v.at);
                            }
                        });
                        ui.end_row();
                    }
                });
                if !m.missing.is_empty() {
                    ui.label(egui::RichText::new(i18n::trf!("基板の表と裏に銅のないゲート: {}", m.missing.join(", "))).small().color(crate::theme::warn()));
                }
                ui.label(egui::RichText::new(i18n::trf!(
                    "汚れの程度の目安: {} ({:.0} ms)。表面の抵抗の値は、ソルダーレジスト・フラックスの残り・ほこり・湿気・塩分で桁で変わる目安です。同じ回路で配置や配線を変えたときの比べに使います",
                    DIRT_LEVELS.iter().map(|l| format!("{} {}Ω/□", i18n::tr_dyn(l.1), si(l.0))).collect::<Vec<_>>().join("・"),
                    self.noise.took_ms
                ))
                .small()
                .weak());
                if let Some(p) = go {
                    self.pan = Vec2::new(p.x as f32, p.y as f32);
                    self.zoom = self.zoom.max(12.0);
                }
            }
        }
    }

    /// The electric map's answers: the swinging nets and the couplings into the quiet nets.
    fn efield_results(&mut self, ui: &mut egui::Ui) {
        match &self.noise.result_e {
            None => {
                ui.label(egui::RichText::new(i18n::tr("「計算する」を押すと、回路図の過渡解析の電圧から地図を作ります")).weak());
            }
            Some(Err(e)) => {
                ui.colored_label(crate::theme::error(), e.as_str());
            }
            Some(Ok(m)) => {
                let (flo, fhi) = (m.freqs.iter().cloned().fold(f64::INFINITY, f64::min), m.freqs.iter().cloned().fold(0.0, f64::max));
                ui.label(i18n::trf!(
                    "いちばん強い所: {:.0} dBµV/m ({:.1}, {:.1} mm)・{:.0} dBµV/m 以上の面積 {:.0} mm²・周波数 {} 〜 {} の {} 本・銅を {:.1} mm の {} 個に分けて {:.0} ms",
                    m.max_db,
                    m.at.x,
                    m.at.y,
                    m.limit_db,
                    m.area_mm2,
                    fmt_hz(flo),
                    fmt_hz(fhi),
                    m.freqs.len(),
                    m.patch_mm,
                    m.patches,
                    self.noise.took_ms
                ));
                let mut go: Option<Point> = None;
                ui.add_space(4.0);
                ui.strong(i18n::tr("電界を作るネット"));
                egui::Grid::new("efield_nets").striped(true).show(ui, |ui| {
                    for h in ["ネット", "強さ", "届く範囲", "電圧", "銅の広さ", ""] {
                        ui.label(egui::RichText::new(i18n::tr_dyn(h)).small());
                    }
                    ui.end_row();
                    for s in &m.sources {
                        ui.label(&s.net).on_hover_text(i18n::tr_dyn(&s.hint));
                        ui.label(format!("{:.0} dB", s.peak_db));
                        ui.label(format!("{:.1} mm", s.range_mm)).on_hover_text(i18n::tr("このネットの銅から、電界が目安の強さ以上のまま届くいちばん遠い距離"));
                        ui.label(format!("{}V", sim_core::format_value(s.volts))).on_hover_text(i18n::tr("帯の中の電圧の実効値"));
                        ui.label(format!("{:.0} mm²", s.copper_mm2)).on_hover_text(i18n::tr("このネットの銅 (パッド・配線・ベタ) の広さ。表と裏の合計"));
                        if ui.small_button(i18n::tr("見る")).on_hover_text(i18n::tr("いちばん強い所へ移ります")).clicked() {
                            go = Some(s.at);
                        }
                        ui.end_row();
                    }
                });
                if let Some(s) = m.sources.first() {
                    ui.label(egui::RichText::new(i18n::trf!("{}: {}", s.net, i18n::tr_dyn(&s.hint))).small());
                }
                if !m.couplings.is_empty() {
                    ui.add_space(4.0);
                    ui.strong(i18n::tr("雑音を拾いやすいネットへの結合"));
                    for c in &m.couplings {
                        ui.horizontal(|ui| {
                            ui.label(i18n::trf!("{} → {}: {:.3} pF・雑音電流 {}A", c.from, c.to, c.pf, sim_core::format_value(c.amps))).on_hover_text(i18n::tr_dyn(&c.hint));
                            if ui.small_button(i18n::tr("見る")).on_hover_text(i18n::tr("いちばん多く入る所へ移ります")).clicked() {
                                go = Some(c.at);
                            }
                        });
                    }
                    if let Some(c) = m.couplings.first() {
                        ui.label(egui::RichText::new(i18n::tr_dyn(&c.hint)).small());
                    }
                }
                ui.label(egui::RichText::new(i18n::tr("目安です: 回路の GND を遠くの 0 V とし、基板の FR-4 は層の間の誘電率として入れています。部品の本体・ヒートシンク・ケース・ケーブルは入りません。同じ回路で配置や銅の形を変えたときの比べに使います")).small().weak());
                if let Some(p) = go {
                    self.pan = Vec2::new(p.x as f32, p.y as f32);
                    self.zoom = self.zoom.max(12.0);
                }
            }
        }
    }
}

/// The map shown on the board, from either field.
struct Shown {
    x0: f64,
    y0: f64,
    d: f64,
    w: usize,
    h: usize,
    db: Vec<f64>,
    max_db: f64,
    limit_db: f64,
    unit: &'static str,
    /// 0 magnetic, 1 electric, 2 the leak over the surface: the colours.
    kind: u8,
    /// Marks with their names: the slits, or where the strongest couplings land.
    marks: Vec<(Point, String)>,
}

/// The line where the field reaches the level: yellow, against the blues of the map.
const LINE: Color32 = Color32::from_rgb(255, 214, 40);

/// The map's colours, 0 (weak) to 1 (strong). Magnetic: navy, blue, cyan, pale mint; electric: deep purple, violet, lilac, pale
/// lavender. Cold colours both, so neither is taken for the heat map's black-red-yellow, and apart from each other in a picture; the
/// lightness rises all the way, so they read in grey and for every colour vision too.
fn noise_color(f: f64, kind: u8) -> [u8; 3] {
    const H: [(f64, [f64; 3]); 4] = [(0.0, [18.0, 24.0, 82.0]), (0.4, [36.0, 96.0, 214.0]), (0.75, [40.0, 196.0, 228.0]), (1.0, [210.0, 255.0, 236.0])];
    const E: [(f64, [f64; 3]); 4] = [(0.0, [38.0, 14.0, 66.0]), (0.4, [118.0, 46.0, 192.0]), (0.75, [190.0, 124.0, 242.0]), (1.0, [246.0, 226.0, 255.0])];
    // the leak: dark olive, moss, yellow-green, pale straw (the colour of dirt, apart from both fields and from the heat map)
    const L: [(f64, [f64; 3]); 4] = [(0.0, [34.0, 36.0, 12.0]), (0.4, [104.0, 112.0, 30.0]), (0.75, [178.0, 196.0, 60.0]), (1.0, [250.0, 248.0, 196.0])];
    let stops = match kind {
        1 => &E,
        2 => &L,
        _ => &H,
    };
    let f = f.clamp(0.0, 1.0);
    let k = stops.windows(2).position(|w| f <= w[1].0).unwrap_or(stops.len() - 2);
    let ((f0, a), (f1, b)) = (stops[k], stops[k + 1]);
    let t = ((f - f0) / (f1 - f0)).clamp(0.0, 1.0);
    [0, 1, 2].map(|i| (a[i] + (b[i] - a[i]) * t).round() as u8)
}

/// A large resistance with its prefix: 7.7 M, 100 G, 1 T.
fn si(v: f64) -> String {
    let (scale, p) = [(1e12, "T"), (1e9, "G"), (1e6, "M"), (1e3, "k")].into_iter().find(|(s, _)| v >= *s).unwrap_or((1.0, ""));
    let x = v / scale;
    if x >= 10.0 { format!("{x:.0} {p}") } else { format!("{x:.1} {p}") }
}

/// A frequency as 150 kHz / 2.7 MHz.
fn fmt_hz(f: f64) -> String {
    if f >= 1e6 {
        format!("{:.2} MHz", f / 1e6)
    } else if f >= 1e3 {
        format!("{:.0} kHz", f / 1e3)
    } else {
        format!("{f:.0} Hz")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A net and a current given by hand on the meter's input board: 1 pA into the 0.9 MΩ input is passed even on a clean board
    /// without a guard (most from the 30 V input through R1's own pads), a guard pour at the buffer's output takes VIN's part away.
    #[test]
    fn the_leak_map_for_a_given_net_and_current_shows_the_guard() {
        let map = |file: &str| {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../docs/examples/{file}"));
            let p = crate::project::load(&path).unwrap();
            let c = sim_core::from_schematic(&p.schematic).unwrap();
            let tr = sim_core::transient(&c, &sim_core::TranSettings { tstop: 1e-3, tstep: 1e-5, uic: false }).unwrap();
            let waves = pcb_core::creepage::CreepInput::from_signals(tr.signals.iter().map(|s| (s.name.as_str(), s.values.as_slice())));
            let mut b = BoardEditor { board: p.board.clone(), ..Default::default() };
            b.open_leak_map();
            b.noise.leak_custom = true;
            assert!(b.custom_leak_input(&waves).is_err(), "no net chosen yet");
            b.noise.leak_net = "AIN".into();
            b.noise.leak_amps = "1p".into();
            b.run_leak_map(b.custom_leak_input(&waves));
            let ctx = egui::Context::default();
            let mut out = ctx.run_ui(Default::default(), |ui| b.noise_window(ui.ctx()));
            out.textures_delta.clear();
            b.noise.result_l.unwrap().unwrap().victims.remove(0)
        };
        let bare = map("meter_leak_bare.ccproj");
        assert!(bare.rho_break > 1e13 && bare.level() == Some(0) && bare.sources[0].net == "VIN", "{bare:?}");
        let guard = map("meter_leak_guard.ccproj");
        assert!(guard.current_at_1 < 0.5 * bare.current_at_1 && !guard.sources.iter().any(|s| s.net == "VIN"), "{guard:?}");
    }

    /// The schematic's "基板で確かめる" path on the sample board: the schematic's leak check (from the bus only, to be quick) gives the
    /// board's input, the map finds both gates breaking under a wet, salty film, and the window and the overlay draw it.
    #[test]
    fn the_leak_map_of_the_sample_board_shows_the_weak_gates() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/gate_leak_board.ccproj");
        let p = crate::project::load(&path).unwrap();
        let mut sch = crate::schematic::SchEditor::default();
        sch.sch = p.schematic.clone();
        assert!(sch.leak_board_input().is_err(), "no leak check yet");
        let c = sim_core::from_schematic(&p.schematic).unwrap();
        let s = sim_core::leakage::LeakSettings { tran: sim_core::TranSettings { tstop: 0.1, tstep: 1e-4, uic: false }, from: vec!["HV".into()], to: vec![] };
        sch.leak.view = Some(sim_core::leakage::leak_check(&p.schematic, &c, &s));
        let mut b = BoardEditor { board: p.board.clone(), ..Default::default() };
        b.open_leak_map();
        assert!(b.take_leak_request() && !b.take_noise_request());
        b.run_leak_map(sch.leak_board_input());
        let m = b.noise.result_l.as_ref().unwrap().as_ref().unwrap();
        assert_eq!(m.victims.len(), 2, "{:?}", m.victims);
        assert!(m.victims.iter().all(|v| v.level() == Some(3)), "{:?}", m.victims.iter().map(|v| v.rho_break).collect::<Vec<_>>());
        assert!(b.shown_noise().is_some_and(|s| s.kind == 2 && s.marks.len() == 2));
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            b.noise_window(ui.ctx());
            let rect = ui.max_rect();
            b.draw_noise(ui.painter(), rect);
        });
        out.textures_delta.clear();
    }
}
