//! The data sheet window: a PDF opened beside the part form, to read while typing the numbers in.

use datasheet::{Datasheet, HEADINGS, Hit, Quantity, Query, Rect, looks_like_part_number};
use super::graph_reader::{Dest, GraphOut, GraphReader, Mode};
use super::pin_import::{Action, PinImport, TablePanel};
use eframe::egui::{self, Vec2};
use std::path::Path;
use std::time::{Duration, Instant};

/// Time spent searching in one frame.
const SEARCH_BUDGET: Duration = Duration::from_millis(8);
/// More hits than this are not listed (a word like "the" would fill the list and the memory for nothing).
const MAX_HITS: usize = 1000;

/// Longest side of the picture handed to the GPU (pixels); a bigger texture is refused by some graphics cards.
const MAX_TEXTURE_PX: f32 = 4096.0;
const ZOOM_MIN: f32 = 0.3;
const ZOOM_MAX: f32 = 4.0;

/// What a click on a word of the page fills in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Name,
    Pitch,
    Row,
    PadLen,
    PadWidth,
    Span,
    /// Between the pads of the top and the bottom side, when they are not as far apart as the left and the right ones.
    SpanY,
    PadDia,
    Drill,
    BodyW,
    BodyH,
    Height,
    MaxV,
    MaxI,
    MaxP,
    ThermalW,
    ThermalH,
}

impl Target {
    pub const ALL: [Target; 17] = [
        Target::Name,
        Target::Pitch,
        Target::Row,
        Target::PadLen,
        Target::PadWidth,
        Target::Span,
        Target::SpanY,
        Target::PadDia,
        Target::Drill,
        Target::BodyW,
        Target::BodyH,
        Target::Height,
        Target::MaxV,
        Target::MaxI,
        Target::MaxP,
        Target::ThermalW,
        Target::ThermalH,
    ];

    pub fn from_label(label: &str) -> Option<Target> {
        Target::ALL.into_iter().find(|t| t.label() == label)
    }

    pub fn label(self) -> &'static str {
        match self {
            Target::Name => "部品名",
            Target::Pitch => "ピッチ",
            Target::Row => "列間隔",
            Target::PadLen => "パッド長",
            Target::PadWidth => "パッド幅",
            Target::Span => "対向パッド間隔",
            Target::SpanY => "上下のパッドの間隔",
            Target::PadDia => "パッド径",
            Target::Drill => "穴径",
            Target::BodyW => "本体の幅",
            Target::BodyH => "本体の長さ",
            Target::Height => "高さ",
            Target::MaxV => "最大電圧",
            Target::MaxI => "最大電流",
            Target::MaxP => "最大電力",
            Target::ThermalW => "放熱パッドの幅",
            Target::ThermalH => "放熱パッドの長さ",
        }
    }

    /// The kind of number the field takes (None: a name).
    pub fn quantity(self) -> Option<Quantity> {
        match self {
            Target::Name => None,
            Target::MaxV => Some(Quantity::Voltage),
            Target::MaxI => Some(Quantity::Current),
            Target::MaxP => Some(Quantity::Power),
            _ => Some(Quantity::Length),
        }
    }

    fn ask(self) -> String {
        if self.quantity().is_some() { format!("「{}」の数字を、下のページでクリックしてください", self.label()) } else { format!("「{}」にする語を、下のページでクリックしてください", self.label()) }
    }
}

/// A PC hole layout read off the page: where (to read it again with a length typed in) and what was read.
pub struct HolesRead {
    pub page: usize,
    pub area: Rect,
    pub layout: Result<datasheet::holes::HoleLayout, String>,
}

/// A word clicked in the page, for the form to take.
pub struct Picked {
    pub target: Target,
    pub text: String,
    /// The unit written right after it on the page ("mm" after "0.65"), if any.
    pub unit_after: Option<String>,
    /// The page (counted from 0) it was on.
    pub page: usize,
}

/// The numbers of the pages that have a land pattern or package drawing.
pub struct DimensionPages {
    pub pages: Vec<usize>,
    pub lengths: Vec<(usize, Vec<datasheet::PageLength>)>,
    /// No page had such a heading, so the page that was shown was used.
    pub fallback: bool,
}

/// What the first pages suggest, for a person to pick from.
pub struct Candidates {
    pub names: Vec<String>,
    pub category: Option<&'static str>,
}

#[derive(Default)]
pub struct SheetView {
    open: bool,
    /// The pins in the form now, as (number, name), set by the form every frame (the pin table window compares them).
    current_pins: Vec<(String, String)>,
    doc: Option<Opened>,
    /// Why the last file could not be opened.
    msg: String,
}

struct Opened {
    ds: Datasheet,
    /// The sheet's edition and table values as a part keeps them (`part_lib::SheetRecord`), made the first time it is asked for.
    record: std::cell::OnceCell<part_lib::SheetRecord>,
    name: String,
    path: std::path::PathBuf,
    /// A PDF of pictures only (a scan) is read by the OCR, a page a frame: the next page to read.
    ocr_next: Option<usize>,
    candidates: Candidates,
    page: usize,
    /// Screen points per PDF point.
    zoom: f32,
    /// Set by "fit the width": applied at the start of the next frame, when the window's width is known.
    fit: bool,
    texture: Option<Drawn>,
    /// The text in the search box.
    query: String,
    search: Option<Search>,
    /// A place to bring into view at the next frame (a hit was picked).
    jump: Option<Rect>,
    /// Size of the page area at the last frame, to centre a hit in it.
    viewport: Vec2,
    /// A field of the form waits for a word to be clicked.
    target: Option<Target>,
    /// The word that was clicked, for the form to take.
    picked: Option<Picked>,
    /// The pin table is being cut out: drag a rectangle over it.
    selecting: bool,
    /// An outline drawing is being cut out (for SolidCraft): drag a rectangle over it.
    cut_view: Option<super::solidcraft::View>,
    /// The drawing cut out, for the form to take.
    drawing_out: Option<super::solidcraft::Drawing>,
    /// A PC hole layout is being read: drag a rectangle over it (`datasheet::holes`).
    hole_cut: bool,
    /// The holes read (page, rectangle and what was read), for the form to take.
    holes_out: Option<HolesRead>,
    drag_from: Option<egui::Pos2>,
    /// The pins read from the rectangle, being checked.
    panel: Option<TablePanel>,
    /// The pins the person accepted, for the form to take.
    pins_out: Option<PinImport>,
    /// Points being read off a graph (its own window beside this one).
    graph: Option<GraphReader>,
    /// The page drawn at a fixed scale for finding curves under the pointer (page, picture, pixels per point).
    snap: Option<(usize, datasheet::PageImage, f32)>,
    /// The graph captions of the whole PDF, read the first time a field asks for its graph.
    figures: Option<Vec<datasheet::figures::Figure>>,
    /// The reading guide (Q10): the step shown, while it is open (`crate::ds_reading::STEPS`).
    guide: Option<usize>,
}

/// A search that goes on a few pages per frame, so that a long data sheet does not freeze the window.
struct Search {
    /// Any of these (the words of a heading in English and in Japanese).
    queries: Vec<Query>,
    /// The name of the heading searched, shown instead of the box text.
    title: Option<&'static str>,
    next_page: usize,
    hits: Vec<Hit>,
    /// The hit shown as picked.
    current: Option<usize>,
    /// Letters were found on at least one page (false: the PDF may be all pictures).
    any_text: bool,
    /// Where to bring into view for each hit, when not the hit itself (a graph above or below its caption).
    focus: Vec<Rect>,
}

impl Search {
    fn new(queries: Vec<Query>, title: Option<&'static str>) -> Option<Search> {
        if queries.is_empty() { None } else { Some(Search { queries, title, next_page: 0, hits: vec![], current: None, any_text: false, focus: vec![] }) }
    }
}

/// The texture of the page on screen, and what it was drawn for.
struct Drawn {
    handle: egui::TextureHandle,
    page: usize,
    key: u32,
}

impl SheetView {
    /// Opens a PDF file in the window.
    pub fn load(&mut self, path: &Path) {
        match Datasheet::open_file(path) {
            Ok(ds) => {
                let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
                let candidates = candidates_of(&ds, path);
                // pictures only (a scan): the OCR reads the pages, a page a frame, so search, tables and the draft work
                let scan = !ds.has_text(0) && datasheet::ocr::max_side().is_some();
                ds.set_ocr(scan);
                self.doc = Some(Opened {
                    ds,
                    record: std::cell::OnceCell::new(),
                    name,
                    path: path.to_path_buf(),
                    ocr_next: scan.then_some(0),
                    candidates,
                    page: 0,
                    zoom: 1.0,
                    fit: true,
                    texture: None,
                    query: String::new(),
                    search: None,
                    jump: None,
                    viewport: Vec2::ZERO,
                    target: None,
                    picked: None,
                    selecting: false,
                    cut_view: None,
                    drawing_out: None,
                    hole_cut: false,
                    holes_out: None,
                    drag_from: None,
                    panel: None,
                    pins_out: None,
                    graph: None,
                    snap: None,
                    figures: None,
                    guide: None,
                });
                self.msg.clear();
                self.open = true;
            }
            Err(e) => {
                self.msg = format!("{}: {e}", path.display());
            }
        }
    }

    /// Closes the window; the data sheet stays open for the form.
    pub fn shut(&mut self) {
        self.open = false;
    }

    /// The file of the open data sheet.
    pub fn path(&self) -> Option<&Path> {
        self.doc.as_ref().map(|d| d.path.as_path())
    }

    pub fn has_doc(&self) -> bool {
        self.doc.is_some()
    }

    /// The open data sheet itself (for reading it whole: `draft.rs`).
    pub fn datasheet(&self) -> Option<&Datasheet> {
        self.doc.as_ref().map(|d| &d.ds)
    }

    /// What the first pages suggest (part numbers and the kind of part), when a PDF is open.
    pub fn candidates(&self) -> Option<&Candidates> {
        self.doc.as_ref().map(|d| &d.candidates)
    }

    /// The candidates read again now (a scanned PDF: from the words the OCR reads, which may not have been read when it
    /// was opened).
    pub fn fresh_candidates(&self) -> Option<Candidates> {
        self.doc.as_ref().map(|d| candidates_of(&d.ds, &d.path))
    }

    /// The form asks for a word to be clicked in the PDF: the window comes forward and waits.
    pub fn start_pick(&mut self, target: Target) {
        if let Some(d) = self.doc.as_mut() {
            d.target = Some(target);
            d.picked = None;
            self.open = true;
        }
    }

