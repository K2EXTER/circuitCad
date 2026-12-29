//! 「回路図から取り込む前の確認」 (候補 Y2): what the schematic will change on a board that has parts already, a row a change with a box
//! to leave it out (`pcb_core::changes`). A board without parts is filled at once, and so is one nothing changes on.

use super::*;
use pcb_core::changes::{changes, Change, What};

/// The window while it is open.
pub(super) struct ImportAsk {
    rows: Vec<(Change, bool)>,
    /// The schematic, the board and the library the rows were made from (their revisions).
    of: (u64, u64, u64),
    /// The row gone to last.
    shown: Option<usize>,
}

/// The headings, in the order of what needs the most care, with what to know about them.
const GROUPS: &[(&str, &str)] = &[
    ("消える部品", "回路図に無くなった部品です。基板からも消えます。つながっていた配線は消えずに残るので、取り込んだあとに片付けます。基板だけに置いた部品 (ネジ穴の代わりなど) なら、チェックを外すと残ります"),
    ("フットプリントが変わる部品", "パッドの形と位置が変わります。部品の位置はそのままで、パッドに届いていた配線の端は新しいパッドへ動かします。大きさが違うと、まわりの配線と近くなることがあります"),
    ("つなぎが変わるピン", "ピンのつながる相手が変わります。そのパッドに届いている配線は、前のネットの銅のままなので、引き直しが要ります"),
    ("増える部品", "基板の外形の右に並びます。取り込んだあとに、置き場所を決めて配線します"),
    ("形を直した部品", "ライブラリの部品 (パッド・外形・3D の形) が、基板に取り込んだあとに変わっています。同じフットプリントの部品は、まとめて変わります"),
    ("値が変わる部品", "値の文字だけが変わります。配線には影響しません"),
    ("名前だけが変わるネット", "つながりは同じで、ネットの名前だけが変わります。ベタ・ビア・ネットクラス・電流の設定も、新しい名前に付いていきます"),
];

fn group(w: &What) -> usize {
    match w {
        What::Remove { .. } => 0,
        What::Footprint { .. } => 1,
        What::Net { .. } => 2,
        What::Add { .. } => 3,
        What::Shape { .. } => 4,
        What::Value { .. } => 5,
        What::Rename { .. } => 6,
    }
}

/// A change in words ("R2 の 2 番ピン: GND → VCC").
fn words(c: &Change) -> String {
    let r = &c.refdes;
    let named = |n: &str| if n.is_empty() { i18n::tr("(つながない)").to_string() } else { n.to_string() };
    match &c.what {
        What::Add { value, footprint } | What::Remove { value, footprint } => format!("{r}  {value}  ({footprint})"),
        What::Value { from, to } => format!("{r}: {from} → {to}"),
        What::Footprint { from, to } => format!("{r}: {from} → {to}"),
        What::Shape { footprint, parts } => format!("{footprint} ({})", if parts.len() > 6 { i18n::trf!("{} ほか {} 個", parts[..5].join("・"), parts.len() - 5) } else { parts.join("・") }),
        What::Net { pin, from, to } => i18n::trf!("{r} の {pin} 番ピン: {} → {}", named(from), named(to)),
        What::Rename { from, to, pins } => i18n::trf!("{from} → {to} (ピン {pins} 本)"),
    }
}

/// What the tracks on the changed pads come to.
fn about_tracks(c: &Change) -> Option<String> {
    let n = c.tracks;
    (n > 0).then(|| match c.what {
        What::Remove { .. } => i18n::trf!("配線 {n} 本の端が残ります"),
        What::Footprint { .. } => i18n::trf!("配線 {n} 本の端が動きます"),
        _ => i18n::trf!("配線 {n} 本を引き直します"),
    })
}

