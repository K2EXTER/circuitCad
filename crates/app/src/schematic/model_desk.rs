//! 「等価回路を描く」 (候補 Q32): the model of the part being made drawn as a circuit. While it is drawn, the schematic tab shows a drawing
//! desk: an editor of its own (`ModelDesk::ed`) with a port for each pin of the part and the elements only a model has
//! (`sch_core::model_sheet`). The circuit the person was working on stays as it is underneath: saving, the project and the board
//! see that one all the time. Leaving the desk puts the drawing into the part form, as a `.subckt` or just kept.

use super::*;
use crate::part_form::PartForm;
use sch_core::model_sheet::{self, ports_beside, ModelSheet, Terminal, ELEMENTS};
use sch_core::{Label, PinSide};
use std::collections::BTreeMap;

pub struct ModelDesk {
    ed: Box<SchEditor>,
    /// The part's name, for the heading, and the model's own.
    part: String,
    terminals: Vec<(Terminal, PinSide)>,
    /// The part's pins, and whether the drawing is of one unit only (`ModelSheet::unit`).
    pins: Vec<part_lib::PinDef>,
    unit: bool,
    /// The figures of its own (`RON = 0.05`, one a line).
    values: String,
    /// The data sheet's figures the braces may name: (name, value, what it is).
    data: Vec<(String, f64, String)>,
    /// Why the model could not be made.
    errors: Vec<String>,
    /// The drawing as the form has it already.
    kept: (u64, String, bool),
}

/// A drawing to start from: its name, how many terminals it takes, what it is, and its parts (what, value, the terminals or inner nets
/// of its pins: `0`…`9` are the terminals in order).
struct Example {
    name: &'static str,
    needs: usize,
    tip: &'static str,
    parts: &'static [(&'static str, &'static str, &'static [&'static str])],
}

const EXAMPLES: &[Example] = &[
    Example { name: "抵抗・コイル・容量 (2 端子)", needs: 2, tip: "ヒューズ・コネクタの接点・配線のような 2 端子の部品。直列の抵抗とコイル、両端の容量", parts: &[("R", "50m", &["0", "m"]), ("L", "10n", &["m", "1"]), ("C", "1p", &["0", "1"])] },
    Example { name: "トランス (4 端子)", needs: 4, tip: "1 次側が 1・2 本目のピン、2 次側が 3・4 本目のピン。巻線の抵抗つき", parts: &[("R", "1", &["0", "p"]), ("MODEL_TR", "L=10m N=10 K=0.999", &["p", "1", "s", "3"]), ("R", "0.1", &["s", "2"])] },
    Example { name: "リレー (コイル 2・接点 2)", needs: 4, tip: "コイルが 1・2 本目のピン、接点が 3・4 本目のピン。コイルの電圧が VT を超えると接点がつながります", parts: &[("R", "125", &["0", "c"]), ("L", "0.2", &["c", "1"]), ("MODEL_SW", "VT=3.5 VW=0.2 RON=0.05 ROFF=1G", &["2", "3", "0", "1"])] },
    Example { name: "レギュレータ (入力・出力・GND)", needs: 3, tip: "入力が 1 本目、出力が 2 本目、GND が 3 本目のピン。入力が低いときは、入力に付いて下がります。入力に流れる電流は入っていないので、要るときは「式の電流源」を足します", parts: &[("MODEL_V", "min({VOUT}, max(V(0,2)-{DROP}, 0))", &["r", "2"]), ("R", "50m", &["r", "1"])] },
];

/// The parts of an example, joined by labels and laid out.
fn example_sheet(e: &Example, terminals: &[(Terminal, PinSide)]) -> Schematic {
    let mut s = Schematic::default();
    // an inner net's name must not be a pin's: labels of one name are one net
    let inner = |n: &str| {
        let mut name = format!("N_{}", n.to_uppercase());
        while terminals.iter().any(|t| t.0.name.eq_ignore_ascii_case(&name)) {
            name.push('_');
        }
        name
    };
    let net = |n: &str| n.parse::<usize>().ok().and_then(|i| terminals.get(i)).map_or_else(|| inner(n), |t| t.0.name.clone());
    for (k, (what, value, nets)) in e.parts.iter().enumerate() {
        let at = (16 * k as i32, 0);
        // (the terminals an expression reads are written with their numbers too)
        let value = if value.contains("V(0,2)") { value.replace("V(0,2)", &format!("V({},{})", net("0"), net("2"))) } else { value.to_string() };
        let i = match *what {
            "R" => s.add(Kind::Resistor, at, 0),
            "L" => s.add(Kind::Inductor, at, 0),
            "C" => s.add(Kind::Capacitor, at, 0),
            id => {
                let sym = model_sheet::element(id).map(|e| e.symbol()).unwrap_or_default();
                s.add_custom(sym, &value, "", at, 0)
            }
        };
        s.components[i].value = value;
        let c = s.components[i].pos;
        for ((_, p), n) in s.components[i].pins().into_iter().zip(*nets) {
            let end = (p.0 + 2 * (p.0 - c.0).signum(), if p.0 == c.0 { p.1 + 2 * (p.1 - c.1).signum() } else { p.1 });
            s.wires.push(Wire { a: p, b: end });
            s.labels.push(Label { pos: end, text: net(n) });
        }
    }
    sch_core::tidy::tidy(&s, None).map(|t| t.0).unwrap_or(s)
}

/// The library of the desk: the elements of a model first, then the parts that have a model.
fn desk_library(library: &[PartDef]) -> Vec<PartDef> {
    part_lib::model_elements().iter().chain(library.iter().filter(|d| d.sim.is_some())).cloned().collect()
}

impl ModelDesk {
    fn new(form: &PartForm, library: &[PartDef], sheet: Option<ModelSheet>) -> Result<ModelDesk, String> {
        let pins = form.parse_pins()?;
        let units = pins.iter().any(|p| p.unit > 0);
        // a part of several like units: one of them is enough to draw
        let sheet = sheet.or_else(|| form.model_sheet.clone()).unwrap_or_else(|| ModelSheet { unit: units, ..Default::default() });
        let unit = sheet.unit && units;
        let terminals = form.model_terminals(unit)?;
        let mut ed = Box::new(SchEditor { library: std::sync::Arc::new(desk_library(library)), in_desk: true, ..SchEditor::default() });
        ed.sch = sheet.sch;
        if ed.sch.ports.is_empty() {
            ed.sch.ports = ports_beside(&ed.sch, &terminals);
        }
        ed.reset_history();
        ed.tool = Tool::Select;
        ed.fit_pending = true;
        ed.lib.open = false;
        ed.status = String::new();
        let kept = (ed.rev, sheet.values.clone(), unit);
        Ok(ModelDesk { ed, part: form.name.trim().to_string(), terminals, pins, unit, values: sheet.values, data: form.data_values(), errors: vec![], kept })
    }

