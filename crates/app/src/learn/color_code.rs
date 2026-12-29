//! Practice at reading a resistor's colour code (P2b): a resistor with four or five bands is drawn, the learner types its value,
//! and a wrong answer is told apart (the zeros, the end it was read from, a figure). Opened from 「学ぶ」.

use eframe::egui::{self, Color32};
use part_lib::series::{compose, mantissas, ohms_text, parse_ohms};
use pcb_core::body::{BandColor, ColorCode, band_places};

/// A resistor to read.
#[derive(Clone, Debug, PartialEq)]
struct Question {
    ohms: f64,
    code: ColorCode,
    /// Drawn with its tolerance band on the left (a real one lies either way).
    flipped: bool,
}

/// What an answer was.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict {
    Right,
    /// Not a resistance.
    Unreadable,
    /// The figures are right, the number of zeros is not.
    Zeros,
    /// The value read from the tolerance end.
    OtherEnd,
    Wrong,
}

impl Question {
    /// The `n`th question of a seed: E24 values with four bands, E96 with five, 1 Ω to 1 MΩ.
    fn new(seed: u64, five: bool, flip: bool) -> Self {
        // splitmix64: neighbouring seeds give unrelated numbers
        let mut z = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let set = mantissas(five);
        let ohms = compose(set[(z % set.len() as u64) as usize], ((z >> 16) % 6) as i32);
        let code = if five {
            ColorCode { bands: 5, tolerance_pct: 1.0, body: Some([120, 170, 205]) }
        } else {
            ColorCode { bands: 4, tolerance_pct: 5.0, body: Some([215, 185, 140]) }
        };
        Question { ohms, code, flipped: flip && (z >> 32) & 1 == 1 }
    }

    fn bands(&self) -> Vec<BandColor> {
        self.code.bands_for(self.ohms).unwrap_or_default()
    }

    fn judge(&self, answer: &str) -> Verdict {
        let Some(x) = parse_ohms(answer).filter(|x| x.is_finite() && *x > 0.0) else { return Verdict::Unreadable };
        let same = |a: f64, b: f64| (a / b - 1.0).abs() < 1e-3;
        if same(x, self.ohms) {
            return Verdict::Right;
        }
        let tens = (x / self.ohms).log10().round();
        if tens != 0.0 && same(x, self.ohms * 10f64.powf(tens)) {
            return Verdict::Zeros;
        }
        let mut back = self.bands();
        back.reverse();
        if value(&back).is_some_and(|b| same(x, b)) {
            return Verdict::OtherEnd;
        }
        Verdict::Wrong
    }

    /// How the bands are read, one after another: "黄 4・紫 7・赤 ×100・金 ±5 % → 47 × 100 = 4.7kΩ".
    fn working(&self) -> String {
        let b = self.bands();
        let n = b.len().saturating_sub(2);
        let figures: String = b[..n].iter().filter_map(|x| if let BandColor::Digit(d) = x { Some(char::from(b'0' + d)) } else { None }).collect();
        let mut words: Vec<String> = b[..n].iter().zip(figures.chars()).map(|(x, d)| format!("{} {d}", i18n::tr_dyn(x.name()))).collect();
        let times = multiplier(b[n]);
        words.push(format!("{} ×{}", i18n::tr_dyn(b[n].name()), times));
        words.push(format!("{} ±{} %", i18n::tr_dyn(b[n + 1].name()), self.code.tolerance_pct));
        format!("{} → {figures} × {times} = {}Ω", words.join("・"), shown(self.ohms))
    }
}

/// The value as a learner writes it (`1M`, not the simulator's `1Meg`).
fn shown(ohms: f64) -> String {
    ohms_text(ohms).replace("Meg", "M")
}