    /// The form (or the window's own button) starts reading points off a graph on the page shown. `dest` is the
    /// form's field the points can be sent to.
    /// The page goes to the graph the field's curve is drawn in, found by its caption ("Figure 9. DC Current Gain"):
    /// the page shown when it has one, else the likeliest. The other graphs of that curve are listed like search hits.
    pub fn start_graph(&mut self, dest: Option<Dest>) {
        if let Some(d) = self.doc.as_mut() {
            d.target = None;
            d.selecting = false;
            let mut note = None;
            let mut axes = None;
            let mut figure = None;
            if let Some(dest) = dest {
                let figures = d.figures.get_or_insert_with(|| d.ds.figures());
                let found = datasheet::figures::showing(figures, dest.curve());
                if found.is_empty() {
                    note = Some(i18n::trf!("「{}」のグラフの見出しは見つかりませんでした。ページをめくってグラフを探してください", i18n::tr(dest.curve_name())));
                } else {
                    let hits: Vec<Hit> = found.iter().map(|f| Hit { page: f.page, rect: f.rect, text: f.caption.clone(), context: f.caption.clone(), in_contents: false }).collect();
                    let focus: Vec<Rect> = found.iter().map(|f| f.area).collect();
                    let at = hits.iter().position(|h| h.page == d.page).unwrap_or(0);
                    if hits[at].page != d.page || d.graph.as_ref().is_none_or(|g| g.page != d.page) {
                        d.jump = Some(focus[at]);
                    }
                    d.page = hits[at].page;
                    axes = d.ds.figure_axes(found[at]).map(|a| d.ds.axes_on_grid(found[at], a));
                    figure = Some((found[at].caption.clone(), found[at].area));
                    let n = hits.len();
                    d.search = Some(Search { queries: vec![], title: Some(dest.curve_name()), next_page: d.ds.page_count(), hits, current: Some(at), any_text: true, focus });
                    if n > 1 {
                        note = Some(i18n::trf!("「{}」のグラフが {n} 枚あります。違う図なら、検索の一覧から選んでください", i18n::tr(dest.curve_name())));
                    }
                }
            }
            // the same page's graph already set up: read another curve with its ticks (VBE(sat) and VCE(sat) share a figure)
            match d.graph.as_mut() {
                Some(g) if g.page == d.page && g.has_axes() => g.retarget(dest),
                _ => {
                    let mut g = GraphReader::new(d.page, dest);
                    if let Some((caption, area)) = &figure {
                        g.set_figure(caption, *area);
                    }
                    // the axes from the tick labels around the graph: one click on the curve is left; and the curve
                    // itself when its label (or being the only one) tells which
                    if let Some((a, moved)) = &axes {
                        g.set_axes(a);
                        if let Some(dest) = dest
                            && g.has_axes()
                        {
                            match d.pick_curve(a, dest) {
                                datasheet::pick::Pick::One { path, by } => g.auto_trace(path, &by),
                                datasheet::pick::Pick::Several(c) => {
                                    let n = c.len();
                                    g.show_candidates(c);
                                    g.note(i18n::trf!("この図には曲線が {n} 本あり、どれを読むか決められませんでした。色を付けた候補の線から、読みたい曲線を 1 回クリックしてください (候補にない線もクリックでたどれます)"));
                                }
                                datasheet::pick::Pick::None => {}
                            }
                        }
                        // (after the curve: taking it writes the message anew)
                        g.note_moved(*moved);
                        // an hFE graph "normalized" to 1 at one current (BC546's Figure 7): its numbers are ratios
                        let top = a.y.ticks.iter().filter_map(|t| datasheet::graph::tick_value(&t.1)).fold(0.0_f64, f64::max);
                        if dest.is_some_and(|d| d.curve() == datasheet::figures::Curve::DcGain) && top > 0.0 && top <= 5.0 {
                            g.note(i18n::trf!("この図の縦軸は {top} までで、hFE の値でなく 1 つの電流での値を 1 とした比 (normalized) のようです。表の hFE (その電流の値) を掛けて入れるか、ほかの図を使ってください"));
                        }
                    }
                    d.graph = Some(g);
                }
            }
            if let (Some(g), Some(n)) = (d.graph.as_mut(), note) {
                g.note(n);
            }
            self.open = true;
        }
    }

    /// Reads a graph for a screenshot (`--form-graph "page|x=0.2,0.8|y=1.0E-04,1.0E+00|pts=0.55:1e-3,0.62:1e-2"`, page
    /// from 1): the labels are clicked where they are printed (the last one on the page with that text), the points
    /// are placed at their values. `trace=0.5:1.26e-3` follows the curve through that point (「曲線をたどる」), `between=X:Y:X:Y`
    /// takes the curve between two ends (「両端を指定」), `through=X:Y;X:Y;…` lays one through points (「点を置いて合わせる」),
    /// `fit=0` turns 「インクに合わせる」 off, `all=1` reads every curve (「全部の曲線を読む」); `label=25`
    /// takes the curve a label names (「名前で選ぶ」), `pale=1` and `shift=1:5:1.4` set 「薄い線」 and 「表の値に寄せる」, `fresh=1` first puts the ticks read on opening away.
    pub fn graph_for_screenshot(&mut self, spec: &str) {
        let mut parts = spec.split('|');
        let page = parts.next().and_then(|p| p.trim().parse::<usize>().ok()).unwrap_or(1).saturating_sub(1);
        self.go_to_page(page);
        self.start_graph(Some(Dest::DiodeForward));
        let Some(d) = self.doc.as_mut() else { return };
        let labels = datasheet::graph::number_labels(d.ds.words(d.page));
        let Some(mut g) = d.graph.take() else { return };
        // fig=33 xgrid=1..10M ygrid=1..10k (「格子に目盛りを置く」, xlog=1 / ylog=1 first), legend=NAME (「凡例を読む」 and the
        // curve of the entry whose name ends so): whole parts, their lists keep their commas
        let mut grid = (String::new(), String::new(), String::new());
        let mut legend_name = None;
        for part in spec.split('|').skip(1) {
            let (key, list) = part.split_once('=').unwrap_or((part, ""));
            match key {
                "fig" => grid.0 = list.into(),
                "xgrid" => grid.1 = list.into(),
                "ygrid" => grid.2 = list.into(),
                "xlog" | "ylog" => g.set_log(key == "xlog", list == "1"),
                "legend" => legend_name = Some(list.to_string()),
                _ => {}
            }
        }
        if !grid.1.is_empty() || !grid.2.is_empty() {
            g.ask_grid(&grid.0, &grid.1, &grid.2);
            if let Some(ask) = g.want_grid.take() {
                d.answer_grid(&mut g, &ask);
            }
            if let Some(name) = legend_name {
                d.answer_legend(&mut g);
                if let Some(i) = g.legend().iter().position(|e| e.name.ends_with(name.as_str())) {
                    d.answer_legend_curve(&mut g, i);
                }
            }
            d.graph = Some(g);
            return;
        }
        for part in parts {
            let (key, list) = part.split_once('=').unwrap_or((part, ""));
            for item in list.split(',').filter(|s| !s.is_empty()) {
                match key {
                    "x" | "y" => {
                        g.mode = Some(if key == "x" { Mode::XTick } else { Mode::YTick });
                        // the same number is printed on several graphs: the lowest one for the horizontal axis, the
                        // rightmost for the vertical (the graph at the bottom right)
                        let same = labels.iter().filter(|l| l.0 == item);
                        let l = if key == "x" { same.max_by(|a, b| a.2.total_cmp(&b.2)) } else { same.max_by(|a, b| a.1.total_cmp(&b.1)) };
                        if let Some(l) = l {
                            g.click((l.1, l.2), Some((&l.0, (l.1, l.2))));
                            d.jump = Some(Rect { x0: l.1, y0: l.2, x1: l.1, y1: l.2 });
                        }
                    }
                    "trace" => {
                        if let Some((a, b)) = item.split_once(':')
                            && let (Ok(a), Ok(b)) = (a.parse(), b.parse())
                            && let Some((x, y)) = g.position_of(a, b)
                        {
                            // (the reader back in place for its 「薄い線」 and 「インクに合わせる」)
                            d.graph = Some(g);
                            let (t, path) = d.trace_at(x, y);
                            g = d.graph.take().unwrap_or_else(|| GraphReader::new(0, None));
                            g.add_traced(&t, path);
                        }
                    }
                    // between=X:Y:X:Y (「両端を指定」), through=X:Y;X:Y;... (「点を置いて合わせる」), fit=0 (「インクに合わせる」 off)
                    "fit" => g.fit = item != "0",
                    "between" | "through" => {
                        let nums: Vec<f64> = item.split([':', ';']).filter_map(|s| s.parse().ok()).collect();
                        let pts: Vec<(f32, f32)> = nums.chunks(2).filter(|c| c.len() == 2).filter_map(|c| g.position_of(c[0], c[1])).collect();
                        if key == "between" && pts.len() == 2 {
                            g.mode = Some(Mode::Between);
                            d.graph = Some(g);
                            let (path, doubtful) = d.trace_between_at(pts[0], pts[1]);
                            g = d.graph.take().unwrap_or_else(|| GraphReader::new(0, None));
                            g.add_made(path, true, &doubtful);
                        } else if key == "through" && pts.len() >= 2 {
                            g.mode = Some(Mode::Through);
                            d.graph = Some(g);
                            let path = d.fit_through(&pts);
                            g = d.graph.take().unwrap_or_else(|| GraphReader::new(0, None));
                            g.add_made(path, false, &[]);
                        }
                    }
                    // label=25°C (「名前で選ぶ」), pale=1 (「薄い線」), shift=1:5:1.4 (the first column moved: 1.4 at 5 of the second)
                    // fresh=1: the ticks read on opening put away (a figure whose axes were read wrong)
                    "fresh" => g = GraphReader::new(g.page, Some(Dest::DiodeForward)),
                    "label" => g.ask_label(item),
                    "pale" => g.pale = item == "1",
                    // all=1: 「全部の曲線を読む」
                    "all" if item == "1" => d.answer_all(&mut g),
                    "shift" => {
                        if let [col, at, to] = item.split(':').collect::<Vec<_>>()[..] {
                            g.set_shift(col == "1", at, to);
                        }
                    }
                    "pts" => {
                        if let Some((a, b)) = item.split_once(':')
                            && let (Ok(a), Ok(b)) = (a.parse(), b.parse())
                        {
                            g.add_point_at_values(a, b);
                        }
                    }
                    _ => {}
                }
            }
        }
        g.mode = Some(Mode::Points);
        d.graph = Some(g);
    }

