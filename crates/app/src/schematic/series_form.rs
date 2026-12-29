//! The window that makes one's own series of resistors (P1): a series in the library chosen as the start gives the pads and the
//! body, the figures are typed from the data sheet, and the part numbers it will make are shown (and one from the catalogue can
//! be tried) before it is saved as a `*.series.json` in the library folder (`part_lib::own_series`).

use super::*;
use part_lib::own_series::{self, CODES};
use part_lib::series::{SeriesDef, ohms_text, parse_ohms};

/// The numbers of the form: the label, the hover, and where the number lives in the series.
type Num = (&'static str, &'static str, fn(&mut SeriesDef) -> &mut f64);

const NUMS: [Num; 10] = [
    ("許容差 [±%]", "抵抗値の許容差。1 なら ±1 %", |s| &mut s.tolerance_pct),
    ("温度係数 [±ppm/℃]", "データシートの温度係数の上限 (T.C.R.)。値の範囲で違うときは、大きいほうを入れます", |s| &mut s.tc_ppm),
    ("定格電力 [W]", "1/10 W なら 0.1。電力を下げ始める温度まで使える電力です", |s| &mut s.p_max),
    ("素子の最高電圧 [V]", "最高使用電圧 (Limiting element voltage)。値ごとに使える電圧は、これと √(電力 × 抵抗値) の小さいほうになります。0 なら制限なし", |s| &mut s.v_limit),
    ("過負荷の最高電圧 [V]", "最高過負荷電圧 (Max. overload voltage)。分からなければ 0", |s| &mut s.v_overload),
    ("電力を下げ始める温度 [℃]", "負荷軽減曲線の折れ目。チップ抵抗はふつう 70 ℃", |s| &mut s.derate_from_c),
    ("0 W になる温度 [℃]", "負荷軽減曲線が 0 になる温度。ふつう 125 ℃ か 155 ℃", |s| &mut s.derate_zero_c),
    ("使える温度の下限 [℃]", "カテゴリ温度範囲の下限", |s| &mut s.temp_min_c),
    ("使える温度の上限 [℃]", "カテゴリ温度範囲の上限", |s| &mut s.temp_max_c),
    ("厚さ [mm]", "本体の高さ。3D とケースとのぶつかりの点検に使います", |s| &mut s.height),
];

/// The series being made, with the numbers as typed.
pub struct SeriesForm {
    s: SeriesDef,
    /// The numbers of `NUMS`.
    nums: Vec<String>,
    min: String,
    max: String,
    /// The series whose pads and body it has.
    base: String,
    /// The name it was opened under; none for a new one.
    was: Option<String>,
    /// A part number from the catalogue, tried against the series.
    probe: String,
    error: Option<String>,
}

impl SeriesForm {
    /// A new series with the pads and the ratings of `b`.
    pub fn based_on(b: &SeriesDef) -> Self {
        Self::of(own_series::based_on(b), b.series.clone(), None)
    }

    /// One of the user's own series, to change.
    pub fn edit(s: &SeriesDef) -> Self {
        Self::of(s.clone(), String::new(), Some(s.series.clone()))
    }

    fn of(mut s: SeriesDef, base: String, was: Option<String>) -> Self {
        let nums = NUMS.iter().map(|n| format!("{}", n.2(&mut s))).collect();
        let (min, max) = (ohms_text(s.values.min), ohms_text(s.values.max));
        Self { s, nums, min, max, base, was, probe: String::new(), error: None }
    }

