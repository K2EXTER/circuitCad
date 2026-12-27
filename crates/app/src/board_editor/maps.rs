//! "基板の地図": one window for the maps painted over the board (the heat, the magnetic and the electric field, the leak of a dirty
//! surface), with a tab for each. One map is over the board at a time: two of them would mix their colours and their scales. What a
//! map works out and says is in `thermalmap.rs` and `noiseview.rs`.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapKind {
    Heat,
    Magnetic,
    Electric,
    Leak,
}

/// Each map: its tab, what it answers in one line.
const MAPS: [(MapKind, &str, &str); 4] = [
    (MapKind::Heat, "熱", "基板と部品が何 ℃ になるか"),
    (MapKind::Magnetic, "ノイズ (磁界)", "電流の輪が作る磁界が、どこまで届くか"),
    (MapKind::Electric, "ノイズ (電界)", "電圧の変わる銅が、どのネットに雑音を入れるか"),
    (MapKind::Leak, "汚れの漏れ", "表面が汚れたとき、どこからゲートや入力へ電気が漏れるか"),
];

impl BoardEditor {
    /// The map whose window is open.
    pub fn map_shown(&self) -> Option<MapKind> {
        if self.thermal.open {
            return Some(MapKind::Heat);
        }
        self.noise.open.then_some(match (self.noise.leak, self.noise.electric) {
            (true, _) => MapKind::Leak,
            (_, true) => MapKind::Electric,
            _ => MapKind::Magnetic,
        })
    }

    /// Opens the window on `kind`; the map that was over the board gives way (its result is kept).
    pub fn open_map(&mut self, kind: MapKind) {
        let heat = kind == MapKind::Heat;
        self.thermal.open = heat;
        self.thermal.overlay = heat && (matches!(self.thermal.result, Some(Ok(_))) || matches!(self.thermal.transient, Some(Ok(_))));
        self.noise.open = !heat;
        if !heat {
            self.noise.electric = kind == MapKind::Electric;
            self.noise.leak = kind == MapKind::Leak;
            self.noise.texture = None;
        }
    }

    pub fn map_window(&mut self, ctx: &egui::Context) {
        let Some(now) = self.map_shown() else { return };
        let mut open = true;
        let mut pick = None;
        // at the right, off the parts at the left; it stays where it is put when the map is changed
        let at = [(ctx.content_rect().right() - 540.0).max(420.0), 120.0];
        egui::Window::new(i18n::tr("基板の地図")).id(egui::Id::new("board_map")).open(&mut open).default_width(500.0).default_pos(at).show(ctx, |ui| {
            crate::widgets::window_body(ui, |ui| {
                let names: Vec<(&str, Option<&str>)> = MAPS.iter().map(|m| (m.1, None)).collect();
                let on = MAPS.iter().position(|m| m.0 == now);
                for (m, r) in MAPS.iter().zip(crate::widgets::segment_bar(ui, &names, on)) {
                    if r.on_hover_text(i18n::tr(m.2)).clicked() && m.0 != now {
                        pick = Some(m.0);
                    }
                }
                let question = on.map_or("", |k| MAPS[k].2);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(i18n::tr(question)).strong());
                    crate::icons::help(ui, self.map_about(now));
                });
                if now == MapKind::Heat { self.heat_body(ui) } else { self.noise_body(ui) }
            })
        });
        if let Some(k) = pick {
            self.open_map(k);
        }
        if !open {
            (self.thermal.open, self.thermal.overlay, self.noise.open) = (false, false, false);
        }
    }

    /// "地図で見る" in "③ 確認する": a button for each window's map, the open one lit.
    pub(super) fn panel_maps(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            crate::widgets::section_heading(ui, "地図で見る");
            crate::icons::help(ui, "基板の上に色を重ねて見ます。熱: 回路図の「自己発熱」の電力で、どこが何 ℃ になるか。ノイズ: スイッチングの電流と電圧が作る磁界・電界が、どこまで届くか。漏れ: 汚れと湿気で、表面を伝ってどこへ電気が漏れるか。窓の上のタブで切り替えられます。基板に重なるのは 1 つずつです");
        });
        let shown = self.map_shown();
        let on = shown.map(|k| match k {
            MapKind::Heat => 0,
            MapKind::Magnetic | MapKind::Electric => 1,
            MapKind::Leak => 2,
        });
        let tips = [
            "回路図の自己発熱の電力から、基板のどこが何 ℃ になるかを計算して、サーマルカメラのような色で重ねます。ベタやビアで熱がどう広がるかが分かります",
            "回路図の過渡解析の電流と電圧が作る磁界・電界 (スイッチングの雑音) を、基板の上の高さで計算して色で重ねます。電流の輪の大きさ・GND のベタ・ベタの切れ目 (スリット) の効き方が分かります",
            "ほこり・湿気・塩分で基板の表面に電気が少し通るようになったとき、高い電圧の銅からゲートや計器の入力へ漏れる道を色で重ねます",
        ];
        for (k, r) in crate::widgets::segment_bar(ui, &[("熱の地図…", None), ("ノイズの地図…", None), ("漏れの地図…", None)], on).into_iter().enumerate() {
            if r.on_hover_text(i18n::tr(tips[k])).clicked() && on != Some(k) {
                self.open_map([MapKind::Heat, MapKind::Magnetic, MapKind::Leak][k]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_map_is_over_the_board_at_a_time_and_its_result_is_kept() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/thermal_emf.ccproj");
        let mut b = BoardEditor { board: crate::project::load(&path).unwrap().board.clone(), ..Default::default() };
        assert_eq!(b.map_shown(), None);
        let part = b.board.parts[0].refdes.clone();
        b.open_map(MapKind::Heat);
        assert!(!b.thermal.overlay, "nothing worked out yet");
        b.run_thermal_map(Ok((vec![pcb_core::thermal::HeatSource { refdes: part, power: 0.2, ..Default::default() }], vec![], 25.0)));
        assert!(b.thermal.overlay && b.shown_heat().is_some());
        for k in [MapKind::Magnetic, MapKind::Electric, MapKind::Leak] {
            b.open_map(k);
            assert_eq!(b.map_shown(), Some(k));
            assert!(!b.thermal.overlay && !b.thermal.open);
        }
        b.open_map(MapKind::Heat);
        assert!(b.map_shown() == Some(MapKind::Heat) && b.thermal.overlay && !b.noise.open, "back, with the map worked out before");
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| b.map_window(ui.ctx()));
        out.textures_delta.clear();
    }
}
