//! "グラフから点を読む" in the data sheet window (M10, step 2): the person clicks the tick labels of both axes (or a
//! grid line and types its value), then clicks on the curve; the points come out as numbers, to copy (lines or
//! the `.fit.json` form) or to put into the form's field that asked for them. In 「曲線をたどる」 one click on a curve
//! follows it to its ends and spreads points along it (`datasheet::graph::trace_curve_report`, laid on the ink with
//! 「インクに合わせる」 by `fit_trace`; with 「薄い線」 a light grey curve); where it stopped or ran together with another line
//! is told and ringed in orange (`add_traced`). 「両端を指定」 takes the curve between two clicked ends (`want_between`,
//! `trace_between`), 「点を置いて合わせる」 a smooth curve through points placed on it (`want_fit`, `fit_curve`). 「名前で選ぶ」 takes the curve a label in the figure names, or a note's marker under it
//! (`datasheet::pick::by_label`); 「表の値に寄せる」 moves the read curve onto a value of the table (a figure of the max
//! curve set to the typ, `datasheet::graph::shifted`). A tick off the line of the others is told (`Axis::misplaced`). The
//! arithmetic is `datasheet::graph`. For a graph whose numbers are pictures, 「格子に目盛りを置く」 sets both axes from the
//! figure's number and the values printed at its grid, and 「凡例を読む」 lists the legend's curves to take one by its
//! name (`datasheet::plot_read`; the window answers `want_grid`, `want_legend` and `want_legend_curve`).

use datasheet::graph::{Axis, Graph, Tick, tick_value};
use eframe::egui::{self, Color32};

/// What a click on the page does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    XTick,
    YTick,
    Points,
    /// A click on a curve follows it and adds points spread along it.
    Trace,
    /// Two clicks, the curve's two ends: the curve between them (`datasheet::graph::trace_between`).
    Between,
    /// Clicks put points on the curve (its ends and one at each bend); 「合わせる」 lays a smooth curve through them on
    /// the ink (`datasheet::graph::fit_curve`).
    Through,
}

/// The form's field that asked for the points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dest {
    /// The diode's forward points ("current voltage" lines).
    DiodeForward,
    /// The diode's capacitance ("reverse voltage capacitance" lines).
    DiodeCap,
    /// The transistor's fields ("IC value" lines; the capacitances "voltage capacitance").
    BjtHfe,
    BjtVbeOn,
    BjtVbeSat,
    BjtVceSat,
    BjtCobo,
    BjtCibo,
    /// The Darlington's fields ("IC value" lines).
    DarlHfe,
    DarlVbeOn,
    DarlVbeSat,
    DarlVceSat,
    /// The optocoupler's LED ("IF VF" lines) and its CTR curve ("IF CTR%" lines, compared only).
    OptoLed,
    OptoCtr,
    /// The photodiode's light current ("irradiance current" lines) and capacitance ("reverse voltage capacitance").
    PdLight,
    PdCap,
    /// The transient thermal impedance ("time Zth" lines).
    Zth,
    /// The regulator's dropout against its output current (a line fitted: vdo0 + rdo × I), its ripple rejection
    /// against frequency (the value at the field's frequency) and its output noise density (the value at 1 kHz).
    RegDropout,
    RegRipple,
    RegNoise,
    /// A coil's inductance against its DC current (the table's "current percent" lines, from the first point's inductance).
    CoilSat,
}

impl Dest {
    fn button(self) -> &'static str {
        match self {
            Dest::DiodeForward => "ダイオードの「順方向特性の点」に入れる",
            Dest::DiodeCap => "ダイオードの「容量の点」に入れる",
            Dest::BjtHfe => "トランジスタの「hFE」に入れる",
            Dest::BjtVbeOn => "トランジスタの「VBE(on)」に入れる",
            Dest::BjtVbeSat => "トランジスタの「VBE(sat)」に入れる",
            Dest::BjtVceSat => "トランジスタの「VCE(sat)」に入れる",
            Dest::BjtCobo => "トランジスタの「Cobo」に入れる",
            Dest::BjtCibo => "トランジスタの「Cibo」に入れる",
            Dest::Zth => "「過渡熱抵抗 (Zth) の点」に入れる",
            Dest::DarlHfe => "ダーリントンの「hFE」に入れる",
            Dest::DarlVbeOn => "ダーリントンの「VBE(on)」に入れる",
            Dest::DarlVbeSat => "ダーリントンの「VBE(sat)」に入れる",
            Dest::DarlVceSat => "ダーリントンの「VCE(sat)」に入れる",
            Dest::OptoLed => "フォトカプラの「LED の順方向」に入れる",
            Dest::OptoCtr => "フォトカプラの「CTR の曲線」に入れる",
            Dest::PdLight => "フォトダイオードの「光電流」に入れる",
            Dest::PdCap => "フォトダイオードの「容量」に入れる",
            Dest::RegDropout => "レギュレータの「ドロップアウト」に入れる",
            Dest::RegRipple => "レギュレータの「リップル除去」に入れる",
            Dest::RegNoise => "レギュレータの「出力雑音」に入れる",
            Dest::CoilSat => "コイルの「インダクタンスと電流の表」に入れる",
        }
    }

    pub const ALL: [Dest; 21] = [
        Dest::DiodeForward,
        Dest::DiodeCap,
        Dest::BjtHfe,
        Dest::BjtVbeOn,
        Dest::BjtVbeSat,
        Dest::BjtVceSat,
        Dest::BjtCobo,
        Dest::BjtCibo,
        Dest::DarlHfe,
        Dest::DarlVbeOn,
        Dest::DarlVbeSat,
        Dest::DarlVceSat,
        Dest::OptoLed,
        Dest::OptoCtr,
        Dest::PdLight,
        Dest::PdCap,
        Dest::Zth,
        Dest::RegDropout,
        Dest::RegRipple,
        Dest::RegNoise,
        Dest::CoilSat,
    ];

    /// The field by its name in the code ("DarlHfe"), for `--form-graph-for`.
    pub fn by_name(name: &str) -> Option<Dest> {
        Dest::ALL.into_iter().find(|d| format!("{d:?}").eq_ignore_ascii_case(name))
    }

    /// The curve its graph shows, to find the graph by its caption.
    pub fn curve(self) -> datasheet::figures::Curve {
        use datasheet::figures::Curve;
        match self {
            Dest::DiodeForward | Dest::OptoLed => Curve::Forward,
            Dest::DiodeCap | Dest::BjtCobo | Dest::BjtCibo | Dest::PdCap => Curve::Capacitance,
            Dest::BjtHfe | Dest::DarlHfe => Curve::DcGain,
            Dest::BjtVbeOn | Dest::DarlVbeOn => Curve::VbeOn,
            Dest::BjtVbeSat | Dest::DarlVbeSat => Curve::VbeSat,
            Dest::BjtVceSat | Dest::DarlVceSat => Curve::VceSat,
            Dest::Zth => Curve::ThermalImpedance,
            Dest::OptoCtr => Curve::Ctr,
            Dest::PdLight => Curve::LightCurrent,
            Dest::RegDropout => Curve::Dropout,
            Dest::RegRipple => Curve::Ripple,
            Dest::RegNoise => Curve::NoiseDensity,
            Dest::CoilSat => Curve::Inductance,
        }
    }

    /// The name of that graph, for the search list and the messages.
    /// The names a label in the graph may give its curve, when the graph has several kinds (the output and input
    /// capacitances on one graph).
    pub fn label_names(self) -> &'static [&'static str] {
        match self {
            Dest::BjtCobo => &["cob", "cobo", "ccb"],
            Dest::BjtCibo => &["cib", "cibo", "ceb"],
            _ => &[],
        }
    }

    pub fn curve_name(self) -> &'static str {
        use datasheet::figures::Curve;
        match self.curve() {
            Curve::Forward => "順方向特性",
            Curve::Capacitance => "容量",
            Curve::DcGain => "hFE",
            Curve::VbeOn => "VBE(on)",
            Curve::VbeSat => "VBE(sat)",
            Curve::VceSat => "VCE(sat)",
            Curve::ThermalImpedance => "過渡熱抵抗",
            Curve::Ctr => "CTR",
            Curve::LightCurrent => "光電流",
            Curve::Dropout => "ドロップアウト",
            Curve::Ripple => "リップル除去",
            Curve::NoiseDensity => "雑音密度",
            Curve::Inductance => "インダクタンス - 電流",
        }
    }

    /// The usual axes of its graph: (horizontal log, vertical log, the vertical value written first).
    fn axes(self) -> (bool, bool, bool) {
        match self {
            // VF across, IF up on a log axis; the field wants "current voltage"
            Dest::DiodeForward | Dest::OptoLed => (false, true, true),
            Dest::PdLight | Dest::PdCap => (true, true, false),
            Dest::DarlHfe => (true, true, false),
            Dest::DarlVbeOn | Dest::DarlVbeSat | Dest::DarlVceSat | Dest::OptoCtr => (true, false, false),
            Dest::DiodeCap | Dest::BjtCobo | Dest::BjtCibo | Dest::Zth => (true, true, false),
            Dest::BjtHfe => (true, true, false),
            Dest::BjtVbeOn | Dest::BjtVbeSat | Dest::BjtVceSat => (true, false, false),
            Dest::RegDropout => (false, false, false),
            Dest::RegRipple => (true, false, false),
            Dest::RegNoise => (true, true, false),
            Dest::CoilSat => (false, false, false),
        }
    }
}