    /// The series as typed, or what to change first.
    fn series(&self) -> Result<SeriesDef, String> {
        let mut s = self.s.clone();
        for (n, t) in NUMS.iter().zip(&self.nums) {
            *n.2(&mut s) = t.trim().parse::<f64>().ok().filter(|x| x.is_finite()).ok_or_else(|| i18n::trf!("「{}」は数で入れてください (例: 0.1)", i18n::tr(n.0)))?;
        }
        if s.list.is_empty() {
            for (t, name, at) in [(&self.min, "いちばん小さい値", &mut s.values.min), (&self.max, "いちばん大きい値", &mut s.values.max)] {
                *at = parse_ohms(t).ok_or_else(|| i18n::trf!("「{}」は抵抗値で入れてください (例: 10、4.7k、1M)", i18n::tr(name)))?;
            }
        }
        // the printed bands end with the series' own tolerance
        if let Some(c) = s.outline.as_mut().and_then(|o| o.color_code.as_mut()) {
            c.tolerance_pct = s.tolerance_pct;
        }
        for t in [&mut s.series, &mut s.maker, &mut s.mpn, &mut s.summary, &mut s.datasheet, &mut s.checked] {
            *t = t.trim().to_string();
        }
        own_series::check(&s)?;
        Ok(s)
    }

