//! "Create part" window: pin table + package dimensions + simulation model -> `PartDef`.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use part_lib::passive::{self, PassiveKind, PassiveTemplate};
use part_lib::templates::{ChargerTemplate, CurrentSetting, Topology};
use part_lib::{PartDef, PinDef};
use pcb_core::footprints::Footprint;
use pcb_core::body::{BodyMark, BodySpec};
use pcb_core::package::{HoleSpec, PackageSpec, PadSpec};
use sch_core::{LifeRating, PartRatings, PinSide, RippleRating, SimKind, SimModel, SpecRow};

/// What the form asks the editor to do, because the editor owns the library: add a part from a file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FormRequest {
    /// Read a `.part.json` into the library.
    ImportJson,
    /// Open the KiCad import window.
    ImportKicad,
    ImportEasyeda,
    DrawModelText,
    /// Close the form and choose this part of the library instead.
    Use(String),
    /// Save the full-size print of the part's pads (`pcb_core::print_check`).
    PrintPads,
    /// Open the circuit the part was tried in as a schematic of its own.
    OpenTry,
    /// Draw the model as a circuit (`schematic/model_desk.rs`).
    DrawModel,
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum PkgKind {
    Chip2,
    Dual,
    Quad,
    Row,
    /// Two rows of through-hole pins numbered across (2xN headers): `PackageSpec::DoubleRow`.
    Row2,
    /// Balls in a grid (BGA): the pin table's numbers say which (`pkg_dims.rs`).
    Grid,
}

/// The tabs of the form.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum FormTab {
    Basic,
    Pins,
    Package,
    Sim,
}

const FORM_TABS: &[(FormTab, &str, &str)] = &[
    (FormTab::Basic, "① 基本", "部品の名前・番号の頭文字・値・説明と、データシートの数字 (絶対最大定格 = 電圧・電流・電力、電気的特性)。チップ部品や充電ICは、ここの「かんたん作成」で数字を入れるだけで作れます。定格は入れておくと、回路で超えそうなときに警告します"),
    (FormTab::Sim, "② シミュレーション", "SPICE モデルを貼ると、種類・ピンを自動で入力します。シミュレーションしない部品 (基板づくりだけ) は「なし」のままです"),
    (FormTab::Pins, "③ ピン", "ピンの番号と名前、記号のどの辺に出すか。データシートの「ピン配置」の表を見ながら入れます"),
    (FormTab::Package, "④ 部品の形", "データシートの推奨ランドパターン (パッド) と外形寸法 (本体の大きさ・高さ) を入れます。右の絵で確かめられます"),
];

/// What kind of part: the first question of the form.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum PartType {
    Ic,
    Transistor,
    Diode,
    Capacitor,
    Resistor,
    Inductor,
    Connector,
}

const PART_TYPES: &[(PartType, &str, &str)] = &[
    (PartType::Ic, "IC", "オペアンプ・レギュレータ・マイコンなど。足が2列に並ぶ (SOIC・DIP) 形を例に、ピン・パッケージ・本体の外形を入れます。QFN や放熱パッドは「④ 部品の形」で変えます"),
    (PartType::Transistor, "トランジスタ", "NPN・PNP・MOSFET。足が1列の形 (TO-92 など) を例に入れます。記号は規格の形になります"),
    (PartType::Diode, "ダイオード", "整流・ショットキー・ツェナー・LED。足が2本の形 (DO-35 など) を例に入れます。カソードの棒も付きます"),
    (PartType::Capacitor, "コンデンサ", "積層セラミック・電解・タンタル・フィルム。種類を選ぶと、部品の形 (リード付きかチップか)・極性・高さの例が入ります。「① 基本」の「かんたん作成」に、容量と ESR などの数字を入れてモデルを作ります"),
    (PartType::Resistor, "抵抗", "チップ抵抗 (0603 など) かリード付き。「① 基本」の「かんたん作成」に、抵抗値を入れて作ります"),
    (PartType::Inductor, "コイル", "チップインダクタかリード付き。「① 基本」の「かんたん作成」に、インダクタンスと DCR を入れて作ります"),
    (PartType::Connector, "コネクタ", "ピンヘッダ・端子台など、足が1列に並ぶ部品"),
];

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum SimChoice {
    None,
    Model,
    Subckt,
}

/// How the body outline was fitted to the pads, so it can follow when the pins or the pitch change.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum BodyFit {
    /// Over the two rows of a dual IC.
    Dual,
    /// Over the whole single row (a header): `across` wide, as long as the row.
    Span(f64),
    /// A fixed body (`along` x `across`) in the middle of a single row (a diode between its two holes).
    Middle(f64, f64),
}

