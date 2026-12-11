//! The "ノイズの地図" window: the magnetic field the switching currents make near the board (`pcb_core::noisemap`), from the
//! schematic's transient run, coloured over the board with a line where it reaches the chosen level, the nets that make it with how far it
//! reaches, the tracks crossing a slit in the plane under them, and the quiet nets in it. The App hands the currents over when the window
//! asks for them (`take_noise_request`, `run_noise_map`).

use super::*;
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
    /// Measure the reach to `limit` (dBµA/m) instead of 20 dB under the strongest field.
    pub fixed_limit: bool,
    pub limit: f64,
    pub result: Option<Result<NoiseMap, String>>,
    request: bool,
    texture: Option<egui::TextureHandle>,
    pub took_ms: f64,
}

impl Default for NoiseView {
    fn default() -> Self {
        Self { open: false, overlay: true, band: 0, spec: NoiseSpec::default(), fixed_limit: false, limit: 120.0, result: None, request: false, texture: None, took_ms: 0.0 }
    }
}

impl BoardEditor {
    pub fn open_noise_view(&mut self) {
        self.noise.open = true;
    }

    /// Whether the window asked for a map (the App then takes the currents from the schematic's transient run).
    pub(crate) fn take_noise_request(&mut self) -> bool {
        std::mem::take(&mut self.noise.request)
    }

    /// The map with these currents (or why there are none).
    pub(crate) fn run_noise_map(&mut self, input: Result<NoiseInput, String>) {
        let t0 = std::time::Instant::now();
        self.noise.texture = None;
        let (lo, hi) = (BANDS[self.noise.band].1, BANDS[self.noise.band].2);
        let spec = NoiseSpec { f_lo: lo, f_hi: hi, limit_db: self.noise.fixed_limit.then_some(self.noise.limit), ..self.noise.spec };
        self.noise.result = Some(input.and_then(|i| pcb_core::noisemap::noise_map(&self.board, &i, &spec)));
        self.noise.took_ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.noise.overlay = true;
    }

    /// The map over the board (after the copper), with the line where it reaches the level and the slits.
    pub(super) fn draw_noise(&mut self, painter: &egui::Painter, rect: Rect) {
        if !self.noise.overlay || !self.noise.open {
            return;
        }
        let Some(Ok(m)) = &self.noise.result else { return };
        // colours from 40 dB under the strongest to the strongest
        let (lo, hi) = (m.max_db - 40.0, m.max_db);
        if self.noise.texture.is_none() {
            let mut img = egui::ColorImage::new([m.w, m.h], vec![Color32::TRANSPARENT; m.w * m.h]);
            for (c, v) in m.db.iter().enumerate() {
                if v.is_finite() && *v > lo {
                    let [r, g, b] = noise_color((v - lo) / (hi - lo));
                    let (i, j) = (c % m.w, m.h - 1 - c / m.w);
                    img.pixels[j * m.w + i] = Color32::from_rgba_unmultiplied(r, g, b, 160);
                }
            }
            self.noise.texture = Some(painter.ctx().load_texture("noise_map", img, egui::TextureOptions::LINEAR));
        }
        let Some(Ok(m)) = &self.noise.result else { return };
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
        for s in &m.slits {
            let p = self.to_screen(rect, s.at);
            painter.circle_stroke(p, 9.0, egui::Stroke::new(2.0, Color32::from_rgb(255, 80, 200)));
            painter.text(p + egui::vec2(11.0, -11.0), egui::Align2::LEFT_BOTTOM, i18n::tr("スリット"), font.clone(), Color32::from_rgb(255, 80, 200));
        }
        // the scale, at the canvas's bottom left
        let bar = Rect::from_min_size(Pos2::new(rect.left() + 56.0, rect.bottom() - 34.0), egui::vec2(160.0, 10.0));
        for k in 0..32 {
            let [r, g, b] = noise_color(k as f64 / 31.0);
            let x0 = bar.left() + bar.width() * k as f32 / 32.0;
            painter.rect_filled(Rect::from_min_size(Pos2::new(x0, bar.top()), egui::vec2(bar.width() / 32.0 + 0.5, bar.height())), 0.0, Color32::from_rgb(r, g, b));
        }
        painter.text(Pos2::new(bar.left(), bar.top() - 2.0), egui::Align2::LEFT_BOTTOM, format!("{lo:.0}"), font.clone(), Color32::WHITE);
        painter.text(Pos2::new(bar.right(), bar.top() - 2.0), egui::Align2::RIGHT_BOTTOM, format!("{hi:.0} dBµA/m"), font.clone(), Color32::WHITE);
        painter.text(Pos2::new(bar.right() + 8.0, bar.center().y), egui::Align2::LEFT_CENTER, i18n::trf!("ノイズの地図 (磁界)・黄色い線 = {:.0} dBµA/m", m.limit_db), font, Color32::WHITE);
    }