/// The points the person sent to the form.
pub struct GraphOut {
    pub dest: Dest,
    /// (first, second) in the order the form wants (already swapped and scaled).
    pub points: Vec<(f64, f64)>,
    pub page: usize,
    /// Which curve was taken by its label ("「Cob」の曲線"), empty when the graph had one or it was clicked.
    pub by: String,
    /// An hFE graph normalized to 1 at one current (2N3903's Figure 15): the values are ratios, to be scaled by the table.
    pub normalized: bool,
    /// The VCE the graph was measured at, as printed in it ("VCE = 5 V"; for hFE and VBE(on)), when it says one.
    pub vce: Option<f64>,
}

/// Units the axis labels may be printed in: a label "10" on a "mA" axis is 0.01 A.
const SCALES: &[(&str, f64)] = &[("そのまま", 1.0), ("m (1/1000)", 1e-3), ("µ (1/100万)", 1e-6), ("n (1/10億)", 1e-9), ("p (1/1兆)", 1e-12), ("k (1000 倍)", 1e3)];

/// 「表の値に寄せる」 as the person sets it: in the points' order (after 「縦軸の値を先に書く」), which column moves, the
/// other column's value where the table gives one, and the table's value there.
#[derive(Default)]
struct ShiftInput {
    on: bool,
    /// Move the first column (else the second).
    first: bool,
    at: String,
    to: String,
    /// Multiply instead of adding the difference.
    times: bool,
}

impl ShiftInput {
    /// The shift, None when it is off, or why the numbers cannot be read.
    fn shift(&self) -> Result<Option<datasheet::graph::Shift>, String> {
        if !self.on {
            return Ok(None);
        }
        let num = |t: &str, what: &str| tick_value(t).ok_or_else(|| format!("表の値に寄せる: {what}「{t}」が数字として読めません"));
        Ok(Some(datasheet::graph::Shift { across: self.first, at: num(&self.at, "相手の列の値")?, to: num(&self.to, "表の値")?, times: self.times }))
    }
}

/// 「格子に目盛りを置く」 as asked: the figure's number (empty: the graph's area or the page shown) and the values printed
/// at the grid's lines across and up (`datasheet::plot_read::grid_ticks`: a list, or `LO..HI`).
#[derive(Clone, Debug, PartialEq)]
pub struct GridAsk {
    pub fig: String,
    pub xs: String,
    pub ys: String,
    pub xlog: bool,
    pub ylog: bool,
    /// The area of the graph the field's caption named (the plot's frame is looked for in it).
    pub area: Option<datasheet::Rect>,
}

/// One axis as the person sets it: tick positions with the label text as typed or clicked.
#[derive(Default)]
struct AxisInput {
    log: bool,
    ticks: Vec<(f32, String)>,
    /// Index into `SCALES`.
    scale: usize,
}

impl AxisInput {
    /// The axis, or why it is not ready.
    fn axis(&self) -> Result<Axis, String> {
        let mut ticks = vec![];
        for (n, (at, text)) in self.ticks.iter().enumerate() {
            let value = tick_value(text).ok_or_else(|| format!("目盛り {} の値「{text}」が数字として読めません", n + 1))?;
            ticks.push(Tick { at: *at, value });
        }
        let a = Axis { log: self.log, ticks };
        match a.problem() {
            Some(p) => Err(p),
            None => Ok(a),
        }
    }

    fn scale(&self) -> f64 {
        SCALES.get(self.scale).map_or(1.0, |s| s.1)
    }
}

pub struct GraphReader {
    pub page: usize,
    pub mode: Option<Mode>,
    x: AxisInput,
    y: AxisInput,
    /// Picked points (page points).
    points: Vec<(f32, f32)>,
    /// Write the vertical axis's value first (a diode's graph has the voltage across and the current up; its field
    /// wants "current voltage").
    swap: bool,
    dest: Option<Dest>,
    /// A click near a curve goes to the curve's centre line (the page's picture is read in the click's column).
    pub snap: bool,
    /// How many points a traced curve gives.
    trace_n: usize,
    /// The curves followed so far (page points), drawn so the person sees which curve was taken.
    traced: Vec<(Vec<(f32, f32)>, usize)>,
    /// The curves found on the graph when no label told which one the field wants (`datasheet::pick::Pick::Several`),
    /// drawn in colours for the person to click one.
    candidates: Vec<Vec<(f32, f32)>>,
    /// The candidates' names from the plot's labels (「全部の曲線を読む」; empty, or None where no label names one).
    candidate_names: Vec<Option<String>>,
    /// 「全部の曲線を読む」: the request the window answers (`datasheet::plot_curves::read_plot`).
    pub want_all: bool,
    /// A click in 「曲線をたどる」 follows a pale curve in its own colour (`datasheet::graph::trace_pale`).
    pub pale: bool,
    /// 「インクに合わせる」: a traced curve is laid again as one smooth curve on the ink (`datasheet::graph::fit_trace`),
    /// through gaps of a dashed curve and past an arrowhead.
    pub fit: bool,
    /// The points clicked for 「両端を指定」 (the first end, waiting for the second) or 「点を置いて合わせる」.
    marks: Vec<(f32, f32)>,
    /// The requests the window answers: the curve between two ends, a curve laid through points.
    pub want_between: Option<((f32, f32), (f32, f32))>,
    pub want_fit: Option<Vec<(f32, f32)>>,
    /// Where the last traced curve stopped or ran together with another line (page points), drawn as orange rings.
    doubts: Vec<(f32, f32)>,
    /// The label typed for 「名前で選ぶ」, and the request the window answers (`datasheet::pick::by_label`).
    label: String,
    pub want_label: Option<String>,
    /// 「表の値に寄せる」.
    shift: ShiftInput,
    /// 「格子に目盛りを置く」: the figure's number and the values printed at the grid across and up, as typed.
    fig: String,
    xgrid: String,
    ygrid: String,
    /// The area of the graph found by its caption, and the plot's frame once the grid set the axes.
    pub area: Option<datasheet::Rect>,
    frame: Option<datasheet::Rect>,
    pub want_grid: Option<GridAsk>,
    /// The legend's entries read (「凡例を読む」), and the requests the window answers.
    legend: Vec<datasheet::plot_read::LegendEntry>,
    pub want_legend: bool,
    pub want_legend_curve: Option<usize>,
    msg: Option<(bool, String)>,
    out: Option<GraphOut>,
}

impl GraphReader {
    pub fn new(page: usize, dest: Option<Dest>) -> GraphReader {
        let (xlog, ylog, swap) = dest.map_or((false, false, false), Dest::axes);
        GraphReader {
            page,
            mode: Some(Mode::XTick),
            x: AxisInput { log: xlog, ..Default::default() },
            y: AxisInput { log: ylog, ..Default::default() },
            points: vec![],
            swap,
            dest,
            snap: true,
            trace_n: 12,
            traced: vec![],
            candidates: vec![],
            candidate_names: vec![],
            want_all: false,
            pale: false,
            fit: true,
            marks: vec![],
            want_between: None,
            want_fit: None,
            doubts: vec![],
            label: String::new(),
            want_label: None,
            shift: ShiftInput::default(),
            fig: String::new(),
            xgrid: String::new(),
            ygrid: String::new(),
            area: None,
            frame: None,
            want_grid: None,
            legend: vec![],
            want_legend: false,
            want_legend_curve: None,
            msg: None,
            out: None,
        }
    }

    /// The figure the field's graph was found by (its number from the caption "Figure 33. …", and its area), so that
    /// 「格子に目盛りを置く」 needs only the values.
    pub fn set_figure(&mut self, caption: &str, area: datasheet::Rect) {
        self.area = Some(area);
        if let Some(n) = caption.split_whitespace().nth(1).filter(|_| caption.starts_with("Fig")) {
            self.fig = n.trim_end_matches(['.', ':']).to_string();
        }
    }

    /// Fills 「格子に目盛りを置く」 and asks for it (for `--form-graph`; an empty `fig` keeps the number from the caption).
    pub fn ask_grid(&mut self, fig: &str, xs: &str, ys: &str) {
        if !fig.is_empty() {
            self.fig = fig.into();
        }
        self.xgrid = xs.into();
        self.ygrid = ys.into();
        self.want_grid = Some(self.grid_ask());
    }

    fn grid_ask(&self) -> GridAsk {
        GridAsk { fig: self.fig.trim().into(), xs: self.xgrid.trim().into(), ys: self.ygrid.trim().into(), xlog: self.x.log, ylog: self.y.log, area: self.area }
    }

    /// The answer to 「格子に目盛りを置く」: the page and the plot's frame, and the ticks of the axes that were asked for
    /// (the values written as numbers, the axis's unit prefix kept).
    pub fn set_grid(&mut self, page: usize, frame: datasheet::Rect, x: Option<Vec<Tick>>, y: Option<Vec<Tick>>) {
        if page != self.page {
            // another figure: what was placed on the other page goes
            self.points.clear();
            self.traced.clear();
            self.candidates.clear();
            self.candidate_names.clear();
            self.page = page;
        }
        self.frame = Some(frame);
        self.legend.clear();
        let text = |t: &Tick| (t.at, part_lib::fit::num::g(t.value, 6));
        if let Some(x) = x {
            self.x.ticks = x.iter().map(text).collect();
        }
        if let Some(y) = y {
            self.y.ticks = y.iter().map(text).collect();
        }
        if self.has_axes() {
            self.mode = Some(Mode::Trace);
            self.msg = Some((true, i18n::trf!("格子の線に目盛りを置きました ({})。青い線が目盛りの数字に合っているか確かめて、曲線を 1 回クリックするか、「凡例を読む」で名前から選んでください", self.axes_said())));
        } else {
            self.msg = Some((true, i18n::tr("格子の線に目盛りを置きました。もう一方の軸の値も入れてください").to_string()));
        }
    }