pub struct PartForm {
    /// The 3D body read from a STEP file, as it is saved with the part (see `step3d.rs`).
    pub model3d: Option<pcb_core::mesh::Mesh3d>,
    /// The STEP as it was read, and how it is turned and placed to make `model3d` (see `step3d.rs`).
    pub step_base: Option<pcb_core::mesh::Mesh3d>,
    pub step_file: String,
    /// Where `step_base` came from (the file and how it stood when read), and where `model3d` comes from (that, turned and placed as
    /// `model3d` is): saved as `PartDef.model3d_src`, so the board's STEP can keep the maker's curved faces (E3b).
    pub step_src_base: Option<pcb_core::mesh::ModelSource>,
    pub model3d_src: Option<pcb_core::mesh::ModelSource>,
    /// Who turned the STEP into triangles (SolidCraft when it is installed).
    pub step_by: step3d::StepBy,
    /// The pads were not checked against the data sheet's land pattern drawing (an estimate): saved as `PartDef.land_unverified`.
    pub land_unverified: bool,
    pub step_rot: [u8; 3],
    pub step_center: bool,
    pub step_drop: bool,
    pub step_msg: String,
    /// The tab shown and the kind of part chosen first (None = not chosen: the form is as before).
    pub tab: FormTab,
    pub ptype: Option<PartType>,
    /// The sub-kind chosen under the kind ("ceramic", "electrolytic", "tantalum", "film", "chip", "leaded").
    pub ptype_sub: &'static str,
    /// A polarised capacitor (electrolytic, tantalum): the symbol shows the + and the pins are named + and -.
    pub pas_polar: bool,
    /// What the form held when the kind was last applied (see `kind_bar`): a click on another kind asks first once it differs.
    pub(super) type_base: Option<String>,
    /// The rows of the pin table and the text they were read from (see `pintable.rs`).
    pub(super) pin_rows: Vec<pintable::PinRow>,
    pub(super) pin_rows_of: Option<String>,
    /// What the last CSV of the pin table did (written to / read from which file, or why not).
    pub(super) pin_csv_msg: Option<Result<String, String>>,
    /// The rows of the extra pads table and the text they were read from (see `padtable.rs`).
    pub(super) extra_rows: Vec<padtable::ExtraRow>,
    pub(super) extra_rows_of: Option<String>,
    /// A kind clicked after the form was filled in, waiting for the answer to "overwrite?".
    pub(super) pending_type: Option<&'static str>,
    pub name: String,
    pub category: String,
    pub prefix: String,
    pub value: String,
    pub description: String,
    pub datasheet: String,
    pub pins_text: String,
    pub pkg: PkgKind,
    pub pitch: f64,
    pub row: f64,
    pub span: f64,
    pub len: f64,
    pub width: f64,
    pub pad_d: f64,
    pub drill: f64,
    pub tht: bool,
    /// Four unlike sides: the pins on the left (0 = all four alike) and between the centres of the top and bottom pads.
    pub quad_side: usize,
    pub span_y: f64,
    /// A 2-row connector: flat pads (no holes), and numbered down one row and then the other.
    pub row2_smd: bool,
    pub row2_along: bool,
    /// A BGA's columns and rows, and the columns and rows left out in the middle.
    pub grid_cols: usize,
    pub grid_rows: usize,
    pub grid_gap: (usize, usize),
    /// How the boxes give the distance of two rows of pads (`pkg_dims.rs`).
    pub apart_by: pkg_dims::ApartBy,
    /// The dimension whose box is pointed at or typed in: the picture shows it brighter.
    dim_hot: Option<datasheet_view::Target>,
    /// The model drawn as a circuit (`drawn_model.rs`), saved with the part.
    pub model_sheet: Option<sch_core::model_sheet::ModelSheet>,
    /// 「試す回路」: the last circuit solved, while its window is open (`try_circuit.rs`).
    try_out: Option<Result<try_circuit::TryCircuit, String>>,
    /// 「写した表を貼る」 while its window is open (`pin_paste.rs`).
    pin_paste: Option<pin_paste::PinPaste>,
    /// Where the values came from, each with the value it was noted for; the field 「未確認」 showed last (`origin.rs`).
    pub(super) origins: Vec<(origin::Field, String, origin::Origin)>,
    origin_at: Option<origin::Field>,
    origin_scroll: bool,
    /// The exposed pad under an IC (QFN, ESOP, SOT-223 tab): its pin, width and length. The pin must be in the pin table.
    pub thermal_on: bool,
    pub thermal_pin: String,
    pub thermal_w: f64,
    pub thermal_h: f64,
    /// The body drawn on the silkscreen: a rectangle (`body_w` x `body_h`) or a circle (`body_w` across), centred `body_x`, `body_y` from the origin.
    pub body_on: bool,
    pub body_circle: bool,
    pub body_w: f64,
    pub body_h: f64,
    pub body_x: f64,
    pub body_y: f64,
    pub body_mark: BodyMark,
    /// The pin the orientation mark belongs to (empty = the first pad).
    pub body_pin: String,
    /// The colour bands of a leaded resistor (kept from the part being edited; the form has no field for them).
    pub body_color_code: Option<pcb_core::body::ColorCode>,
    /// The fit the body was given and the values it gave (w, h, x, y). While the body still has those values it follows
    /// the pads; typing another value stops that.
    pub body_fit: Option<(BodyFit, [f64; 4])>,
    /// Body height above the board in mm (0 = not given: the 3D view guesses from the footprint).
    pub height: f64,
    /// Extra pads and holes beyond the package: shield legs, locating pegs, slots. One per line, see `EXTRAS_HELP`.
    pub extras: String,
    /// A built-in footprint used as the package (empty = the dimensions typed below).
    pub fp_preset: String,
    /// The maker model picker of the chip capacitor section.
    pub mu: vendor::VendorPicker,
    /// Symbol drawn for a chip part (see `PartDef.glyph`); set by the chip part section.
    pub glyph: String,
    /// The chip part section: kind, value and what the data sheet says, as typed.
    pub pas_kind: PassiveKind,
    pub pas_value: String,
    pub pas_esr: String,
    /// The impedance at 100 kHz from the data sheet's table; for an electrolytic it is about the ESR.
    pub pas_z100k: String,
    pub pas_esl: String,
    pub pas_dcr: String,
    pub pas_cp: String,
    pub pas_srf: String,
    /// Inductor: "Q frequency" (the data sheet's Q at its test frequency: the core's loss, P5).
    pub pas_q: String,
    pub pas_bias: String,
    pub pas_table: String,
    /// Temperature coefficients typed in ppm (/°C and /°C²) and the table they can be fitted from ("°C percent" per line).
    pub pas_tc1: String,
    pub pas_tc2: String,
    pub pas_tctable: String,
    /// Inductor saturation: the current (A) and how far the inductance has fallen there (percent, blank = 30), and the
    /// "current percent" table of the data sheet's L-versus-current graph.
    pub pas_isat: String,
    pub pas_ldrop: String,
    pub pas_sattable: String,
    /// Use the L-versus-current table as the model's curve (`LCURVE`) instead of fitting an Isat to it.
    pub pas_sat_curve: bool,
    pub pas_message: Option<Result<String, String>>,
    /// What 「データシートの寸法表から」 did (`chip_land.rs`).
    pub chip_land_msg: Option<Result<String, String>>,
    /// The lines of 「作った元の版と表の値を比べる」 (`sheet_record.rs`).
    pub sheet_diff: Option<Vec<String>>,
    /// What 「ピン表のユニットから作る」 did (`unit_model.rs`).
    pub unit_model_msg: Option<Result<String, String>>,
    /// The output voltage of 「分圧の抵抗 R1・R2 を足す」 (`companion_fill.rs`).
    pub companions_vout: String,
    /// The buck's boxes of 「DC-DC の周辺部品を足す」: input V, output current A, frequency Hz.
    pub companions_vin: String,
    pub companions_iout: String,
    pub companions_fsw: String,
    /// The diode section: points read off the forward characteristics ("current voltage" per line), the reverse
    /// ratings, and the fitted (or slider-set) IS / N / RS.
    pub dio_points: String,
    pub dio_vrrm: String,
    pub dio_ir: String,
    /// Junction capacitance (F) and the reverse voltage (V) it was measured at; reverse recovery time (s) and its test currents (A).
    pub dio_cj: String,
    pub dio_cj_vr: String,
    pub dio_trr: String,
    pub dio_trr_if: String,
    pub dio_trr_ir: String,
    pub dio_is: f64,
    pub dio_n: f64,
    pub dio_rs: f64,
    pub dio_message: Option<Result<String, String>>,
    /// Capacitance points ("reverse voltage capacitance" lines) from a graph; used instead of the one Cj when given.
    pub dio_caps: String,
    /// The fit of the same kind as the bundled diodes (`part_lib::fit`): the model and the table of gaps.
    pub dio_result: Option<Result<part_lib::fit::Fitted, String>>,
    /// What was taken from the PDF's table, or what was not found.
    pub dio_found: Vec<(bool, String)>,
    /// The MOSFET section ("かんたん作成" from the data sheet's table).
    pub mos: mosfet::MosInput,
    pub bjt: bjt::BjtInput,
    pub opamp: linear::OpampInput,
    pub reg: linear::RegulatorInput,
    /// The electrolytic capacitor's lineup picker (`elcap_lineup.rs`).
    pub lineup: elcap_lineup::LineupInput,
    /// The power inductor's lineup picker (`coil_lineup.rs`).
    pub coil_lineup: coil_lineup::CoilLineupInput,
    /// The Darlington box (`darlington.rs`), the optocoupler and photodiode boxes (`opto.rs`).
    pub darl: darlington::DarlingtonInput,
    pub opto: opto::OptoInput,
    pub pd: opto::PhotodiodeInput,
    /// A model box the draft filled, to open once (its id: "opamp_box", "opto_box", "darl_box").
    model_box: Option<&'static str>,
    /// The IC's easy-make box shown (`tabs.rs` `IC_QUICK`): None = the one the part's symbol or a made model suggests,
    /// Some("") = put away by a click.
    quick: Option<&'static str>,
    /// The row of "作る部品" chosen (`kind.rs` `ROWS`) and what is typed in its search box.
    row_id: Option<&'static str>,
    row_search: String,
    /// The logic IC box: inputs and one Boolean expression per output (`logic.rs`).
    pub logic: logic::LogicInput,
    /// The leaded-part helper of the package tab: lead diameter, body length / diameter (axial) or lead spacing (radial), in mm as typed.
    pub thru_lead: String,
    pub thru_len: String,
    pub thru_dia: String,
    pub thru_pitch: String,
    pub thru_radial: bool,
    pub sim: SimChoice,
    pub sim_element: String,
    pub sim_name: String,
    pub sim_text: String,
    pub sim_pins: String,
    /// A model of one unit (Q6): per unit, its pins in the model's order, as the opened part had them (kept as they are).
    pub sim_units: Vec<Vec<String>>,
    /// What the model leaves out, one note per line.
    pub sim_limits: String,
    /// Where the model comes from, and the model text it was recorded for: kept only while the text is unchanged.
    pub sim_origin: Option<(sch_core::ModelOrigin, String)>,
    /// Data sheet ratings: absolute maximum voltage [V] / current [A] / power [W] (blank = not given) and
    /// further rows, one per line as `name | value | condition`.
    pub rt_v: String,
    pub rt_i: String,
    pub rt_p: String,
    /// The highest temperature of the junction or element [°C] and the surrounding temperature the rated power starts to fall from.
    pub rt_t: String,
    pub rt_derate: String,
    /// θjc (K/W), junction to case.
    pub rt_jc: String,
    /// θJA (K/W), junction to air on the smallest pads, and what 「PDF の熱の表から読む」 said.
    pub rt_ja: String,
    /// A crystal's load capacitance CL (pF): the design review checks the capacitors beside it against it.
    pub rt_load: String,
    pub rt_heat_msg: Vec<(bool, String)>,
    /// 「推奨の周辺部品」: one per line (`companion_fill.rs`), and what 「PDF から読む」 said.
    pub companions_text: String,
    pub companions_msg: Vec<(bool, String)>,
    /// The transient thermal impedance: points read off the data sheet's Zth curve ("time Zth" lines), the Foster stages ("R τ" lines)
    /// and what the last fit said.
    pub rt_zth_points: String,
    pub rt_zth: String,
    pub rt_zth_msg: Option<Result<String, String>>,
    /// A transistor's safe operating area: a line per pulse length, "100u  15 110  100 15" (`parse::soa`).
    pub rt_soa: String,
    pub rt_rows: String,
    /// An electrolytic capacitor's rated ripple current [A rms] and the frequency it is given at, the data sheet's
    /// multiplier table (one `frequency multiplier` per line), and its endurance (hours at a temperature).
    pub rt_ripple: String,
    pub rt_ripple_f: String,
    pub rt_ripple_table: String,
    pub rt_life_h: String,
    pub rt_life_t: String,
    /// Which checklist of what to look up the form offers (index into `CHECKLISTS`).
    pub rt_kind: usize,
    /// The rows of the ratings table added by hand and the ones removed (`ratings.rs` `ITEMS` ids): a row shows when it
    /// holds a value, was added, or the kind of part starts with it and it was not removed.
    rt_added: Vec<&'static str>,
    rt_removed: Vec<&'static str>,
    /// The charger template section and what it said last.
    pub tpl: ChargerTemplate,
    pub tpl_message: String,
    /// What the last "fill from SPICE" did or why it could not.
    pub spice_message: Option<Result<String, String>>,
    /// Why the model of the boxes could not be opened as a drawing.
    pub draw_refused: Option<String>,
    /// Result of the last trial read of the model (shown under the model box).
    pub trial_message: Option<trial::Trial>,
    /// The data sheet (PDF) window opened beside the form.
    pub sheet: datasheet_view::SheetView,
    /// "SolidCraft で形を作る": the outline drawings cut out of the data sheet, whether to add a starting body, the folder of the last
    /// opening (watched for the exported STEP), when that STEP last changed, and what happened.
    pub sc_drawings: Vec<solidcraft::Drawing>,
    pub sc_starter: bool,
    pub sc_dir: Option<std::path::PathBuf>,
    pub sc_seen: Option<std::time::SystemTime>,
    pub sc_msg: Option<Result<String, String>>,
    /// "ひな形から作る": the template picked (None = the one that fits the footprint) and the dimensions changed from its usual ones.
    pub sc_template: Option<pcb_core::shape_script::Template>,
    pub sc_dims: std::collections::BTreeMap<String, f64>,
    /// What the last click in the PDF did: (worked, message).
    pub pick_msg: Option<(bool, String)>,
    /// What 「表とグラフから全部読む」 read, a line a field: (field, read, line).
    pub(super) graph_all: Vec<(graph_reader::Dest, bool, String)>,
    /// The graphs whose points went into fields, and the pages of the report card's rows (`sheet_page.rs`).
    graphs_read: Vec<sheet_page::GraphRead>,
    page_cache: sheet_page::PageCache,
    /// The report card is open from the first (`--form-measure`).
    report_open: bool,
    /// The logic IC's model run against its expressions (`logic/measure.rs`).
    logic_measured: Option<Result<Vec<measure_model::CompareRow>, String>>,
    /// The draft read from the whole data sheet, while its window is open (`draft.rs`).
    pub(super) draft: Option<draft::FormDraft>,
    /// The pin table of the data sheet the pins are compared with, and the last comparison.
    pub pin_ref: Option<pdf_check::PinRef>,
    pub pin_check: Option<pdf_check::PinCheck>,
    /// The numbers of the data sheet's drawings, for the dimension check.
    pub dim_ref: Option<pdf_check::DimRef>,
    /// Set by the file buttons of the basic tab; the editor takes it after the frame.
    pub request: Option<FormRequest>,
    /// Parts made at once (every voltage of a regulator: `reg_make_all`), for the editor to save into the library.
    pub batch: Vec<PartDef>,
    /// The boxes of the thermistor, crystal and TVS sections (`simple_kinds.rs`).
    pub ntc: simple_kinds::NtcInput,
    pub relay: simple_kinds::RelayInput,
    pub emi: emi_form::EmiInput,
    /// The boxes of the voltage reference and SET-pin LDO sections (`refldo.rs`).
    pub vref: refldo::ReferenceInput,
    pub setldo: refldo::SetLdoInput,
    /// The boxes of the buck converter section (`buck_form.rs`).
    pub buck: buck_form::BuckInput,
    pub xtal: simple_kinds::CrystalInput,
    pub tvs: simple_kinds::TvsInput,
    pub zener: simple_kinds::ZenerInput,
    pub cmp: simple_kinds::ComparatorInput,
    /// The library part being edited (None = a new part), see `edit.rs`.
    pub orig: Option<PartDef>,
    /// The library part this new one was made from (`base_on.rs`), and the parts of the library like it.
    pub copy_of: Option<String>,
    pub doubles: base_on::Doubles,
    /// Keep the package of `orig` as it is (a pad list written by hand): the dimensions of the package tab do not describe it.
    pub keep_package: bool,
    /// "穴の図から読む": the last reading of a PC hole layout (`hole_read.rs`).
    pub hole_read: hole_read::HoleRead,
    /// "絵で直す": the pads edited one by one on the picture (None = made from the package tab), see `padedit.rs`.
    pub pad_edit: Option<padedit::PadEdit>,
    /// Why the pads could not be taken into the picture editor.
    pub pad_edit_error: Option<String>,
    /// The symbol as drawn on the pin tab (`symdraw.rs`): saved as `PartDef::symbol_art` when not empty.
    pub sym_art: sch_core::symbol_art::SymArt,
    /// The drawing tools' state (the tool, the picked pieces, undo).
    pub sym_draw: symdraw::SymDraw,
    /// The silkscreen drawn by hand (`padedit.rs`), saved as `PartDef::silk`.
    pub silk: Vec<part_lib::SilkShape>,
}

