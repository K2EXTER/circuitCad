//! "SolidCraft で形を作る": the outline drawings cut out of the data sheet (seen from above and from the side) go to SolidCraft as
//! pictures to draw over (its canvases), scaled to millimetres, with a starting body from the form's dimensions; SolidCraft opens the
//! design, the person models the part and exports a STEP into the same folder, and the form takes it as the part's 3D shape.
//!
//! SolidCraft is an outside program (docs/integration-policy.md): found by `SOLIDCRAFT_DIR`, else the PATH, else its usual install
//! folder; without it the panel says how to get it and nothing else changes. The only thing particular to SolidCraft is the command
//! script (`script`) and the two program names: the drawings are plain PNG files in the folder, usable with any other CAD.

use super::*;
use std::path::{Path, PathBuf};

/// Which way a drawing looks at the part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// From above: the board's plane (x right, y up).
    Top,
    /// From the front: x right, z up.
    Side,
}

impl View {
    pub fn label(self) -> &'static str {
        match self {
            View::Top => "上から見た図",
            View::Side => "横から見た図",
        }
    }

    fn file(self) -> &'static str {
        match self {
            View::Top => "top.png",
            View::Side => "side.png",
        }
    }
}

/// A drawing cut out of a page of the data sheet, and the two points and the distance that set its scale.
pub struct Drawing {
    pub view: View,
    pub page: usize,
    pub rgba: Vec<u8>,
    /// Pixels (width, height).
    pub size: [usize; 2],
    /// The cut's width in PDF points (1/72 in): the drawing's size as printed, used until two points set the scale.
    pub width_pt: f64,
    /// Two points on the picture (pixels) and their true distance, in inches when `inch` (as the drawing's numbers are written).
    pub a: Option<[f32; 2]>,
    pub b: Option<[f32; 2]>,
    pub dist: f64,
    pub inch: bool,
    /// The big window (`drawing_pick.rs`): open, its zoom and pan, and the point being dragged (0 = a, 1 = b).
    pub big: bool,
    pub zoom: f32,
    pub pan: egui::Vec2,
    pub dragging: Option<u8>,
    /// The dimensions' numbers printed in the drawing (from the PDF's text): value as printed, unit if printed, and where (pixels:
    /// left, top, right, bottom). A click on one makes it the length between the two points (E7 ①).
    pub numbers: Vec<(f64, Option<bool>, String, [f32; 4])>,
    tex: Option<egui::TextureHandle>,
}

impl Drawing {
    pub fn new(view: View, page: usize, rgba: Vec<u8>, size: [usize; 2], width_pt: f64) -> Drawing {
        Drawing { view, page, rgba, size, width_pt, a: None, b: None, dist: 0.0, inch: false, big: false, zoom: 1.0, pan: egui::Vec2::ZERO, dragging: None, numbers: vec![], tex: None }
    }

    /// Takes a printed number as the length between the two points (its unit too, when printed with it).
    pub fn use_number(&mut self, k: usize) {
        if let Some((v, unit, ..)) = self.numbers.get(k) {
            self.dist = *v;
            if let Some(inch) = unit {
                self.inch = *inch;
            }
        }
    }

    /// The printed number at a pixel of the picture (within `slack` pixels of its box).
    pub fn number_at(&self, p: [f32; 2], slack: f32) -> Option<usize> {
        self.numbers.iter().position(|n| p[0] >= n.3[0] - slack && p[0] <= n.3[2] + slack && p[1] >= n.3[1] - slack && p[1] <= n.3[3] + slack)
    }