    /// The legend read (「凡例を読む」): its entries to take a curve by.
    pub fn set_legend(&mut self, entries: Vec<datasheet::plot_read::LegendEntry>) {
        self.msg = Some(if entries.is_empty() {
            (false, i18n::tr("凡例が見つかりません (枠の中に、短い色の線とその右の名前が並んだもの)。曲線を直接クリックしてください").to_string())
        } else {
            (true, i18n::trf!("凡例の曲線が {} 本あります。読みたい名前を押してください。同じ色の名前は区別できません", entries.len()))
        });
        self.legend = entries;
    }


    /// The plot's box (page points): its frame when the grid set the axes, else from the ticks of both axes, when both are set.
    pub fn plot(&self) -> Option<datasheet::Rect> {
        if let Some(f) = self.frame
            && self.has_axes()
        {
            return Some(f);
        }
        let (x, y) = (self.x.axis().ok()?, self.y.axis().ok()?);
        let span = |a: &Axis| a.ticks.iter().fold((f32::MAX, f32::MIN), |m, t| (m.0.min(t.at), m.1.max(t.at)));
        let ((x0, x1), (y0, y1)) = (span(&x), span(&y));
        Some(datasheet::Rect { x0, y0, x1, y1 })
    }

    /// Asks for the curve named `text` (「名前で選ぶ」, also from the screenshot flags).
    pub fn ask_label(&mut self, text: &str) {
        self.label = text.to_string();
        self.want_label = Some(text.to_string());
    }

    /// Turns on 「表の値に寄せる」: the first (or second) column moved so that at `at` of the other it is `to`.
    pub fn set_shift(&mut self, first: bool, at: &str, to: &str) {
        self.shift = ShiftInput { on: true, first, at: at.into(), to: to.into(), times: false };
    }

    /// The curve asked for by name could not be found: why, in red.
    pub fn fail(&mut self, text: String) {
        self.msg = Some((false, text));
    }

    /// The graph as far as it is set (axes that are not ready are left empty).
    fn graph(&self) -> Graph {
        Graph { page: self.page, x: self.x.axis().unwrap_or_default(), y: self.y.axis().unwrap_or_default(), points: self.points.clone() }
    }

    /// The points as values in the output order (swapped and scaled), or why there are none.
    pub fn values(&self) -> Result<Vec<(f64, f64)>, String> {
        let x = self.x.axis().map_err(|e| format!("横軸: {e}"))?;
        let y = self.y.axis().map_err(|e| format!("縦軸: {e}"))?;
        if self.points.is_empty() {
            return Err("点がまだありません。「点を取る」を押して、曲線の上をクリックしてください".into());
        }
        let g = Graph { page: self.page, x, y, points: self.points.clone() };
        let (sx, sy) = (self.x.scale(), self.y.scale());
        let mut v: Vec<(f64, f64)> = g.values().unwrap_or_default().into_iter().map(|(a, b)| if self.swap { (b * sy, a * sx) } else { (a * sx, b * sy) }).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        match self.shift.shift()? {
            Some(s) => datasheet::graph::shifted(&v, s).map_err(|e| format!("表の値に寄せる: {e}")),
            None => Ok(v),
        }
    }

    /// Both axes are set (two readable ticks each).
    pub fn has_axes(&self) -> bool {
        self.x.axis().is_ok() && self.y.axis().is_ok()
    }

    /// Starts with the axes read from the graph's tick labels (`datasheet::axes`): the person only clicks the curve
    /// ("曲線をたどる"). Says what was read, so a wrong axis is seen at once.
    pub fn set_axes(&mut self, a: &datasheet::axes::ReadAxes) {
        let scale = |k: f64| SCALES.iter().position(|s| (s.1 / k - 1.0).abs() < 1e-6).unwrap_or(0);
        for (axis, read) in [(&mut self.x, &a.x), (&mut self.y, &a.y)] {
            axis.ticks = read.ticks.clone();
            axis.log = read.log;
            axis.scale = scale(read.prefix);
        }
        if !self.has_axes() {
            return;
        }
        self.mode = Some(Mode::Trace);
        self.msg = Some((
            true,
            i18n::trf!("目盛りを図の数字から読みました ({})。曲線を 1 回クリックしてください。青い線が目盛りの数字に合っていなければ「目盛りから始め直す」", self.axes_said()),
        ));
    }

    /// Says that the ticks were moved from their printed numbers onto the grid's lines, when that is more than the numbers' own play.
    pub fn note_moved(&mut self, points: f32) {
        if points > 1.5 {
            self.note(i18n::tr("数字が格子の線からずれて印刷されていたので、目盛りは線に合わせました").to_string());
        }
    }

    /// Another page's graph for the field `old` was reading (its settings, not what was placed on its page).
    pub fn take_target(&mut self, old: GraphReader) {
        self.dest = old.dest;
        self.snap = old.snap;
        self.trace_n = old.trace_n;
        self.fig = old.fig;
        self.swap = old.swap;
    }

    /// The axes as set, for a message: "横 0〜3.5、縦 500〜1 (対数) m (1/1000)".
    fn axes_said(&self) -> String {
        let say = |axis: &AxisInput| {
            let (first, last) = (axis.ticks.first().map_or("", |t| t.1.as_str()), axis.ticks.last().map_or("", |t| t.1.as_str()));
            let unit = if axis.scale == 0 { String::new() } else { format!(" {}", i18n::tr(SCALES[axis.scale].0)) };
            format!("{first}〜{last}{}{unit}", if axis.log { i18n::tr(" (対数)") } else { "" })
        };
        i18n::trf!("横 {}、縦 {}", say(&self.x), say(&self.y))
    }

    /// The curve the field wants, found and followed without a click (`datasheet::pick`): its points are taken, and the
    /// message says which curve it is (by its label), to be checked against the red line.
    pub fn auto_trace(&mut self, path: Vec<(f32, f32)>, by: &str) {
        self.add_trace(path);
        let Some((_, n)) = self.traced.last() else { return };
        let which = if by.is_empty() { i18n::tr("図にただ 1 本の曲線").to_string() } else { i18n::trf!("「{}」の曲線", by) };
        self.msg = Some((
            true,
            i18n::trf!(
                "目盛り ({}) と{}を図から読み、{} 点を取りました。青い線が目盛りの数字に、赤い線が読みたい曲線に合っているか確かめて、下のボタンで欄に入れてください。曲線が違えば「最後の曲線を消す」を押して、読みたい曲線をクリックします",
                self.axes_said(),
                which,
                n
            ),
        ));
    }

    /// Shows the curves to pick from (each in its own colour, numbered at its right end).
    pub fn show_candidates(&mut self, curves: Vec<Vec<(f32, f32)>>) {
        self.candidates = curves;
        self.candidate_names.clear();
    }

    /// The answer to 「全部の曲線を読む」: every curve of the plot (`datasheet::plot_curves::read_plot`) shown as a
    /// candidate, numbered and with its name where a label in the plot names it, to take one by a click on it or by
    /// its button.
    pub fn show_plot(&mut self, plot: datasheet::plot_curves::PlotCurves) {
        let n = plot.curves.len();
        let named = plot.curves.iter().filter(|c| c.name.is_some()).count();
        let dashed = plot.curves.iter().filter(|c| c.dashed).count();
        self.candidate_names = plot.curves.iter().map(|c| c.name.clone()).collect();
        self.candidates = plot.curves.into_iter().map(|c| c.path).collect();
        if self.frame.is_none() {
            self.frame = Some(plot.frame);
        }
        self.mode = Some(Mode::Trace);
        self.msg = Some(if n == 0 {
            (false, i18n::tr("枠の中に曲線が見つかりませんでした。曲線を直接クリックしてください").to_string())
        } else {
            let mut m = i18n::trf!("曲線が {n} 本見つかりました (名前の分かったもの {named} 本、破線 {dashed} 本)。読みたい曲線を色の線の上で 1 回クリックするか、下の番号のボタンを押してください");
            if named < n {
                m.push('\n');
                m.push_str(i18n::tr("名前は図の中の文字と引き出し線から推しています。違うことがあるので、ページで確かめてください"));
            }
            (true, m)
        });
    }

    /// Takes the candidate `i` (its button under 「全部の曲線を読む」), the others put away.
    fn take_candidate_at(&mut self, i: usize) {
        if i >= self.candidates.len() {
            return;
        }
        let path = self.candidates.swap_remove(i);
        let name = self.candidate_names.get(i).cloned().flatten().unwrap_or_default();
        self.candidates.clear();
        self.candidate_names.clear();
        self.auto_trace(path, &name);
    }

    /// The plot's frame was found (by 「格子に目盛りを置く」 or 「全部の曲線を読む」).
    pub fn has_frame(&self) -> bool {
        self.frame.is_some()
    }

    /// The axes as typed, as the axes read off a figure (`datasheet::axes::ReadAxes`): the ticks as printed, log or
    /// not, the unit's prefix. None until both axes are set.
    pub fn read_axes(&self) -> Option<datasheet::axes::ReadAxes> {
        if !self.has_axes() {
            return None;
        }
        let axis = |a: &AxisInput| datasheet::axes::ReadAxis { ticks: a.ticks.clone(), log: a.log, prefix: a.scale() };
        Some(datasheet::axes::ReadAxes { x: axis(&self.x), y: axis(&self.y) })
    }

    /// The candidate curve passing within 5 points of a click (the nearest), taken out with the others put away; None
    /// when no candidate is near (the click then follows the curve under it as usual).
    pub fn take_candidate(&mut self, p: (f32, f32)) -> Option<Vec<(f32, f32)>> {
        let dist = |c: &Vec<(f32, f32)>| c.iter().map(|q| (q.0 - p.0).hypot(q.1 - p.1)).fold(f32::MAX, f32::min);
        let i = (0..self.candidates.len()).filter(|&i| dist(&self.candidates[i]) < 5.0).min_by(|&a, &b| dist(&self.candidates[a]).total_cmp(&dist(&self.candidates[b])))?;
        let path = self.candidates.swap_remove(i);
        self.candidates.clear();
        self.candidate_names.clear();
        Some(path)
    }