impl BoardEditor {
    /// What taking the schematic in would change, the edited library parts among it.
    pub(super) fn import_changes(&self, sch_ed: &SchEditor) -> Vec<Change> {
        let sch = &*sch_ed.sch.flat();
        let (parts, nets) = Self::netlist_of(sch);
        let mut out = changes(&self.board, &parts, &nets);
        let names: Vec<(String, Option<String>)> = sch.components.iter().map(|c| (c.refdes.clone(), c.custom.as_ref().map(|s| s.name.clone()))).collect();
        for r in super::file::library_changes(&self.board, &parts, &names, &sch_ed.library) {
            // (a part that is new or gets this footprint now is told of already; its shape comes with it)
            let Some(p) = parts.iter().find(|p| p.refdes == r) else { continue };
            let Some(b) = self.board.parts.iter().find(|b| b.refdes == r && b.footprint == p.footprint) else { continue };
            match out.iter_mut().find_map(|c| if let What::Shape { footprint, parts } = &mut c.what { (*footprint == p.footprint).then_some(parts) } else { None }) {
                Some(parts) => parts.push(r),
                None => out.push(Change { refdes: String::new(), what: What::Shape { footprint: p.footprint.clone(), parts: vec![r] }, tracks: 0, at: Some(b.pos) }),
            }
        }
        out.sort_by_key(|c| group(&c.what));
        out
    }

    /// 「回路図から取り込み」: at once on a board without parts or when nothing changes, else the window first.
    pub fn ask_import(&mut self, sch_ed: &SchEditor) {
        let rows = if self.board.parts.is_empty() { vec![] } else { self.import_changes(sch_ed) };
        if rows.is_empty() {
            self.import_from_schematic(sch_ed);
            return;
        }
        self.import_ask = Some(ImportAsk { rows: rows.into_iter().map(|c| (c, true)).collect(), of: (sch_ed.rev, self.rev, sch_ed.lib_rev), shown: None });
    }

    /// The window. The rows follow the schematic and the board when one of them changes under it.
    pub(super) fn import_window(&mut self, ctx: &egui::Context, sch_ed: &SchEditor) {
        let Some(mut ask) = self.import_ask.take() else { return };
        let now = (sch_ed.rev, self.rev, sch_ed.lib_rev);
        if ask.of != now {
            let rows = self.import_changes(sch_ed);
            ask.rows = rows.into_iter().map(|c| { let on = ask.rows.iter().find(|r| r.0.same(&c)).is_none_or(|r| r.1); (c, on) }).collect();
            (ask.of, ask.shown) = (now, None);
        }
        let (mut open, mut done, mut go) = (true, false, None);
        egui::Window::new(i18n::tr("回路図から取り込む前の確認")).open(&mut open).default_pos(crate::widgets::beside_panel()).default_size([560.0, 520.0]).resizable(true).show(ctx, |ui| {
            crate::widgets::window_body(ui, |ui| {
                if ask.rows.is_empty() {
                    ui.colored_label(crate::theme::ok(), i18n::tr("✔ 基板は、もう回路図と同じです"));
                    return;
                }
                let picked = ask.rows.iter().filter(|r| r.1).count();
                let tracks: usize = ask.rows.iter().filter(|r| r.1 && matches!(r.0.what, What::Remove { .. } | What::Net { .. })).map(|r| r.0.tracks).sum();
                ui.label(i18n::tr("取り込むと、基板はこう変わります。入れたくない行は、チェックを外します"));
                if tracks > 0 {
                    ui.colored_label(crate::theme::warn(), i18n::trf!("手直しの要る配線: {tracks} 本 (消えるピンや、つなぎの変わるピンに届いているもの)"));
                }
                let b = crate::widgets::segment_row(ui, &[("全部入れる", (picked == ask.rows.len()).then_some("もう全部入っています")), ("全部外す", (picked == 0).then_some("もう全部外れています"))]);
                for (k, on) in [(0, true), (1, false)] {
                    if b[k].clicked() {
                        ask.rows.iter_mut().for_each(|r| r.1 = on);
                    }
                }
                let height = (ui.available_height() - 74.0).max(160.0);
                egui::ScrollArea::vertical().id_salt("import_rows").max_height(height).min_scrolled_height(height).auto_shrink([false, true]).show(ui, |ui| {
                    for (g, (title, about)) in GROUPS.iter().enumerate() {
                        let n = ask.rows.iter().filter(|r| group(&r.0.what) == g).count();
                        if n == 0 {
                            continue;
                        }
                        ui.add_space(crate::theme::SPACE_S);
                        ui.horizontal(|ui| {
                            crate::widgets::heading_inline(ui, &format!("{} ({n})", i18n::tr(title)));
                            crate::icons::help(ui, about);
                        });
                        for (k, (c, on)) in ask.rows.iter_mut().enumerate().filter(|(_, r)| group(&r.0.what) == g) {
                            ui.horizontal_wrapped(|ui| {
                                ui.checkbox(on, words(c)).on_hover_text(i18n::tr("チェックを外すと、この変更は取り込まず、基板はいまのままにします (回路図とは違うままになり、次に取り込むときにまた出ます)"));
                                if let Some(t) = about_tracks(c) {
                                    ui.label(egui::RichText::new(t).small().color(crate::theme::warn()));
                                }
                                if let Some(at) = c.at
                                    && ui.add(egui::Button::selectable(ask.shown == Some(k), i18n::tr("見る")).small()).on_hover_text(i18n::tr("基板の、その部品やピンの所へ移ります")).clicked()
                                {
                                    go = Some((k, at));
                                }
                            });
                        }
                    }
                });
                ui.add_space(4.0);
                let label = if picked == ask.rows.len() { i18n::tr("取り込む").to_string() } else { i18n::trf!("選んだ {picked} 件を取り込む") };
                if crate::widgets::primary_button_wide(ui, None, &label).on_hover_text(i18n::tr("チェックの付いた変更を基板に入れます。部品の位置と配線は残ります。Ctrl+Z で元に戻せます")).clicked() {
                    done = true;
                }
            });
        });
        if let Some((k, at)) = go {
            ask.shown = Some(k);
            self.pan = Vec2::new(at.x as f32, at.y as f32);
            self.zoom = self.zoom.max(18.0);
        }
        if done {
            let leave: Vec<Change> = ask.rows.into_iter().filter(|r| !r.1).map(|r| r.0).collect();
            self.import_but(sch_ed, &leave);
        } else if open {
            self.import_ask = Some(ask);
        }
    }