fn multiplier(b: BandColor) -> String {
    match b {
        BandColor::Digit(d) if d < 3 => 10u32.pow(d as u32).to_string(),
        BandColor::Digit(d) if d < 6 => format!("{}k", 10u32.pow(d as u32 - 3)),
        BandColor::Digit(d) => format!("{}M", 10u32.pow(d as u32 - 6)),
        BandColor::Gold => "0.1".into(),
        BandColor::Silver => "0.01".into(),
    }
}

/// The value a row of bands stands for, if it can start at that end.
fn value(b: &[BandColor]) -> Option<f64> {
    let n = b.len().checked_sub(2)?;
    let mut m = 0.0;
    for x in &b[..n] {
        let BandColor::Digit(d) = x else { return None };
        m = m * 10.0 + *d as f64;
    }
    let e = match b[n] {
        BandColor::Digit(d) => d as i32,
        BandColor::Gold => -1,
        BandColor::Silver => -2,
    };
    Some(m * 10f64.powi(e))
}

pub struct ColorPractice {
    pub open: bool,
    five: bool,
    flip: bool,
    /// Grows by one a question; the first comes from the clock, so a new run asks other values.
    seed: u64,
    q: Question,
    answer: String,
    verdict: Option<Verdict>,
    /// The answer has been given or shown: the next press goes on.
    settled: bool,
    asked: u32,
    right: u32,
    /// Put the cursor in the answer box on the next frame.
    focus: bool,
}

impl Default for ColorPractice {
    fn default() -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_secs());
        Self { open: false, five: false, flip: false, seed, q: Question::new(seed, false, false), answer: String::new(), verdict: None, settled: false, asked: 0, right: 0, focus: true }
    }
}

impl ColorPractice {
    /// Opens the window; `first` asks a fixed question (a screenshot shows the same one every time).
    pub fn open_at(&mut self, first: Option<u64>) {
        self.open = true;
        self.focus = true;
        if let Some(s) = first {
            self.seed = s;
            self.next();
        }
    }

    fn next(&mut self) {
        self.seed = self.seed.wrapping_add(1);
        self.q = Question::new(self.seed, self.five, self.flip);
        self.answer.clear();
        (self.verdict, self.settled, self.focus) = (None, false, true);
    }