    /// A message under the panel (where the graph was found, or that it was not), after the one already there.
    pub fn note(&mut self, text: String) {
        self.msg = Some(match self.msg.take() {
            Some((ok, m)) => (ok, format!("{m}\n{text}")),
            None => (true, text),
        });
    }

    /// Reads another curve of the same graph for another field: the ticks stay, the points go.
    pub fn retarget(&mut self, dest: Option<Dest>) {
        self.dest = dest;
        self.points.clear();
        self.traced.clear();
        self.candidates.clear();
        self.candidate_names.clear();
        self.msg = Some((true, i18n::tr("前に置いた目盛りをそのまま使います。別の図なら「目盛りから始め直す」を押します").to_string()));
        if self.has_axes() {
            self.mode = Some(Mode::Points);
        }
    }

    pub fn take_out(&mut self) -> Option<GraphOut> {
        self.out.take()
    }

    /// A click on the page at `p` (page points). `label` is the word under the pointer when it reads as a number
    /// (a tick label: its centre is the tick's position).
    pub fn click(&mut self, p: (f32, f32), label: Option<(&str, (f32, f32))>) {
        match self.mode {
            Some(Mode::XTick) => match label {
                Some((t, c)) => self.x.ticks.push((c.0, t.to_string())),
                None => self.x.ticks.push((p.0, String::new())),
            },
            Some(Mode::YTick) => match label {
                Some((t, c)) => self.y.ticks.push((c.1, t.to_string())),
                None => self.y.ticks.push((p.1, String::new())),
            },
            Some(Mode::Points) => self.points.push(p),
            // the window follows the curve under the click and hands the line to `add_trace`
            Some(Mode::Trace) | None => {}
            Some(Mode::Between) => {
                self.marks.push(p);
                if let [a, b] = self.marks[..] {
                    self.want_between = Some((a, b));
                    self.marks.clear();
                } else {
                    self.msg = Some((true, i18n::tr("始点を置きました。同じ曲線のもう一方の端をクリックしてください").to_string()));
                }
            }
            Some(Mode::Through) => {
                self.marks.push(p);
                self.msg = Some((true, i18n::trf!("{} 点を置きました。曲線の両端と、曲がる所ごとに 1 点を線の上に置いて「合わせる」を押してください", self.marks.len())));
            }
        }
        // two ticks on the horizontal axis: go on with the vertical one; then with the points
        if self.mode == Some(Mode::XTick) && self.x.ticks.len() >= 2 && self.y.ticks.is_empty() {
            self.mode = Some(Mode::YTick);
        } else if self.mode == Some(Mode::YTick) && self.y.ticks.len() >= 2 && self.points.is_empty() && self.x.axis().is_ok() && self.y.axis().is_ok() {
            self.mode = Some(Mode::Points);
        }
    }

    /// Adds points spread along a curve followed from a click (`datasheet::graph::trace_curve`; empty when nothing was
    /// near the click).
    pub fn add_trace(&mut self, path: Vec<(f32, f32)>) {
        if path.len() < 2 {
            self.msg = Some((false, i18n::tr("クリックした所の上下 6 pt に曲線が見つかりません。曲線の線の上をクリックしてください (拡大すると当てやすくなります)").to_string()));
            return;
        }
        let pts = datasheet::graph::spread_along(&path, self.trace_n);
        let n = pts.len();
        self.points.extend(pts);
        self.traced.push((path, n));
        self.msg = Some((true, i18n::trf!("曲線をたどって {} 点を足しました。ページの赤い線が、読みたい曲線の上を端まで通っているか確かめてください", n)));
    }

    /// [`Self::add_trace`] for a trace that tells where it may have gone astray (`datasheet::graph::Trace`): its
    /// stretches run together with another line and where its line changed between dashed and solid (where it
    /// stopped) are told and drawn as orange rings, to look at on the page. `path` is the line whose points are taken
    /// (the trace, or the trace laid on the ink).
    pub fn add_traced(&mut self, t: &datasheet::graph::Trace, path: Vec<(f32, f32)>) {
        self.add_trace(path);
        if self.traced.is_empty() || t.path.is_empty() {
            return;
        }
        self.doubts = t.merged.iter().flat_map(|(a, b)| [*a, *b]).chain(t.style_changes.iter().copied()).collect();
        let mut said = vec![];
        if !t.style_changes.is_empty() {
            said.push(i18n::tr("破線と実線が入れ替わる所で止めました (その先は別の曲線です)。もっと先まで読むなら「両端を指定」で終点もクリックしてください").to_string());
        }
        if !t.merged.is_empty() {
            said.push(i18n::trf!("ほかの線と重なって進んだ所が {} か所あります。橙の丸の間を確かめてください", t.merged.len()));
        }
        if !said.is_empty() {
            self.note(said.join("\n"));
        }
    }

    /// The curve between two ends, or through points, the window made: its points are taken; empty when it could not.
    /// `doubtful`: the stretches of another way along the ink nearly as cheap (`datasheet::graph::Trace::doubtful`),
    /// told and drawn as orange rings at their ends and middle.
    pub fn add_made(&mut self, path: Vec<(f32, f32)>, between: bool, doubtful: &[Vec<(f32, f32)>]) {
        if path.len() < 2 {
            self.msg = Some((
                false,
                if between {
                    i18n::tr("両端を結ぶ曲線が見つかりませんでした (2 つの端が別の曲線の上にあるか、間で線が途切れるか急に曲がります)。端を置き直すか、「点を置いて合わせる」で曲がる所にも点を置いてください").to_string()
                } else {
                    i18n::tr("点のそばに曲線が見つかりません。点を曲線の線の上に置いてください").to_string()
                },
            ));
            return;
        }
        self.doubts.clear();
        self.add_trace(path);
        if doubtful.is_empty() {
            return;
        }
        self.doubts = doubtful.iter().filter(|d| !d.is_empty()).flat_map(|d| [d[0], d[d.len() / 2], d[d.len() - 1]]).collect();
        self.note(i18n::trf!("ほとんど同じくらい通りやすい別の道が {} か所あります (2 本の曲線が浅い角度で交わるか、接しています)。橙の丸のあたりで、赤い線が読みたい曲線の上を通っているか確かめてください。違っていたら「点を置いて合わせる」で、その間にも点を置いてください", doubtful.len()));
    }

    /// Takes back the last traced curve and the points it added.
    fn remove_last_trace(&mut self) {
        if let Some((_, n)) = self.traced.pop() {
            self.points.truncate(self.points.len().saturating_sub(n));
        }
    }

    /// The page position of values of the axes as printed (for `--form-graph`).
    pub fn position_of(&self, xv: f64, yv: f64) -> Option<(f32, f32)> {
        Some((self.x.axis().ok()?.position(xv)?, self.y.axis().ok()?.position(yv)?))
    }

    /// Adds a point at values of the axes as printed (for `--form-graph`, screenshots): placed where the axes put it.
    pub fn add_point_at_values(&mut self, xv: f64, yv: f64) {
        if let (Ok(x), Ok(y)) = (self.x.axis(), self.y.axis())
            && let (Some(px), Some(py)) = (x.position(xv), y.position(yv))
        {
            self.points.push((px, py));
        }
    }

    /// The value under the pointer, for the tooltip while picking points.
    pub fn value_at(&self, p: (f32, f32)) -> Option<(f64, f64)> {
        let g = self.graph();
        let (a, b) = g.value_at(p.0, p.1)?;
        Some((a * self.x.scale(), b * self.y.scale()))
    }