    /// While the window is open: a ring round each place a row is about, the row gone to last larger, the ones left out grey.
    pub(super) fn draw_import_marks(&self, painter: &egui::Painter, rect: Rect) {
        let Some(ask) = &self.import_ask else { return };
        for (k, (c, on)) in ask.rows.iter().enumerate() {
            let Some(at) = c.at else { continue };
            let color = match (on, &c.what) {
                (false, _) => Color32::from_gray(130),
                (_, What::Remove { .. }) => crate::theme::error(),
                (_, What::Net { .. } | What::Footprint { .. }) => crate::theme::warn(),
                _ => crate::theme::info(),
            };
            let big = ask.shown == Some(k);
            painter.circle_stroke(self.to_screen(rect, at), if big { 20.0 } else { 11.0 }, Stroke::new(if big { 3.0 } else { 1.8 }, color));
        }
    }

    /// `--import-ask`: the window (for a screenshot).
    pub fn open_import_ask(&mut self, sch_ed: &SchEditor) {
        self.ask_import(sch_ed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sch_core::{Kind, Label};

    /// R1 (IN, OUT) and R2 (OUT, GND) on a sheet.
    fn divider() -> SchEditor {
        let mut e = SchEditor::default();
        for (k, nets) in [["IN", "OUT"], ["OUT", "GND"]].iter().enumerate() {
            let i = e.sch.add(Kind::Resistor, (20 * k as i32, 0), 0);
            e.sch.components[i].value = "10k".into();
            for ((_, p), n) in e.sch.components[i].pins().into_iter().zip(nets) {
                e.sch.labels.push(Label { pos: p, text: n.to_string() });
            }
        }
        e.rev += 1;
        e
    }

    fn frame(b: &mut BoardEditor, e: &SchEditor) {
        let ctx = egui::Context::default();
        crate::startup::install_japanese_font(&ctx);
        let mut out = ctx.run_ui(Default::default(), |ui| b.import_window(ui.ctx(), e));
        out.textures_delta.clear();
    }

    #[test]
    fn the_first_import_and_an_empty_one_do_not_ask() {
        let e = divider();
        let mut b = BoardEditor::default();
        b.ask_import(&e);
        assert!(b.import_ask.is_none() && b.board.parts.len() == 2);
        b.ask_import(&e);
        assert!(b.import_ask.is_none(), "nothing changes");
    }

    #[test]
    fn a_row_taken_out_is_left_as_it_is_on_the_board() {
        let mut e = divider();
        let mut b = BoardEditor::default();
        b.ask_import(&e);
        // R2 goes, R1 gets another value
        e.sch.components[0].value = "22k".into();
        e.sch.components.remove(1);
        e.sch.labels.truncate(2);
        e.rev += 1;
        b.ask_import(&e);
        assert_eq!(b.board.parts.len(), 2, "nothing is done before the button");
        frame(&mut b, &e);
        let ask = b.import_ask.as_mut().unwrap();
        assert!(ask.rows.iter().any(|r| matches!(r.0.what, What::Remove { .. })) && ask.rows.iter().any(|r| matches!(r.0.what, What::Value { .. })), "{:?}", ask.rows);
        for r in ask.rows.iter_mut().filter(|r| matches!(r.0.what, What::Remove { .. })) {
            r.1 = false;
        }
        // the schematic changes under the open window: the rows follow, the box taken out stays so
        e.sch.components[0].value = "33k".into();
        e.rev += 1;
        frame(&mut b, &e);
        let ask = b.import_ask.as_ref().unwrap();
        assert!(ask.rows.iter().any(|r| matches!(&r.0.what, What::Value { to, .. } if to == "33k") && r.1), "{:?}", ask.rows);
        let leave: Vec<Change> = ask.rows.iter().filter(|r| !r.1).map(|r| r.0.clone()).collect();
        assert_eq!(leave.len(), 1);
        b.import_but(&e, &leave);
        let value = |b: &BoardEditor, r: &str| b.board.parts.iter().find(|p| p.refdes == r).map(|p| p.value.clone());
        assert_eq!((value(&b, "R1"), value(&b, "R2")), (Some("33k".into()), Some("10k".into())));
        // one Ctrl+Z puts the board back
        b.undo();
        assert_eq!(value(&b, "R1"), Some("10k".into()));
    }

    /// A library part edited after the import is a row of its own, and left out it keeps the board's shape.
    #[test]
    fn an_edited_library_part_can_be_left_out() {
        let mut e = SchEditor::default();
        let mut def = e.library.iter().find(|d| d.name == "LM358").unwrap().clone();
        e.sch.add_custom(def.symbol(), "LM358", &def.footprint_name(), (0, 0), 0);
        e.rev += 1;
        let mut b = BoardEditor::default();
        b.ask_import(&e);
        let before = serde_json::to_value(&b.board.footprints).unwrap();
        def.body = Some(pcb_core::body::BodySpec { shape: "rect".into(), w: 2.0, h: 2.0, x: 0.0, y: 0.0, mark: pcb_core::body::BodyMark::None, mark_pin: String::new(), color_code: None });
        let lib: Vec<_> = e.library.iter().map(|d| if d.name == "LM358" { def.clone() } else { d.clone() }).collect();
        e.library = std::sync::Arc::new(lib);
        let c = b.import_changes(&e);
        assert!(matches!(&c[..], [Change { what: What::Shape { parts, .. }, .. }] if parts == &["U1"]), "{c:?}");
        b.import_but(&e, &c);
        assert_eq!(serde_json::to_value(&b.board.footprints).unwrap(), before);
        b.import_from_schematic(&e);
        assert!(serde_json::to_value(&b.board.footprints).unwrap() != before && b.import_changes(&e).is_empty());
    }
}