    /// The capacitors the open PDF names with a value (`Datasheet::capacitors`; none when no PDF is open).
    pub fn capacitors(&self) -> Vec<datasheet::companions::FoundCap> {
        self.doc.as_ref().map(|d| d.ds.capacitors()).unwrap_or_default()
    }

    /// The ESR the open PDF asks of the capacitors (`Datasheet::esr`; none when no PDF is open).
    pub fn esr(&self) -> Option<datasheet::companions::FoundEsr> {
        self.doc.as_ref().and_then(|d| d.ds.esr())
    }

    /// The open PDF's thermal resistances (`Datasheet::thermal`; none when no PDF is open).
    pub fn thermal(&self) -> Vec<datasheet::thermal::ThermalRow> {
        self.doc.as_ref().map(|d| d.ds.thermal()).unwrap_or_default()
    }

    /// The power derating curves drawn in the open PDF (`Datasheet::derating_curves`; none when no PDF is open).
    pub fn derating_curves(&self) -> Vec<datasheet::thermal::ThermalRow> {
        self.doc.as_ref().map(|d| d.ds.derating_curves()).unwrap_or_default()
    }

    /// The part numbers of `name`'s family in the open PDF and the output voltages it lists as options (none when no PDF
    /// is open; `Datasheet::part_numbers`, `voltage_options`).
    pub fn part_numbers(&self, name: &str) -> (Vec<(String, usize)>, Vec<f64>) {
        self.doc.as_ref().map(|d| (d.ds.part_numbers(name), d.ds.voltage_options())).unwrap_or_default()
    }

    /// The package of each part number of the family of `name` (`Datasheet::part_packages`).
    pub fn part_packages(&self, name: &str) -> Vec<(String, String)> {
        self.doc.as_ref().map(|d| d.ds.part_packages(name)).unwrap_or_default()
    }

    /// A Darlington's resistors R1, R2 [Ω] and the page, from the open PDF's circuit drawing (`Datasheet::darlington_resistors`).
    pub fn darlington_resistors(&self) -> Option<(f64, f64, usize)> {
        self.doc.as_ref().and_then(|d| d.ds.darlington_resistors())
    }

    /// The rows of `symbol` in the open PDF's electrical characteristics tables (none when no PDF is open).
    /// The open PDF as a part records it (候補 Q9): its file name, revision and date, fingerprint and table values (made once).
    pub fn sheet_record(&self) -> Option<part_lib::SheetRecord> {
        let d = self.doc.as_ref()?;
        Some(d.record.get_or_init(|| sheet_record_of(&d.ds, &d.name, std::fs::read(&d.path).ok().as_deref())).clone())
    }

    /// The rows of the open PDF's chip dimension tables (`Datasheet::chip_sizes`).
    pub fn chip_sizes(&self) -> Vec<datasheet::land::ChipSize> {
        self.doc.as_ref().map(|d| d.ds.chip_sizes()).unwrap_or_default()
    }

    /// The packages the open PDF names, the most written first (`Datasheet::package_names`).
    pub fn package_names(&self) -> Vec<datasheet::draft::PackageName> {
        self.doc.as_ref().map(|d| d.ds.package_names()).unwrap_or_default()
    }

    pub fn spec_values(&self, symbol: &str) -> Vec<datasheet::spec_table::SpecValue> {
        self.doc.as_ref().map(|d| d.ds.spec_values(symbol)).unwrap_or_default()
    }

    /// `spec_values` for the part number `part`: its grade's columns where the tables print grades over them
    /// (`Datasheet::spec_values_for`: onsemi's MC7805B and MC7805C side by side).
    pub fn spec_values_for(&self, symbol: &str, part: &str) -> Vec<datasheet::spec_table::SpecValue> {
        self.doc.as_ref().map(|d| d.ds.spec_values_for(symbol, part)).unwrap_or_default()
    }

    /// The grades the open PDF's tables print over their columns (`Datasheet::grades`).
    pub fn grades(&self) -> Vec<String> {
        self.doc.as_ref().map(|d| d.ds.grades()).unwrap_or_default()
    }

    /// The temperature range of each part number of the family of `name` (`Datasheet::part_temperatures`).
    pub fn part_temperatures(&self, name: &str) -> Vec<(String, (f64, f64))> {
        self.doc.as_ref().map(|d| d.ds.part_temperatures(name)).unwrap_or_default()
    }

    /// Reads the field `dest`'s curve without a click (「表とグラフから全部読む」): the graphs with its caption in turn
    /// (at most 3), each with its axes from the tick labels and the curve picked by its label or as the only one; the
    /// first that gives points. Why none did, when none did. The window and the page shown are left as they were.
    pub fn read_curve(&mut self, dest: Dest) -> Result<GraphOut, String> {
        let d = self.doc.as_mut().ok_or_else(|| i18n::tr("PDF が開いていません").to_string())?;
        let figures = d.figures.get_or_insert_with(|| d.ds.figures()).clone();
        let found = datasheet::figures::showing(&figures, dest.curve());
        if found.is_empty() {
            return Err(i18n::tr("図の見出しが見つかりません").to_string());
        }
        let mut why = String::new();
        for f in found.iter().take(3) {
            let Some((a, _)) = d.ds.figure_axes(f).map(|a| d.ds.axes_on_grid(f, a)) else {
                why = i18n::trf!("p.{} の図の目盛りが読めません", f.page + 1);
                continue;
            };
            let mut g = GraphReader::new(f.page, Some(dest));
            g.set_axes(&a);
            if !g.has_axes() {
                why = i18n::trf!("p.{} の図の目盛りが読めません", f.page + 1);
                continue;
            }
            // a regulator's curve against frequency is on a log axis: a linear one is another graph's (the axes of the
            // graph beside it, LM317's Figure 6-12) or not against frequency (LP5907's "Noise Density Test")
            if matches!(dest, Dest::RegRipple | Dest::RegNoise) && !a.x.log {
                why = i18n::trf!("p.{} の図の横軸が周波数 (対数) ではありません", f.page + 1);
                continue;
            }
            // an hFE graph normalized to 1 (BC546's Figure 7) is not hFE: a transistor's is read as ratios and scaled by
            // the table's hFE in the form; a Darlington's is not used
            let top = a.y.ticks.iter().filter_map(|t| datasheet::graph::tick_value(&t.1)).fold(0.0_f64, f64::max);
            let normalized = dest.curve() == datasheet::figures::Curve::DcGain && top > 0.0 && top <= 5.0;
            if normalized && dest != Dest::BjtHfe {
                why = i18n::trf!("p.{} の図は 1 を基準にした比 (normalized) です", f.page + 1);
                continue;
            }
            match d.pick_curve_on(f.page, &a, dest) {
                datasheet::pick::Pick::One { path, by } => {
                    g.auto_trace(path, &by);
                    match g.values() {
                        Ok(points) if !points.is_empty() => {
                            // the VCE it was measured at: the picked curve's own label, else the one the graph prints
                            let vce = match dest {
                                Dest::BjtHfe | Dest::BjtVbeOn | Dest::DarlHfe | Dest::DarlVbeOn => datasheet::spec_table::condition(&by, "VCE").or_else(|| match d.ds.figure_condition(f, "VCE")[..] {
                                    [v] => Some(v),
                                    _ => None,
                                }),
                                _ => None,
                            };
                            let by = if by.is_empty() { String::new() } else { i18n::trf!("「{}」の曲線", by) };
                            return Ok(GraphOut { dest, points, page: f.page, by, normalized, vce });
                        }
                        _ => why = i18n::trf!("p.{} の図の曲線から点が取れません", f.page + 1),
                    }
                }
                // one line found that goes the wrong way for the curve: pieces of other curves joined (dashed lines), not the curve
                datasheet::pick::Pick::Several(c) if c.len() == 1 => why = i18n::trf!("p.{} の図で見つかった線が{}の曲線らしくありません (破線などの別の線をつないだ恐れ)", f.page + 1, i18n::tr(dest.curve_name())),
                datasheet::pick::Pick::Several(c) => why = i18n::trf!("p.{} の図に曲線が {} 本あり、どれか決められません。「グラフから読む」で候補の線に色が付きます", f.page + 1, c.len()),
                datasheet::pick::Pick::None => why = i18n::trf!("p.{} の図に曲線が見つかりません", f.page + 1),
            }
        }
        Err(why)
    }

    /// The first graph of the open PDF whose caption says it shows `curve`: its page and the graph's name.
    pub fn figure_of(&mut self, curve: datasheet::figures::Curve) -> Option<(usize, String)> {
        let d = self.doc.as_mut()?;
        let figures = d.figures.get_or_insert_with(|| d.ds.figures());
        datasheet::figures::showing(figures, curve).first().map(|f| (f.page, f.caption.clone()))
    }

    /// The points the person sent to the form since the last call.
    pub fn take_graph(&mut self) -> Option<GraphOut> {
        self.doc.as_mut().and_then(|d| d.graph.as_mut()).and_then(|g| g.take_out())
    }

    /// The form asks for an outline drawing to be cut out (for SolidCraft): the window comes forward and waits for a rectangle.
    pub fn start_drawing_cut(&mut self, view: super::solidcraft::View) {
        if let Some(d) = self.doc.as_mut() {
            d.cut_view = Some(view);
            d.selecting = false;
            d.target = None;
            self.open = true;
        }
    }

    /// Cuts the drawing in `area` (points) of `page` (from 0) as if it had been dragged round (`--form-drawing`, for screenshots).
    pub fn cut_drawing_at(&mut self, view: super::solidcraft::View, page: usize, area: Rect) {
        if let Some(d) = self.doc.as_mut() {
            d.page = page;
            d.drawing_out = cut_drawing(&d.ds, page, area, view);
            self.open = true;
        }
    }

    /// The drawing cut out since the last call.
    pub fn take_drawing(&mut self) -> Option<super::solidcraft::Drawing> {
        self.doc.as_mut().and_then(|d| d.drawing_out.take())
    }

    /// The form asks for a PC hole layout to be read: the window comes forward and waits for a rectangle round the drawing.
    pub fn start_hole_cut(&mut self) {
        if let Some(d) = self.doc.as_mut() {
            d.hole_cut = true;
            d.cut_view = None;
            d.selecting = false;
            d.target = None;
            self.open = true;
        }
    }

    /// Reads the hole layout in `area` (points) of `page` (from 0) as if it had been dragged round (`--form-holes`), or again
    /// with the nearest two holes `pitch` mm apart.
    pub fn read_holes_at(&mut self, page: usize, area: Rect, pitch: Option<f64>) {
        if let Some(d) = self.doc.as_mut() {
            d.page = page;
            let layout = match pitch {
                Some(mm) => d.ds.hole_layout_pitch(page, area, mm),
                None => d.ds.hole_layout(page, area, None),
            };
            d.holes_out = Some(HolesRead { page, area, layout });
        }
    }