    /// Draws the ticks (as lines across the page) and the points over the page picture.
    pub fn paint(&self, painter: &egui::Painter, to_screen: impl Fn(f32, f32) -> egui::Pos2, page_size: (f32, f32)) {
        let tick = Color32::from_rgba_unmultiplied(40, 120, 230, 170);
        for (at, text) in &self.x.ticks {
            let (a, b) = (to_screen(*at, 0.0), to_screen(*at, page_size.1));
            painter.line_segment([a, b], egui::Stroke::new(1.0, tick));
            painter.text(a + egui::vec2(3.0, 2.0), egui::Align2::LEFT_TOP, text, egui::FontId::proportional(14.0), tick);
        }
        for (at, text) in &self.y.ticks {
            let (a, b) = (to_screen(0.0, *at), to_screen(page_size.0, *at));
            painter.line_segment([a, b], egui::Stroke::new(1.0, tick));
            painter.text(a + egui::vec2(2.0, -2.0), egui::Align2::LEFT_BOTTOM, text, egui::FontId::proportional(14.0), tick);
        }
        // the plot's frame the grid was found in
        if let Some(f) = self.frame {
            let r = egui::Rect::from_two_pos(to_screen(f.x0, f.y0), to_screen(f.x1, f.y1));
            painter.rect_stroke(r, 0.0, egui::Stroke::new(1.0, tick), egui::StrokeKind::Outside);
        }
        // the candidates to pick from: each its own colour (none red, the colour of a curve taken), its number at its right end
        const COLOURS: [Color32; 6] = [
            Color32::from_rgb(20, 150, 70),
            Color32::from_rgb(40, 110, 230),
            Color32::from_rgb(230, 140, 20),
            Color32::from_rgb(160, 60, 200),
            Color32::from_rgb(0, 160, 170),
            Color32::from_rgb(140, 100, 40),
        ];
        for (i, c) in self.candidates.iter().enumerate() {
            let colour = COLOURS[i % COLOURS.len()];
            let pts: Vec<egui::Pos2> = c.iter().map(|&(x, y)| to_screen(x, y)).collect();
            painter.add(egui::Shape::line(pts, egui::Stroke::new(3.0, colour.gamma_multiply(0.75))));
            // (the curves read whole often end together at the frame: the number of the i-th of n at (i + 1) / (n + 1) of
            // its length, so they stand apart; the names on the buttons)
            let n = self.candidates.len();
            let at = if self.candidate_names.is_empty() { c.iter().max_by(|a, b| a.0.total_cmp(&b.0)).copied() } else { datasheet::graph::spread_along(c, n + 2).get(i + 1).copied() };
            if let Some((x, y)) = at {
                if self.candidate_names.is_empty() {
                    painter.text(to_screen(x, y) + egui::vec2(4.0, 0.0), egui::Align2::LEFT_CENTER, format!("{}", i + 1), egui::FontId::proportional(15.0), colour);
                } else {
                    // on the line itself: in a white disc ringed in its colour, to be read over the curves
                    let c = to_screen(x, y);
                    painter.circle(c, 9.0, Color32::WHITE, egui::Stroke::new(2.0, colour));
                    painter.text(c, egui::Align2::CENTER_CENTER, format!("{}", i + 1), egui::FontId::proportional(13.0), colour);
                }
            }
        }
        // the points placed for 「両端を指定」 and 「点を置いて合わせる」, and where the last trace may have gone astray
        let blue = Color32::from_rgb(40, 110, 230);
        for (n, &(x, y)) in self.marks.iter().enumerate() {
            let c = to_screen(x, y);
            painter.circle_filled(c, 4.0, blue);
            painter.text(c + egui::vec2(6.0, 6.0), egui::Align2::LEFT_TOP, format!("{}", n + 1), egui::FontId::proportional(14.0), blue);
        }
        let orange = Color32::from_rgb(240, 140, 20);
        for &(x, y) in &self.doubts {
            painter.circle_stroke(to_screen(x, y), 8.0, egui::Stroke::new(2.0, orange));
        }
        let red = Color32::from_rgb(230, 40, 40);
        let line = Color32::from_rgba_unmultiplied(230, 40, 40, 140);
        for (path, _) in &self.traced {
            let pts: Vec<egui::Pos2> = path.iter().map(|&(x, y)| to_screen(x, y)).collect();
            painter.add(egui::Shape::line(pts, egui::Stroke::new(2.0, line)));
        }
        for (n, &(x, y)) in self.points.iter().enumerate() {
            let c = to_screen(x, y);
            painter.circle_stroke(c, 4.0, egui::Stroke::new(1.5, red));
            painter.line_segment([c - egui::vec2(6.0, 0.0), c + egui::vec2(6.0, 0.0)], egui::Stroke::new(1.0, red));
            painter.line_segment([c - egui::vec2(0.0, 6.0), c + egui::vec2(0.0, 6.0)], egui::Stroke::new(1.0, red));
            painter.text(c + egui::vec2(6.0, -6.0), egui::Align2::LEFT_BOTTOM, format!("{}", n + 1), egui::FontId::proportional(14.0), red);
        }
    }

