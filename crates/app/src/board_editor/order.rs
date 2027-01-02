//! "発注の準備": pick the fab, run the pre-order check, look at the board as the fab will see it,
//! write the files and follow the steps for that fab.

use super::*;
use pcb_core::fab::{self, Check, FabPreset, Level};
use pcb_core::gerber_view::Preview;

/// The tabs of the order window, in the order of the work.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum OrderTab {
    #[default]
    Check,
    Look,
    Export,
    Shop,
}

impl OrderTab {
    pub(crate) const ALL: [OrderTab; 4] = [OrderTab::Check, OrderTab::Look, OrderTab::Export, OrderTab::Shop];
}

/// State of the order window.
pub(super) struct OrderState {
    pub(super) open: bool,
    pub(super) tab: OrderTab,
    /// The check whose explanation is open (index into `checks`), and the board's revision the checks were run on.
    pub(super) shown: Option<usize>,
    pub(super) checked_rev: u64,
    /// The picture of the tab "出来上がり" was asked for once (it is made when the tab first opens, not again after a failure).
    pub(super) looked: bool,
    pub(super) fab_id: String,
    pub(super) checks: Vec<Check>,
    pub(super) ran: bool,
    pub(super) preview: Option<PreviewView>,
    /// Where the files were last written.
    pub(super) exported_to: Option<PathBuf>,
    /// How the board differs from the schematic (blocks the order or only warns), as last seen by `note_schematic_diff`.
    pub(super) sync: Option<(bool, String)>,
    /// The shopping list: how many boards to buy parts for, and whether chip parts get spares.
    pub(super) boards: usize,
    pub(super) spare: bool,
    /// The picture starts with the solder paste shown (`--order-paste`).
    pub(super) show_paste: bool,
    /// The picture shows the whole panel (when the board has one), not one board.
    pub(super) whole_panel: bool,
    /// The panel worked out for the board as it was at this revision.
    pub(super) panel_plan: Option<(u64, pcb_core::panel::PanelSpec, Result<pcb_core::panel::Plan, String>)>,
}

impl Default for OrderState {
    fn default() -> Self {
        Self { open: false, tab: OrderTab::Check, shown: None, checked_rev: 0, looked: false, fab_id: "standard".into(), checks: vec![], ran: false, preview: None, exported_to: None, sync: None, boards: 1, spare: true, show_paste: false, whole_panel: true, panel_plan: None }
    }
}

pub(super) struct PreviewView {
    pub(super) texture: egui::TextureHandle,
    pub(super) size_px: [usize; 2],
    pub(super) drills: Vec<(f64, usize, bool)>,
    pub(super) size_mm: (f64, f64),
    pub(super) bottom: bool,
    pub(super) mask: bool,
    pub(super) silk: bool,
    pub(super) paste: bool,
    pub(super) zoom: f32,
}

/// What each exported file is, for a beginner reading the folder.
const FILE_KINDS: &[(&str, &str)] = &[
    (".GTL", "表面の銅箔 (配線とパッド)"),
    (".GBL", "裏面の銅箔"),
    (".GTS", "表面のソルダーマスク (緑のレジストの穴あけ)"),
    (".GBS", "裏面のソルダーマスク"),
    (".GTO", "表面のシルク (白い文字)"),
    (".GBO", "裏面のシルク"),
    (".GTP", "表面のはんだペースト (ステンシルの穴。表面実装の部品があるときだけ)"),
    (".GBP", "裏面のはんだペースト (裏に表面実装の部品があるときだけ)"),
    (".GKO", "基板の外形"),
    ("-PTH.DRL", "メッキ穴 (部品の足・ビア)"),
    ("-NPTH.DRL", "メッキなしの穴 (取付穴)"),
    ("-BOM.csv", "部品表 (部品実装を頼むとき)"),
    ("-CPL.csv", "部品の位置 (部品実装を頼むとき)"),
    ("_gerber.zip", "上のガーバーとドリルをまとめた zip。発注先へはこれを渡します"),
];

impl BoardEditor {
    pub fn open_order(&mut self) {
        self.order.open = true;
        self.run_checks();
    }

    /// Remember how the board differs from the schematic, for the order window's checks (call every frame the window is up).
    pub fn note_schematic_diff(&mut self, sch: &SchEditor) {
        let d = self.schematic_diff(sch);
        self.order.sync = (!d.is_empty()).then(|| (d.blocking(), d.summary()));
    }

    #[cfg(test)]
    pub fn order_checks(&self) -> &[Check] {
        &self.order.checks
    }