    /// The holes read since the last call.
    pub fn take_holes(&mut self) -> Option<HolesRead> {
        self.doc.as_mut().and_then(|d| d.holes_out.take())
    }

    /// The form asks for the pin table to be cut out: the window comes forward and waits for a rectangle.
    pub fn start_pin_select(&mut self) {
        if let Some(d) = self.doc.as_mut() {
            d.selecting = true;
            d.target = None;
            d.panel = None;
            self.open = true;
        }
    }

    /// The form tells the window which pins it has now.
    pub fn set_current_pins(&mut self, pins: Vec<(String, String)>) {
        self.current_pins = pins;
    }

    /// A table cut out of a page again (the same rectangle as when it was accepted).
    pub fn table_at(&self, page: usize, area: Rect) -> Option<datasheet::Table> {
        self.doc.as_ref().map(|d| d.ds.table_in(page, area))
    }

    /// The numbers on the pages that have a land pattern or package drawing, for checking the dimensions typed in:
    pub fn dimension_lengths(&self) -> Option<DimensionPages> {
        let d = self.doc.as_ref()?;
        let mut pages = d.ds.dimension_pages();
        let fallback = pages.is_empty();
        if fallback {
            pages = vec![d.page];
        }
        let lengths = pages.iter().map(|&p| (p, d.ds.lengths_on(p))).collect();
        Some(DimensionPages { pages, lengths, fallback })
    }

    /// Shows a page (a result of a check is looked at).
    pub fn go_to_page(&mut self, page: usize) {
        if let Some(d) = self.doc.as_mut() {
            d.page = page.min(d.ds.page_count() - 1);
            self.open = true;
        }
    }

    /// The pins the person accepted since the last call.
    pub fn take_pins(&mut self) -> Option<PinImport> {
        self.doc.as_mut().and_then(|d| d.pins_out.take())
    }

    /// The word that was clicked since the last call, and what it was for.
    pub fn take_picked(&mut self) -> Option<Picked> {
        self.doc.as_mut().and_then(|d| d.picked.take())
    }

    /// Starts a search as if the text had been typed and "探す" pressed (`--form-find`, for screenshots).
    /// Reads the table in `area` (points) of `page` (from 0) as if it had been dragged round (`--form-table`, for screenshots).
    pub fn open_table_at(&mut self, page: usize, area: Rect) {
        if let Some(d) = self.doc.as_mut() {
            d.page = page.min(d.ds.page_count().saturating_sub(1));
            d.panel = Some(TablePanel::new(d.page, area, d.ds.table_in(d.page, area)).with_drawing(drawing_pins(&d.ds, d.page, area)));
        }
    }

    /// Opens the reading guide at step `k` (0 = the first) and searches its heading (Q10; `--form-guide`).
    pub fn open_guide(&mut self, k: usize) {
        if let Some(d) = self.doc.as_mut() {
            let k = k.min(crate::ds_reading::STEPS.len() - 1);
            let s = &crate::ds_reading::STEPS[k];
            d.guide = Some(k);
            d.search = Search::new(s.terms.iter().filter_map(|t| Query::new(t)).collect(), Some(s.title));
        }
    }

    pub fn find(&mut self, text: &str) {
        if let Some(d) = self.doc.as_mut() {
            // the name of a heading ("ピン配置") searches that heading, like its button
            if let Some(h) = HEADINGS.iter().find(|h| h.label() == text) {
                d.search = Search::new(h.queries(), Some(h.label()));
                return;
            }
            d.query = text.to_string();
            d.search = Search::new(Query::new(text).into_iter().collect(), None);
        }
    }

    /// The form's button that opens a PDF (on the tab row, one for every tab), and "窓を出す" when its window was
    /// closed. Laid out by the caller's layout (right to left on the tab row). Why a PDF did not open is `message`.
    pub fn open_button(&mut self, ui: &mut egui::Ui) {
        if self.doc.is_some() && !self.open && ui.button(i18n::tr("窓を出す")).on_hover_text(i18n::tr("閉じたデータシートの窓をもう一度出します")).clicked() {
            self.open = true;
        }
        let label = if self.doc.is_some() { "データシート (PDF) を替える…" } else { "データシート (PDF) を開く…" };
        if ui.button(i18n::tr(label)).on_hover_text(i18n::tr("手元のデータシート (PDF) を、別の窓に出します。日本語でも英語でも開けます。開いておくと、各タブの「PDFから選ぶ」で、窓の数字をクリックして欄に入れられます (ピン表は囲んで取り込めます)。PDF の窓に、PDF ファイルをドラッグしても開けます。ファイルはこのパソコンの中だけで読み、どこにも送りません")).clicked()
            && let Some(p) = rfd::FileDialog::new().set_title("データシート (PDF)").add_filter("PDF", &["pdf", "PDF"]).pick_file()
        {
            self.load(&p);
        }
    }

    /// Why the last PDF did not open (nothing when it did).
    pub fn message(&self, ui: &mut egui::Ui) {
        if !self.msg.is_empty() {
            ui.colored_label(crate::theme::error(), &self.msg);
        }
    }

    /// Opens a PDF dropped on the app. Returns true when a file was taken.
    pub fn take_dropped(&mut self, ctx: &egui::Context) -> bool {
        let path = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| Some(f.path().to_path_buf()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")))));
        match path {
            Some(p) => {
                self.load(&p);
                true
            }
            None => false,
        }
    }

    /// Draws the window (nothing when closed).
    pub fn window(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = true;
        let Some(doc) = self.doc.as_mut() else { return };
        // beside the form, which is opened at the left of the screen: the window starts at the right edge
        let at = egui::pos2((ctx.content_rect().right() - 660.0).max(0.0), 40.0);
        egui::Window::new(i18n::tr("データシート")).open(&mut open).default_pos(at).default_size([640.0, 760.0]).resizable(true).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
            doc.ui(ui);
        }));
        self.open = open;
        if !open && let Some(d) = self.doc.as_mut() {
            d.target = None;
            d.selecting = false;
            d.graph = None;
        }
        // the window that reads points off a graph: over the left panel, like the pin table's
        if let Some(d) = self.doc.as_mut()
            && let Some(g) = d.graph.as_mut()
        {
            let mut keep = true;
            let mut keep_open = true;
            egui::Window::new(i18n::tr("グラフから点を読む")).open(&mut keep_open).default_pos([8.0, 56.0]).default_size([crate::PANEL_WIDTH - 20.0, 760.0]).resizable(true).vscroll(true).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
                keep = g.ui(ui, d.page);
            }));
            if !keep || !keep_open {
                d.graph = None;
            }
        }
        // 「格子に目盛りを置く」・「凡例を読む」・a legend entry's curve
        if let Some(d) = self.doc.as_mut()
            && let Some(mut g) = d.graph.take()
        {
            if let Some(ask) = g.want_grid.take() {
                d.answer_grid(&mut g, &ask);
            }
            if std::mem::take(&mut g.want_legend) {
                d.answer_legend(&mut g);
            }
            if let Some(i) = g.want_legend_curve.take() {
                d.answer_legend_curve(&mut g, i);
            }
            if std::mem::take(&mut g.want_all) {
                d.answer_all(&mut g);
            }
            d.graph = Some(g);
        }
        // 「両端を指定」 and 「点を置いて合わせる」: the curve between two ends, a curve laid through points
        if let Some(d) = self.doc.as_mut() {
            if let Some((a, b)) = d.graph.as_mut().and_then(|g| g.want_between.take()) {
                let (path, doubtful) = d.trace_between_at(a, b);
                if let Some(g) = d.graph.as_mut() {
                    g.add_made(path, true, &doubtful);
                }
            }
            if let Some(knots) = d.graph.as_mut().and_then(|g| g.want_fit.take()) {
                let path = d.fit_through(&knots);
                if let Some(g) = d.graph.as_mut() {
                    g.add_made(path, false, &[]);
                }
            }
        }
        // 「名前で選ぶ」: the curve the typed label names
        if let Some(d) = self.doc.as_mut()
            && let Some((text, pale, plot)) = d.graph.as_mut().and_then(|g| g.want_label.take().map(|t| (t, g.pale, g.plot())))
        {
            let found = match plot {
                Some(plot) => d.curve_by_label(&text, plot, pale),
                None => Err(i18n::tr("先に横軸と縦軸の目盛りを 2 つずつ入れてください").to_string()),
            };
            if let Some(g) = d.graph.as_mut() {
                match found {
                    Ok((path, by)) => g.auto_trace(path, &by),
                    Err(e) => g.fail(e),
                }
            }
        }
        // the window that checks the pins read from the rectangle
        let current = &self.current_pins;
        if let Some(d) = self.doc.as_mut()
            && let Some(panel) = d.panel.as_mut()
        {
            let mut keep = true;
            let mut action = Action::None;
            // over the left panel (its parts list is not used while making a part), so the form's pin table and the data sheet stay
            // in sight to compare with
            egui::Window::new(i18n::tr("ピン表の取り込み")).open(&mut keep).default_pos([8.0, 56.0]).default_size([crate::PANEL_WIDTH - 20.0, 460.0]).resizable(true).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
                action = panel.ui(ui, current);
            }));
            match action {
                Action::Apply(mode) => {
                    let (num_col, name_col) = panel.columns();
                    d.pins_out = Some(PinImport { lines: panel.text.clone(), mode, page: panel.page, area: panel.area, num_col, name_col, from_drawing: panel.as_drawing });
                    d.panel = None;
                }
                Action::Cancel => d.panel = None,
                Action::None if !keep => d.panel = None,
                Action::None => {}
            }
        }
    }
}

/// The pins of a pin drawing in `area` (the first whose numbers run 1, 2, 3 …), for the table window.
fn drawing_pins(ds: &Datasheet, page: usize, area: Rect) -> Option<Vec<(String, String)>> {
    datasheet::pin_diagram::pins_in_drawings(ds.words(page), area).into_iter().find(|p| datasheet::draft::plausible_pins(p))
}

/// Part numbers (from the title and from the file name) and the kind of part.
fn candidates_of(ds: &Datasheet, path: &Path) -> Candidates {
    let mut names = ds.name_candidates();
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    for t in stem.split(['_', ' ', '(', ')', ',']).map(|t| t.trim_matches(|c: char| !c.is_ascii_alphanumeric())) {
        if looks_like_part_number(t) && !names.iter().any(|n| n.eq_ignore_ascii_case(t)) {
            names.push(t.to_string());
        }
    }
    Candidates { names, category: ds.category_hint() }
}