    /// The panel. `shown` is the page on screen; returns false when the reading should be dropped.
    pub fn ui(&mut self, ui: &mut egui::Ui, shown: usize) -> bool {
        let mut keep = true;
        // nothing placed yet: the reading goes with the page turned to (another graph of the list)
        if shown != self.page && self.x.ticks.is_empty() && self.y.ticks.is_empty() && self.points.is_empty() {
            self.page = shown;
        }
        if shown != self.page {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(crate::theme::warn(), i18n::trf!("このグラフは p.{} のものです", self.page + 1));
                if ui.button(i18n::tr("このページで始め直す")).on_hover_text(i18n::tr("目盛りと点を消して、いま出ているページのグラフを読み始めます")).clicked() {
                    *self = GraphReader::new(shown, self.dest);
                }
            });
        }
        // --- step 1: the axes
        ui.horizontal(|ui| {
            crate::widgets::heading_inline(ui, "① 軸の目盛りを入れる");
            crate::icons::help(ui, "横軸・縦軸の順に、目盛りの数字を 2 つ以上ずつクリックします。数字が文字でない図は、目盛りの線をクリックして値を入れます。拡大すると正確に取れます");
        });
        let mode = self.mode;
        for (axis, m, name, tip) in [
            (&mut self.x, Mode::XTick, "横軸", "ページの横軸の目盛りの数字をクリックすると、その位置と値を目盛りにします (数字の真ん中が目盛りの位置)。数字でない所をクリックしたら、下の欄に値を入れます"),
            (&mut self.y, Mode::YTick, "縦軸", "ページの縦軸の目盛りの数字をクリックすると、その位置と値を目盛りにします。格子が対数どおりでない図は、数字の付いた目盛りを全部足すと、隣の目盛りの間で読みます"),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.label(i18n::tr(name));
                let on = mode == Some(m);
                if ui.add(egui::Button::new(if on { i18n::tr("クリックして入れる…") } else { i18n::tr("目盛りを足す") }).selected(on)).on_hover_text(i18n::tr(tip)).clicked() {
                    self.mode = if on { None } else { Some(m) };
                }
                ui.checkbox(&mut axis.log, i18n::tr("対数")).on_hover_text(i18n::tr("目盛りが 1・10・100 のように 10 倍ずつの軸なら入れます"));
                egui::ComboBox::from_id_salt((name, "scale")).selected_text(i18n::tr(SCALES[axis.scale].0)).show_ui(ui, |ui| {
                    for (i, (s, _)) in SCALES.iter().enumerate() {
                        ui.selectable_value(&mut axis.scale, i, i18n::tr(s));
                    }
                })
                .response
                .on_hover_text(i18n::tr("軸の単位の接頭語。軸が mA なら m を選ぶと、目盛りの「10」を 0.01 (A) として読みます"));
            });
            let mut remove = None;
            if !axis.ticks.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for (i, (_, text)) in axis.ticks.iter_mut().enumerate() {
                        // as wide as the number: a cut-off "0.0001" would read as another value
                    let width = (text.chars().count() as f32 * 8.0 + 8.0).max(36.0);
                    ui.add(egui::TextEdit::singleline(text).desired_width(width).hint_text(i18n::tr("値"))).on_hover_text(i18n::tr("目盛りの値。ページの数字をそのまま (10、0.1、1E-3、10m など)"));
                        if ui.small_button("×").on_hover_text(i18n::tr("この目盛りを消します")).clicked() {
                            remove = Some(i);
                        }
                    }
                });
            }
            if let Some(i) = remove {
                axis.ticks.remove(i);
            }
            match axis.axis() {
                Err(e) if !axis.ticks.is_empty() => {
                    ui.colored_label(crate::theme::warn(), e);
                }
                // a label taken for the wrong tick (a number of the graph beside, the other axis's "0")
                Ok(a) => {
                    for v in a.misplaced() {
                        ui.colored_label(crate::theme::warn(), i18n::trf!("目盛り {} の位置が、ほかの目盛りの並びと合いません。隣の図の数字や別の軸の数字を取っていないか確かめてください", short(v)));
                    }
                }
                Err(_) => {}
            }
        }
        self.grid_ui(ui);
        // --- step 2: the curve, one way at a time with the settings of that way
        crate::widgets::group_gap(ui);
        ui.horizontal(|ui| {
            crate::widgets::heading_inline(ui, "② 曲線を読む");
            crate::icons::help(ui, "ふつうは「曲線をたどる」で、曲線の上を 1 回クリックします。別の曲線に移ってしまうときは「両端を指定」、それでも取れないときは「点を置いて合わせる」か「点を取る」を使います");
        });
        const WAYS: [[(Mode, &str, &str); 2]; 2] = [
            [
                (Mode::Trace, "曲線をたどる", "曲線の上を 1 回クリックすると、その曲線を左右の端までたどり、長さに沿って同じ間隔で点を足します。曲線の色 (黒・赤・青 …) を見分け、交わる所では向きの続く方をたどり、細い矢印の線や矢じりには乗りません。破線と実線が入れ替わる所 (別の曲線に移った所) で止め、ほかの線と重なって進んだ所とともに橙の丸で知らせます。たどった線はページに赤く出ます。途中で折り返す曲線は、折り返しの手前までです"),
                (Mode::Between, "両端を指定", "曲線の始点と終点を 1 回ずつクリックすると、その間でインクの上を通る道のうち、いちばん滑らかで線から外れない道を探して曲線を取ります。破線の切れ目は線の続きとして越え、交わる所はまっすぐ抜け、細い矢印の線や格子の線は避けます。束になった所や破線が実線に重なる所で、1 回のクリックのたどりが別の曲線に移るときに使います。端は近くの曲線の太さの線に寄せます。見つからなければ知らせます"),
            ],
            [
                (Mode::Through, "点を置いて合わせる", "曲線の線の上に、両端と曲がる所ごとに 1 点をクリックで置き、「合わせる」を押すと、その点を通る滑らかな曲線を線のインクに乗せて点を取ります。点はいちばん近い線に乗るので、隣の曲線より読みたい曲線の近くに置きます。たどれない曲線 (破線が別の線と何度も交わる) に使います"),
                (Mode::Points, "点を取る", "曲線の上をクリックすると点を足します。ポインタの所の値が、そばに出ます"),
            ],
        ];
        for row in &WAYS {
            let lit = row.iter().position(|w| mode == Some(w.0));
            for (w, r) in row.iter().zip(crate::widgets::segment_bar(ui, &[(row[0].1, None), (row[1].1, None)], lit)) {
                if r.on_hover_text(i18n::tr(w.2)).clicked() {
                    self.mode = if mode == Some(w.0) { None } else { Some(w.0) };
                }
            }
        }
        match self.mode {
            Some(Mode::Points) => {
                ui.checkbox(&mut self.snap, i18n::tr("曲線に合わせる")).on_hover_text(i18n::tr("クリックした所の上下 6 pt に曲線 (黒か色の線) があれば、その線の真ん中に点を置きます。灰色の格子・枠の線・グラフの中の文字は曲線として扱いません。曲線が重なっている所は、外して自分で置いてください"));
            }
            Some(Mode::Trace | Mode::Between | Mode::Through) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(i18n::tr("点の数"));
                    ui.add(egui::DragValue::new(&mut self.trace_n).range(3..=60)).on_hover_text(i18n::tr("1 本の曲線から取る点の数。曲線の長さに沿って同じ間隔で並べます (急な所にも点が入ります)"));
                    ui.checkbox(&mut self.pale, i18n::tr("薄い線")).on_hover_text(i18n::tr("薄い灰色や淡い色の曲線をたどります (ふつうは黒か濃い色の線だけを曲線として扱います)。クリックした所のいちばん近い線の色を覚え、その色だけをたどるので、色の違う格子や隣の曲線には移りません。名前で選ぶときにも使います"));
                    ui.checkbox(&mut self.fit, i18n::tr("インクに合わせる")).on_hover_text(i18n::tr("たどった線を、少ない点 (両端と曲がる所) とそこでの向きで決まる滑らかな曲線にして、線のインクに乗せ直します。破線の切れ目・交わる線・矢じりで揺れた所がならされます"));
                });
            }
            _ => {}
        }
        if self.mode == Some(Mode::Through) || !self.marks.is_empty() {
            ui.horizontal_wrapped(|ui| {
                let why_not = (self.marks.len() < 2).then_some("曲線の上に、両端の 2 点以上を置いてください");
                if crate::widgets::unless(ui, why_not, egui::Button::new(i18n::tr("合わせる"))).on_hover_text(i18n::tr("置いた点を通る滑らかな曲線を線のインクに乗せて、点を取ります")).clicked() {
                    self.want_fit = Some(std::mem::take(&mut self.marks));
                }
                if !self.marks.is_empty() && ui.small_button(i18n::tr("置いた点を消す")).on_hover_text(i18n::tr("「両端を指定」「点を置いて合わせる」で置いた点を消します")).clicked() {
                    self.marks.clear();
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(i18n::tr("名前で選ぶ"));
            ui.add(egui::TextEdit::singleline(&mut self.label).desired_width(110.0).hint_text("25°C")).on_hover_text(i18n::tr("読みたい曲線の名前を、図の中の文字のとおりに入れます (25°C、IL = 500mA、(2) など。空白は無視します)。図の下の注にある文字なら (「(2) Tj = 25 °C; typical」の 25°C)、その番号 (2) が付いた曲線を取ります"));
            let why_not = if !self.has_axes() {
                Some("先に横軸と縦軸の目盛りを 2 つずつ入れてください")
            } else if self.label.trim().is_empty() {
                Some("左の欄に曲線の名前を入れてください")
            } else {
                None
            };
            if crate::widgets::unless(ui, why_not, egui::Button::new(i18n::tr("その曲線を取る"))).on_hover_text(i18n::tr("名前の文字のそばの曲線 (引き出し線があればその先の曲線、凡例なら同じ色の曲線) を端までたどって点を取ります。先に横軸と縦軸の目盛りを入れてください")).clicked() {
                self.want_label = Some(self.label.clone());
            }
        });
        let why_not = self.plot().is_none().then_some("先に横軸と縦軸の目盛りを入れてください");
        let many = crate::widgets::segment_row(ui, &[("全部の曲線を読む", why_not), ("凡例を読む", why_not)]);
        if many[0].clone().on_hover_text(i18n::tr("枠の中の曲線を全部いっぺんに見つけ (破線も、交わる所と格子の上も)、図の中の文字と引き出し線から名前を付けて、色の線と番号で出します。読みたい曲線を 1 回クリックするか、番号のボタンを押すと、その曲線の点を取ります")).clicked() {
            self.want_all = true;
        }
        if many[1].clone().on_hover_text(i18n::tr("枠の中の凡例 (短い色の線と、その右の名前) を読み、名前のボタンを並べます。絵の名前は文字認識で読むので、少し時間がかかり、読み違えることがあります")).clicked() {
            self.want_legend = true;
        }
        if !self.candidate_names.is_empty() {
            ui.horizontal_wrapped(|ui| {
                // the curves found by it, by number and name (the colour of each on the page)
                let mut take = None;
                for (i, name) in self.candidate_names.iter().enumerate() {
                    let text = match name {
                        Some(t) => format!("{} {t}", i + 1),
                        None => format!("{}", i + 1),
                    };
                    if ui.small_button(text).on_hover_text(i18n::tr("この番号の曲線の点を取ります (ページの同じ番号の色の線)")).clicked() {
                        take = Some(i);
                    }
                }
                if let Some(i) = take {
                    self.take_candidate_at(i);
                }
            });
        }
        self.legend_ui(ui);
        if !self.points.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.strong(i18n::trf!("{} 点", self.points.len()));
                if !self.points.is_empty() && ui.small_button(i18n::tr("最後の点を消す")).on_hover_text(i18n::tr("最後に取った点を消します")).clicked() {
                    self.points.pop();
                }
                if !self.traced.is_empty() && ui.small_button(i18n::tr("最後の曲線を消す")).on_hover_text(i18n::tr("最後にたどった曲線と、その点を消します")).clicked() {
                    self.remove_last_trace();
                }
                if !self.points.is_empty() && ui.small_button(i18n::tr("全部消す")).on_hover_text(i18n::tr("取った点を全部消します (目盛りは残します)")).clicked() {
                    self.points.clear();
                    self.traced.clear();
                }
            });
        }
        // (what the last reading said, over the values: under them it was out of sight)
        if let Some((ok, m)) = &self.msg {
            ui.colored_label(if *ok { crate::theme::ok() } else { crate::theme::error() }, m);
        }
        // --- step 3: the values, and where they go
        crate::widgets::group_gap(ui);
        crate::widgets::heading_inline(ui, "③ 値を使う");
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.shift.on, i18n::tr("表の値に寄せる")).on_hover_text(i18n::tr("図が最大値 (max) の曲線しかないときなどに、読んだ曲線を表の 1 点 (typ) に合わせて全体をずらします。例: BT136 のオンの電圧の図は max なので、IT = 5 A で VT = 1.4 V (表の typ) に寄せる"));
            if self.shift.on {
                egui::ComboBox::from_id_salt("graph_shift_col").selected_text(if self.shift.first { i18n::tr("1 列目を") } else { i18n::tr("2 列目を") }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.shift.first, true, i18n::tr("1 列目を"));
                    ui.selectable_value(&mut self.shift.first, false, i18n::tr("2 列目を"));
                })
                .response
                .on_hover_text(i18n::tr("下の点の一覧の、どちらの列の値をずらすか。もう一方の列の値で場所を決めます"));
                ui.label(i18n::tr("相手の列が"));
                ui.add(egui::TextEdit::singleline(&mut self.shift.at).desired_width(56.0)).on_hover_text(i18n::tr("表の値の条件 (BT136 なら IT = 5)。点の一覧と同じ単位で入れます"));
                ui.label(i18n::tr("の所で"));
                ui.add(egui::TextEdit::singleline(&mut self.shift.to).desired_width(56.0)).on_hover_text(i18n::tr("表の値 (BT136 なら VT typ = 1.4)"));
                ui.checkbox(&mut self.shift.times, i18n::tr("掛け算で")).on_hover_text(i18n::tr("差を足す代わりに、比を掛けて寄せます (容量・利得のように、値に比例してずれるもの)"));
            }
        });
        ui.checkbox(&mut self.swap, i18n::tr("縦軸の値を先に書く")).on_hover_text(i18n::tr("ダイオードの順方向特性は横軸が電圧・縦軸が電流ですが、入れる欄は「電流 電圧」の順です。そのときは入れます"));
        match self.values() {
            Ok(v) => {
                let lines: Vec<String> = v.iter().map(|(a, b)| format!("{} {}", short(*a), short(*b))).collect();
                ui.horizontal_wrapped(|ui| {
                    if let Some(d) = self.dest
                        && ui.button(i18n::tr(d.button())).on_hover_text(i18n::tr("取った点を、部品作成フォームの欄に入れます (前の中身は置き換えます)")).clicked()
                    {
                        self.out = Some(GraphOut { dest: d, points: v.clone(), page: self.page, by: String::new(), normalized: false, vce: None });
                        self.msg = Some((true, i18n::trf!("{} 点をフォームに入れました", v.len())));
                    }
                    if ui.button(i18n::tr("写す (1 行 1 点)")).on_hover_text(i18n::tr("「値 値」の行にして、クリップボードに写します")).clicked() {
                        ui.ctx().copy_text(lines.join("\n"));
                        self.msg = Some((true, i18n::trf!("{} 点を写しました", v.len())));
                    }
                    if ui.button(i18n::tr("写す (.fit.json の形)")).on_hover_text(i18n::tr("[[値, 値], ...] の形で写します。データシートの読みのファイル (crates/part-lib/fits/*.fit.json) に貼れます")).clicked() {
                        let items: Vec<String> = v.iter().map(|(a, b)| format!("[{}, {}]", json_number(*a), json_number(*b))).collect();
                        ui.ctx().copy_text(format!("[{}]", items.join(", ")));
                        self.msg = Some((true, i18n::trf!("{} 点を .fit.json の形で写しました", v.len())));
                    }
                });
                egui::ScrollArea::vertical().id_salt("graph_points").max_height(120.0).show(ui, |ui| {
                    ui.monospace(lines.join("\n"));
                });
            }
            Err(e) => {
                ui.colored_label(crate::theme::info(), e);
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(i18n::tr("目盛りから始め直す")).on_hover_text(i18n::tr("目盛りと点を消して、いま出ているページの別の図を読み始めます (送り先の欄はそのまま)")).clicked() {
                *self = GraphReader::new(shown, self.dest);
            }
            if ui.button(i18n::tr("グラフの読み取りを終える")).on_hover_text(i18n::tr("目盛りと点を消して、この窓を閉じます")).clicked() {
                keep = false;
            }
        });
        keep
    }
}