    /// The printed number nearest the middle of the line between the two points (a dimension's number stands by its line).
    pub fn nearest_number(&self) -> Option<usize> {
        let (a, b) = (self.a?, self.b?);
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let len = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
        self.numbers
            .iter()
            .enumerate()
            .map(|(k, n)| (k, (((n.3[0] + n.3[2]) / 2.0 - m[0]).powi(2) + ((n.3[1] + n.3[3]) / 2.0 - m[1]).powi(2)).sqrt()))
            .filter(|(_, d)| *d < len.max(40.0))
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(k, _)| k)
    }

    /// The distance between the two points in millimetres.
    pub fn dist_mm(&self) -> f64 {
        if self.inch { self.dist * 25.4 } else { self.dist }
    }

    /// Millimetres per pixel, when two points and their distance are set.
    fn calibrated(&self) -> Option<f64> {
        let (a, b) = (self.a?, self.b?);
        let px = f64::from(((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt());
        (px > 2.0 && self.dist > 0.0).then(|| self.dist_mm() / px)
    }

    /// The picture as a texture (made once).
    pub fn texture(&mut self, ctx: &egui::Context) -> egui::TextureHandle {
        self.tex.get_or_insert_with(|| ctx.load_texture(format!("sc_drawing_{:?}", self.view), egui::ColorImage::from_rgba_unmultiplied(self.size, &self.rgba), egui::TextureOptions::LINEAR)).clone()
    }

    /// The picture's width in millimetres: from the two points, else as printed (data sheet drawings are rarely printed 1:1).
    pub fn width_mm(&self) -> f64 {
        match self.calibrated() {
            Some(mm_per_px) => mm_per_px * self.size[0] as f64,
            None => self.width_pt * 25.4 / 72.0,
        }
    }

    fn png(&self) -> Result<Vec<u8>, String> {
        let img = image::RgbaImage::from_raw(self.size[0] as u32, self.size[1] as u32, self.rgba.clone()).ok_or("絵の大きさが合いません")?;
        let mut out = std::io::Cursor::new(vec![]);
        img.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        Ok(out.into_inner())
    }
}

pub use pcb_core::shape_script::{Template, find_solidcraft};

/// The triangles of a STEP file as SolidCraft cuts them (`solidcraft-cli run --in FILE --out FILE.obj`): every curved face follows its
/// surface (a dome, a round, a free-form face), where our own reader makes flat patches of what is not a plane, a cylinder, a cone, a
/// sphere or a torus. `None` when SolidCraft is not installed; the caller then reads the STEP itself.
pub fn tessellate_step(step: &Path) -> Option<Result<pcb_core::mesh::Mesh3d, String>> {
    let (cli, _) = find_solidcraft()?;
    let dir = std::env::temp_dir().join("circuitcad_solidcraft").join(format!("_mesh_{}", std::process::id()));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return Some(Err(format!("{}: {e}", dir.display())));
    }
    let obj = dir.join("part.obj");
    let _ = std::fs::remove_file(&obj);
    let run = std::process::Command::new(&cli).arg("run").arg("--in").arg(step).arg("--out").arg(&obj).arg("--quality").arg("standard").arg("--quiet").output();
    let result = match run {
        Err(e) => Err(format!("{}: {e}", cli.display())),
        Ok(out) if !out.status.success() => Err(format!("SolidCraft が STEP を読めませんでした: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or(""))),
        Ok(_) => {
            let colors = std::fs::read_to_string(obj.with_extension("mtl")).map(|t| pcb_core::mesh_io::read_mtl(&t)).unwrap_or_default();
            std::fs::read_to_string(&obj).map_err(|e| format!("{}: {e}", obj.display())).and_then(|t| pcb_core::mesh_io::read_obj(&t, &colors))
        }
    };
    let _ = std::fs::remove_dir_all(&dir);
    Some(result)
}

/// What to tell someone without SolidCraft.
pub const SOLIDCRAFT_MISSING: &str = "SolidCraft が見つかりません。無料のオープンソースの CAD で、PowerShell で「winget install bherbruck.SolidCraft」と入れるか、github.com/bherbruck/solidcraft から入れてください。別の場所に入れたときは、環境変数 SOLIDCRAFT_DIR にそのフォルダを書きます。切り出した図 (PNG) は、ほかの CAD の下絵にも使えます";

/// A starting body: a box `w` (x) × `h` (y) × `height` (z) standing on the board's face, centred on the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Starter {
    pub w: f64,
    pub h: f64,
    pub height: f64,
}

/// The SolidCraft command script (`pcb_core::shape_script::sketch_script`): the drawings as canvases, the starting body, and a leg in
/// each through-hole of the footprint (`pads`).
pub fn script(drawings: &[(View, PathBuf, f64)], starter: Option<Starter>, pads: &[pcb_core::footprints::FpPad]) -> serde_json::Value {
    let sketches: Vec<pcb_core::shape_script::Sketch> = drawings.iter().map(|(v, p, w)| pcb_core::shape_script::Sketch { side: *v == View::Side, path: p.display().to_string(), width: *w }).collect();
    pcb_core::shape_script::sketch_script(&sketches, starter.map(|s| [s.w, s.h, s.height]), pads)
}

/// The folder a part's SolidCraft work goes in (one per part name, under the system's temporary folder).
fn work_dir(name: &str) -> PathBuf {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    std::env::temp_dir().join("circuitcad_solidcraft").join(if safe.is_empty() { "part".to_string() } else { safe })
}

/// The STEP file the person is asked to export (and that the form watches for).
pub const STEP_NAME: &str = "part.step";

impl PartForm {
    /// Takes a drawing cut out of the data sheet.
    pub(super) fn take_pdf_drawing(&mut self) {
        if let Some(d) = self.sheet.take_drawing() {
            let view = d.view;
            self.sc_drawings.retain(|x| x.view != view);
            self.sc_drawings.push(d);
            self.sc_drawings.sort_by_key(|x| x.view == View::Side);
            self.sc_msg = Some(Ok(i18n::trf!("「{}」を切り出しました。図の中の寸法線の両端を 2 回クリックし、その長さ (mm かインチ) を入れると縮尺が合います。小さくて選びにくいときは「大きく開く」", i18n::tr(view.label()))));
        }
    }

    /// Takes a drawing cut out just now (`--form-drawing`, before the first frame).
    pub fn take_drawing_now(&mut self) {
        self.take_pdf_drawing();
    }

    /// Opens the big window of the first drawing with two points and a length in inches (`--drawing-big`, for screenshots).
    pub fn drawing_big_for_screenshot(&mut self) {
        if let Some(d) = self.sc_drawings.first_mut() {
            let (w, h) = (d.size[0] as f32, d.size[1] as f32);
            (d.a, d.b, d.dist, d.inch, d.big, d.zoom) = (Some([w * 0.3, h * 0.4]), Some([w * 0.6, h * 0.4]), 0.264, true, true, 1.5);
        }
    }

    /// Writes the drawings and the script into the part's folder, makes the design with SolidCraft's command line and opens it.
    fn solidcraft_open(&mut self) -> Result<String, String> {
        let (cli, app) = find_solidcraft().ok_or(SOLIDCRAFT_MISSING)?;
        let dir = work_dir(&self.name);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut drawn = vec![];
        for d in &self.sc_drawings {
            let p = dir.join(d.view.file());
            std::fs::write(&p, d.png()?).map_err(|e| format!("{}: {e}", p.display()))?;
            drawn.push((d.view, p, d.width_mm()));
        }
        let starter = (self.sc_starter && self.body_w > 0.0 && self.body_h > 0.0).then(|| Starter { w: self.body_w, h: self.body_h, height: if self.height > 0.0 { self.height } else { 1.0 } });
        let script_path = dir.join("script.json");
        let pads = self.to_def().ok().and_then(|d| d.footprint().ok()).map(|f| f.pads).unwrap_or_default();
        std::fs::write(&script_path, serde_json::to_string_pretty(&script(&drawn, starter, &pads)).unwrap_or_default()).map_err(|e| e.to_string())?;
        let design = dir.join("part.sc");
        let out = std::process::Command::new(&cli).arg("run").arg(&script_path).arg("--save").arg(&design).arg("--quiet").output().map_err(|e| format!("{}: {e}", cli.display()))?;
        if !out.status.success() {
            return Err(format!("SolidCraft が下絵の設計を作れませんでした: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("")));
        }
        std::process::Command::new(&app).arg(&design).spawn().map_err(|e| format!("{}: {e}", app.display()))?;
        self.sc_dir = Some(dir.clone());
        self.sc_seen = std::fs::metadata(dir.join(STEP_NAME)).and_then(|m| m.modified()).ok();
        Ok(i18n::trf!("SolidCraft を開きました。形を作ったら「ファイル → 書き出し → STEP」で、このフォルダに {STEP_NAME} という名前で保存してください。保存すると、ここに自動で読み込みます: {}", dir.display()))
    }

    /// Loads the STEP that SolidCraft saved into the part's folder, when it is new or has changed.
    pub(super) fn solidcraft_poll(&mut self, ctx: &egui::Context) {
        let Some(dir) = &self.sc_dir else { return };
        let path = dir.join(STEP_NAME);
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if modified.is_some() && modified != self.sc_seen {
            self.sc_seen = modified;
            self.step_load(&path);
            self.sc_msg = Some(if self.step_msg.is_empty() { Ok(i18n::trf!("SolidCraft の {STEP_NAME} を、3D の形に読み込みました。上から・横から見た図で向きを確かめてください")) } else { Err(self.step_msg.clone()) });
        }
        // look again in a while, without the person moving the mouse
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }

    /// The template that would be used: the one picked, else the one that fits the footprint.
    fn shape_template(&self) -> Option<Template> {
        self.sc_template.or_else(|| {
            let def = self.to_def().ok()?;
            Template::for_footprint(&def.prefix, &def.footprint_name())
        })
    }

    /// Builds the body from the template with SolidCraft and takes it as the part's 3D shape (in the footprint's frame
    /// already: not centred or dropped again).
    pub(crate) fn shape_from_template(&mut self) -> Result<String, String> {
        let t = self.shape_template().ok_or_else(|| i18n::tr("ひな形を選んでください (このフットプリントに合うひな形が見つかりません)").to_string())?;
        let def = self.to_def()?;
        let fp = def.footprint()?;
        let dims = pcb_core::shape_script::with_body(t, &self.sc_dims, def.body.as_ref(), &fp.pads);
        let script = pcb_core::shape_script::script(t, &dims, &fp.pads)?;
        let (cli, _) = find_solidcraft().ok_or_else(|| i18n::tr(SOLIDCRAFT_MISSING).to_string())?;
        let dir = work_dir(&def.name).join("template");
        let mesh = pcb_core::shape_script::build(&cli, &script, &dir)?;
        let n = mesh.triangles.len();
        self.step_base = Some(mesh);
        self.step_rot = [0; 3];
        (self.step_center, self.step_drop) = (false, false);
        self.step_file = i18n::trf!("ひな形: {}", i18n::tr(t.label()));
        self.step_by = super::step3d::StepBy::SolidCraft;
        self.step_msg = String::new();
        self.step_apply();
        self.sc_dir = Some(dir.clone());
        Ok(i18n::trf!("「{}」の形を作りました (三角形 {n} 個)。上から・横から見た図で確かめてください。SolidCraft の台本 shape.json は {} にあり、SolidCraft で開いて直せます", i18n::tr(t.label()), dir.display()))
    }

    /// "ひな形から作る": pick a template, change its dimensions, build it.
    fn shape_template_ui(&mut self, ui: &mut egui::Ui, found: bool) {
        ui.label(egui::RichText::new(i18n::tr("ひな形から作る")).strong());
        ui.label(egui::RichText::new(i18n::tr("DC ジャック・タクトスイッチ・リレー・ねじ端子台は、寸法を入れるだけで形を作れます。足はこの部品のパッドの穴に立ちます。寸法の既定はよくある大きさなので、データシートの値に直してください")).weak());
        let auto = self.to_def().ok().and_then(|d| Template::for_footprint(&d.prefix, &d.footprint_name()));
        let shown = |t: Option<Template>| match t {
            Some(t) => i18n::tr(t.label()).to_string(),
            None => i18n::tr("(合うひな形なし)").to_string(),
        };
        let before = self.sc_template;
        egui::ComboBox::from_id_salt("part_shape_template")
            .selected_text(match self.sc_template {
                None => i18n::trf!("フットプリントから: {}", shown(auto)),
                Some(t) => i18n::tr(t.label()).to_string(),
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.sc_template, None, i18n::trf!("フットプリントから: {}", shown(auto)));
                for t in Template::ALL {
                    ui.selectable_value(&mut self.sc_template, Some(t), i18n::tr(t.label()));
                }
            })
            .response
            .on_hover_text(i18n::tr("フットプリントの名前 (jack・sw_push・relay・terminalblock など) から合うひな形を選びます。違うときは選び直します"));
        if self.sc_template != before {
            self.sc_dims.clear();
        }
        let Some(t) = self.shape_template() else { return };
        // the sizes the body outline gives (a slide switch's length, depth and place) stand in for the template's own
        let from_body = self.to_def().ok().and_then(|d| Some(pcb_core::shape_script::with_body(t, &Default::default(), d.body.as_ref(), &d.footprint().ok()?.pads))).unwrap_or_default();
        egui::Grid::new("part_shape_dims").num_columns(2).show(ui, |ui| {
            for p in t.params() {
                let mut v = self.sc_dims.get(p.key).or(from_body.get(p.key)).copied().unwrap_or(p.default);
                ui.label(i18n::tr(p.label));
                let default = from_body.get(p.key).copied().unwrap_or(p.default);
                if ui.add(egui::DragValue::new(&mut v).speed(0.1).max_decimals(2)).on_hover_text(i18n::trf!("既定は {}", default)).changed() {
                    self.sc_dims.insert(p.key.to_string(), v);
                }
                ui.end_row();
            }
        });
        ui.horizontal(|ui| {
            if crate::widgets::unless(ui, (!found).then_some("SolidCraft が見つかりません"), egui::Button::new(i18n::tr("ひな形で形を作る"))).on_hover_text(i18n::tr("SolidCraft で形を作って、この部品の 3D の形にします (1〜2 秒)。SolidCraft の画面は開きません")).on_disabled_hover_text(i18n::tr(SOLIDCRAFT_MISSING)).clicked() {
                self.sc_msg = Some(self.shape_from_template());
            }
            if !self.sc_dims.is_empty() && ui.small_button(i18n::tr("寸法を既定に戻す")).clicked() {
                self.sc_dims.clear();
            }
        });
        ui.separator();
    }

    /// The "SolidCraft で形を作る" panel inside the 3D section.
    pub(super) fn solidcraft_ui(&mut self, ui: &mut egui::Ui) {
        let open = !self.sc_drawings.is_empty() || self.shape_template().is_some();
        egui::CollapsingHeader::new(i18n::tr("STEP が無いとき: SolidCraft で形を作る")).id_salt("part_solidcraft").default_open(open).show(ui, |ui| {
            self.shape_template_ui(ui, find_solidcraft().is_some());
            ui.label(egui::RichText::new(i18n::tr("データシートから作る")).strong());
            ui.label(egui::RichText::new(i18n::tr("データシートの外形図 (Package Outline・Dimensions) を切り出して、無料の CAD「SolidCraft」に下絵として渡します。SolidCraft で形を作って STEP で保存すると、ここに読み込みます")).weak());
            let has_doc = self.sheet.has_doc();
            ui.horizontal_wrapped(|ui| {
                for view in [View::Top, View::Side] {
                    if crate::widgets::unless(ui, (!has_doc).then_some("先にデータシートを開いてください"), egui::Button::new(i18n::trf!("{} を切り出す", i18n::tr(view.label())))).on_hover_text(i18n::tr("データシートの窓で、外形図を囲むようにドラッグします。寸法の数字と線が入るように少し広めに")).on_disabled_hover_text(i18n::tr("先に「データシート (PDF) を開く…」でデータシートを開いてください")).clicked() {
                        self.sheet.start_drawing_cut(view);
                    }
                }
            });
            let mut remove = None;
            for (k, d) in self.sc_drawings.iter_mut().enumerate() {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(i18n::tr(d.view.label())).strong());
                    ui.small(i18n::trf!("p.{}  幅 {:.1} mm{}", d.page + 1, d.width_mm(), if d.calibrated().is_some() { "" } else { " (縮尺は未設定: 印刷の大きさ)" }));
                    if ui.small_button(i18n::tr("消す")).on_hover_text(i18n::tr("この図を下絵から外します")).clicked() {
                        remove = Some(k);
                    }
                });
                super::drawing_pick::calibrate_ui(ui, d);
            }
            if let Some(k) = remove {
                self.sc_drawings.remove(k);
            }
            for d in &mut self.sc_drawings {
                super::drawing_pick::big_window(ui.ctx(), d);
            }
            ui.checkbox(&mut self.sc_starter, i18n::trf!("たたき台に本体の箱を入れる ({:.2} × {:.2} × 高さ {:.2} mm)", self.body_w, self.body_h, self.height))
                .on_hover_text(i18n::tr("「① 基本」「④ 部品の形」に入れた本体の幅・奥行き・高さで、半透明の箱を置きます。下絵と大きさを見比べたり、そのまま形を作り始めたりできます"));
            let found = find_solidcraft().is_some();
            ui.horizontal(|ui| {
                if crate::widgets::unless(ui, (!(!self.sc_drawings.is_empty() || self.sc_starter)).then_some("下絵を切り出すか、「たたき台に本体の箱を入れる」を入れてください"), egui::Button::new(i18n::tr("SolidCraft で開く"))).on_hover_text(i18n::tr("下絵とたたき台を入れた設計を作って、SolidCraft を開きます。作った形を STEP で保存すると、自動で読み込みます")).clicked() {
                    self.sc_msg = Some(self.solidcraft_open());
                }
                if !found {
                    ui.colored_label(crate::theme::warn(), i18n::tr("SolidCraft が入っていません")).on_hover_text(i18n::tr(SOLIDCRAFT_MISSING));
                }
                if let Some(dir) = self.sc_dir.clone()
                    && ui.small_button(i18n::tr("作業フォルダを開く")).on_hover_text(i18n::tr("下絵の PNG・SolidCraft の設計・保存した STEP が入っているフォルダを開きます")).clicked()
                {
                    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                }
            });
            match &self.sc_msg {
                Some(Ok(m)) => {
                    ui.colored_label(crate::theme::ok(), m);
                }
                Some(Err(e)) => {
                    ui.colored_label(crate::theme::error(), e);
                }
                None => {}
            }
        });
        self.solidcraft_poll(ui.ctx());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_puts_the_top_view_flat_and_the_side_view_standing_behind_the_part() {
        let hole = |pin: &str, x: f64| pcb_core::footprints::FpPad { pin: pin.into(), pos: pcb_core::model::Point::new(x, 0.0), shape: pcb_core::model::PadShape::Circle { d: 1.6 }, drill: Some(0.8), slot: 0.0, slot_v: false };
        let s = script(&[(View::Top, PathBuf::from("top.png"), 12.0), (View::Side, PathBuf::from("side.png"), 12.0)], Some(Starter { w: 6.0, h: 4.0, height: 3.0 }), &[hole("1", -1.27), hole("2", 1.27)]);
        // a leg in each of the two holes (E7 ②)
        assert_eq!(s.as_array().unwrap().iter().filter(|c| c["params"]["name"].as_str().is_some_and(|n| n.starts_with("Leg"))).count(), 2);
        let cmds = s.as_array().unwrap();
        assert_eq!(cmds[0]["command"], "solid.box");
        assert_eq!(cmds[0]["params"]["corner"], serde_json::json!([-3.0, -2.0, 0.0]));
        let top = &cmds[2]["params"];
        assert_eq!((top["plane"].as_str(), top["width"].as_f64()), (Some("XY"), Some(12.0)));
        let side = &cmds[3]["params"];
        // standing up: its picture's up is +z, behind the part (half its 4 mm depth + 5 mm, more than half the 12 mm top view)
        assert_eq!(side["plane"]["y_dir"], serde_json::json!([0.0, 0.0, 1.0]));
        assert_eq!(side["plane"]["origin"][1].as_f64(), Some(7.0));
        assert_eq!(side["center"][1].as_f64(), Some(1.5));
    }

    /// When SolidCraft is installed, the script it is given makes a design with the two pictures and the body (skipped without it).
    #[test]
    fn solidcraft_takes_the_script() {
        let Some((cli, _)) = find_solidcraft() else { return };
        let dir = std::env::temp_dir().join("circuitcad_solidcraft_test");
        let _ = std::fs::create_dir_all(&dir);
        let d = Drawing::new(View::Top, 0, vec![200; 80 * 40 * 4], [80, 40], 60.0);
        let (top, side) = (dir.join("top.png"), dir.join("side.png"));
        std::fs::write(&top, d.png().unwrap()).unwrap();
        std::fs::write(&side, d.png().unwrap()).unwrap();
        let s = script(&[(View::Top, top, 20.0), (View::Side, side, 20.0)], Some(Starter { w: 6.0, h: 4.0, height: 3.0 }), &[]);
        let (sp, design) = (dir.join("script.json"), dir.join("part.sc"));
        std::fs::write(&sp, serde_json::to_string(&s).unwrap()).unwrap();
        let _ = std::fs::remove_file(&design);
        let out = std::process::Command::new(cli).arg("run").arg(&sp).arg("--save").arg(&design).arg("--quiet").output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        // the design is a zip whose document.json lists the canvases
        let bytes = std::fs::read(&design).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("document.json"), "a SolidCraft design");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// When SolidCraft is installed, a STEP comes back as its triangles: a board with a round hole (written by circuitCad) keeps its size,
    /// and the hole's wall is cut more finely than our own 16-sided hole (skipped without SolidCraft).
    #[test]
    fn solidcraft_cuts_a_step_into_triangles() {
        if find_solidcraft().is_none() {
            return;
        }
        let mut b = pcb_core::model::Board::new("t", 20.0, 10.0);
        b.holes.push(pcb_core::model::Hole { pos: pcb_core::model::Point::new(10.0, 5.0), drill: 3.0, slot: 0.0, slot_v: false, refdes: String::new() });
        let path = std::env::temp_dir().join("circuitcad_tess_test.step");
        std::fs::write(&path, pcb_core::step_out::write(&b)).unwrap();
        let m = tessellate_step(&path).unwrap().unwrap();
        let (lo, hi) = m.bounds().unwrap();
        assert!((hi[0] - lo[0] - 20.0).abs() < 1e-3 && (hi[1] - lo[1] - 10.0).abs() < 1e-3 && (hi[2] - lo[2] - 1.6).abs() < 1e-3, "{lo:?} {hi:?}");
        assert!(m.volume() > 0.0 && m.triangles.len() >= 12, "{} triangles", m.triangles.len());
        let _ = std::fs::remove_file(&path);
        // a file that is not a STEP is explained, not a crash
        let bad = std::env::temp_dir().join("circuitcad_tess_bad.step");
        std::fs::write(&bad, "not a step").unwrap();
        assert!(tessellate_step(&bad).unwrap().is_err());
        let _ = std::fs::remove_file(&bad);
    }

    #[test]
    fn printed_numbers_set_the_length() {
        let mut d = Drawing::new(View::Top, 0, vec![255; 100 * 50 * 4], [100, 50], 72.0);
        d.numbers = vec![(6.0, None, "6.0".into(), [45.0, 2.0, 55.0, 8.0]), (0.25, Some(true), "0.25in".into(), [80.0, 40.0, 95.0, 46.0])];
        assert_eq!(d.nearest_number(), None, "no line yet");
        (d.a, d.b) = (Some([10.0, 10.0]), Some([90.0, 10.0]));
        assert_eq!(d.nearest_number(), Some(0), "the number over the line's middle");
        d.use_number(0);
        assert!(d.dist == 6.0 && !d.inch);
        assert_eq!(d.number_at([85.0, 43.0], 1.0), Some(1));
        d.use_number(1);
        assert!(d.dist == 0.25 && d.inch && (d.dist_mm() - 6.35).abs() < 1e-9, "the unit printed with it");
    }

    #[test]
    fn two_points_set_the_scale() {
        let mut d = Drawing::new(View::Top, 0, vec![0; 200 * 100 * 4], [200, 100], 72.0);
        // as printed: 72 points = 25.4 mm
        assert!((d.width_mm() - 25.4).abs() < 1e-9);
        // 50 pixels are 5 mm: the 200-pixel picture is 20 mm wide
        d.a = Some([10.0, 10.0]);
        d.b = Some([60.0, 10.0]);
        d.dist = 5.0;
        assert!((d.width_mm() - 20.0).abs() < 1e-9);
        // the same line written in inches: 0.2 in = 5.08 mm
        (d.dist, d.inch) = (0.2, true);
        assert!((d.dist_mm() - 5.08).abs() < 1e-12 && (d.width_mm() - 20.32).abs() < 1e-9);
        assert!(d.png().unwrap().starts_with(&[0x89, b'P', b'N', b'G']));
    }
}