impl Opened {
    /// Reading a scanned PDF with the OCR: one page a frame with the progress and a button to stop; afterwards a note
    /// that the words were read off pictures. A PDF without text that is not being read offers to read it.
    fn ocr_ui(&mut self, ui: &mut egui::Ui) {
        let pages = self.ds.page_count();
        if let Some(p) = self.ocr_next {
            // the page shown first, then the rest in order
            let next = if !self.ds.ocr_done(self.page) { self.page } else { p };
            let _ = self.ds.words(next);
            let left = (0..pages).find(|&q| !self.ds.ocr_done(q));
            self.ocr_next = left;
            if left.is_none() {
                // the part names and the kind from the words now read
                self.candidates = candidates_of(&self.ds, &self.path);
            }
            let done = (0..pages).filter(|&q| self.ds.ocr_done(q)).count();
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(crate::theme::info(), i18n::trf!("画像の PDF なので、文字認識で文字を読み取っています… {done}/{pages} ページ"));
                if ui.button(i18n::tr("やめる")).on_hover_text(i18n::tr("読み取りをやめます。読み終えたページの文字はそのまま使えます")).clicked() {
                    self.ocr_next = None;
                    self.ds.set_ocr(false);
                }
            });
            ui.ctx().request_repaint();
        } else if self.ds.ocr_on() {
            ui.label(egui::RichText::new(i18n::tr("このPDFの文字は、Windows の文字認識でページの絵から読みました。読み違いがあるので、入れた値は絵と見比べてください")).small().color(crate::theme::warn()));
        } else if !self.ds.has_text(self.page) && datasheet::ocr::max_side().is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(i18n::tr("このページには文字がありません (画像の PDF)")).small());
                if ui.button(i18n::tr("文字を読み取る (OCR)")).on_hover_text(i18n::tr("Windows の文字認識で、文字の無いページの絵から文字を読みます (1 ページ 1 秒ほど)。読めた文字で検索・表の読み取り・下書きが使えます")).clicked() {
                    self.ds.set_ocr(true);
                    self.ocr_next = Some(0);
                }
            });
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let pages = self.ds.page_count();
        let (pw, _) = self.ds.page_size(self.page).unwrap_or((595.0, 842.0));
        if std::mem::take(&mut self.fit) {
            self.zoom = ((ui.available_width() - 24.0) / pw).clamp(ZOOM_MIN, ZOOM_MAX);
        }
        if (self.target.is_some() || self.selecting || self.hole_cut || self.cut_view.is_some() || self.graph.as_ref().is_some_and(|g| g.mode.is_some())) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.target = None;
            self.selecting = false;
            self.hole_cut = false;
            self.cut_view = None;
            if let Some(g) = self.graph.as_mut() {
                g.mode = None;
            }
        }
        self.ocr_ui(ui);
        ui.horizontal_wrapped(|ui| {
            if crate::widgets::unless(ui, (!(self.page > 0)).then_some("最初のページです"), egui::Button::new("◀")).on_hover_text(i18n::tr("前のページ")).clicked() {
                self.page -= 1;
            }
            let mut shown = self.page + 1;
            if ui.add(egui::DragValue::new(&mut shown).range(1..=pages).suffix(i18n::trf!(" / {pages} ページ"))).on_hover_text(i18n::tr("ページ番号。ドラッグか、数字を入れて切り替えます")).changed() {
                self.page = shown - 1;
            }
            if crate::widgets::unless(ui, (!(self.page + 1 < pages)).then_some("最後のページです"), egui::Button::new("▶")).on_hover_text(i18n::tr("次のページ")).clicked() {
                self.page += 1;
            }
            ui.separator();
            if ui.button(i18n::tr("－")).on_hover_text(i18n::tr("小さくする (Ctrl + マウスホイールでも変えられます)")).clicked() {
                self.zoom = (self.zoom / 1.25).max(ZOOM_MIN);
            }
            ui.label(format!("{:.0}%", self.zoom * 100.0));
            if ui.button(i18n::tr("＋")).on_hover_text(i18n::tr("大きくする (Ctrl + マウスホイールでも変えられます)")).clicked() {
                self.zoom = (self.zoom * 1.25).min(ZOOM_MAX);
            }
            if ui.button(i18n::tr("幅に合わせる")).on_hover_text(i18n::tr("窓の幅にページの幅を合わせます")).clicked() {
                self.fit = true;
            }
            ui.small(&self.name);
        });
        if let Some(t) = self.target {
            ui.horizontal(|ui| {
                ui.colored_label(crate::theme::info(), t.ask());
                if ui.button(i18n::tr("やめる")).on_hover_text(i18n::tr("選ぶのをやめます (Esc キーでも)")).clicked() {
                    self.target = None;
                }
            });
        }
        if let Some(view) = self.cut_view {
            ui.horizontal(|ui| {
                ui.colored_label(crate::theme::info(), i18n::trf!("外形図の「{}」を、下のページでドラッグして囲んでください (寸法の数字と線が入るように)", i18n::tr(view.label())));
                if ui.button(i18n::tr("やめる")).on_hover_text(i18n::tr("囲むのをやめます (Esc キーでも)")).clicked() {
                    self.cut_view = None;
                }
            });
        }
        if self.hole_cut {
            ui.horizontal(|ui| {
                ui.colored_label(crate::theme::info(), i18n::tr("穴の図 (PC Hole Layout・取付穴寸法図) を、下のページでドラッグして囲んでください (穴と寸法の数字が入り、ほかの図が入らないように)"));
                if ui.button(i18n::tr("やめる")).on_hover_text(i18n::tr("囲むのをやめます (Esc キーでも)")).clicked() {
                    self.hole_cut = false;
                }
            });
        }
        if self.selecting {
            ui.horizontal(|ui| {
                ui.colored_label(crate::theme::info(), i18n::tr("ピン表を、下のページでドラッグして囲んでください (番号と名前の列が入るように)"));
                if ui.button(i18n::tr("やめる")).on_hover_text(i18n::tr("囲むのをやめます (Esc キーでも)")).clicked() {
                    self.selecting = false;
                }
            });
        }
        self.search_ui(ui);
        ui.separator();
        let ctx = ui.ctx().clone();
        let mut scroll = egui::ScrollArea::both().auto_shrink([false, false]);
        if let Some(r) = self.jump.take() {
            // centred, but never past its top left corner (a whole graph taller than the window, or the window's size
            // not known yet in the frame it opens)
            let centre = Vec2::new(r.x0 + r.x1, r.y0 + r.y1) * 0.5 * self.zoom;
            let corner = Vec2::new(r.x0, r.y0) * self.zoom;
            scroll = scroll.scroll_offset((centre - self.viewport * 0.5).min(corner).max(Vec2::ZERO));
        }
        let area = scroll.show(ui, |ui| self.page_image(ui, &ctx));
        self.viewport = area.inner_rect.size();
        // Ctrl + wheel (or a pinch) zooms, only while the pointer is over the page
        if area.inner_rect.contains(ctx.input(|i| i.pointer.hover_pos()).unwrap_or_default()) {
            let z = ctx.input(|i| i.zoom_delta());
            if z != 1.0 {
                self.zoom = (self.zoom * z).clamp(ZOOM_MIN, ZOOM_MAX);
            }
        }
    }

    fn page_image(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some((w, h)) = self.ds.page_size(self.page) else { return };
        let size = Vec2::new(w, h) * self.zoom;
        let ppp = ctx.pixels_per_point();
        let key = ((self.zoom * ppp) * 100.0).round() as u32;
        if self.texture.as_ref().is_none_or(|t| t.page != self.page || t.key != key) {
            let scale = (self.zoom * ppp).min(MAX_TEXTURE_PX / w.max(h));
            match self.ds.render(self.page, scale) {
                Ok(img) => {
                    let color = egui::ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.rgba);
                    let handle = ctx.load_texture("datasheet_page", color, egui::TextureOptions::LINEAR);
                    self.texture = Some(Drawn { handle, page: self.page, key });
                }
                Err(e) => {
                    self.texture = None;
                    ui.colored_label(crate::theme::error(), e);
                    return;
                }
            }
        }
        let Some(tex_id) = self.texture.as_ref().map(|t| t.handle.id()) else { return };
        let sense = if self.selecting || self.hole_cut || self.cut_view.is_some() { egui::Sense::click_and_drag() } else { egui::Sense::click() };
        let page_size = (w, h);
        let resp = ui.add(egui::Image::new((tex_id, size)).sense(sense));
        let origin = resp.rect.min;
        let zoom = self.zoom;
        let on_screen = |r: &Rect| egui::Rect::from_min_max(origin + Vec2::new(r.x0 - 1.0, r.y0) * zoom, origin + Vec2::new(r.x1 + 1.0, r.y1) * zoom);
        if let Some(s) = &self.search {
            for (i, h) in s.hits.iter().enumerate().filter(|(_, h)| h.page == self.page) {
                let r = on_screen(&h.rect);
                if s.current == Some(i) {
                    ui.painter().rect_filled(r, 2.0, egui::Color32::from_rgba_unmultiplied(255, 140, 0, 110));
                    ui.painter().rect_stroke(r.expand(1.0), 2.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(230, 90, 0)), egui::StrokeKind::Outside);
                } else {
                    ui.painter().rect_filled(r, 2.0, egui::Color32::from_rgba_unmultiplied(255, 230, 0, 100));
                }
            }
        }
        // cutting out the pin table or an outline drawing: a rectangle is dragged over it
        if self.selecting || self.hole_cut || self.cut_view.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            if resp.drag_started() {
                // where the button went down, not where the pointer is when egui notices the drag
                self.drag_from = ui.input(|i| i.pointer.press_origin());
            }
            if let (Some(from), Some(to)) = (self.drag_from, resp.interact_pointer_pos()) {
                let r = egui::Rect::from_two_pos(from, to);
                ui.painter().rect_filled(r, 0.0, egui::Color32::from_rgba_unmultiplied(70, 150, 255, 50));
                ui.painter().rect_stroke(r, 0.0, egui::Stroke::new(1.5, crate::theme::info()), egui::StrokeKind::Inside);
                if resp.drag_stopped() {
                    let (a, b) = ((r.min - origin) / zoom, (r.max - origin) / zoom);
                    // a click or a speck is not a table
                    if b.x - a.x > 20.0 && b.y - a.y > 10.0 {
                        let area = Rect { x0: a.x, y0: a.y, x1: b.x, y1: b.y };
                        if let Some(view) = self.cut_view.take() {
                            self.drawing_out = cut_drawing(&self.ds, self.page, area, view);
                        } else if std::mem::take(&mut self.hole_cut) {
                            self.holes_out = Some(HolesRead { page: self.page, area, layout: self.ds.hole_layout(self.page, area, None) });
                        } else {
                            self.panel = Some(TablePanel::new(self.page, area, self.ds.table_in(self.page, area)).with_drawing(drawing_pins(&self.ds, self.page, area)));
                            self.selecting = false;
                        }
                    }
                    self.drag_from = None;
                }
            }
            if resp.drag_stopped() {
                self.drag_from = None;
            }
        }
        // picking points: the curve nearest to the pointer in its column (within 6 points) is where the point goes
        let snapped = match (self.graph.as_ref().filter(|g| g.page == self.page).and_then(|g| g.mode), resp.hover_pos()) {
            (Some(Mode::Points), Some(pos)) if self.graph.as_ref().is_some_and(|g| g.snap) => {
                let p = (pos - origin) / zoom;
                self.curve_near(p.x, p.y)
            }
            (Some(Mode::Trace | Mode::Between | Mode::Through), Some(pos)) => {
                let p = (pos - origin) / zoom;
                self.curve_near(p.x, p.y)
            }
            _ => None,
        };
        // following a curve: a click traces the curve under the pointer (before the reader is borrowed below)
        let traced = match (self.graph.as_ref().filter(|g| g.page == self.page).and_then(|g| g.mode), resp.hover_pos()) {
            (Some(Mode::Trace), Some(pos)) if resp.clicked() => {
                let p = (pos - origin) / zoom;
                // a candidate curve near the click is taken as found (whole, with its joined pieces)
                match self.graph.as_mut().and_then(|g| g.take_candidate((p.x, p.y))) {
                    Some(path) => Some((None, path)),
                    None => {
                        let (t, path) = self.trace_at(p.x, p.y);
                        Some((Some(t), path))
                    }
                }
            }
            _ => None,
        };
        // reading a graph: the ticks and points are drawn; a click adds a tick (on a label: its number) or a point
        if let Some(g) = self.graph.as_mut()
            && g.page == self.page
        {
            g.paint(ui.painter(), |x, y| origin + Vec2::new(x, y) * zoom, page_size);
            if let (Some(mode), Some(pos)) = (g.mode, resp.hover_pos()) {
                let mut p = (pos - origin) / zoom;
                if let Some(y) = snapped {
                    p.y = y;
                    let c = origin + p * zoom;
                    ui.painter().line_segment([c - Vec2::new(8.0, 0.0), c + Vec2::new(8.0, 0.0)], egui::Stroke::new(1.5, egui::Color32::from_rgb(230, 40, 40)));
                }
                let label = if matches!(mode, Mode::Points | Mode::Trace | Mode::Between | Mode::Through) {
                    None
                } else {
                    self.ds.words(self.page).iter().find(|w| w.rect.x0 - 1.0 <= p.x && p.x <= w.rect.x1 + 1.0 && w.rect.y0 <= p.y && p.y <= w.rect.y1).and_then(|w| {
                        let (token, x0, x1) = w.token_span_at(p.x)?;
                        datasheet::graph::tick_value(token)?;
                        // the label's own centre is the tick (several labels may be read as one word)
                        let r = Rect { x0, x1, ..w.rect };
                        Some((token.to_string(), ((x0 + x1) / 2.0, (r.y0 + r.y1) / 2.0), r))
                    })
                };
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                let tip = match (&label, mode) {
                    (Some((t, _, r)), _) => {
                        ui.painter().rect_stroke(on_screen(r).expand(1.0), 2.0, egui::Stroke::new(1.5, crate::theme::info()), egui::StrokeKind::Outside);
                        format!("目盛り {t}")
                    }
                    (None, Mode::Points | Mode::Trace | Mode::Between | Mode::Through) => match g.value_at((p.x, p.y)) {
                        Some((a, b)) => format!("({}, {}){}", super::graph_reader::short(a), super::graph_reader::short(b), if snapped.is_some() { "  曲線に合わせました" } else { "" }),
                        None => "先に横軸と縦軸の目盛りを 2 つずつ入れてください".into(),
                    },
                    (None, _) => "ここを目盛りにします (値はあとで入れます)".into(),
                };
                resp.clone().on_hover_text(tip);
                if let Some((t, path)) = traced {
                    match t {
                        Some(t) => g.add_traced(&t, path),
                        None => g.add_trace(path),
                    }
                } else if resp.clicked() {
                    g.click((p.x, p.y), label.as_ref().map(|(t, c, _)| (t.as_str(), *c)));
                }
            }
        }
        // waiting for a word: the one under the pointer is framed, and a click takes it
        if let Some(target) = self.target
            && let Some(pos) = resp.hover_pos()
        {
            let p = (pos - origin) / zoom;
            let under = self.ds.words(self.page).iter().find(|w| w.rect.x0 - 1.0 <= p.x && p.x <= w.rect.x1 + 1.0 && w.rect.y0 <= p.y && p.y <= w.rect.y1);
            if let Some(word) = under
                && let Some(token) = word.token_at(p.x)
            {
                ui.painter().rect_stroke(on_screen(&word.rect).expand(1.0), 2.0, egui::Stroke::new(1.5, crate::theme::info()), egui::StrokeKind::Outside);
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                resp.clone().on_hover_text(format!("→ {token}"));
                if resp.clicked() {
                    // a unit on the page after the number ("0.65" then "mm"), when the number ends its word
                    let unit_after = if word.text.ends_with(token) { self.ds.unit_after(self.page, word) } else { None };
                    self.picked = Some(Picked { target, text: token.to_string(), unit_after, page: self.page });
                    self.target = None;
                }
            } else {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
        }
    }

    /// The page drawn at 4 pixels per point for finding curves (`snap`), drawn again for another page.
    fn snap_page(&mut self, page: usize) -> Option<(&datasheet::PageImage, f32)> {
        if self.snap.as_ref().is_none_or(|s| s.0 != page) {
            let img = self.ds.render(page, 4.0).ok()?;
            let k = img.width as f32 / self.ds.page_size(page)?.0;
            self.snap = Some((page, img, k));
        }
        self.snap.as_ref().map(|s| (&s.1, s.2))
    }

    /// 「格子に目盛りを置く」: the figure (by its number, else the graph's area, else the whole page shown), its plot's
    /// frame, and the ticks the values make on its grid (`datasheet::plot_read`); the page goes to the figure.
    fn answer_grid(&mut self, g: &mut GraphReader, ask: &super::graph_reader::GridAsk) {
        // no values given: the numbers printed at the figure, moved onto the grid
        if ask.xs.is_empty() && ask.ys.is_empty() {
            let page = self.page;
            let figures = self.figures.get_or_insert_with(|| self.ds.figures());
            let f = if ask.fig.is_empty() {
                let on: Vec<&datasheet::figures::Figure> = figures.iter().filter(|f| f.page == page).collect();
                match ask.area.filter(|_| g.page == page) {
                    Some(a) => on.into_iter().find(|f| f.area == a),
                    None if on.len() == 1 => Some(on[0]),
                    None => None,
                }
            } else {
                datasheet::plot_read::figure(figures, &ask.fig)
            };
            let Some(f) = f.cloned() else {
                return g.fail(i18n::tr("どの図か決められません。図の番号 (「Figure 33.」なら 33) を入れてください").to_string());
            };
            let Some(a) = self.ds.figure_axes(&f) else {
                return g.fail(i18n::tr("図のまわりに目盛りの数字が見つかりません。格子の線に印刷された値を、横と縦の欄に書いてください").to_string());
            };
            let (a, moved) = self.ds.axes_on_grid(&f, a);
            if g.page != f.page {
                let kept = std::mem::replace(g, GraphReader::new(f.page, None));
                g.take_target(kept);
            }
            self.page = f.page;
            self.jump = Some(f.area);
            g.set_axes(&a);
            g.note_moved(moved);
            return;
        }
        let found = if ask.fig.is_empty() {
            let (w, h) = self.ds.page_size(self.page).unwrap_or((595.0, 842.0));
            Ok((self.page, ask.area.filter(|_| g.page == self.page).unwrap_or(Rect { x0: 0.0, y0: 0.0, x1: w, y1: h })))
        } else {
            let figures = self.figures.get_or_insert_with(|| self.ds.figures());
            datasheet::plot_read::figure(figures, &ask.fig).map(|f| (f.page, self.ds.whole_figure(f).area)).ok_or_else(|| i18n::trf!("「Figure {}.」の見出しが見つかりません。図の番号を確かめてください (見出しが文字でない PDF では、ページを出して番号を空にします)", ask.fig))
        };
        let answer = found.and_then(|(page, area)| {
            let (img, k) = self.snap_page(page).ok_or_else(|| i18n::tr("ページを描けませんでした").to_string())?;
            let frame = datasheet::plot_read::plot_frame(img, k, area).ok_or_else(|| i18n::tr("図の枠 (上下と左右の線で囲んだ四角) が見つかりません。枠の無い図には使えないので、目盛りの線をクリックして値を入れてください").to_string())?;
            let axis = |spec: &str, log: bool, across: bool| -> Result<Option<Vec<datasheet::graph::Tick>>, String> {
                if spec.is_empty() {
                    return Ok(None);
                }
                let lines = datasheet::plot_read::frame_lines(img, k, frame, across);
                datasheet::plot_read::grid_ticks(&lines, spec, log, across).map(Some).map_err(|e| format!("{}: {e}", if across { i18n::tr("横軸") } else { i18n::tr("縦軸") }))
            };
            Ok((page, area, frame, axis(&ask.xs, ask.xlog, true)?, axis(&ask.ys, ask.ylog, false)?))
        });
        match answer {
            Ok((page, area, frame, x, y)) => {
                self.page = page;
                self.jump = Some(area);
                g.set_grid(page, frame, x, y);
            }
            Err(e) => g.fail(e),
        }
    }

    /// 「凡例を読む」: the legend's entries in the plot's frame, with the names the figure draws read by the OCR (at two
    /// sizes: each misses some small names).
    fn answer_legend(&mut self, g: &mut GraphReader) {
        let Some(frame) = g.plot() else { return };
        let page = g.page;
        let mut words = self.ds.words(page).to_vec();
        for w in self.ds.drawn_words_at(page, frame, 4.0).into_iter().chain(self.ds.drawn_words_at(page, frame, 8.0)) {
            let (cx, cy) = ((w.rect.x0 + w.rect.x1) / 2.0, (w.rect.y0 + w.rect.y1) / 2.0);
            if !words.iter().any(|o| o.rect.x0 <= cx && cx <= o.rect.x1 && o.rect.y0 <= cy && cy <= o.rect.y1) {
                words.push(w);
            }
        }
        let Some((img, k)) = self.snap_page(page) else { return };
        g.set_legend(datasheet::plot_read::legend(img, k, &words, frame));
    }

    /// 「全部の曲線を読む」: every curve of the plot read whole (`datasheet::plot_curves::read_plot_lines`: the page's own
    /// lines where it draws its curves so) on the axes typed,
    /// shown as candidates with their names. The plot's frame: the one the grid was found in, else found in the
    /// figure's area (or around the ticks), else the box of the ticks.
    fn answer_all(&mut self, g: &mut GraphReader) {
        let (Some(ticks), Some(axes)) = (g.plot(), g.read_axes()) else { return };
        let page = g.page;
        let area = g.area.unwrap_or(Rect { x0: ticks.x0 - 30.0, y0: ticks.y0 - 30.0, x1: ticks.x1 + 30.0, y1: ticks.y1 + 30.0 });
        let given = g.plot().filter(|_| g.has_frame());
        let words = self.ds.words(page).to_vec();
        // (where the page draws its curves as lines, those exactly: the lines of the whole page, kept to the frame there)
        let lines = self.ds.vector_curves(page, Rect { x0: 0.0, y0: 0.0, x1: f32::MAX, y1: f32::MAX });
        let Some((img, k)) = self.snap_page(page) else { return };
        let frame = given.or_else(|| datasheet::plot_read::plot_frame(img, k, area)).unwrap_or(ticks);
        g.show_plot(datasheet::plot_curves::read_plot_lines(img, k, frame, &words, Some(&axes), datasheet::graph::Colour::Any, &lines));
    }

    /// A legend entry's curve read across the plot (`datasheet::plot_read::legend_curve`), its points taken.
    fn answer_legend_curve(&mut self, g: &mut GraphReader, i: usize) {
        let (Some(frame), Some(name)) = (g.plot(), g.legend_name(i)) else { return };
        let entries = g.legend().to_vec();
        let mut skip: Vec<Rect> = self.ds.words(g.page).iter().map(|w| w.rect).collect();
        skip.extend(entries.iter().map(|e| Rect { x0: e.rect.x0 - 1.0, y0: e.rect.y0 - 1.0, x1: e.rect.x1 + 1.0, y1: e.rect.y1 + 1.0 }));
        let Some((img, k)) = self.snap_page(g.page) else { return };
        let path = datasheet::plot_read::legend_curve(img, k, frame, &skip, &entries, i);
        if path.len() < 2 {
            g.fail(i18n::trf!("「{}」の色の曲線が見つかりません (ほかの曲線の下に隠れているかもしれません)。曲線を直接クリックしてください", name));
        } else {
            g.auto_trace(path, &name);
        }
    }

    /// The centre of the curve nearest to page point (x, y) in its column, within 6 points (`datasheet::graph::
    /// curve_crossings` on the page drawn at 4 pixels per point; the words on the page are not curves).
    fn curve_near(&mut self, x: f32, y: f32) -> Option<f32> {
        if self.snap.as_ref().is_none_or(|s| s.0 != self.page) {
            let img = self.ds.render(self.page, 4.0).ok()?;
            let k = img.width as f32 / self.ds.page_size(self.page)?.0;
            self.snap = Some((self.page, img, k));
        }
        let (_, img, k) = self.snap.as_ref()?;
        let skip: Vec<Rect> = self.ds.words(self.page).iter().map(|w| w.rect).collect();
        datasheet::graph::curve_crossings(img, *k, x, y - 6.0, y + 6.0, &skip).into_iter().min_by(|a, b| (a - y).abs().total_cmp(&(b - y).abs()))
    }

    /// The curve the field `dest` wants on the graph with axes `a` on the page shown (`datasheet::pick`, on the same
    /// picture as [`Self::curve_near`]).
    fn pick_curve(&mut self, a: &datasheet::axes::ReadAxes, dest: Dest) -> datasheet::pick::Pick {
        self.pick_curve_on(self.page, a, dest)
    }

    /// [`Self::pick_curve`] on the graph of page `page`.
    fn pick_curve_on(&mut self, page: usize, a: &datasheet::axes::ReadAxes, dest: Dest) -> datasheet::pick::Pick {
        if self.snap.as_ref().is_none_or(|s| s.0 != page) {
            let Ok(img) = self.ds.render(page, 4.0) else { return datasheet::pick::Pick::None };
            let Some(k) = self.ds.page_size(page).map(|s| img.width as f32 / s.0) else { return datasheet::pick::Pick::None };
            self.snap = Some((page, img, k));
        }
        // the table's conditions for that quantity name the curve wanted among several ("IL = 500mA", 候補 Q15)
        let want = self.ds.curve_conditions(dest.curve());
        // the labels of a graph that is a picture, read by the OCR (LM317's "CADJ = 0")
        let words = datasheet::pick::words_with_drawn_labels(&self.ds, page, a);
        let Some((_, img, k)) = self.snap.as_ref() else { return datasheet::pick::Pick::None };
        datasheet::pick::pick_with(img, *k, &words, a, dest.curve(), dest.label_names(), &want)
    }

    /// The page's picture for following curves (the same as [`Self::curve_near`] reads), and the colour a curve at page
    /// point `at` is read in: with 「薄い線」 the colour of the line nearest to it, else any ink.
    fn curve_picture(&mut self, at: (f32, f32)) -> Option<(&datasheet::PageImage, f32, datasheet::graph::Colour)> {
        if self.snap.as_ref().is_none_or(|s| s.0 != self.page) {
            let img = self.ds.render(self.page, 4.0).ok()?;
            let k = self.ds.page_size(self.page).map(|s| img.width as f32 / s.0)?;
            self.snap = Some((self.page, img, k));
        }
        let pale = self.graph.as_ref().is_some_and(|g| g.pale);
        let (_, img, k) = self.snap.as_ref()?;
        let colour = if pale { datasheet::graph::Colour::Near(datasheet::graph::colour_near(img, *k, at)?) } else { datasheet::graph::Colour::Any };
        Some((img, *k, colour))
    }

    /// The curve under page point (x, y) followed to its ends (`datasheet::graph::trace_curve_report` on the same
    /// picture as [`Self::curve_near`]), and the line whose points are taken: with 「インクに合わせる」 the trace laid on the
    /// ink as one smooth curve (`fit_trace`).
    fn trace_at(&mut self, x: f32, y: f32) -> (datasheet::graph::Trace, Vec<(f32, f32)>) {
        let fit = self.graph.as_ref().is_some_and(|g| g.fit);
        let skip: Vec<Rect> = self.ds.words(self.page).iter().map(|w| w.rect).collect();
        let Some((img, k, colour)) = self.curve_picture((x, y)) else { return Default::default() };
        let t = datasheet::graph::trace_curve_report(img, k, (x, y), &skip, colour);
        let path = if fit && t.path.len() > 2 { datasheet::graph::fit_trace(img, k, &t.path, colour) } else { t.path.clone() };
        (t, path)
    }

    /// The curve between two ends clicked (`datasheet::graph::trace_between`), laid on the ink with 「インクに合わせる」;
    /// empty when the traces from the two ends do not meet.
    fn trace_between_at(&mut self, a: (f32, f32), b: (f32, f32)) -> (Vec<(f32, f32)>, Vec<Vec<(f32, f32)>>) {
        let fit = self.graph.as_ref().is_some_and(|g| g.fit);
        let skip: Vec<Rect> = self.ds.words(self.page).iter().map(|w| w.rect).collect();
        let Some((img, k, colour)) = self.curve_picture(a) else { return (vec![], vec![]) };
        let t = datasheet::graph::trace_between(img, k, a, b, &skip, colour);
        let path = if fit && t.path.len() > 2 { datasheet::graph::fit_trace(img, k, &t.path, colour) } else { t.path };
        (path, t.doubtful)
    }

    /// A smooth curve through points placed on a curve, laid on its ink (`datasheet::graph::fit_curve`; each point
    /// goes to the nearest line within 4 points). Empty when the first point has no line near.
    fn fit_through(&mut self, knots: &[(f32, f32)]) -> Vec<(f32, f32)> {
        let Some(&first) = knots.first() else { return vec![] };
        let Some((img, k, colour)) = self.curve_picture(first) else { return vec![] };
        // no ink near the first point: nothing to lay the curve on
        if datasheet::graph::curve_crossings_of(img, k, first.0, first.1 - 4.0, first.1 + 4.0, &[], colour).is_empty()
            && datasheet::graph::curve_crossings_row(img, k, first.1, first.0 - 4.0, first.0 + 4.0, &[]).is_empty()
        {
            return vec![];
        }
        datasheet::graph::fit_curve(img, k, knots, colour, 4.0)
    }

    /// The curve of the plot `plot` that the label `text` names (`datasheet::pick::by_label`, on the same picture as
    /// [`Self::curve_near`]); when the page's text has no such label, with the words the figure draws, read by the OCR
    /// (BT136's "(1)" … "(3)" are lines).
    fn curve_by_label(&mut self, text: &str, plot: Rect, pale: bool) -> Result<(Vec<(f32, f32)>, String), String> {
        if self.snap.as_ref().is_none_or(|s| s.0 != self.page) {
            let img = self.ds.render(self.page, 4.0)?;
            let k = img.width as f32 / self.ds.page_size(self.page).map_or(1.0, |s| s.0);
            self.snap = Some((self.page, img, k));
        }
        let Some((_, img, k)) = self.snap.as_ref() else { return Err(String::new()) };
        let words = self.ds.words(self.page).to_vec();
        match datasheet::pick::by_label(img, *k, &words, plot, text, pale) {
            Ok(found) => Ok(found),
            Err(first) => {
                let around = Rect { x0: plot.x0 - 80.0, y0: plot.y0 - 60.0, x1: plot.x1 + 200.0, y1: plot.y1 + 160.0 };
                let mut more = words;
                more.extend(self.ds.drawn_words_at(self.page, around, 4.0));
                datasheet::pick::by_label(img, *k, &more, plot, text, pale).map_err(|_| first)
            }
        }
    }

    /// The reading guide (Q10): one step at a time, what to look at and why, and its heading searched in this PDF.
    fn guide_ui(&mut self, ui: &mut egui::Ui) {
        let Some(k) = self.guide else { return };
        let steps = crate::ds_reading::STEPS;
        let step = &steps[k.min(steps.len() - 1)];
        let mut go: Option<usize> = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.strong(i18n::tr(step.title));
                ui.small(format!("{}/{}", k + 1, steps.len()));
            });
            ui.label(crate::learn::spaced(step.detail));
            ui.small(i18n::tr("見るところ:"));
            for c in step.checks {
                ui.small(i18n::trf!("・{}", i18n::tr_dyn(c)));
            }
            ui.horizontal(|ui| {
                if crate::widgets::unless(ui, (k == 0).then_some("いまが最初の手順です"), egui::Button::new(i18n::tr("◀ 前へ"))).on_hover_text(i18n::tr("前の手順")).clicked() {
                    go = Some(k - 1);
                }
                if ui.button(i18n::tr("このページを探す")).on_hover_text(i18n::tr("この手順の見出しを、データシートの全ページから探して、そのページを出します (英語・日本語の見出し)")).clicked() {
                    go = Some(k);
                }
                if crate::widgets::unless(ui, (k + 1 >= steps.len()).then_some("いまが最後の手順です"), egui::Button::new(i18n::tr("次へ ▶"))).on_hover_text(i18n::tr("次の手順に進み、その見出しを探します")).clicked() {
                    go = Some(k + 1);
                }
                if ui.small_button(i18n::tr("閉じる")).on_hover_text(i18n::tr("読み方の案内を閉じます")).clicked() {
                    self.guide = None;
                }
            });
        });
        if let Some(n) = go {
            self.guide = Some(n);
            let s = &steps[n];
            self.search = Search::new(s.terms.iter().filter_map(|t| Query::new(t)).collect(), Some(s.title));
        }
    }

    /// The search box, the heading buttons, the hit counter and the list of hits.
    fn search_ui(&mut self, ui: &mut egui::Ui) {
        let pages = self.ds.page_count();
        let mut start = false;
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text(i18n::tr("検索 (例: SOIC、pin 1)")).desired_width(200.0));
            // Enter in a one-line box takes the focus away
            start |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            r.on_hover_text(i18n::tr("データシートの中の文字を探します。大文字・小文字、全角・半角は区別しません。空白で区切ると、続いて並ぶ語を探します (例: pin 1)。Enter で探します"));
            if ui.button(i18n::tr("探す")).on_hover_text(i18n::tr("入れた文字を、全ページから探します。見つかった所は黄色の枠で示します")).clicked() {
                start = true;
            }
            if self.search.is_some() && ui.button(i18n::tr("消す")).on_hover_text(i18n::tr("検索の結果と枠を消します")).clicked() {
                self.search = None;
            }
            ui.menu_button(i18n::tr("見出しへ"), |ui| {
                for h in HEADINGS {
                    if ui.button(h.label()).on_hover_text(i18n::trf!("{} (英語・日本語の見出しを探します)", h.help())).clicked() {
                        self.search = Search::new(h.queries(), Some(h.label()));
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(i18n::tr("ピン配置・外形寸法・絶対最大定格などの見出しのあるページへ飛びます"));
        });
        if start {
            self.search = Search::new(Query::new(&self.query).into_iter().collect(), None);
        }
        // what to do with the page: read its pin table, its graph, or be shown how to read it
        let guide_open = self.guide.is_some();
        let lit = if self.selecting { Some(0) } else if self.graph.is_some() { Some(1) } else { guide_open.then_some(2) };
        let bar = crate::widgets::segment_bar(ui, &[("ピン表を囲む", None), ("グラフから点を読む", None), ("読み方の案内", None)], lit);
        if bar[0].clone().on_hover_text(i18n::tr("ページの上でピン表をドラッグで囲むと、番号と名前を読み取ります。読み取った内容は確認して、ピン表に入れます")).clicked() {
            self.selecting = true;
            self.target = None;
            self.graph = None;
        }
        // (a press while a graph is being read would throw its points away)
        if bar[1].clone().on_hover_text(i18n::tr("いま出ているページのグラフで、軸の目盛りを 2 つずつクリックしてから曲線の上をクリックすると、点の値を読みます。読んだ点は写したり、部品作成フォームの欄に入れたりできます")).clicked() && self.graph.is_none() {
            self.target = None;
            self.selecting = false;
            self.graph = Some(GraphReader::new(self.page, None));
        }
        if bar[2]
            .clone()
            .on_hover_text(i18n::tr("データシートを、どの順に・どこを読めばよいかを、8 つの手順で案内します (絶対最大定格、推奨動作条件、min・typ・max と条件、グラフ …)。手順ごとに、このデータシートのその見出しのページへ飛びます"))
            .clicked()
        {
            self.guide = if guide_open { None } else { Some(0) };
            if !guide_open {
                let s = &crate::ds_reading::STEPS[0];
                self.search = Search::new(s.terms.iter().filter_map(|t| Query::new(t)).collect(), Some(s.title));
            }
        }
        self.guide_ui(ui);
        // a few pages per frame
        let mut picked = None;
        if let Some(s) = self.search.as_mut() {
            let t = Instant::now();
            while s.next_page < pages && t.elapsed() < SEARCH_BUDGET && s.hits.len() < MAX_HITS {
                s.any_text |= !self.ds.words(s.next_page).is_empty();
                let found = self.ds.search_page_any(s.next_page, &s.queries);
                s.hits.extend(found);
                s.next_page += 1;
            }
            let working = s.next_page < pages && s.hits.len() < MAX_HITS;
            // go to the first hit that is not a row of a table of contents, or to the first one when all are
            if s.current.is_none() {
                picked = s.hits.iter().position(|h| !h.in_contents).or(if working || s.hits.is_empty() { None } else { Some(0) });
            }
            let mut note = if working {
                ui.ctx().request_repaint();
                format!("探しています… {}/{} ページ", s.next_page, pages)
            } else if s.hits.is_empty() && !s.any_text {
                "このPDFには検索できる文字がありません (画像のPDFかもしれません)。上の「文字を読み取る (OCR)」で読めます。読めないときは絵を見て探してください".to_string()
            } else if s.hits.is_empty() {
                "見つかりませんでした。別の書き方 (略さない・省く) で探してみてください".to_string()
            } else if s.hits.len() >= MAX_HITS {
                format!("{MAX_HITS} 件以上あります。もっと長い語で絞ってください")
            } else {
                format!("{} 件", s.hits.len())
            };
            if let Some(title) = s.title {
                note = format!("「{title}」の見出し: {note}");
            }
            if !s.hits.is_empty() {
                let n = s.hits.len();
                ui.horizontal(|ui| {
                    if ui.small_button("◀").on_hover_text(i18n::tr("前の見つかった所")).clicked() {
                        picked = Some(s.current.map_or(n - 1, |c| (c + n - 1) % n));
                    }
                    if ui.small_button("▶").on_hover_text(i18n::tr("次の見つかった所")).clicked() {
                        picked = Some(s.current.map_or(0, |c| (c + 1) % n));
                    }
                    if let Some(c) = s.current {
                        note = format!("{}/{}  {note}", c + 1, n);
                    }
                    ui.small(note);
                });
                egui::ScrollArea::vertical().id_salt("datasheet_hits").max_height(110.0).auto_shrink([false, true]).show(ui, |ui| {
                    for (i, h) in s.hits.iter().enumerate() {
                        let text = format!("p.{}  {}{}", h.page + 1, if h.in_contents { "[目次] " } else { "" }, h.context);
                        if ui.selectable_label(s.current == Some(i), text).on_hover_text(i18n::tr("クリックで、そのページのその場所へ移ります")).clicked() {
                            picked = Some(i);
                        }
                    }
                });
            } else {
                ui.small(note);
            }
        }
        if let Some(i) = picked
            && let Some(s) = self.search.as_mut()
            && let Some(h) = s.hits.get(i)
        {
            s.current = Some(i);
            self.page = h.page;
            self.jump = Some(s.focus.get(i).copied().unwrap_or(h.rect));
        }
    }
}