    fn sheet(&self) -> ModelSheet {
        ModelSheet { sch: self.ed.sch.clone(), values: self.values.clone(), unit: self.unit }
    }

    /// Nothing was drawn: there is no sheet to keep.
    fn is_blank(&self) -> bool {
        self.ed.sch.components.is_empty() && self.ed.sch.wires.is_empty() && self.values.trim().is_empty()
    }

    /// The whole part or one unit: the ports of the pins that go or come change, the drawing stays.
    fn set_unit(&mut self, unit: bool) {
        self.unit = unit;
        self.terminals = part_lib::model_terminals(&self.pins, unit);
        let ports = ports_beside(&self.ed.sch, &self.terminals);
        self.ed.sch.ports.retain(|p| ports.iter().any(|q| q.name == p.name));
        for p in ports {
            if !self.ed.sch.ports.iter().any(|q| q.name == p.name) {
                self.ed.sch.ports.push(p);
            }
        }
        self.errors.clear();
    }

    /// The model, and for a drawing of one unit each unit's pins in its order.
    fn make(&self) -> Result<(model_sheet::Made, Vec<Vec<String>>), Vec<String>> {
        let own = model_sheet::own_values(&self.values, sim_core::parse_value).map_err(|e| vec![e])?;
        let mut values: BTreeMap<String, f64> = self.data.iter().map(|(k, v, _)| (k.clone(), *v)).collect();
        values.extend(own);
        let terminals: Vec<Terminal> = self.terminals.iter().map(|t| t.0.clone()).collect();
        let name: String = self.part.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c } else { '_' }).collect();
        let made = model_sheet::to_subckt(&self.ed.sch, if name.is_empty() { "MODEL1" } else { &name }, &terminals, &values)?;
        let units = if self.unit { part_lib::model_draw::infer_units(&self.pins, &made.pins).map_err(|e| vec![e])? } else { vec![] };
        Ok((made, units))
    }
}