impl Default for PartForm {
    fn default() -> Self {
        Self {
            model3d: None,
            step_base: None,
            step_file: String::new(),
            step_src_base: None,
            model3d_src: None,
            step_by: Default::default(),
            land_unverified: false,
            step_rot: [0; 3],
            step_center: true,
            step_drop: true,
            step_msg: String::new(),
            tab: FormTab::Basic,
            ptype: None,
            ptype_sub: "",
            type_base: None,
            pin_rows: vec![],
            pin_rows_of: None,
            pin_csv_msg: None,
            extra_rows: vec![],
            extra_rows_of: None,
            pending_type: None,
            pas_polar: false,
            name: String::new(),
            category: "ユーザー".into(),
            prefix: "U".into(),
            value: String::new(),
            description: String::new(),
            datasheet: String::new(),
            pins_text: "1 IN\n2 GND\n3 OUT\n4 VCC".into(),
            pkg: PkgKind::Dual,
            pitch: 1.27,
            row: 5.4,
            span: 8.4,
            quad_side: 0,
            span_y: 8.4,
            row2_smd: false,
            row2_along: false,
            grid_cols: 8,
            grid_rows: 8,
            grid_gap: (0, 0),
            apart_by: Default::default(),
            dim_hot: None,
            model_sheet: None,
            try_out: None,
            pin_paste: None,
            origins: vec![],
            origin_at: None,
            origin_scroll: false,
            len: 1.55,
            width: 0.6,
            pad_d: 1.7,
            drill: 1.0,
            tht: false,
            thermal_on: false,
            thermal_pin: String::new(),
            thermal_w: 3.0,
            thermal_h: 3.0,
            body_on: false,
            body_circle: false,
            body_w: 3.9,
            body_h: 4.9,
            body_x: 0.0,
            body_y: 0.0,
            body_mark: BodyMark::Dot,
            body_pin: String::new(),
            body_color_code: None,
            body_fit: None,
            height: 0.0,
            extras: String::new(),
            fp_preset: String::new(),
            mu: Default::default(),
            glyph: String::new(),
            pas_kind: PassiveKind::Capacitor,
            pas_value: String::new(),
            pas_esr: String::new(),
            pas_z100k: String::new(),
            pas_esl: String::new(),
            pas_dcr: String::new(),
            pas_cp: String::new(),
            pas_srf: String::new(),
            pas_q: String::new(),
            pas_bias: String::new(),
            pas_table: String::new(),
            pas_tc1: String::new(),
            pas_tc2: String::new(),
            pas_tctable: String::new(),
            pas_isat: String::new(),
            pas_ldrop: String::new(),
            pas_sattable: String::new(),
            pas_sat_curve: false,
            pas_message: None,
            chip_land_msg: None,
            sheet_diff: None,
            unit_model_msg: None,
            companions_vout: String::new(),
            companions_vin: String::new(),
            companions_iout: String::new(),
            companions_fsw: String::new(),
            dio_points: String::new(),
            dio_vrrm: String::new(),
            dio_ir: String::new(),
            dio_cj: String::new(),
            dio_cj_vr: String::new(),
            dio_trr: String::new(),
            dio_trr_if: String::new(),
            dio_trr_ir: String::new(),
            dio_is: 1e-10,
            dio_n: 1.5,
            dio_rs: 0.05,
            dio_message: None,
            dio_caps: String::new(),
            dio_result: None,
            dio_found: vec![],
            mos: Default::default(),
            bjt: Default::default(),
            opamp: Default::default(),
            reg: Default::default(),
            lineup: Default::default(),
            coil_lineup: Default::default(),
            darl: Default::default(),
            model_box: None,
            quick: None,
            row_id: None,
            row_search: String::new(),
            opto: Default::default(),
            pd: Default::default(),
            logic: Default::default(),
            thru_lead: String::new(),
            thru_len: String::new(),
            thru_dia: String::new(),
            thru_pitch: String::new(),
            thru_radial: false,
            sim: SimChoice::None,
            sim_element: "D".into(),
            sim_name: String::new(),
            sim_text: String::new(),
            sim_pins: String::new(),
            sim_units: vec![],
            sim_limits: String::new(),
            sim_origin: None,
            rt_v: String::new(),
            rt_i: String::new(),
            rt_p: String::new(),
            rt_t: String::new(),
            rt_derate: String::new(),
            rt_jc: String::new(),
            rt_ja: String::new(),
            rt_load: String::new(),
            rt_heat_msg: vec![],
            companions_text: String::new(),
            companions_msg: vec![],
            rt_zth_points: String::new(),
            rt_zth: String::new(),
            rt_zth_msg: None,
            rt_soa: String::new(),
            sc_drawings: vec![],
            sc_starter: true,
            sc_dir: None,
            sc_seen: None,
            sc_msg: None,
            sc_template: None,
            sc_dims: Default::default(),
            rt_rows: String::new(),
            rt_ripple: String::new(),
            rt_ripple_f: "100k".into(),
            rt_ripple_table: String::new(),
            rt_life_h: String::new(),
            rt_life_t: "105".into(),
            rt_kind: 0,
            rt_added: vec![],
            rt_removed: vec![],
            tpl: ChargerTemplate::default(),
            tpl_message: String::new(),
            spice_message: None,
            draw_refused: None,
            trial_message: None,
            sheet: datasheet_view::SheetView::default(),
            pick_msg: None,
            graph_all: vec![],
            graphs_read: vec![],
            page_cache: Default::default(),
            report_open: false,
            logic_measured: None,
            draft: None,
            pin_ref: None,
            pin_check: None,
            dim_ref: None,
            request: None,
            batch: vec![],
            ntc: Default::default(),
            relay: Default::default(),
            emi: Default::default(),
            vref: Default::default(),
            setldo: Default::default(),
            buck: Default::default(),
            xtal: Default::default(),
            tvs: Default::default(),
            zener: Default::default(),
            cmp: Default::default(),
            orig: None,
            copy_of: None,
            doubles: Default::default(),
            keep_package: false,
            hole_read: Default::default(),
            pad_edit: None,
            pad_edit_error: None,
            sym_art: Default::default(),
            sym_draw: Default::default(),
            silk: vec![],
        }
    }
}