    fn ui(&mut self, ui: &mut egui::Ui) -> bool {
        let now = self.series();
        let s = &mut self.s;
        if !self.base.is_empty() {
            ui.label(i18n::trf!("{} のパッドと本体の寸法を写した、新しいシリーズを作ります。ほかの欄を、作りたいシリーズのデータシートに合わせて直します", self.base));
        }
        let foot = 92.0;
        let height = (ui.available_height() - foot).max(160.0);
        egui::ScrollArea::vertical().id_salt("series_form").max_height(height).min_scrolled_height(height).auto_shrink([false, true]).show(ui, |ui| {
            crate::widgets::section_heading(ui, i18n::tr("名前と型番"));
            egui::Grid::new("series_names").num_columns(2).show(ui, |ui| {
                let text = |ui: &mut egui::Ui, label: &str, tip: &str, hint: &str, t: &mut String| {
                    ui.label(i18n::tr(label)).on_hover_text(i18n::tr(tip));
                    ui.add(egui::TextEdit::singleline(t).hint_text(hint).desired_width(360.0)).on_hover_text(i18n::tr(tip));
                    ui.end_row();
                };
                text(ui, "シリーズの名前", "メーカーの呼び方。大きさで名前が違うシリーズは、大きさごとに 1 つずつ作ります", "RC0603", &mut s.series);
                text(ui, "メーカー", "型番と一緒に部品の説明と部品表に出ます", "Yageo", &mut s.maker);
                text(ui, "短い説明", "部品一覧と部品の説明に出る 1 行 (種類・許容差・大きさ)", "厚膜チップ抵抗 ±1% 0603 (1608)", &mut s.summary);
                text(ui, "大きさ", "インチの大きさ。部品一覧の行に出ます", "0603", &mut s.size);
                if s.list.is_empty() {
                    text(ui, "型番の作り方", "値の符号が入る所を {code} と書きます。前とうしろの文字は、包装や許容差の記号まで含めて、データシートの「型番の読み方」のとおりに", "RC0603FR-07{code}L", &mut s.mpn);
                    ui.label(i18n::tr("値の書き方")).on_hover_text(i18n::tr("型番の中で抵抗値をどう書くか。かっこの中は 4.7 Ω・470 Ω・10 kΩ・1 MΩ の書き方です"));
                    let words = |c: &str| CODES.iter().find(|x| x.0 == c).map_or(c.to_string(), |x| i18n::tr_dyn(x.1));
                    egui::ComboBox::from_id_salt("series_code").width(360.0).selected_text(words(&s.code)).show_ui(ui, |ui| {
                        for (c, about) in CODES {
                            ui.selectable_value(&mut s.code, c.to_string(), i18n::tr_dyn(about));
                        }
                    });
                    ui.end_row();
                    ui.label(i18n::tr("作っている値")).on_hover_text(i18n::tr("データシートの抵抗値範囲と、E24・E96 のどちらの値を作っているか。±1 % のシリーズはふつう両方です"));
                    ui.horizontal(|ui| {
                        for set in ["E24", "E96"] {
                            let mut on = s.values.sets.iter().any(|x| x == set);
                            if ui.checkbox(&mut on, set).changed() {
                                s.values.sets.retain(|x| x != set);
                                if on {
                                    s.values.sets.push(set.into());
                                    s.values.sets.sort();
                                }
                            }
                        }
                        ui.add(egui::TextEdit::singleline(&mut self.min).desired_width(60.0)).on_hover_text(i18n::tr("いちばん小さい値"));
                        ui.label("〜");
                        ui.add(egui::TextEdit::singleline(&mut self.max).desired_width(60.0)).on_hover_text(i18n::tr("いちばん大きい値"));
                        ui.label("Ω");
                    });
                    ui.end_row();
                }
            });
            ui.add_space(crate::theme::SPACE_S);
            crate::widgets::section_heading(ui, i18n::tr("定格と寸法"));
            egui::Grid::new("series_nums").num_columns(4).show(ui, |ui| {
                for (k, (n, t)) in NUMS.iter().zip(&mut self.nums).enumerate() {
                    ui.label(i18n::tr(n.0)).on_hover_text(i18n::tr(n.1));
                    ui.add(egui::TextEdit::singleline(t).desired_width(70.0)).on_hover_text(i18n::tr(n.1));
                    if k % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
            ui.add_space(crate::theme::SPACE_S);
            crate::widgets::section_heading(ui, i18n::tr("出どころ"));
            egui::Grid::new("series_source").num_columns(2).show(ui, |ui| {
                for (label, tip, hint, t) in [
                    ("データシート", "データシートの場所 (URL)", "https://…", &mut s.datasheet),
                    ("確かめた資料", "どの資料のどこを見て、いつ確かめたか。あとで見直すときのための控えで、部品の説明に出ます", "RC series V.10 の表 2、2026-12-29", &mut s.checked),
                ] {
                    ui.label(i18n::tr(label)).on_hover_text(i18n::tr(tip));
                    ui.add(egui::TextEdit::singleline(t).hint_text(hint).desired_width(360.0)).on_hover_text(i18n::tr(tip));
                    ui.end_row();
                }
                ui.label(i18n::tr("パッド")).on_hover_text(i18n::tr("元にしたシリーズのパッドです。大きさの違う部品を作るときは、同じ大きさのシリーズを元にしてください"));
                ui.add(egui::Label::new(egui::RichText::new(format!("{}: {}", s.footprint_name, s.land)).small()).wrap());
                ui.end_row();
            });
        });
        ui.separator();
        let mut save = false;
        match &now {
            Ok(d) => {
                let v = d.values();
                let shown: Vec<String> = [v[0], d.default_value(), v[v.len() - 1]].iter().map(|x| format!("{}Ω → {}", ohms_text(*x), d.part_name(*x))).collect();
                ui.add(egui::Label::new(i18n::trf!("{} 個の部品になります: {}", v.len(), shown.join("、"))).wrap());
            }
            Err(e) => {
                ui.add(egui::Label::new(egui::RichText::new(e).color(crate::theme::warn())).wrap());
            }
        }
        ui.horizontal(|ui| {
            ui.label(i18n::tr("カタログの型番で確かめる"));
            let tip = i18n::tr("データシートやお店のページにある型番を 1 つ入れると、このシリーズの何 Ω になるかを出します。型番の作り方の間違いが、ここで分かります");
            ui.add(egui::TextEdit::singleline(&mut self.probe).hint_text("RC0603FR-0710KL").desired_width(170.0)).on_hover_text(tip);
            if let (Ok(d), false) = (&now, self.probe.trim().is_empty()) {
                match own_series::value_of(d, &self.probe) {
                    Some(v) => ui.colored_label(crate::theme::ok(), format!("✔ {}Ω", ohms_text(v))),
                    None => ui.colored_label(crate::theme::warn(), i18n::tr("この型番にはなりません")),
                };
            }
            let why = now.is_err().then_some("上の注意を直すと保存できます");
            save = crate::widgets::primary_button(ui, why, i18n::tr("ライブラリに保存")).on_hover_text(i18n::tr("ライブラリのフォルダに、シリーズのファイル (.series.json) を 1 つ書きます。部品一覧ではシリーズが 1 行になります")).clicked();
        });
        if let Some(e) = &self.error {
            ui.colored_label(crate::theme::error(), e);
        }
        save
    }
}

impl SchEditor {
    /// The series window, when it is open.
    pub(super) fn series_window(&mut self, ctx: &egui::Context) {
        let Some(mut f) = self.lib.series_form.take() else { return };
        let (mut open, mut save) = (true, false);
        let title = if f.was.is_some() { i18n::tr("自分のシリーズを直す") } else { i18n::tr("自分のシリーズを作る") };
        egui::Window::new(title).id(egui::Id::new("series_form")).open(&mut open).default_pos(crate::widgets::beside_panel()).default_size([600.0, 680.0]).resizable(true).show(ctx, |ui| {
            save = crate::widgets::window_body(ui, |ui| f.ui(ui));
        });
        if save {
            match f.series().and_then(|s| own_series::save(&self.lib.dir, &s, f.was.as_deref()).map(|_| s)) {
                Ok(s) => {
                    self.reload_library();
                    // the new series is the part in hand, so its row is lit and its value can be picked
                    if let Some(k) = self.library.iter().position(|d| d.name == s.part_name(s.default_value())) {
                        self.choose_library_part(k);
                    }
                    self.status = i18n::trf!("ライブラリにシリーズを保存しました: {} ({} 個の値)", s.series, s.values().len());
                    return;
                }
                Err(e) => f.error = Some(i18n::trf!("保存できませんでした: {e}")),
            }
        }
        if open {
            self.lib.series_form = Some(f);
        }
    }

    /// Opens the window on a series: one's own to change, another as the start of a new one (`--series-form NAME`).
    pub fn open_series_form(&mut self, name: &str) {
        match part_lib::series::by_name(name) {
            Some(s) if own_series::is_own(s) => self.lib.series_form = Some(SeriesForm::edit(s)),
            Some(s) => self.lib.series_form = Some(SeriesForm::based_on(s)),
            None => self.status = i18n::trf!("シリーズ {name} が見つかりません"),
        }
    }

    pub(super) fn delete_own_series(&mut self, name: &str) {
        self.status = match own_series::remove(&self.lib.dir, name) {
            Ok(0) => i18n::trf!("{name} のファイルが見つかりませんでした。「再読み込み」を押してから、もう一度ためしてください"),
            Ok(_) => i18n::trf!("ライブラリからシリーズを削除しました: {name} (回路図に置いた部品は、そのまま残ります)"),
            Err(e) => i18n::trf!("削除できませんでした: {e}"),
        };
        self.reload_library();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Based on RT0603 and typed as Yageo's RC: the same file comes out as typed, and a wrong number is told.
    #[test]
    fn a_series_is_made_from_what_is_typed() {
        let mut f = SeriesForm::based_on(part_lib::series::by_name("RT0603").unwrap());
        assert!(f.series().unwrap_err().contains("名前"), "it has no name yet");
        (f.s.series, f.s.mpn, f.s.maker) = ("RC0603X".into(), "RC0603FR-07{code}L".into(), "Yageo".into());
        f.nums[0] = "1".into();
        (f.min, f.max) = ("10".into(), "1M".into());
        let s = f.series().unwrap();
        assert_eq!((s.tolerance_pct, s.values.min, s.values.max), (1.0, 10.0, 1e6));
        assert_eq!(own_series::value_of(&s, "RC0603FR-0710KL"), Some(1e4));
        f.nums[2] = "1/10".into();
        assert!(f.series().unwrap_err().contains("定格電力"));
    }
}