    pub fn noise_window(&mut self, ctx: &egui::Context) {
        if !self.noise.open {
            return;
        }
        let mut open = true;
        egui::Window::new(i18n::tr("ノイズの地図 (磁界)")).id(egui::Id::new("noise_window")).open(&mut open).default_width(500.0).default_pos([(ctx.content_rect().right() - 540.0).max(420.0), 120.0]).show(ctx, |ui| {
            ui.label(egui::RichText::new(i18n::tr("回路図の過渡解析の電流が、基板の配線を流れて作る磁界を、基板の上の高さで計算します。電流の輪が大きいほど、磁界は強く遠くまで届きます。隣の層のベタ (GND) は配線の真下に戻りの電流を流して輪を小さくし、ベタの切れ目 (スリット) をまたぐと戻りの電流が回り道をして輪が大きくなります")).small());
            ui.horizontal(|ui| {
                ui.label(i18n::tr("帯"));
                egui::ComboBox::from_id_salt("noise_band").selected_text(BANDS[self.noise.band].0).show_ui(ui, |ui| {
                    for (k, b) in BANDS.iter().enumerate() {
                        ui.selectable_value(&mut self.noise.band, k, b.0).on_hover_text(i18n::tr_dyn(b.3));
                    }
                });
                ui.label(i18n::tr("高さ"));
                ui.add(egui::DragValue::new(&mut self.noise.spec.height_mm).range(0.5..=50.0).speed(0.1).suffix(" mm"))
                    .on_hover_text(i18n::tr("基板の面から測る高さ。近くで測る磁界のプローブを、基板の上に持つ高さです。近いほど配線 1 本ずつの形が、遠いほど電流の輪の大きさが効きます"));
                ui.checkbox(&mut self.noise.spec.bottom, i18n::tr("裏面の側")).on_hover_text(i18n::tr("基板の裏面の下で計算します。ベタの層は、その向こうの配線の磁界を隠します"));
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.noise.fixed_limit, i18n::tr("届く範囲の目安"))
                    .on_hover_text(i18n::tr("黄色い線と「届く範囲」を、この強さで測ります。違う基板や配置を比べるときは、同じ値にします。切ると、いちばん強い所より 20 dB 弱い所までを範囲にします"));
                let why_not = (!self.noise.fixed_limit).then_some("左のチェックを入れると、自分で決めた強さで測れます");
                crate::widgets::unless(ui, why_not, egui::DragValue::new(&mut self.noise.limit).range(40.0..=200.0).speed(0.5).suffix(" dBµA/m"))
                    .on_hover_text(i18n::tr("120 dBµA/m は 1 A/m"));
            });
            ui.horizontal(|ui| {
                if ui.button(i18n::tr("計算する")).on_hover_text(i18n::tr("回路図の最後の過渡解析の、後ろ半分 (立ち上がりのあと) の電流を使います。まだなら回路図の「過渡解析」をスイッチングの周期が何十回か入る長さで実行してください")).clicked() {
                    self.noise.request = true;
                }
                ui.checkbox(&mut self.noise.overlay, i18n::tr("基板に重ねる")).on_hover_text(i18n::tr("磁界の強さを色で、届く範囲を黄色い線で基板に重ねます"));
            });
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
                    ui.label(egui::RichText::new(i18n::tr("目安です: 近くの磁界だけで、部品の本体・ケース・ケーブルは入りません。同じ回路で配置や配線を変えたときの比べに使います")).small().weak());
                    if let Some(p) = go {
                        self.pan = Vec2::new(p.x as f32, p.y as f32);
                        self.zoom = self.zoom.max(12.0);
                    }
                }
            }
        });
        if !open {
            self.noise.open = false;
        }
    }
}

/// The line where the field reaches the level: yellow, against the blues of the map.
const LINE: Color32 = Color32::from_rgb(255, 214, 40);

/// The map's colours, 0 (weak) to 1 (strong): navy, blue, cyan, pale mint. Cold colours, so the map is not taken for the heat map's
/// black-red-yellow; the lightness rises all the way, so it reads in grey and for every colour vision too.
fn noise_color(f: f64) -> [u8; 3] {
    const STOPS: [(f64, [f64; 3]); 4] = [(0.0, [18.0, 24.0, 82.0]), (0.4, [36.0, 96.0, 214.0]), (0.75, [40.0, 196.0, 228.0]), (1.0, [210.0, 255.0, 236.0])];
    let f = f.clamp(0.0, 1.0);
    let k = STOPS.windows(2).position(|w| f <= w[1].0).unwrap_or(STOPS.len() - 2);
    let ((f0, a), (f1, b)) = (STOPS[k], STOPS[k + 1]);
    let t = ((f - f0) / (f1 - f0)).clamp(0.0, 1.0);
    [0, 1, 2].map(|i| (a[i] + (b[i] - a[i]) * t).round() as u8)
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