    fn check(&mut self) {
        let v = self.q.judge(&self.answer);
        // only the first try at a question counts; an answer that is no number is not a try
        if v != Verdict::Unreadable {
            if self.verdict.is_none_or(|x| x == Verdict::Unreadable) {
                self.asked += 1;
                self.right += (v == Verdict::Right) as u32;
            }
            self.settled = v == Verdict::Right;
        }
        self.verdict = Some(v);
        self.focus = true;
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = true;
        egui::Window::new(i18n::tr("抵抗の色を読む練習")).open(&mut open).default_pos(crate::widgets::beside_panel()).default_size([460.0, 430.0]).resizable(true).show(ctx, |ui| crate::widgets::window_body(ui, |ui| self.ui(ui)));
        self.open = open;
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        ui.label(i18n::tr("この抵抗は何 Ω でしょう?"));
        resistor(ui, &self.q);
        let mut go = false;
        ui.horizontal(|ui| {
            let done = self.settled.then_some("答えが出ています。「次の抵抗」を押してください");
            let r = crate::widgets::unless(ui, done, egui::TextEdit::singleline(&mut self.answer).hint_text("4.7k").desired_width(110.0)).on_hover_text(i18n::tr("例: 220、4.7k、1M (メガ)。Enter でも答えられます"));
            ui.label("Ω");
            // Enter answers, and on a settled question goes on
            go = (r.lost_focus() || self.settled) && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if std::mem::take(&mut self.focus) && !self.settled {
                r.request_focus();
            }
            let label = if self.settled { i18n::tr("次の抵抗") } else { i18n::tr("答える") };
            let why = (!self.settled && self.answer.trim().is_empty()).then_some("先に抵抗値を入れてください");
            go |= crate::widgets::primary_button(ui, why, label).clicked();
            go &= why.is_none();
            if !self.settled && ui.button(i18n::tr("答えを見る")).on_hover_text(i18n::tr("読み方と答えを出します。この問題は正解に数えません")).clicked() {
                if self.verdict.is_none_or(|v| v == Verdict::Unreadable) {
                    self.asked += 1;
                }
                (self.settled, self.verdict) = (true, None);
            }
        });
        if go {
            if self.settled { self.next() } else { self.check() }
        }
        match self.verdict {
            Some(Verdict::Right) => _ = ui.colored_label(crate::theme::ok(), i18n::tr("✔ 正解です")),
            Some(Verdict::Unreadable) => _ = ui.colored_label(crate::theme::warn(), i18n::tr("抵抗値として読めません。220、4.7k、1M のように入れてください")),
            Some(Verdict::Zeros) => _ = ui.colored_label(crate::theme::warn(), i18n::tr("数字は合っていますが、桁が違います。許容差の 1 つ手前の帯が「0 の数」です")),
            Some(Verdict::OtherEnd) => _ = ui.colored_label(crate::theme::warn(), i18n::tr("反対の端から読んだ値です。ほかの帯から離れている帯 (許容差) を右にして、左から読みます")),
            Some(Verdict::Wrong) => _ = ui.colored_label(crate::theme::warn(), i18n::tr("違います。下の表で、帯を 1 本ずつ数字にしてみてください")),
            None => {}
        }
        if self.settled {
            ui.add(egui::Label::new(self.q.working()).wrap());
        }
        ui.add_space(crate::theme::SPACE_S);
        ui.horizontal(|ui| {
            let mut five = self.five;
            ui.selectable_value(&mut five, false, i18n::tr("4 本の帯")).on_hover_text(i18n::tr("±5 % の炭素皮膜抵抗など。数字 2 本・0 の数・許容差"));
            ui.selectable_value(&mut five, true, i18n::tr("5 本の帯")).on_hover_text(i18n::tr("±1 % の金属皮膜抵抗など。数字 3 本・0 の数・許容差"));
            let mut flip = self.flip;
            ui.checkbox(&mut flip, i18n::tr("向きも混ぜる")).on_hover_text(i18n::tr("実物は、どちら向きに置かれているか分かりません。許容差の帯がほかの帯から離れているほうを、右にして読みます"));
            if (five, flip) != (self.five, self.flip) {
                (self.five, self.flip) = (five, flip);
                self.next();
            }
        });
        ui.label(i18n::trf!("正解 {} / {}", self.right, self.asked)).on_hover_text(i18n::tr("1 回目の答えで当たった数 / 答えた問題の数"));
        ui.separator();
        table(ui);
    }
}

/// The resistor lying down with its leads and bands.
fn resistor(ui: &mut egui::Ui, q: &Question) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(420.0), 96.0), egui::Sense::hover());
    let p = ui.painter();
    let body = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width() * 0.6, 56.0));
    p.line_segment([rect.left_center(), rect.right_center()], egui::Stroke::new(3.0, Color32::from_gray(165)));
    let [r, g, b] = q.code.body.unwrap_or([215, 185, 140]);
    p.rect_filled(body, 14.0, Color32::from_rgb(r, g, b));
    let bands = q.bands();
    for (c, at) in bands.iter().zip(band_places(bands.len())) {
        let at = if q.flipped { 1.0 - *at as f32 } else { *at as f32 };
        let [r, g, b] = c.rgb();
        let x = body.left() + body.width() * at;
        p.rect_filled(egui::Rect::from_center_size(egui::pos2(x, body.center().y), egui::vec2(body.width() * 0.055, body.height())), 0.0, Color32::from_rgb(r, g, b));
    }
    // the names of the colours, for eyes that do not tell them apart
    let mut names: Vec<String> = bands.iter().map(|b| i18n::tr_dyn(b.name())).collect();
    if q.flipped {
        names.reverse();
    }
    resp.on_hover_text(i18n::trf!("左から: {}", names.join("・")));
}