/// The picture of `area` (PDF points) of a page, drawn sharp enough to read the dimensions (about 1600 pixels across, 2 to 6 pixels a point).
fn cut_drawing(ds: &Datasheet, page: usize, area: Rect, view: super::solidcraft::View) -> Option<super::solidcraft::Drawing> {
    let (w, h) = (f64::from(area.x1 - area.x0), f64::from(area.y1 - area.y0));
    let scale = (1600.0 / w.max(h)).clamp(2.0, 6.0) as f32;
    let img = ds.render(page, scale).ok()?;
    let (x0, y0) = (((area.x0 * scale).max(0.0) as usize).min(img.width), ((area.y0 * scale).max(0.0) as usize).min(img.height));
    let (x1, y1) = (((area.x1 * scale) as usize).min(img.width), ((area.y1 * scale) as usize).min(img.height));
    if x1 <= x0 + 1 || y1 <= y0 + 1 {
        return None;
    }
    let mut rgba = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
    for y in y0..y1 {
        rgba.extend_from_slice(&img.rgba[(y * img.width + x0) * 4..(y * img.width + x1) * 4]);
    }
    let mut d = super::solidcraft::Drawing::new(view, page, rgba, [x1 - x0, y1 - y0], w);
    // the dimensions' numbers in it, in the picture's pixels: those with a decimal point (a drawing's pin numbers and note numbers are
    // whole numbers; a whole-number dimension is typed)
    let px = |x: f32, y: f32| [x * scale - x0 as f32, y * scale - y0 as f32];
    d.numbers = ds.lengths_in(page, area).into_iter().filter(|n| n.text.contains(['.', ','])).map(|n| { let (a, b) = (px(n.rect.x0, n.rect.y0), px(n.rect.x1, n.rect.y1)); (n.value, n.inch, n.text, [a[0], a[1], b[0], b[1]]) }).collect();
    Some(d)
}/// A sheet's record: its revision and date (`Datasheet::revision`), the fingerprint of the file's bytes, the key table values.
pub fn sheet_record_of(ds: &Datasheet, file: &str, bytes: Option<&[u8]>) -> part_lib::SheetRecord {
    let r = ds.revision();
    part_lib::SheetRecord {
        file: file.to_string(),
        rev: r.rev.unwrap_or_default(),
        date: r.date.unwrap_or_default(),
        fingerprint: bytes.map(datasheet::revision::fingerprint).unwrap_or_default(),
        values: ds
            .key_values()
            .into_iter()
            .map(|v| part_lib::SheetValueRecord { symbol: v.symbol, conditions: v.conditions, min: v.min, typ: v.typ, max: v.max, unit: v.unit, page: v.page })
            .collect(),
    }
}