impl GraphReader {
    /// 「数字が絵の図」: the figure's number and the values at the grid.
    fn grid_ui(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(i18n::tr("数字が絵の図 (クリックで数字が取れない)")).id_salt("graph_grid").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(i18n::tr("図"));
                ui.add(egui::TextEdit::singleline(&mut self.fig).desired_width(36.0).hint_text("33")).on_hover_text(i18n::tr("図の見出しの番号 (「Figure 33.」なら 33)。空なら、欄から開いたグラフか、いま出ているページのいちばん大きいグラフ"));
                ui.label(i18n::tr("横の値"));
                ui.add(egui::TextEdit::singleline(&mut self.xgrid).desired_width(100.0).hint_text("10..10M")).on_hover_text(i18n::tr("横軸の格子の線に印刷された値。左から順に「-40,-5,25,85,125」(値が等間隔でなくてよい。枠の線は数えない)、または両端「0..50」。対数の軸 (下の「対数」に印) は桁の範囲「10..10M」で、桁の線を細かい線の中から探します"));
                ui.label(i18n::tr("縦の値"));
                ui.add(egui::TextEdit::singleline(&mut self.ygrid).desired_width(100.0).hint_text("-120..0")).on_hover_text(i18n::tr("縦軸の格子の線に印刷された値。下から順に並べるか、両端「4.95..5.05」。対数の軸は「1..10k」"));
                if ui.button(i18n::tr("格子に目盛りを置く")).on_hover_text(i18n::tr("図の枠と格子の線を見つけ、入れた値をその線に置きます。対数の軸は、先に下の「対数」に印を付けてください。横も縦も空なら、図のまわりに印刷された数字を読んで、それぞれの線に合わせます")).clicked() {
                    self.want_grid = Some(self.grid_ask());
                }
            });
        })
        .header_response
        .on_hover_text(i18n::tr("目盛りの数字や凡例が文字でなく絵の図 (ADI など) は、図の番号と、格子の線に印刷された値を書くと、枠と格子の線を見つけて目盛りを置きます"));
    }

    /// "凡例を読む": the legend's curves, to take by name.
    fn legend_ui(&mut self, ui: &mut egui::Ui) {
        if self.legend.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let mut take = None;
            for (i, e) in self.legend.iter().enumerate() {
                // the square in the curve's colour (dark ones too), the name in the panel's text colour
                let c = Color32::from_rgb(e.colour[0], e.colour[1], e.colour[2]);
                let font = egui::TextStyle::Button.resolve(ui.style());
                let mut job = egui::text::LayoutJob::default();
                // a dark colour on a light patch, to be seen on the dark panel
                let dark = c.r().max(c.g()).max(c.b()) < 90;
                job.append("■", 0.0, egui::TextFormat { background: if dark { Color32::from_gray(200) } else { Color32::TRANSPARENT }, ..egui::TextFormat::simple(font.clone(), c) });
                job.append(&e.name, 4.0, egui::TextFormat::simple(font, ui.visuals().text_color()));
                if ui.add(egui::Button::new(job)).on_hover_text(i18n::trf!("「{}」の曲線 (この色の線) を左から右へ読み、点を取ります", e.name)).clicked() {
                    take = Some(i);
                }
            }
            if take.is_some() {
                self.want_legend_curve = take;
            }
        });
    }

    /// The name of legend entry `i`, for the message on the curve taken.
    pub fn legend_name(&self, i: usize) -> Option<String> {
        self.legend.get(i).map(|e| e.name.clone())
    }

    /// Sets an axis as log or not (for `--form-graph`: `xlog=1`).
    pub fn set_log(&mut self, across: bool, log: bool) {
        if across { self.x.log = log } else { self.y.log = log }
    }

    /// The legend's entries read.
    pub fn legend(&self) -> &[datasheet::plot_read::LegendEntry] {
        &self.legend
    }
}

/// A number for a "value value" line: plain for ordinary sizes, with an SI prefix for small ones (`10u`).
pub fn short(v: f64) -> String {
    if v != 0.0 && v.abs() < 1e-3 { part_lib::passive::eng(v) } else { part_lib::fit::num::g(v, 4) }
}