impl SchEditor {
    /// The desk is open: the schematic tab shows the model's drawing.
    pub fn drawing_model(&self) -> bool {
        self.desk.is_some()
    }

    /// Opens the desk for the part in the form.
    pub(super) fn open_desk(&mut self) {
        self.open_desk_with(None);
    }

    /// 「いまのモデルを図にする…」: the desk with the model the form has (a template's, a pasted one) read back into a drawing; what has no
    /// element in a drawing is said in the form, and nothing changes.
    pub(super) fn open_desk_on_model(&mut self) {
        let Some(f) = self.form.as_mut() else { return };
        match f.model_as_drawing() {
            Ok(sheet) => self.open_desk_with(Some(sheet)),
            Err(e) => f.refuse_drawing(format!("{}\n{}", i18n::tr("このモデルは図にできませんでした。モデルの文はそのままです"), e.join("\n"))),
        }
    }

    fn open_desk_with(&mut self, sheet: Option<ModelSheet>) {
        let Some(f) = &self.form else { return };
        match ModelDesk::new(f, &self.library, sheet) {
            Ok(d) => {
                self.status = i18n::trf!("{} のモデルを描きます。いまの回路図は、そのまま残っています", if d.part.is_empty() { i18n::tr("部品") } else { d.part.as_str() });
                self.panel_tab = PanelTab::Draw;
                self.desk = Some(d);
            }
            Err(e) => self.status = e,
        }
    }

    /// Closes the desk, the drawing kept in the form.
    pub(super) fn fold_desk(&mut self) {
        if let Some(d) = self.desk.take()
            && let Some(f) = self.form.as_mut()
        {
            f.model_sheet = (!d.is_blank()).then(|| d.sheet());
        }
    }

    /// 「モデルにして部品に戻る」: the drawing as the part's `.subckt`; with something wrong in it, the desk stays and says what.
    pub(super) fn finish_desk(&mut self) {
        let Some(d) = self.desk.as_mut() else { return };
        match d.make() {
            Err(e) => d.errors = e,
            Ok((m, units)) => {
                self.fold_desk();
                if let Some(f) = self.form.as_mut() {
                    f.take_drawn_model(m, units);
                }
                self.status = i18n::tr("描いた等価回路を、部品のモデルにしました").to_string();
            }
        }
    }