mod checklist;
mod ratings;
mod datasheet_view;
mod graph_reader;
mod mosfet;
mod bjt;
mod darlington;
mod linear;
mod measure_model;
mod sheet_page;
mod opto;
mod table_fill;
mod heat_fill;
mod companion_fill;
mod reg_fill;
mod elcap_lineup;
mod coil_lineup;
pub mod emi_form;
pub mod simple_kinds;
pub mod refldo;
pub mod buck_form;
mod logic;
mod pdf_check;
mod pdf_input;
mod pin_import;
pub use datasheet_view::Target as PickTarget;
mod kind;
mod parse;
mod chip;
mod chip_land;
mod sheet_record;
mod origin;
mod card;
mod try_circuit;
mod drawn_model;
mod pin_paste;
pub mod keep;
mod pkg_dims;
mod unit_model;
mod vendor;
mod diode;
mod edit;
mod pintable;
mod symedit;
mod symdraw;
pub use symdraw::DrawTool;
mod padtable;
mod hole_read;
mod base_on;
mod padedit;
mod glyph_pick;
pub use glyph_pick::glyph_combo;
pub use try_circuit::TryCircuit;
#[cfg(test)]
pub(crate) use {trial::Trial, try_circuit::try_circuit};
pub(crate) use preview::{footprint_preview, symbol_preview};
mod zchart;
mod thru;
mod preview;
mod tabs;
mod step3d;
mod solidcraft;
mod drawing_pick;
mod draft;
mod draft_land;
mod template;
mod trial;
#[cfg(test)]
mod tests;