/// A number for JSON (no SI prefix).
fn json_number(v: f64) -> String {
    part_lib::fit::num::g(v, 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window draws in every way of reading, with a graph read and with nothing yet.
    #[test]
    fn the_window_draws_in_every_mode() {
        let ctx = egui::Context::default();
        for ticks in [false, true] {
            let mut g = GraphReader::new(0, Some(Dest::DiodeForward));
            if ticks {
                for (m, p, v) in [(Mode::XTick, (10.0, 100.0), "0"), (Mode::XTick, (110.0, 100.0), "1"), (Mode::YTick, (0.0, 90.0), "0.0001"), (Mode::YTick, (0.0, 10.0), "1")] {
                    g.mode = Some(m);
                    g.click(p, Some((v, p)));
                }
                g.add_trace(vec![(10.0, 90.0), (110.0, 10.0)]);
                assert!(g.values().is_ok_and(|v| !v.is_empty()));
            }
            for m in [None, Some(Mode::XTick), Some(Mode::YTick), Some(Mode::Points), Some(Mode::Trace), Some(Mode::Between), Some(Mode::Through)] {
                g.mode = m;
                let mut out = ctx.run_ui(Default::default(), |ui| assert!(g.ui(ui, 0)));
                out.textures_delta.clear();
                assert_eq!(g.mode, m);
            }
        }
    }

    #[test]
    fn a_max_curve_is_moved_onto_the_tables_value_and_a_wrong_tick_is_told() {
        // the same diode graph, read as a max curve; the table's typ: 0.7 V at 100 mA (the second column at 0.1 A)
        let mut g = GraphReader::new(2, Some(Dest::DiodeForward));
        g.click((99.0, 600.0), Some(("0.4", (100.0, 600.0))));
        g.click((501.0, 600.0), Some(("1.2", (500.0, 600.0))));
        g.click((40.0, 401.0), Some(("1", (40.0, 400.0))));
        g.click((40.0, 99.0), Some(("1000", (40.0, 100.0))));
        g.y.scale = 1;
        g.click((300.0, 200.0), None);
        g.click((200.0, 300.0), None);
        let p = g.plot().unwrap();
        assert_eq!((p.x0, p.x1, p.y0, p.y1), (100.0, 500.0, 100.0, 400.0));
        g.shift = ShiftInput { on: true, first: false, at: "0.1".into(), to: "0.7".into(), times: false };
        let v = g.values().unwrap();
        // the voltages (second column) 0.1 V lower: 0.5 V at 10 mA, 0.7 V at 100 mA
        assert!((v[0].1 - 0.5).abs() < 1e-9 && (v[1].1 - 0.7).abs() < 1e-9, "{v:?}");
        g.shift.at = "5".into();
        assert!(g.values().unwrap_err().contains("範囲"));
        g.shift.to = "x".into();
        assert!(g.values().unwrap_err().contains("数字"));
        // a "0.8" taken 50 points right of its place (300): off the line the 0.4, 1.0 and 1.2 make
        g.x.ticks.push((350.0, "0.8".into()));
        g.x.ticks.push((400.0, "1.0".into()));
        assert_eq!(g.x.axis().unwrap().misplaced(), vec![0.8]);
    }

    #[test]
    fn clicking_labels_then_the_curve_gives_the_points_in_the_forms_order() {
        // a diode graph: VF across (0.4 V at x = 100, 1.2 V at x = 500), IF up on a log axis in mA (1 at y = 400, 1000 at y = 100)
        let mut g = GraphReader::new(2, Some(Dest::DiodeForward));
        assert_eq!(g.mode, Some(Mode::XTick));
        g.click((99.0, 600.0), Some(("0.4", (100.0, 600.0))));
        g.click((501.0, 600.0), Some(("1.2", (500.0, 600.0))));
        assert_eq!(g.mode, Some(Mode::YTick), "two ticks across: on to the vertical axis");
        g.click((40.0, 401.0), Some(("1", (40.0, 400.0))));
        g.click((40.0, 99.0), Some(("1000", (40.0, 100.0))));
        assert_eq!(g.mode, Some(Mode::Points));
        g.y.scale = 1; // mA
        g.click((300.0, 200.0), None);
        g.click((200.0, 300.0), None);
        let v = g.values().unwrap();
        // swapped (current first) and sorted by current: 10 mA at 0.6 V, 100 mA at 0.8 V
        assert!((v[0].0 - 0.01).abs() < 1e-12 && (v[0].1 - 0.6).abs() < 1e-9, "{v:?}");
        assert!((v[1].0 - 0.1).abs() < 1e-12 && (v[1].1 - 0.8).abs() < 1e-9, "{v:?}");
        assert_eq!(short(v[0].0), "0.01");
        assert_eq!(short(2e-5), "20u");
    }

    #[test]
    fn axes_read_from_the_page_leave_one_click_on_the_curve() {
        use datasheet::axes::{ReadAxes, ReadAxis};
        let mut g = GraphReader::new(6, Some(Dest::OptoLed));
        let ticks = |v: &[(f32, &str)]| v.iter().map(|(a, t)| (*a, t.to_string())).collect();
        g.set_axes(&ReadAxes {
            x: ReadAxis { ticks: ticks(&[(100.0, "0"), (150.0, "0.5"), (200.0, "1.0")]), log: false, prefix: 1.0 },
            y: ReadAxis { ticks: ticks(&[(50.0, "500"), (100.0, "50"), (150.0, "5")]), log: true, prefix: 1e-3 },
        });
        assert_eq!(g.mode, Some(Mode::Trace));
        assert!(g.has_axes() && g.y.log && !g.x.log);
        assert_eq!(SCALES[g.y.scale].1, 1e-3, "(mA)");
        g.points.push((150.0, 100.0));
        // swapped for the LED field: 50 mA at 0.5 V
        let v = g.values().unwrap();
        assert!((v[0].0 - 0.05).abs() < 1e-9 && (v[0].1 - 0.5).abs() < 1e-9, "{v:?}");
        // axes that do not make two ticks each leave the reading as it was
        let mut g = GraphReader::new(6, None);
        g.set_axes(&ReadAxes { x: ReadAxis { ticks: vec![], log: false, prefix: 1.0 }, y: ReadAxis { ticks: vec![], log: false, prefix: 1.0 } });
        assert_eq!(g.mode, Some(Mode::XTick));
    }

    #[test]
    fn a_traced_curve_adds_points_along_it_and_goes_away_as_one() {
        let mut g = GraphReader::new(0, None);
        g.click((100.0, 0.0), Some(("0", (100.0, 0.0))));
        g.click((200.0, 0.0), Some(("1", (200.0, 0.0))));
        g.click((0.0, 300.0), Some(("0", (0.0, 300.0))));
        g.click((0.0, 100.0), Some(("1", (0.0, 100.0))));
        g.points.push((150.0, 200.0));
        g.trace_n = 5;
        // a straight line from (0, 0) to (1, 1) in values, traced every half point
        let path: Vec<(f32, f32)> = (0..=200).map(|i| (100.0 + i as f32 * 0.5, 300.0 - i as f32)).collect();
        g.add_trace(path);
        let v = g.values().unwrap();
        assert_eq!(v.len(), 6, "{v:?}");
        assert!(v.iter().any(|p| (p.0 - 0.25).abs() < 1e-6 && (p.1 - 0.25).abs() < 1e-6), "{v:?}");
        // nothing near the click: a message, no points
        g.add_trace(vec![]);
        assert_eq!(g.points.len(), 6);
        assert!(g.msg.as_ref().is_some_and(|m| !m.0));
        // 「最後の曲線を消す」 takes that curve's points and leaves the one picked by hand
        g.remove_last_trace();
        assert_eq!(g.points, vec![(150.0, 200.0)]);
    }

    #[test]
    fn two_ends_and_points_placed_become_requests_and_a_doubtful_trace_is_told() {
        let mut g = GraphReader::new(0, None);
        // 「両端を指定」: the first click waits, the second asks the window for the curve between
        g.mode = Some(Mode::Between);
        g.click((10.0, 20.0), None);
        assert_eq!(g.want_between, None);
        g.click((50.0, 60.0), None);
        assert_eq!(g.want_between, Some(((10.0, 20.0), (50.0, 60.0))));
        assert!(g.marks.is_empty());
        // 「点を置いて合わせる」: the points stay until 「合わせる」 (here by hand)
        g.mode = Some(Mode::Through);
        g.click((1.0, 2.0), None);
        g.click((3.0, 4.0), None);
        assert_eq!(g.marks.len(), 2);
        // nothing made: told why, no points
        g.add_made(vec![], true, &[]);
        assert!(g.msg.as_ref().is_some_and(|m| !m.0) && g.points.is_empty());
        // a trace that stopped where its line changed from dashed to solid: told, and the spot ringed
        let path: Vec<(f32, f32)> = (0..=40).map(|i| (i as f32, i as f32)).collect();
        let t = datasheet::graph::Trace { path: path.clone(), style_changes: vec![(40.0, 40.0)], ..Default::default() };
        g.add_traced(&t, path);
        assert_eq!(g.doubts, vec![(40.0, 40.0)]);
        assert!(g.msg.as_ref().is_some_and(|m| m.1.contains("破線と実線")), "{:?}", g.msg);
        assert_eq!(g.points.len(), 12);
        // a curve between two ends with another way nearly as cheap beside a stretch: told, its ends and middle ringed
        let path: Vec<(f32, f32)> = (0..=40).map(|i| (i as f32, 50.0)).collect();
        let other: Vec<(f32, f32)> = (10..=30).map(|i| (i as f32, 55.0)).collect();
        g.add_made(path, true, &[other]);
        assert_eq!(g.doubts, vec![(10.0, 55.0), (20.0, 55.0), (30.0, 55.0)]);
        assert!(g.msg.as_ref().is_some_and(|m| m.1.contains("別の道が 1 か所")), "{:?}", g.msg);
    }

    #[test]
    fn a_tick_off_the_labels_waits_for_its_value() {
        let mut g = GraphReader::new(0, None);
        g.click((10.0, 0.0), None);
        g.click((110.0, 0.0), None);
        let e = g.values().unwrap_err();
        assert!(e.contains("横軸") && e.contains("読めません"), "{e}");
        g.x.ticks[0].1 = "0".into();
        g.x.ticks[1].1 = "5".into();
        assert!(g.values().unwrap_err().contains("縦軸"));
    }

    #[test]
    fn all_the_curves_read_are_shown_named_and_one_is_taken_by_its_button() {
        use datasheet::plot_curves::{PlotCurve, PlotCurves};
        let mut g = GraphReader::new(0, None);
        for (m, at) in [(Mode::XTick, (10.0, 0.0)), (Mode::XTick, (110.0, 0.0)), (Mode::YTick, (0.0, 110.0)), (Mode::YTick, (0.0, 10.0))] {
            g.mode = Some(m);
            g.click(at, None);
        }
        g.x.ticks[0].1 = "0".into();
        g.x.ticks[1].1 = "10".into();
        g.y.ticks[0].1 = "0".into();
        g.y.ticks[1].1 = "100".into();
        g.y.scale = SCALES.iter().position(|s| s.1 == 1e-3).unwrap();
        let a = g.read_axes().unwrap();
        assert_eq!((a.y.ticks[1].1.as_str(), a.y.prefix), ("100", 1e-3), "the ticks as typed, the unit's prefix");
        let curve = |y: f32, name: Option<&str>| PlotCurve { path: (0..=10).map(|i| (10.0 + 10.0 * i as f32, y)).collect(), dashed: false, name: name.map(String::from), values: vec![] };
        let frame = datasheet::Rect { x0: 10.0, y0: 10.0, x1: 110.0, y1: 110.0 };
        g.show_plot(PlotCurves { frame, axes: Some(a), grid: None, labels: vec![], curves: vec![curve(30.0, Some("5 V")), curve(80.0, None)] });
        assert_eq!((g.candidates.len(), g.candidate_names.clone()), (2, vec![Some("5 V".to_string()), None]));
        assert!(g.has_frame() && g.msg.as_ref().is_some_and(|m| m.0 && m.1.contains("2 本")), "{:?}", g.msg);
        g.take_candidate_at(0);
        assert!(g.candidates.is_empty() && g.candidate_names.is_empty(), "the others are put away");
        assert!(g.points.len() >= 10, "points spread along it");
        assert!(g.msg.as_ref().is_some_and(|m| m.1.contains("5 V")), "{:?}", g.msg);
        // y 30 of 110..10 is 80 of 0..100, read in m: 0.08
        assert!(g.values().unwrap().iter().all(|v| (v.0 - 0.08).abs() < 1e-6 || (v.1 - 0.08).abs() < 1e-6), "{:?}", g.values());
    }

    #[test]
    fn the_grid_sets_both_axes_and_the_frame_on_the_figures_page() {
        let mut g = GraphReader::new(3, Some(Dest::RegNoise));
        g.set_figure("Figure 33. Output Noise Spectral Density vs. Frequency", datasheet::Rect { x0: 300.0, y0: 40.0, x1: 560.0, y1: 280.0 });
        g.ask_grid("", "1..10M", "1..10k");
        let ask = g.want_grid.take().unwrap();
        assert_eq!((ask.fig.as_str(), ask.xlog, ask.ylog), ("33", true, true), "the number from the caption, the field's log axes");
        g.points.push((1.0, 1.0));
        let ticks = |v: &[(f32, f64)]| v.iter().map(|&(at, value)| Tick { at, value }).collect::<Vec<_>>();
        let frame = datasheet::Rect { x0: 369.0, y0: 83.0, x1: 548.0, y1: 226.0 };
        // the figure on another page: the point placed on page 4 goes
        g.set_grid(10, frame, Some(ticks(&[(369.0, 1.0), (547.4, 1e7)])), Some(ticks(&[(225.9, 1.0), (83.4, 1e4)])));
        assert_eq!((g.page, g.points.len(), g.mode), (10, 0, Some(Mode::Trace)));
        assert_eq!(g.x.ticks[1].1, "1e+07");
        assert_eq!(g.plot(), Some(frame), "the frame is the plot");
        let v = g.value_at((458.2, 154.65)).unwrap();
        assert!((v.0 / 3162.0 - 1.0).abs() < 0.01 && (v.1 / 100.0 - 1.0).abs() < 0.01, "{v:?}");
        g.set_legend(vec![]);
        assert!(g.msg.as_ref().is_some_and(|m| !m.0));
    }

    #[test]
    fn a_click_near_a_candidate_takes_it_whole() {
        let mut g = GraphReader::new(0, None);
        let low: Vec<(f32, f32)> = (0..20).map(|i| (100.0 + 5.0 * i as f32, 200.0)).collect();
        let high: Vec<(f32, f32)> = (0..20).map(|i| (100.0 + 5.0 * i as f32, 150.0)).collect();
        g.show_candidates(vec![low, high.clone()]);
        assert_eq!(g.take_candidate((300.0, 175.0)), None, "far from both: the click traces as usual");
        assert_eq!(g.take_candidate((131.0, 152.0)), Some(high));
        assert!(g.candidates.is_empty(), "the others are put away");
    }
}