    pub(super) fn selected_fab(&self) -> Option<&'static FabPreset> {
        fab::preset(&self.order.fab_id)
    }

    pub(super) fn run_checks(&mut self) {
        self.order.checks = fab::preflight(&self.board, self.selected_fab());
        if let Some((blocking, summary)) = &self.order.sync {
            self.order.checks.insert(0, fab::schematic_sync_check(summary, *blocking));
        }
        // what must be fixed first, the passed ones last (the marks on the board take their numbers from this order)
        self.order.checks.sort_by_key(|c| match c.level {
            Level::Error => 0,
            Level::Warn => 1,
            Level::Info => 2,
            Level::Ok => 3,
        });
        self.order.shown = self.order.checks.first().filter(|c| matches!(c.level, Level::Error | Level::Warn)).map(|_| 0);
        self.check_focus = None;
        self.order.checked_rev = self.rev;
        self.order.ran = true;
    }

    pub(crate) fn show_order_paste(&mut self, on: bool) {
        self.order.show_paste = on;
    }

    /// Opens the window at one of its tabs (`--order 2`).
    pub(crate) fn open_order_at(&mut self, tab: OrderTab) {
        self.open_order();
        self.order.tab = tab;
    }

    /// Use this fab's minimums for the DRC and as drawing defaults.
    pub(super) fn apply_fab(&mut self, f: &FabPreset) {
        self.checkpoint();
        f.apply_rules(&mut self.board.rules);
        self.track_width = f.track_width;
        self.via_dia = f.via_diameter;
        self.via_drill = f.via_drill;
        self.violations.clear();
        self.status = format!("{} のルールに合わせました (線幅 {} mm、ビア {} / {} mm)。DRC をやり直してください", f.name, f.track_width, f.via_diameter, f.via_drill);
    }

    pub(super) fn build_preview(&mut self, ctx: &egui::Context) -> Result<(), String> {
        let files = match &self.board.panel {
            Some(s) if self.order.whole_panel => pcb_core::panel::files(&self.board, s)?,
            _ => export::fab_files(&self.board),
        };
        let pv = Preview::from_files(&files, 1100)?;
        let img = egui::ColorImage::from_rgba_unmultiplied([pv.frame.w, pv.frame.h], &pv.render(false, true, true).iter().flatten().copied().collect::<Vec<u8>>());
        let texture = ctx.load_texture("order_preview", img, egui::TextureOptions::LINEAR);
        let (bottom, mask, silk, paste, zoom) = self.order.preview.as_ref().map_or((false, true, true, self.order.show_paste, 1.0), |p| (p.bottom, p.mask, p.silk, p.paste, p.zoom));
        self.order.preview = Some(PreviewView { texture, size_px: [pv.frame.w, pv.frame.h], drills: pv.drills.clone(), size_mm: pv.size_mm, bottom, mask, silk, paste, zoom });
        self.order_preview_src = Some(pv);
        self.repaint_preview(ctx);
        Ok(())
    }

    pub(super) fn repaint_preview(&mut self, ctx: &egui::Context) {
        let (Some(pv), Some(view)) = (self.order_preview_src.as_ref(), self.order.preview.as_mut()) else { return };
        let rgba: Vec<u8> = pv.render_with(view.bottom, view.mask, view.silk, view.paste).iter().flatten().copied().collect();
        let img = egui::ColorImage::from_rgba_unmultiplied(view.size_px, &rgba);
        view.texture = ctx.load_texture("order_preview", img, egui::TextureOptions::LINEAR);
    }

    /// Several boards in one sheet: how many, how they are parted, the rails, and what it comes to.
    fn panel_settings(&mut self, ui: &mut egui::Ui) {
        use pcb_core::panel::{self, Cut, PanelSpec};
        ui.horizontal(|ui| {
            crate::widgets::section_heading(ui, i18n::tr("面付け (何枚も並べて 1 枚で作る)"));
            crate::icons::help(ui, "小さな基板を何枚も並べた 1 枚 (パネル) のデータを作ります。部品の実装を機械に頼むときや、小さすぎて 1 枚では作れないときに使います。自分ではんだ付けする数枚なら、要りません。\n・V カット: 表と裏から溝を入れて、手で折って割ります。四角い基板だけ。すき間なく並びます\n・マウスバイト: 基板の間を削り、小さな穴の並んだ橋でつなぎます。丸い基板や、角を丸めた基板もできます。割ったあと、橋の跡をやすりで落とします\n部品表 (BOM) と部品の位置 (CPL) は 1 枚分のままです。実装も頼むときは、面付けのときの渡し方を発注先で確かめてください");
        });
        let before = self.board.panel.clone();
        let mut spec = before.clone();
        ui.horizontal(|ui| {
            let now = spec.as_ref().map_or(0, |s| if s.cut == Cut::VCut { 1 } else { 2 });
            let bar = crate::widgets::segment_bar(ui, &[("しない", None), ("V カット", None), ("マウスバイト", None)], Some(now));
            let tips = ["基板 1 枚のデータだけを作ります", "まっすぐな溝で割れるように、すき間なく並べます (四角い基板だけ)", "基板の間を削り、穴の並んだ橋でつなぎます (どんな形でも)"];
            for (i, (b, tip)) in bar.iter().zip(tips).enumerate() {
                if b.clone().on_hover_text(i18n::tr(tip)).clicked() {
                    spec = (i > 0).then(|| PanelSpec { cut: if i == 1 { Cut::VCut } else { Cut::Bites }, ..spec.clone().unwrap_or_default() });
                }
            }
        });
        if let Some(s) = spec.as_mut() {
            egui::Grid::new("panel_grid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label(i18n::tr("並べる数"));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut s.cols).speed(0.05).range(1..=panel::MAX_COPIES).prefix(i18n::tr("横 "))).on_hover_text(i18n::tr("横に並べる枚数です (縦と掛けて 20 枚まで)"));
                    ui.add(egui::DragValue::new(&mut s.rows).speed(0.05).range(1..=panel::MAX_COPIES).prefix(i18n::tr("縦 "))).on_hover_text(i18n::tr("縦に並べる枚数です (横と掛けて 20 枚まで)"));
                });
                ui.end_row();
                if s.cut == Cut::Bites {
                    ui.label(i18n::tr("基板の間"));
                    ui.add(egui::DragValue::new(&mut s.gap).speed(0.02).range(panel::GAP.0..=panel::GAP.1).suffix(" mm")).on_hover_text(i18n::tr("削る刃が通る幅です。1.6 か 2 mm がふつうです。端からはみ出す部品があるときは広げます"));
                    ui.end_row();
                }
                ui.label(i18n::tr("捨て板"));
                ui.horizontal(|ui| {
                    ui.checkbox(&mut s.rails_y, i18n::tr("上下")).on_hover_text(i18n::tr("パネルの上と下に、あとで割って捨てる板を付けます。実装の機械がつかむ所です"));
                    ui.checkbox(&mut s.rails_x, i18n::tr("左右")).on_hover_text(i18n::tr("パネルの左と右にも、あとで割って捨てる板を付けます"));
                    if s.rails_x || s.rails_y {
                        ui.add(egui::DragValue::new(&mut s.rail).speed(0.05).range(panel::RAIL.0..=panel::RAIL.1).prefix(i18n::tr("幅 ")).suffix(" mm")).on_hover_text(i18n::tr("捨て板の幅です。5 mm がふつうです (発注先の決まりを確かめてください)"));
                    }
                });
                ui.end_row();
                if s.rails_x || s.rails_y {
                    ui.label(i18n::tr("捨て板の印と穴"));
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut s.fiducials, i18n::tr("フィデューシャル")).on_hover_text(i18n::tr("実装の機械がカメラで見る、丸い銅の印を 3 つ付けます (表と裏)"));
                        let mut on = s.tooling > 0.0;
                        if ui.checkbox(&mut on, i18n::tr("位置決めの穴")).on_hover_text(i18n::tr("機械のピンに通す穴を、四隅に 4 つあけます")).changed() {
                            s.tooling = if on { PanelSpec::default().tooling } else { 0.0 };
                        }
                        if on {
                            ui.add(egui::DragValue::new(&mut s.tooling).speed(0.01).range(panel::TOOLING.0..=panel::TOOLING.1).suffix(" mm")).on_hover_text(i18n::tr("穴の直径です。2 mm は仮の値なので、発注先の決まりを確かめてください"));
                        }
                    });
                    ui.end_row();
                }
            });
        }
        if spec != before {
            self.checkpoint_once();
            self.board.panel = spec;
            self.order.looked = false;
        }
        let Some(s) = self.board.panel.clone() else { return };
        if self.order.panel_plan.as_ref().is_none_or(|(rev, of, _)| *rev != self.rev || *of != s) {
            self.order.panel_plan = Some((self.rev, s.clone(), panel::plan(&self.board, &s)));
        }
        match &self.order.panel_plan {
            Some((_, _, Ok(p))) => {
                ui.label(panel::summary(&s, p));
                for w in &p.warnings {
                    ui.colored_label(crate::theme::warn(), format!("▲ {}", i18n::tr_dyn(w)));
                }
            }
            Some((_, _, Err(e))) => {
                ui.colored_label(crate::theme::error(), format!("✖ {}", i18n::tr_dyn(e)));
            }
            None => {}
        }
    }

    /// The numbers of the solder paste stencil, under the button that writes the files.
    fn stencil_settings(&mut self, ui: &mut egui::Ui) {
        crate::widgets::section_heading(ui, i18n::tr("はんだペースト (ステンシル)"));
        let count = |s| pcb_core::paste::openings(&self.board, s).len();
        let (top, bottom) = (count(Side::Top), count(Side::Bottom));
        if top + bottom == 0 {
            ui.label(i18n::tr("ペーストを塗る表面実装のパッドがないので、ペーストのファイルは作りません"));
            return;
        }
        ui.horizontal(|ui| {
            ui.label(i18n::trf!("穴の数: 表 {top}・裏 {bottom}"));
            crate::icons::help(ui, "はんだペーストを塗って、オーブンやホットプレートで一度にはんだ付けするときに使う、薄い鉄板 (ステンシル) のデータです。基板と一緒に注文できます。手ではんだ付けするだけなら、何もしなくて構いません。「② 出来上がり」の「ペースト」で、塗る所を見られます");
        });
        let mut r = self.board.rules.clone();
        let changed = egui::Grid::new("stencil_grid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            let mut c = vec![];
            ui.label(i18n::tr("穴を縮める量"));
            c.push(ui.add(egui::DragValue::new(&mut r.paste_shrink).speed(0.005).range(0.0..=0.3).max_decimals(3).suffix(" mm")).on_hover_text(i18n::tr("パッドの各辺から、この分だけ穴を小さくします。多くの発注先は、受け取ったあとで自分の機械に合わせて直すので、ふつうは 0 のままです。はんだが多くてブリッジするときに、0.02〜0.05 mm にします")));
            ui.end_row();
            ui.label(i18n::tr("放熱パッドを塗る割合"));
            c.push(ui.add(egui::DragValue::new(&mut r.paste_cover).speed(1.0).range(30.0..=100.0).max_decimals(0).suffix(" %")).on_hover_text(i18n::tr("大きな放熱パッドは、小さな窓に分けて、面積のこの割合だけ塗ります。全部塗ると、はんだが多すぎて部品が浮き、足が付かなくなることがあります。50〜80 % がよく使われます。データシートに穴の図があれば、それに合わせます。100 % にすると、分けずに全部塗ります")));
            ui.end_row();
            ui.label(i18n::tr("ステンシルの厚さ"));
            c.push(ui.add(egui::DragValue::new(&mut r.stencil_thickness).speed(0.005).range(0.05..=0.3).max_decimals(3).suffix(" mm")).on_hover_text(i18n::tr("注文する鉄板の厚さ。穴が小さすぎてペーストが抜けない所を、「① チェック」で知らせるために使います (ファイルには入りません)。0.10〜0.15 mm がよく使われます")));
            ui.end_row();
            c
        }).inner;
        if changed.iter().any(|r| r.drag_started() || r.gained_focus()) {
            self.checkpoint();
        }
        if changed.iter().any(|r| r.changed()) {
            self.board.rules = r;
        }
    }

    /// The tab "購入リスト": what to buy for the board, with the shops' links; a few spares of the tiny parts; a CSV to keep.
    fn shopping_list(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(i18n::tr("基板の枚数"));
            ui.add(egui::DragValue::new(&mut self.order.boards).range(1..=1000)).on_hover_text(i18n::tr("この枚数の基板に載せる分を買います"));
            ui.checkbox(&mut self.order.spare, i18n::tr("予備を足す")).on_hover_text(i18n::tr("小さなチップ部品 (抵抗・コンデンサ・コイル・LED) は、落としたり飛ばしたりしやすいので、2個か全体の1割の多いほうを、多めに買います。ICやコネクタには足しません。目安です"));
            crate::icons::help(ui, "店のボタンで、その店の部品のページ (型番が分かるもの) か、検索のページ (分からないもの) が開きます。買う前に、店のページで値と大きさを確かめます");
        });
        let (boards, spare) = (self.order.boards.max(1), self.order.spare);
        let lines = pcb_core::shops::lines(&self.board);
        if lines.is_empty() {
            ui.small(i18n::tr("基板に部品がありません"));
            return;
        }
        egui::ScrollArea::horizontal().id_salt("shopping_scroll").show(ui, |ui| egui::Grid::new("shopping_grid").striped(true).show(ui, |ui| {
            let with_mpn = lines.iter().any(|l| l.mpn.is_named());
            let own = pcb_core::assembly::own_columns(lines.iter().map(|l| &l.mpn));
            for h in ["値", "形", "買う数", "メーカー型番", "店", "番号"] {
                if with_mpn || h != "メーカー型番" {
                    ui.strong(i18n::tr(h));
                }
            }
            own.iter().for_each(|n| {
                ui.strong(n).on_hover_text(i18n::tr("回路図の部品の設定の「自由な欄」で足した列"));
            });
            ui.end_row();
            for l in &lines {
                let (need, extra) = (l.qty * boards, if spare { l.spare(boards) } else { 0 });
                ui.label(&l.value);
                ui.small(&l.footprint);
                let count = ui.strong((need + extra).to_string());
                if extra > 0 {
                    count.on_hover_text(i18n::trf!("必要 {need} 個 + 予備 {extra} 個"));
                }
                if with_mpn {
                    ui.label(&l.mpn.number).on_hover_text(if l.mpn.maker.is_empty() { i18n::tr("メーカーの型番 (回路図の部品の設定で入れたもの)") } else { &l.mpn.maker });
                }
                ui.horizontal(|ui| {
                    for (shop, s) in pcb_core::shops::SHOPS.iter().zip(&l.sources) {
                        let (text, tip) = match s {
                            pcb_core::shops::Source::Code { number, .. } => (format!("{} {number}", shop.name), "この店の部品のページを開きます (部品に登録された型番)"),
                            pcb_core::shops::Source::Search { .. } => (shop.name.to_string(), "この店の検索のページを開きます (型番が分からないので、値と大きさで探します)"),
                        };
                        ui.hyperlink_to(text, s.url()).on_hover_text(tip);
                    }
                });
                ui.small(l.refdes.join(" ")).on_hover_text(i18n::tr("この部品が使う場所 (部品番号)"));
                own.iter().for_each(|n| {
                    ui.label(l.mpn.fields.get(n).map_or("", String::as_str));
                });
                ui.end_row();
            }
        }));
        if ui.button(i18n::tr("CSVに保存…")).on_hover_text(i18n::tr("この一覧を CSV (表計算ソフトで開けます) に保存します。店のリンクと型番も入ります")).clicked()
            && let Some(path) = rfd::FileDialog::new().add_filter("CSV", &["csv"]).set_file_name(format!("{}-shopping.csv", self.board.name)).save_file()
        {
            self.status = match std::fs::write(&path, pcb_core::shops::purchase_csv(&self.board, boards, spare)) {
                Ok(()) => format!("購入リストを保存しました: {}", path.display()),
                Err(e) => format!("購入リストを保存できませんでした: {e}。保存先に書き込めるか確認してください"),
            };
        }
    }

    pub fn order_window(&mut self, ctx: &egui::Context) {
        if !self.order.open {
            return;
        }
        let mut open = true;
        let mut run = false;
        let mut apply = None;
        let mut jump = None;
        let mut export_now = false;
        let mut make_preview = false;
        let mut repaint = false;
        let mut redraw_silk = false;
        let mut tie_small = false;
        let mut ask = accept_ui::FindingAsk::default();
        let mut print_check: Option<Side> = None;
        egui::Window::new(i18n::tr("発注の準備")).open(&mut open).default_pos(crate::widgets::beside_panel()).default_width(560.0).default_height(700.0).vscroll(true).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
            // the fab: every tab depends on it, so it stays above them
            ui.horizontal(|ui| {
                ui.label(i18n::tr("発注先"));
                egui::ComboBox::from_id_salt("fab_pick")
                    .selected_text(i18n::tr(self.selected_fab().map_or("選んでください", |f| f.name)))
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        for p in fab::PRESETS {
                            if ui.selectable_value(&mut self.order.fab_id, p.id.to_string(), i18n::tr(p.name)).on_hover_text(i18n::tr(p.summary)).clicked() {
                                run = true;
                            }
                        }
                    });
                if let Some(f) = self.selected_fab() {
                    if ui.button(i18n::tr("ルールをこの発注先に合わせる")).on_hover_text(i18n::tr("DRC の最小線幅・最小間隔・最小穴径などを、この発注先の値にします。配線の太さやビアの大きさの初期値も変わります")).clicked() {
                        apply = Some(f);
                    }
                    if !f.url.is_empty() {
                        ui.hyperlink_to(i18n::tr("最新の仕様"), f.url).on_hover_text(i18n::tr("発注先のページを開きます。発注の前に、必ず最新の値を確認してください"));
                    }
                }
            });
            if let Some(f) = self.selected_fab() {
                ui.horizontal(|ui| {
                    ui.small(i18n::tr(f.summary));
                    let mut more: Vec<String> = f.notes.iter().map(|n| format!("・{}", i18n::tr(n))).collect();
                    more.push(format!("・{}", i18n::tr("数値は目安です。発注の前に、必ず発注先のページで最新の値を確認してください。")));
                    crate::icons::help(ui, &more.join("\n"));
                });
            }
            ui.add_space(crate::theme::SPACE_S);
            crate::widgets::tab_bar(ui, &mut self.order.tab, &[
                (OrderTab::Check, "① チェック", "発注の前に直す所を探します"),
                (OrderTab::Look, "② 出来上がり", "書き出すファイルを読み戻した、出来上がりの絵"),
                (OrderTab::Export, "③ 書き出し", "基板の工場に渡すファイルを作って、注文の手順を見ます"),
                (OrderTab::Shop, "購入リスト", "基板に載せる部品を買うための一覧"),
            ]);
            let ready = fab::ready(&self.order.checks);
            let stale = self.order.checked_rev != self.rev;
            match self.order.tab {
                OrderTab::Check => {
                    let count = |l: Level| self.order.checks.iter().filter(|c| c.level == l).count();
                    let (errors, warns) = (count(Level::Error), count(Level::Warn));
                    ui.horizontal(|ui| {
                        if ui.button(i18n::tr("もう一度チェック")).on_hover_text(i18n::tr("いまの基板でチェックをやり直します。直したあとに押します")).clicked() {
                            run = true;
                        }
                        if stale {
                            ui.colored_label(crate::theme::warn(), i18n::tr("チェックのあとで、基板が変わりました"));
                        } else if errors > 0 {
                            ui.colored_label(crate::theme::error(), i18n::trf!("✖ 直す所が {errors} 件あります"));
                        } else if warns > 0 {
                            ui.colored_label(crate::theme::warn(), i18n::trf!("▲ 発注できますが、見ておく所が {warns} 件あります"));
                        } else {
                            ui.colored_label(crate::theme::ok(), i18n::tr("✔ 直すところはありません。次に進めます"));
                        }
                    });
                    let mut number = 0;
                    let mut last = None;
                    let mut toggle = None;
                    for (idx, c) in self.order.checks.iter().enumerate() {
                        if last != Some(c.level) {
                            last = Some(c.level);
                            crate::widgets::section_heading(ui, match c.level {
                                Level::Error => "直さないと発注できない所",
                                Level::Warn => "見ておく所",
                                Level::Info => "知っておくこと",
                                Level::Ok => "問題のない所",
                            });
                        }
                        let (mark, color) = match c.level {
                            Level::Ok => ("✔", crate::theme::ok()),
                            Level::Info => ("ℹ", crate::theme::info()),
                            Level::Warn => ("▲", crate::theme::warn()),
                            Level::Error => ("✖", crate::theme::error()),
                        };
                        let title = i18n::tr_dyn(&c.title);
                        if c.level == Level::Ok {
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(color, mark);
                                ui.label(title);
                            });
                            continue;
                        }
                        let shown = self.order.shown == Some(idx);
                        ui.horizontal_wrapped(|ui| {
                            let mut hit = false;
                            if c.at.is_some() {
                                number += 1;
                                // the same number is drawn on the board at that place
                                hit |= ui.add(egui::Button::new(egui::RichText::new(number.to_string()).strong().color(Color32::BLACK)).small().fill(color)).on_hover_text(i18n::tr("その場所へ移ります (基板の上の印と同じ番号です)")).clicked();
                                if hit {
                                    jump = Some((idx, c.at));
                                }
                            } else {
                                ui.colored_label(color, mark);
                            }
                            let text = if shown { egui::RichText::new(title).strong() } else { egui::RichText::new(title) };
                            let r = ui.add(egui::Label::new(text).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(i18n::tr("押すと、理由と直し方を出します"));
                            if r.clicked() {
                                toggle = Some(if shown { None } else { Some(idx) });
                                jump = (!shown).then_some((idx, c.at));
                            } else if hit {
                                toggle = Some(Some(idx));
                            }
                        });
                        if !shown || c.detail.is_empty() {
                            continue;
                        }
                        ui.indent(("detail", idx), |ui| {
                            // the explanation is the part to read: normal size, not the small print
                            ui.label(i18n::tr_dyn(&c.detail));
                            if c.title.starts_with(fab::STALE_SILK_TITLE)
                                && ui.button(i18n::tr("部品のシルクを作り直す")).on_hover_text(i18n::tr("印の欠けた部品のシルク (外形と向きの印) を、いまのフットプリントの形で描き直します。部品の位置と配線は変わりません")).clicked()
                            {
                                redraw_silk = true;
                            }
                            if c.title.starts_with(fab::TOMBSTONE_TITLE)
                                && ui.button(i18n::tr("小さなチップを細い足でつなぐ")).on_hover_text(i18n::tr("全部のベタで「小さなチップも細い足でつなぐ」を入れます。0805 までのチップのパッドが、ベタに細い十字の足でつながります。配線は変わりません")).clicked()
                            {
                                tie_small = true;
                            }
                            if !c.findings.is_empty() {
                                egui::CollapsingHeader::new(i18n::trf!("1 件ずつ見る ({})", c.findings.len())).id_salt(("findings", &c.title)).show(ui, |ui| {
                                    for x in &c.findings {
                                        accept_ui::finding_row(ui, x, &mut ask);
                                    }
                                });
                            }
                            if c.title == fab::PRINT_CHECK_TITLE {
                                ui.horizontal(|ui| {
                                    for (label, side) in [("原寸の図を保存 (表)…", Side::Top), ("裏…", Side::Bottom)] {
                                        if ui.button(i18n::tr(label)).on_hover_text(i18n::tr("パッドと穴を原寸で描いた図 (SVG、50 mm の目盛りつき) を保存します。ブラウザで開き、印刷の倍率を「実際のサイズ」(100 %) にして印刷します。裏は、裏に付ける部品のため (下から見た図)")).clicked() {
                                            print_check = Some(side);
                                        }
                                    }
                                });
                            }
                        });
                    }
                    if let Some(t) = toggle {
                        self.order.shown = t;
                    }
                }
                OrderTab::Look => {
                    if !self.order.looked {
                        self.order.looked = true;
                        make_preview = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.button(if self.order.preview.is_some() { i18n::tr("プレビューを更新") } else { i18n::tr("プレビューを作る") }).on_hover_text(i18n::tr("書き出すファイルを読み戻して、出来上がりの絵を作り直します")).clicked() {
                            make_preview = true;
                        }
                        if self.board.panel.is_some() && ui.checkbox(&mut self.order.whole_panel, i18n::tr("面付けした全体")).on_hover_text(i18n::tr("何枚も並べたパネル全体の絵にします。外すと、基板 1 枚の絵です")).changed() {
                            make_preview = true;
                        }
                        crate::icons::help(ui, "書き出すファイルを読み戻して、基板の絵にします。発注先に届くのはこの形です。配線や穴が想定どおりか確認しましょう");
                    });
                    if let Some(pv) = self.order.preview.as_mut() {
                        ui.horizontal(|ui| {
                            repaint |= ui.selectable_value(&mut pv.bottom, false, i18n::tr("表面から")).on_hover_text(i18n::tr("基板の表面 (部品を載せる面) から見た絵にします")).changed();
                            repaint |= ui.selectable_value(&mut pv.bottom, true, i18n::tr("裏面から")).on_hover_text(i18n::tr("基板を裏返して、裏面から見た絵にします")).changed();
                            repaint |= ui.checkbox(&mut pv.mask, i18n::tr("ソルダーマスク")).on_hover_text(i18n::tr("緑のレジスト。オフにすると、銅の配線だけが見えます")).changed();
                            repaint |= ui.checkbox(&mut pv.silk, i18n::tr("シルク")).on_hover_text(i18n::tr("シルク (白い印刷の文字と枠) の表示を切り替えます")).changed();
                            repaint |= ui.checkbox(&mut pv.paste, i18n::tr("ペースト")).on_hover_text(i18n::tr("はんだペーストを塗る所 (ステンシルの穴) を灰色で重ねます。大きな放熱パッドは、小さな窓に分かれます")).changed();
                            ui.add(egui::Slider::new(&mut pv.zoom, 0.5..=3.0).text(i18n::tr("拡大"))).on_hover_text(i18n::tr("プレビューの拡大率です"));
                        });
                        let w = (ui.available_width() - 8.0).max(200.0) * pv.zoom;
                        let size = Vec2::new(w, w * pv.size_px[1] as f32 / pv.size_px[0] as f32);
                        // inside the window's own scroll area, egui shrinks this one to its minimum scrolled height (64 px) unless told otherwise
                        egui::ScrollArea::both().max_height(390.0).min_scrolled_height(390.0).id_salt("preview_scroll").show(ui, |ui| {
                            ui.add(egui::Image::new(egui::load::SizedTexture::new(pv.texture.id(), size)));
                        });
                        ui.small(i18n::trf!("基板 {:.1} × {:.1} mm。金色 = むき出しの銅 (はんだが付く所)、緑 = マスクをかぶった配線、黒 = 穴、白 = シルク", pv.size_mm.0, pv.size_mm.1));
                        if self.order.whole_panel && self.board.panel.as_ref().is_some_and(|s| s.cut == pcb_core::panel::Cut::VCut) {
                            ui.small(i18n::tr("橙の線 = V カットの溝 (外形のファイルに、線と V-CUT の文字で書きます)"));
                        }
                        if pv.paste {
                            ui.small(i18n::tr("灰色 = はんだペーストを塗る所。大きな放熱パッドは小さな窓に分かれ、「実装しない」部品には塗りません"));
                        }
                        egui::CollapsingHeader::new(i18n::tr("穴の一覧")).show(ui, |ui| {
                            egui::Grid::new("drill_grid").striped(true).show(ui, |ui| {
                                ui.small(i18n::tr("直径"));
                                ui.small(i18n::tr("個数"));
                                ui.small(i18n::tr("種類"));
                                ui.end_row();
                                for (d, n, plated) in &pv.drills {
                                    ui.small(format!("{d:.2} mm"));
                                    ui.small(n.to_string());
                                    ui.small(if *plated { i18n::tr("メッキ穴") } else { i18n::tr("メッキなし") });
                                    ui.end_row();
                                }
                            });
                        });
                    }
                }
                OrderTab::Export => {
                    if stale {
                        ui.colored_label(crate::theme::warn(), i18n::tr("チェックのあとで、基板が変わりました。「① チェック」でもう一度チェックしてください"));
                    } else if !ready {
                        ui.colored_label(crate::theme::error(), i18n::tr("「① チェック」の ✖ を直すと書き出せます"));
                    }
                    ui.horizontal(|ui| {
                        crate::widgets::unless_ui(ui, (!ready).then_some("「① チェック」の ✖ を直すと書き出せます"), |ui| {
                            if ui.button(i18n::tr("書き出し先のフォルダを選んで書き出す")).on_hover_text(i18n::tr("ガーバー・ドリル・部品表・部品位置・zip をまとめて作ります")).clicked() {
                                export_now = true;
                            }
                        });
                        crate::icons::help(ui, "ガーバーは、基板の工場に渡す設計図のデータです (銅の層・シルク・外形・穴が、層ごとのファイルになります)。まとめて zip にします");
                    });
                    self.panel_settings(ui);
                    self.stencil_settings(ui);
                    if let Some(dir) = &self.order.exported_to {
                        ui.colored_label(crate::theme::ok(), i18n::trf!("書き出しました: {}", dir.display()));
                        if self.board.panel.is_some() {
                            ui.colored_label(crate::theme::ok(), i18n::trf!("面付けで注文するときに渡すのは「{}_panel_gerber.zip」です。1 枚ずつのときは、次のファイルです", self.board.name));
                        }
                        ui.colored_label(crate::theme::ok(), i18n::trf!("発注先に渡すのは「{}_gerber.zip」の1つです (部品の実装も頼むときは、BOM と CPL の csv も)", self.board.name));
                        egui::CollapsingHeader::new(i18n::tr("ファイルの中身")).show(ui, |ui| {
                            for (suffix, what) in FILE_KINDS {
                                ui.small(format!("{}{suffix}  …  {}", self.board.name, i18n::tr(what)));
                            }
                        });
                    }
                    if let Some(f) = self.selected_fab() {
                        crate::widgets::section_heading(ui, i18n::trf!("{} で注文する手順", i18n::tr(f.name)));
                        for (k, step) in f.steps.iter().enumerate() {
                            ui.label(format!("{}. {}", k + 1, i18n::tr(step).replace("基板名", &self.board.name).replace("boardname", &self.board.name)));
                        }
                    }
                }
                OrderTab::Shop => self.shopping_list(ui),
            }
        }));
        if let Some(side) = print_check {
            self.export_print_check(side);
        }
        if redraw_silk {
            self.checkpoint();
            let stale = self.board.stale_part_silk();
            let n = self.board.refresh_part_silk(&stale);
            self.status = format!("{n} 個の部品のシルクを作り直しました: {}", stale.join(", "));
            run = true;
        }
        if tie_small {
            self.checkpoint();
            self.board.zones.iter_mut().for_each(|z| z.thermal_small = true);
            self.status = i18n::tr("全部のベタで、小さなチップを細い足でつなぎました").to_string();
            run = true;
        }
        if run {
            self.run_checks();
        }
        self.answer_finding(ask);
        if let Some(f) = apply {
            self.apply_fab(f);
            self.run_checks();
        }
        if let Some((idx, Some(at))) = jump {
            self.pan = Vec2::new(at.x as f32, at.y as f32);
            // zoom in enough to see what the note is about (never zoom out)
            self.zoom = self.zoom.max(30.0);
            self.check_focus = Some(idx);
        }
        if make_preview {
            match self.build_preview(ctx) {
                Ok(()) => {}
                Err(e) => self.status = format!("プレビューを作れませんでした: {e}"),
            }
        } else if repaint {
            self.repaint_preview(ctx);
        }
        if export_now {
            self.export();
            if self.status.starts_with("書き出し完了") {
                self.order.exported_to = self.last_export_dir.clone();
            }
        }
        if !open {
            self.order.open = false;
        }
    }
}