/// The colours and what they stand for.
fn table(ui: &mut egui::Ui) {
    let all: Vec<BandColor> = (0..=9).map(BandColor::Digit).chain([BandColor::Gold, BandColor::Silver]).collect();
    egui::Grid::new("color_code_table").num_columns(8).spacing([10.0, 4.0]).show(ui, |ui| {
        for _ in 0..2 {
            ui.label("");
            for t in ["色", "数字", "0 の数 (倍率)"] {
                ui.small(i18n::tr(t));
            }
        }
        ui.end_row();
        for k in 0..6 {
            for c in [all[k], all[k + 6]] {
                let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 14.0), egui::Sense::hover());
                let [cr, cg, cb] = c.rgb();
                ui.painter().rect_filled(r, 2.0, Color32::from_rgb(cr, cg, cb));
                ui.painter().rect_stroke(r, 2.0, egui::Stroke::new(0.5, Color32::from_gray(120)), egui::StrokeKind::Inside);
                ui.label(i18n::tr_dyn(c.name()));
                ui.label(if let BandColor::Digit(d) = c { d.to_string() } else { "-".into() });
                ui.label(format!("×{}", multiplier(c)));
            }
            ui.end_row();
        }
    });
    ui.small(i18n::tr("許容差の帯: 金 ±5 %・銀 ±10 %・茶 ±1 %・赤 ±2 %"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(ohms: f64, five: bool) -> Question {
        Question { ohms, ..Question::new(1, five, false) }
    }

    #[test]
    fn a_wrong_answer_is_told_apart() {
        // 4.7 kΩ ±5 %: yellow violet red gold
        let a = q(4700.0, false);
        for (t, v) in [("4.7k", Verdict::Right), ("4k7", Verdict::Right), ("4700", Verdict::Right), ("470", Verdict::Zeros), ("47k", Verdict::Zeros), ("5.6k", Verdict::Wrong), ("abc", Verdict::Unreadable), ("", Verdict::Unreadable)] {
            assert_eq!(a.judge(t), v, "{t}");
        }
        assert_eq!(a.working(), "黄 4・紫 7・赤 ×100・金 ±5 % → 47 × 100 = 4.7kΩ");
        // 1 kΩ ±1 %, brown black black brown brown, from the other end: brown brown black = 110, black = ×1, brown
        assert_eq!(q(1000.0, true).judge("110"), Verdict::OtherEnd);
        // gold cannot be a figure: a 4-band ±5 % part has no value from its other end
        assert_eq!(value(&[BandColor::Gold, BandColor::Digit(2), BandColor::Digit(7), BandColor::Digit(4)]), None);
    }

    /// Every question can be drawn, and the bands stand for the value asked.
    #[test]
    fn every_question_has_its_bands() {
        let mut flipped = 0;
        for s in 0..2000 {
            for five in [false, true] {
                let x = Question::new(s, five, true);
                let b = x.bands();
                assert_eq!(b.len(), if five { 5 } else { 4 }, "{x:?}");
                assert!((value(&b).unwrap() / x.ohms - 1.0).abs() < 1e-9, "{x:?}");
                assert_eq!(x.judge(&shown(x.ohms)), Verdict::Right, "{x:?}");
                flipped += x.flipped as u32;
            }
        }
        assert!((1800..2200).contains(&flipped), "{flipped}");
    }

    #[test]
    fn only_the_first_try_counts() {
        let mut p = ColorPractice { q: q(220.0, false), ..Default::default() };
        for (t, asked, right) in [("x", 0, 0), ("22", 1, 0), ("220", 1, 0)] {
            p.answer = t.into();
            p.check();
            assert_eq!((p.asked, p.right), (asked, right), "{t}");
        }
        assert!(p.settled);
        p.next();
        p.answer = shown(p.q.ohms);
        p.check();
        assert_eq!((p.asked, p.right), (2, 1));
    }
}