pub(crate) use step3d::mesh_over_pads;
pub(crate) use solidcraft::View as SolidCraftView;
use checklist::*;
use parse::*;

impl PartForm {
    /// Draws the form. Returns a finished definition when the user presses save.
    pub fn ui(&mut self, ui: &mut egui::Ui, library: &[PartDef]) -> Option<PartDef> {
        self.follow_body();
        self.dim_hot = None;
        let built = self.to_def();
        self.look_for_doubles(&built, library);
        self.sheet.take_dropped(ui.ctx());
        self.sheet.window(ui.ctx());
        self.draft_window(ui.ctx());
        self.pin_paste_window(ui.ctx());
        self.try_window(ui.ctx());
        self.take_pdf_pick();
        self.take_pdf_pins();
        self.take_pdf_graph();
        self.take_pdf_drawing();
        self.take_pdf_holes();
        self.sync_pdf_checks();
        let labels: Vec<String> = FORM_TABS
            .iter()
            .map(|(tab, label, _)| {
                let warn = match tab {
                    FormTab::Basic => self.name.trim().is_empty(),
                    FormTab::Pins => self.parse_pins().is_err() || self.pin_mismatches() > 0,
                    FormTab::Package => built.is_err() || built.as_ref().is_ok_and(|d| d.footprint().is_err()),
                    _ => false,
                };
                if warn { format!("⚠ {label}") } else { (*label).to_string() }
            })
            .collect();
        let tabs: Vec<(FormTab, &str, &str)> = FORM_TABS.iter().zip(&labels).map(|((tab, _, tip), text)| (*tab, text.as_str(), *tip)).collect();
        // the tab row carries what serves every tab: the data sheet's PDF (its "PDFから選ぶ" buttons are in the tabs)
        // and reading a part that already exists as a file (which needs no form at all)
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button(i18n::tr("読み込む…"), |ui| {
                    if ui.button(i18n::tr("部品のファイル (.part.json)…")).on_hover_text(i18n::tr("部品の定義ファイル (.part.json) を読み込んで、ライブラリに追加します。このフォームに入れたものは使いません")).clicked() {
                        self.request = Some(FormRequest::ImportJson);
                        ui.close();
                    }
                    if ui.button(i18n::tr("KiCad の部品…")).on_hover_text(i18n::tr("KiCad のシンボル (.kicad_sym、旧形式の .lib) と、あればフットプリント (.kicad_mod) を読み込んで、ライブラリに追加します。Ultra Librarian・SnapEDA でダウンロードした zip (形式は KiCad) は、そのまま選べます (3D モデルが入っていれば、それも付けます)。KiCad の公式ライブラリの部品も使えます")).clicked() {
                        self.request = Some(FormRequest::ImportKicad);
                        ui.close();
                    }
                    if ui.button(i18n::tr("EasyEDA の部品…")).on_hover_text(i18n::tr("EasyEDA (Standard 版) で LCSC の部品の記号やフットプリントを開き、「ファイル → EasyEDA ソース」から自分で保存した JSON を読み込んで、ライブラリに追加します。LCSC の番号から自動で取ってくることはしません (サイトの規約が自動の収集を禁じているため)。Pro 版の形式は読めません")).clicked() {
                        self.request = Some(FormRequest::ImportEasyeda);
                        ui.close();
                    }
                }).response.on_hover_text(i18n::tr("部品がもうファイルになっているとき (メーカーや KiCad の部品) は、このフォームを使わずに、そのファイルをライブラリに追加できます"));
                self.sheet.open_button(ui);
                self.draft_button(ui);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    crate::widgets::tab_bar(ui, &mut self.tab, &tabs);
                });
            });
        });
        // no separator here: the tab row draws its own line (two lines sat 8 px apart)
        ui.add_space(4.0);
        self.sheet.message(ui);
        self.pick_message(ui);
        self.copy_note(ui, &built);
        let card = self.card(&built);
        // the two columns fill the window's height (a fixed height left the bottom of a long tab cut off above
        // empty space when the window was taller, and hid more of it when the window was shorter)
        // the save bar first, at the bottom of the window: the columns take what is left above it
        let saved = egui::Panel::bottom("part_form_save").resizable(false).show(ui, |ui| self.save_bar(ui, &built, &card)).inner;
        let h = (ui.available_height() - 4.0).max(280.0);
        ui.horizontal_top(|ui| {
            let right_w = 370.0;
            // the window may be dragged wider; the form keeps to a width where nothing stretches across the screen
            let total = ui.available_width().clamp(760.0, 1040.0);
            let left_w = total - right_w - 20.0;
            ui.allocate_ui_with_layout(Vec2::new(left_w, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(left_w);
                egui::ScrollArea::vertical().id_salt("part_form_tab").max_height(h).auto_shrink([false, false]).show(ui, |ui| {
                    match self.tab {
                        FormTab::Basic => self.tab_basic(ui),
                        FormTab::Pins => self.tab_pins(ui),
                        FormTab::Package => self.tab_package(ui),
                        FormTab::Sim => self.tab_sim(ui),
                    }
                });
            });
            ui.separator();
            ui.allocate_ui_with_layout(Vec2::new(right_w, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(right_w);
                self.preview_pane(ui, &built, &card);
            });
        });
        // a part that is in the library already is saved when the person says so
        self.ask_about_doubles(saved).or_else(|| self.doubles_window(ui.ctx()))
    }
}

/// A number with an SI prefix, 6 digits (`linear::show`), for the other sections.
pub(crate) fn linear_show(v: f64) -> String {
    linear::show(v)
}