    /// The left panel of the desk.
    pub(super) fn desk_panel(&mut self, ui: &mut egui::Ui) {
        let (mut finish, mut leave) = (false, false);
        let Some(d) = self.desk.as_mut() else { return };
        egui::ScrollArea::vertical().id_salt("model_desk").auto_shrink([false, false]).show(ui, |ui| {
            let bar = ui.spacing().scroll.allocated_width() + 18.0;
            ui.set_max_width((ui.available_width() - bar).max(100.0));
            ui.spacing_mut().item_spacing.y = 5.0;
            let part = if d.part.is_empty() { i18n::tr("部品") } else { d.part.as_str() };
            crate::widgets::section_heading(ui, &i18n::trf!("{part} のモデルを描く"));
            ui.horizontal_wrapped(|ui| {
                ui.label(i18n::tr("部品の中身を、簡単な回路で描きます"));
                crate::icons::help(ui, "だいだい色の札は、部品のピン (端子) です。そこから素子を線でつなぐか、端子と同じ名前のラベルを付けてつなぎます。\n値には {VF} のように名前を書けます。下の「値」の欄か、部品の「データシートの数字」の値が入ります。\n「モデルにして部品に戻る」で SPICE のモデル (.subckt) になり、「試す回路…」で確かめられます。図は部品と一緒に残るので、あとで描き直せます。元の回路図は、このあいだもそのまま残っています");
            });
            if crate::widgets::primary_button_wide(ui, None, "モデルにして部品に戻る").on_hover_text(i18n::tr("図を SPICE のモデル (.subckt) にして、部品の「② シミュレーション」に入れます。いま入っているモデルは置き換わります")).clicked() {
                finish = true;
            }
            let b = crate::widgets::segment_row(ui, &[("図だけ残して戻る", None), ("端子を並べ直す", None)]);
            if b[0].clone().on_hover_text(i18n::tr("モデルは変えずに戻ります。図は部品に残り、「図を直す…」で続きを描けます")).clicked() {
                leave = true;
            }
            if b[1].clone().on_hover_text(i18n::tr("部品のピンの端子 (だいだい色の札) を、図の左右に並べ直します。消した端子も戻ります。線はそのままなので、つなぎ直してください")).clicked() {
                d.ed.sch.ports.clear();
                d.ed.sch.ports = ports_beside(&d.ed.sch, &d.terminals);
            }
            if d.pins.iter().any(|p| p.unit > 0) {
                let mut unit = d.unit;
                if ui.checkbox(&mut unit, i18n::tr("1 ユニットぶん (A) だけ描く")).on_hover_text(i18n::tr("中に同じ回路がいくつも入った部品 (デュアルのオペアンプなど) で、ユニット A の中身だけを描きます。ほかのユニットには、同じ役のピン (1IN- と 2IN-) に合わせて同じモデルが入ります。電源のように全部で共有するピンは、ユニット A の側にあるものとして描きます")).changed() {
                    d.set_unit(unit);
                }
            }
            for e in &d.errors {
                ui.horizontal_top(|ui| {
                    ui.colored_label(crate::theme::error(), "•");
                    ui.add(egui::Label::new(egui::RichText::new(i18n::tr_dyn(e)).color(crate::theme::error())).wrap());
                });
            }
            let empty = d.ed.sch.components.is_empty();
            ui.menu_button(i18n::tr("例から始める…"), |ui| {
                for e in EXAMPLES {
                    let why = if !empty { Some("図にもう素子があります。空の図で使えます") } else { (d.terminals.len() < e.needs).then_some("部品のピンの数が足りません") };
                    if crate::widgets::unless(ui, why, egui::Button::new(i18n::tr(e.name))).on_hover_text(i18n::tr(e.tip)).clicked() {
                        d.start_from(e);
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(i18n::tr("よくある部品の等価回路を置きます。値を直し、足りない素子を足して使います"));
            crate::widgets::group_gap(ui);
            crate::widgets::section_heading(ui, "モデルの素子");
            for e in ELEMENTS {
                let k = d.ed.library.iter().position(|p| p.name == e.id);
                let lit = d.ed.tool == Tool::Place && d.ed.place_lib == k;
                if ui.add(egui::Button::selectable(lit, i18n::tr(e.label)).min_size(egui::vec2(ui.available_width(), 0.0))).on_hover_text(i18n::tr(e.tip)).clicked() {
                    (d.ed.tool, d.ed.place_lib, d.ed.pending) = (Tool::Place, k, None);
                }
            }
            crate::widgets::group_gap(ui);
            d.ed.panel_tools(ui);
            // how the value of the chosen element is written
            if let Some(Sel::Comp(i)) = d.ed.selected
                && let Some(e) = d.ed.sch.components.get(i).and_then(|c| c.custom.as_ref()).and_then(|x| model_sheet::element(&x.name))
            {
                ui.label(egui::RichText::new(i18n::tr(e.label)).strong());
                ui.add(egui::Label::new(egui::RichText::new(i18n::tr(e.tip)).small()).wrap());
            }
            d.ed.panel_properties(ui);
            crate::widgets::group_gap(ui);
            crate::widgets::section_heading(ui, "値");
            ui.add(egui::TextEdit::multiline(&mut d.values).desired_rows(3).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace).hint_text(i18n::tr("例: RON = 0.05"))).on_hover_text(i18n::tr("素子の値に {RON} のように書いて使う数字を、1 行に 1 つ「名前 = 数字」で書きます。k・m・u・n などの記号も使えます"));
            if !d.data.is_empty() {
                let text = d.data.iter().map(|(k, v, _)| format!("{k} = {}", format_value(*v))).collect::<Vec<_>>().join("・");
                let hover = d.data.iter().map(|(k, v, what)| format!("{{{k}}} = {} ({what})", format_value(*v))).collect::<Vec<_>>().join("\n");
                ui.add(egui::Label::new(egui::RichText::new(i18n::trf!("データシートの数字から使える名前: {text}")).small().weak()).wrap()).on_hover_text(hover);
            }
            d.ed.panel_parts(ui);
        });
        // the drawing goes into the form as it grows, so that a crash or a closed program loses none of it
        let now = (d.ed.rev, d.values.clone(), d.unit);
        if now != d.kept && !d.is_blank() {
            let sheet = d.sheet();
            d.kept = now;
            if let Some(f) = self.form.as_mut() {
                f.model_sheet = Some(sheet);
            }
        }
        if let Some(f) = &self.form {
            self.part_drafts.tick(f, false);
        }
        if finish {
            self.finish_desk();
        } else if leave {
            self.fold_desk();
        }
    }

    /// The drawing of the desk in place of the circuit.
    pub(super) fn desk_canvas(&mut self, ui: &mut egui::Ui) {
        let Some(d) = self.desk.as_mut() else { return };
        d.ed.canvas(ui);
        if !d.ed.status.is_empty() {
            self.status = std::mem::take(&mut d.ed.status);
        }
    }

    /// `--form-draw [N]`: the desk of the form's part, with example N (from 1) on it; `done` makes the model at once.
    pub fn draw_model_from_args(&mut self, example: Option<usize>, done: bool) {
        self.open_desk();
        self.draw_example(example, done);
    }

    /// `--form-draw model [done]`: 「いまのモデルを図にする…」.
    pub fn draw_model_text_from_args(&mut self, done: bool) {
        self.open_desk_on_model();
        self.draw_example(None, done);
    }

    fn draw_example(&mut self, example: Option<usize>, done: bool) {
        if let (Some(d), Some(e)) = (self.desk.as_mut(), example.and_then(|k| EXAMPLES.get(k.wrapping_sub(1)))) {
            d.start_from(e);
        }
        if done {
            self.finish_desk();
        }
    }
}

impl ModelDesk {
    /// The keys and the menus act on the drawing; what is of a whole circuit (the analyses, the checks) is not for it.
    pub(super) fn run_act(&mut self, act: crate::actions::Act) -> bool {
        if self.why_not(act).is_some() {
            return false;
        }
        self.ed.run_act(act)
    }

    pub(super) fn why_not(&self, act: crate::actions::Act) -> Option<&'static str> {
        use crate::actions::Act;
        match act {
            Act::Rerun | Act::Erc | Act::PowerOn | Act::Tidy => Some("部品のモデルを描いているあいだは使えません"),
            _ => self.ed.why_not(act),
        }
    }

    pub(super) fn part_popup_window(&mut self, ctx: &egui::Context) {
        self.ed.part_popup_window(ctx);
    }

    fn start_from(&mut self, e: &Example) {
        self.ed.sch = example_sheet(e, &self.terminals);
        self.ed.sch.ports = ports_beside(&self.ed.sch, &self.terminals);
        self.ed.fit_pending = true;
        if e.parts.iter().any(|p| p.1.contains("{VOUT}")) && self.values.trim().is_empty() {
            self.values = "VOUT = 3.3\nDROP = 0.3".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(pins: &str) -> PartForm {
        let mut f = PartForm::default();
        (f.name, f.pins_text) = ("MY-1".into(), pins.into());
        f
    }

    fn editor(pins: &str) -> SchEditor {
        let mut e = SchEditor::default();
        e.open_form(form(pins));
        e
    }

    /// Every example becomes a model the simulator reads, with the part's pins in order.
    #[test]
    fn every_example_becomes_a_model_that_reads() {
        for (k, ex) in EXAMPLES.iter().enumerate() {
            let pins = if ex.needs == 3 { "1 IN\n2 OUT\n3 GND".to_string() } else { (1..=ex.needs).map(|i| format!("{i} T{i}")).collect::<Vec<_>>().join("\n") };
            let mut e = editor(&pins);
            e.draw_model_from_args(Some(k + 1), true);
            assert!(e.desk.is_none(), "{}: {:?}", ex.name, e.desk.as_ref().map(|d| d.errors.clone()));
            let f = e.form.as_ref().unwrap();
            assert_eq!(f.sim_pins, (1..=ex.needs).map(|i| i.to_string()).collect::<Vec<_>>().join(" "));
            assert!(matches!(f.trial_read(), crate::part_form::Trial::Ok(_)), "{}: {:?}\n{}", ex.name, f.trial_read(), f.sim_text);
            // the drawing stays with the part, through its file
            let d = f.to_def().unwrap();
            assert!(d.model_sheet.is_some());
            let back: PartDef = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
            assert_eq!(PartForm::from_def(&back).model_sheet, f.model_sheet);
            assert!(d.sim.unwrap().limits[0].contains("描いた等価回路"));
        }
    }

    /// The drawn regulator in its usual circuit: 3.3 V, and with another figure another voltage.
    #[test]
    fn a_drawn_regulator_regulates() {
        let mut e = editor("1 IN\n2 OUT\n3 GND");
        e.draw_model_from_args(Some(4), true);
        let out = |e: &SchEditor| {
            let t = crate::part_form::try_circuit(&e.form.as_ref().unwrap().to_def().unwrap()).unwrap();
            t.result.signals.iter().find(|s| s.name == "V(OUT)").unwrap().values.last().copied().unwrap()
        };
        assert!((out(&e) - 3.3).abs() < 0.05, "{}", out(&e));
        // back to the drawing: it is as it was left
        e.open_desk();
        let d = e.desk.as_mut().unwrap();
        assert_eq!(d.ed.sch.components.iter().filter(|c| !c.kind.is_power_symbol()).count(), 2);
        d.values = "VOUT = 5\nDROP = 0.3".into();
        e.finish_desk();
        assert!((out(&e) - 5.0).abs() < 0.05, "{}", out(&e));
    }

    /// The drawn relay: its contact closes when the coil has its voltage.
    #[test]
    fn a_drawn_relay_switches() {
        let run = |example: usize, sources: &str| {
            // (pins named like the inner nets of the example must not be joined to them)
            let mut e = editor("1 A\n2 K\n3 E\n4 C");
            e.draw_model_from_args(Some(example), true);
            let f = e.form.as_ref().unwrap();
            let mut c = sim_core::Circuit::new();
            let nodes = ["a", "0", "b", "c"].map(|n| if n == "0" { 0 } else { c.node(n) });
            for (k, w) in sources.split(' ').enumerate() {
                let v = sim_core::parse_value(w).unwrap();
                let n = [nodes[0], nodes[2]][k];
                c.add(sim_core::Element::Resistor { name: format!("RS{k}"), a: n, b: 0, r: 1e6 });
                let from = c.node(&format!("s{k}"));
                c.add(sim_core::Element::Resistor { name: format!("RV{k}"), a: from, b: n, r: 1.0 });
                c.add(sim_core::Element::VSource { name: format!("V{k}"), p: from, n: 0, wave: sim_core::parse_source_full(&format!("{v}")).unwrap().wave, ac: Default::default() });
            }
            c.add(sim_core::Element::Resistor { name: "RL".into(), a: nodes[3], b: 0, r: 1e3 });
            sim_core::add_subckt_instance(&mut c, "U1", &f.sim_name, &f.sim_text, &nodes).unwrap();
            sim_core::dc_op(&c).unwrap().voltages.iter().find(|v| v.0 == "c").unwrap().1
        };
        let (on, off) = (run(3, "5 12"), run(3, "2 12"));
        assert!((on - 12.0).abs() < 0.05 && off.abs() < 0.01, "on {on} V, off {off} V");
    }

    /// The circuit underneath is untouched, whatever is done on the desk, and leaving by any way keeps the drawing.
    #[test]
    fn the_circuit_underneath_stays() {
        let mut e = SchEditor::default();
        e.sch.add(Kind::Resistor, (0, 0), 0);
        e.reset_history();
        let before = e.sch.clone();
        e.open_form(form("1 A\n2 B"));
        e.draw_model_from_args(Some(1), false);
        assert!(e.drawing_model() && !e.dirty());
        e.run_act(crate::actions::Act::SelectAll);
        e.run_act(crate::actions::Act::Delete);
        assert_eq!(e.sch, before);
        assert!(e.desk.as_ref().unwrap().ed.sch.components.is_empty(), "the keys go to the drawing");
        e.desk.as_mut().unwrap().start_from(&EXAMPLES[0]);
        // something the model cannot be made with: the desk stays and says it
        e.desk.as_mut().unwrap().values = "RON".into();
        e.finish_desk();
        assert!(e.desk.as_ref().is_some_and(|d| d.errors.len() == 1));
        e.fold_desk();
        assert!(e.form.as_ref().unwrap().model_sheet.as_ref().is_some_and(|s| s.sch.components.len() == 3));
        assert!(e.form.as_ref().unwrap().sim_text.is_empty(), "the model is only made when asked");
        // a desk with nothing drawn leaves nothing
        let mut e = editor("1 A\n2 B");
        e.open_desk();
        e.fold_desk();
        assert_eq!(e.form.as_ref().unwrap().model_sheet, None);
    }

    fn bundled(name: &str) -> PartDef {
        part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<PartDef>(t).unwrap()).find(|d| d.name == name).unwrap_or_else(|| panic!("{name}"))
    }

    /// The model a template makes (one bundled part of each), read into a drawing and made again on the desk, does what it did.
    #[test]
    fn a_models_text_is_drawn_and_works_as_before() {
        let names = ["2N7000", "2N3904", "1N4148", "1N4733A", "LM393P", "AMS1117-3.3", "TL431", "4N35", "TP4056", "74HC00", "MCP1700-3302", "AO3401A", "LT3045", "MP1584EN", "PC817", "S8550"];
        let one = |name: &str| {
            let def = bundled(name);
            let mut e = SchEditor::default();
            e.open_form(PartForm::from_def(&def));
            e.draw_model_text_from_args(true);
            let said = e.desk.as_ref().map(|d| d.errors.clone());
            let f = e.form.as_ref().unwrap();
            assert!(e.desk.is_none() && f.model_sheet.is_some(), "{name}: {said:?} {:?}", f.spice_message);
            let (Ok(a), Ok(b)) = (crate::part_form::try_circuit(&def), crate::part_form::try_circuit(&f.to_def().unwrap())) else { return };
            for net in &a.nets {
                let of = |t: &crate::part_form::TryCircuit| {
                    let v = &t.result.signals.iter().find(|s| s.name == format!("V({net})")).unwrap().values;
                    let (lo, hi) = (v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(f64::MIN, f64::max));
                    (lo, hi, *v.last().unwrap())
                };
                let (x, y) = (of(&a), of(&b));
                let near = |p: f64, q: f64| (p - q).abs() < 0.01 * (x.1 - x.0).abs().max(x.1.abs()) + 1e-3;
                assert!(near(x.0, y.0) && near(x.1, y.1), "{name} {net}: {x:?}, drawn {y:?}");
            }
        };
        std::thread::scope(|s| names.chunks(4).for_each(|c| { s.spawn(move || c.iter().for_each(|n| one(n))); }));
    }

    /// A dual op amp is drawn once: the model goes to both channels, by the pins of each.
    #[test]
    fn one_unit_of_a_dual_part() {
        let mut e = SchEditor::default();
        e.open_form(PartForm::from_def(&bundled("LM358P")));
        // what it has is a model of one unit already
        e.draw_model_text_from_args(false);
        assert!(e.desk.as_ref().unwrap().unit);
        e.finish_desk();
        let f = e.form.as_ref().unwrap();
        assert_eq!(f.sim_units.len(), 2, "{:?}", f.sim_units);
        assert_eq!(f.sim_units[0].join(" "), f.sim_pins);
        // drawn from nothing: one unit at first, and the whole part when asked
        let mut e = editor("1 1OUT right\n2 1IN-\n3 1IN+\n4 GND\n5 2IN+ unit=B\n6 2IN- unit=B\n7 2OUT right unit=B\n8 VCC");
        e.open_desk();
        let d = e.desk.as_mut().unwrap();
        assert_eq!((d.unit, d.ed.sch.ports.len()), (true, 5));
        d.set_unit(false);
        assert_eq!((d.terminals.len(), d.ed.sch.ports.len()), (8, 8));
        d.set_unit(true);
        d.ed.sch.ports.retain(|p| p.name != "x");
        d.start_from(&EXAMPLES[0]);
        e.finish_desk();
        let f = e.form.as_ref().unwrap();
        assert_eq!(f.sim_units, [["1", "2", "3", "4", "8"], ["7", "6", "5", "4", "8"]], "{:?}", f.spice_message);
        assert!(f.to_def().unwrap().model_sheet.unwrap().unit);
    }

    /// A model with no drawing: the form says why, and keeps its model.
    #[test]
    fn a_model_that_cannot_be_drawn_stays() {
        let mut e = SchEditor::default();
        e.open_form(PartForm::from_def(&bundled("LM337")));
        let before = e.form.as_ref().unwrap().sim_text.clone();
        e.draw_model_text_from_args(true);
        let f = e.form.as_ref().unwrap();
        assert!(e.desk.is_none() && f.sim_text == before && f.model_sheet.is_none());
        assert!(f.draw_refused.as_ref().unwrap().contains("X1"));
    }
}
