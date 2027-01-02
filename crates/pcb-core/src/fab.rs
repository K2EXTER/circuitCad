//! Ordering a board: the rules of a few low-cost fabs for 2-layer boards, and a pre-flight check
//! that tells a beginner whether the design is ready to be sent.
//!
//! The numbers are the fabs' published minimums for a standard 2-layer, 1.6 mm, 1 oz board as of
//! 2026 and are for orientation only: always look at the fab's own page before ordering (the URL
//! is in each preset).

use crate::drc;
use crate::geom::{inside_polygon, signed_area};
use crate::model::*;

#[derive(Clone, Debug)]
pub struct FabPreset {
    pub id: &'static str,
    pub name: &'static str,
    /// One line for the drop-down.
    pub summary: &'static str,
    pub min_track_width: f64,
    pub min_clearance: f64,
    pub edge_clearance: f64,
    pub min_drill: f64,
    pub min_annular_ring: f64,
    /// The board left between two holes, wall to wall (mm): between vias, and beside a component's hole.
    pub via_hole_gap: f64,
    pub pad_hole_gap: f64,
    /// The thinnest silk line and the smallest silk text the fab prints (mm; text: the height of the letters).
    pub min_silk_width: f64,
    pub min_silk_text: f64,
    /// The size (mm, either way round) up to which the cheapest price tier applies; `None` when the price does not step with it.
    pub cheap_size: Option<(f64, f64)>,
    /// Suggested defaults when drawing (track width, via diameter, via drill).
    pub track_width: f64,
    pub via_diameter: f64,
    pub via_drill: f64,
    pub url: &'static str,
    /// Things the numbers do not capture.
    pub notes: &'static [&'static str],
    /// How to place the order, in order.
    pub steps: &'static [&'static str],
}

pub const PRESETS: &[FabPreset] = &[
    FabPreset {
        id: "standard",
        name: "標準 (安全側)",
        summary: "線幅・間隔 0.15mm / 穴 0.3mm。ほとんどの低価格2層で通る控えめな値",
        min_track_width: 0.15,
        min_clearance: 0.15,
        edge_clearance: 0.3,
        min_drill: 0.3,
        min_annular_ring: 0.13,
        via_hole_gap: 0.28,
        pad_hole_gap: 0.45,
        min_silk_width: 0.15,
        min_silk_text: 0.8,
        cheap_size: None,
        track_width: 0.25,
        via_diameter: 0.6,
        via_drill: 0.3,
        url: "",
        notes: &["発注先が決まっていないときの値です。決まったら、その発注先を選び直してください"],
        steps: &["発注先のサイトで「ガーバーファイルをアップロード」を選び、書き出した zip を渡します", "板厚 1.6mm・2層・銅箔 1oz が標準です"],
    },
    FabPreset {
        id: "jlcpcb",
        name: "JLCPCB (2層)",
        summary: "線幅 0.127mm / 間隔 0.2mm / ビア穴 0.3mm・外径 0.6mm",
        min_track_width: 0.127,
        min_clearance: 0.2,
        edge_clearance: 0.3,
        min_drill: 0.3,
        min_annular_ring: 0.15,
        via_hole_gap: 0.2,
        pad_hole_gap: 0.45,
        min_silk_width: 0.15,
        min_silk_text: 1.0,
        cheap_size: Some((100.0, 100.0)),
        track_width: 0.25,
        via_diameter: 0.6,
        via_drill: 0.3,
        url: "https://jlcpcb.com/capabilities/pcb-capabilities",
        notes: &[
            "線同士は 0.127mm まで近づけられますが、ビア・パッドと線の間は 0.2〜0.25mm 必要なため、間隔は 0.2mm にしています",
            "ビア穴の下限は 0.3mm、ビア外径は 0.5mm 以上。製造時にアニュラリングは 0.15mm に広げられます",
            "100×100mm 以内だと、最も安い料金の枠に入ります",
        ],
        steps: &[
            "jlcpcb.com にログインし、「今すぐ注文」→「ガーバーファイルを追加」で `基板名_gerber.zip` をアップロードします",
            "層数 2・板厚 1.6mm・銅箔 1oz は初期値のままで構いません。プレビューで外形と穴が想定どおりか確認します",
            "部品実装 (SMT) も頼むときは、`-BOM.csv` と `-CPL.csv` をアップロードします。部品は JLCPCB の部品ライブラリの番号 (LCSC番号) で指定します",
            "見積もりを確認して注文します (画面は変更されることがあります)",
        ],
    },
    FabPreset {
        id: "pcbway",
        name: "PCBWay (2層)",
        summary: "線幅・間隔 0.15mm / 穴 0.3mm / アニュラリング 0.15mm",
        min_track_width: 0.15,
        min_clearance: 0.15,
        edge_clearance: 0.3,
        min_drill: 0.3,
        min_annular_ring: 0.15,
        via_hole_gap: 0.28,
        pad_hole_gap: 0.4064,
        min_silk_width: 0.15,
        min_silk_text: 0.8,
        cheap_size: Some((100.0, 100.0)),
        track_width: 0.25,
        via_diameter: 0.6,
        via_drill: 0.3,
        url: "https://www.pcbway.com/capabilities.html",
        notes: &[
            "実際の下限は線幅・間隔 0.1mm、穴 0.2mm ほどですが、料金が上がらない余裕のある値 (0.15mm / 0.3mm) にしています",
            "アニュラリング (穴のまわりの銅の幅) は 0.15mm 以上",
        ],
        steps: &[
            "pcbway.com で「PCB クイック見積もり」を開き、層数 2・板厚 1.6mm などを選びます",
            "「ガーバーファイルを追加」で `基板名_gerber.zip` をアップロードし、プレビューで確認します",
            "部品実装も頼むときは、`-BOM.csv` と `-CPL.csv` を追加します",
            "見積もりを確認して注文します (画面は変更されることがあります)",
        ],
    },
    FabPreset {
        id: "oshpark",
        name: "OSH Park (2層)",
        summary: "線幅・間隔 6mil (0.152mm) / 穴 10mil (0.254mm) / アニュラリング 5mil",
        min_track_width: 0.152,
        min_clearance: 0.152,
        edge_clearance: 0.381,
        min_drill: 0.254,
        min_annular_ring: 0.127,
        via_hole_gap: 0.127,
        pad_hole_gap: 0.127,
        min_silk_width: 0.127,
        min_silk_text: 0.8,
        cheap_size: None,
        track_width: 0.25,
        via_diameter: 0.6,
        via_drill: 0.3,
        url: "https://docs.oshpark.com/services/",
        notes: &["基板の面積で値段が決まり、同じ基板が3枚届きます", "基板の端から銅までは 15mil (0.381mm) 空けます"],
        steps: &[
            "oshpark.com にログインし、「New Project」で `基板名_gerber.zip` をアップロードします",
            "表示された基板の絵で、外形と穴を確認します",
            "価格を確認して注文します (画面は変更されることがあります)",
        ],
    },
];

pub fn preset(id: &str) -> Option<&'static FabPreset> {
    PRESETS.iter().find(|p| p.id == id)
}

impl FabPreset {
    /// The design rules the DRC should enforce for this fab.
    pub fn apply_rules(&self, rules: &mut Rules) {
        rules.min_track_width = self.min_track_width;
        rules.min_clearance = self.min_clearance;
        rules.edge_clearance = self.edge_clearance;
        rules.min_drill = self.min_drill;
        rules.min_annular_ring = self.min_annular_ring;
        rules.via_hole_gap = self.via_hole_gap;
        rules.pad_hole_gap = self.pad_hole_gap;
        rules.min_silk_width = self.min_silk_width;
        rules.min_silk_text = self.min_silk_text;
    }

    /// True when `rules` are at least as strict as this fab's minimums.
    pub fn covered_by(&self, rules: &Rules) -> bool {
        let eps = 1e-9;
        rules.min_track_width + eps >= self.min_track_width
            && rules.min_clearance + eps >= self.min_clearance
            && rules.edge_clearance + eps >= self.edge_clearance
            && rules.min_drill + eps >= self.min_drill
            && rules.min_annular_ring + eps >= self.min_annular_ring
            && rules.via_hole_gap + eps >= self.via_hole_gap
            && rules.pad_hole_gap + eps >= self.pad_hole_gap
            && rules.min_silk_width + eps >= self.min_silk_width
            && rules.min_silk_text + eps >= self.min_silk_text
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Ok,
    /// Good to know, nothing to fix.
    Info,
    /// Can be ordered, but probably not what was meant.
    Warn,
    /// Must be fixed before ordering.
    Error,
}

#[derive(Clone, Debug)]
pub struct Check {
    pub level: Level,
    pub title: String,
    /// Why it matters and how to fix it.
    pub detail: String,
    pub at: Option<Point>,
    /// The other places the same note is about (`at` is the first of them), so all can be marked on the board.
    pub also: Vec<Point>,
    /// What the check found, one by one, when each can be accepted for itself (`drc::accept`).
    pub findings: Vec<drc::Violation>,
}

fn check(level: Level, title: impl Into<String>, detail: impl Into<String>, at: Option<Point>) -> Check {
    Check { level, title: title.into(), detail: detail.into(), at, also: vec![], findings: vec![] }
}

impl Check {
    fn with_also(mut self, places: impl IntoIterator<Item = Point>) -> Check {
        let at = self.at;
        self.also = places.into_iter().filter(|p| Some(*p) != at).collect();
        self
    }

    /// The findings behind the check: their places, and the list they are accepted from.
    fn with_findings(mut self, found: &[drc::Violation]) -> Check {
        self.findings = found.to_vec();
        self.with_also(found.iter().map(|x| x.at))
    }
}

/// A copper drop above this (V) at a declared current is worth a look before ordering.
const MAX_DROP_V: f64 = 0.1;

/// The check for a board that no longer matches its schematic (`summary` says how). A different net, or a part that is only on one side, makes
/// the ordered board a different circuit from the one simulated, so it blocks; a changed value or footprint only warns.
pub fn schematic_sync_check(summary: &str, blocking: bool) -> Check {
    check(
        if blocking { Level::Error } else { Level::Warn },
        "回路図と基板が合っていません",
        format!("{summary}。回路図を直したあと、基板で「回路図から取り込み」を押していないようです。このまま発注すると、シミュレーションした回路と違う基板が届きます。基板の画面の左パネルで「回路図から取り込み」を押し、必要なら配線をやり直しましょう"),
        None,
    )
}

/// The start of the title of the check for part silk drawn by an older version (the app shows its fix button under it).
pub const STALE_SILK_TITLE: &str = "シルクの印が今の部品の形より少ない部品があります";

/// The start of the title of the note about chips that may stand up in the oven (the app shows its fix button under it).
pub const TOMBSTONE_TITLE: &str = "左右の銅の量が違い、リフローで立ちやすい小さなチップ部品があります";

/// The title of the note to print the board at full size and try the real parts on it (the app shows its save button under it).
pub const PRINT_CHECK_TITLE: &str = "原寸で印刷して、実物の部品を当ててみましょう";

/// Everything a beginner should look at before sending the files.
pub fn preflight(board: &Board, fab: Option<&FabPreset>) -> Vec<Check> {
    let mut out = vec![];

    // outline
    let area = if board.outline.len() >= 3 { signed_area(&board.outline).abs() } else { 0.0 };
    if area < 1.0 {
        out.push(check(Level::Error, "基板の外形がありません", "基板の形 (外形) が決まっていません。手順①の「部品を並べて外形を決める」か、外形ツール (「手で描く」タブ) で決めましょう。発注には外形が必要です", None));
        return out;
    }
    let (mut lo, mut hi) = (Point::new(f64::MAX, f64::MAX), Point::new(f64::MIN, f64::MIN));
    for p in &board.outline {
        lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    out.push(check(Level::Ok, format!("基板の大きさ {:.1} × {:.1} mm", hi.x - lo.x, hi.y - lo.y), "外形が決まっています", None));

    // the presets are for two-layer orders
    if board.inner_layers > 0 {
        let n = board.inner_layers as usize + 2;
        out.push(check(
            Level::Warn,
            format!("{n} 層の基板です (内層 {} 枚)", board.inner_layers),
            format!("書き出した zip には内層のファイル (.G1 …) が入ります。発注の画面で層数を {n} 層にし、層構成 (積層) と板厚を発注先の指定に合わせてください。プリセットの寸法の値は 2 層向けなので、内層のある基板は発注先の「多層」の製造能力で確かめましょう"),
            None,
        ));
    }

    // parts must be on the board
    let outside: Vec<&Part> = board.parts.iter().filter(|p| !inside_polygon(&board.outline, p.pos)).collect();
    if let Some(first) = outside.first() {
        let names: Vec<&str> = outside.iter().take(5).map(|p| p.refdes.as_str()).collect();
        out.push(check(
            Level::Error,
            format!("基板の外に部品があります: {}{}", names.join(", "), if outside.len() > 5 { " ほか" } else { "" }),
            "回路図から取り込んだ部品は、最初は基板の右の外側に並びます。ドラッグして基板の上に置きましょう",
            Some(first.pos),
        ).with_also(outside.iter().map(|p| p.pos)));
    } else if !board.parts.is_empty() {
        out.push(check(Level::Ok, format!("部品 {} 個はすべて基板の上にあります", board.parts.len()), "", None));
    }

    // routing
    let airwires = crate::ratsnest::open_connections(board);
    if let Some(w) = airwires.first() {
        out.push(check(
            Level::Error,
            format!("未配線が {} 本あります (黄色の線)", airwires.len()),
            "つながっていない接続が残っています。「配線」ツールで手でつなぐか、「自動配線」に任せましょう",
            Some(w.a),
        ).with_also(airwires.iter().map(|w| w.a)));
    } else {
        out.push(check(Level::Ok, "すべて配線されています", "", None));
    }

    // design rules, first the board's own, then the fab's
    // (what the designer accepted is left out of every list from here on, and named at the end)
    let mut kept: Vec<(drc::Violation, String)> = vec![];
    let mut open = |found: Vec<drc::Violation>| {
        let (open, accepted) = drc::split_accepted(board, found);
        for a in accepted {
            if !kept.contains(&a) {
                kept.push(a);
            }
        }
        open
    };
    let own = open(drc::check_final(board));
    if let Some(v) = own.first() {
        out.push(check(Level::Error, format!("DRC 違反が {} 件あります", own.len()), format!("例: {}。一覧の行をクリックすると場所へ移動します", v.message), Some(v.at)).with_findings(&own));
    } else {
        out.push(check(Level::Ok, "DRC (設計ルールチェック) に違反はありません", "", None));
    }
    if let Some(f) = fab {
        if !f.covered_by(&board.rules) {
            let mut strict = board.clone();
            f.apply_rules(&mut strict.rules);
            // rules may also be stricter than the fab in some fields: keep the stricter value
            strict.rules.min_track_width = strict.rules.min_track_width.max(board.rules.min_track_width);
            strict.rules.min_clearance = strict.rules.min_clearance.max(board.rules.min_clearance);
            strict.rules.edge_clearance = strict.rules.edge_clearance.max(board.rules.edge_clearance);
            strict.rules.min_drill = strict.rules.min_drill.max(board.rules.min_drill);
            strict.rules.min_annular_ring = strict.rules.min_annular_ring.max(board.rules.min_annular_ring);
            strict.rules.via_hole_gap = strict.rules.via_hole_gap.max(board.rules.via_hole_gap);
            strict.rules.pad_hole_gap = strict.rules.pad_hole_gap.max(board.rules.pad_hole_gap);
            let v = open(drc::check_final(&strict));
            if let Some(first) = v.first() {
                out.push(check(
                    Level::Error,
                    format!("{} のルールでは違反が {} 件あります", f.name, v.len()),
                    format!("例: {}。線を太く・離す、穴やパッドを大きくするなどで直します。「ルールを{}にする」を押すと、DRC もこのルールで調べます", first.message, f.name),
                    Some(first.at),
                ).with_findings(&v));
            } else {
                out.push(check(Level::Warn, format!("DRC のルールが {} より緩くなっています", f.name), "今の設計は発注先のルールを満たしていますが、DRC の設定が緩いままです。「ルールを発注先に合わせる」を押しておくと、あとで直したときも守られます", None));
            }
        } else {
            out.push(check(Level::Ok, format!("{} の最小値を満たしています", f.name), "", None));
        }
    }

    // track widths against the currents the user declared
    let conn = drc::connectivity(board);
    let widths = crate::current::net_widths(board, &conn, &crate::current::CopperSpec::default());
    let thin: Vec<&crate::current::NetWidth> = widths.iter().filter(|w| w.too_thin()).collect();
    if let Some(first) = thin.first() {
        out.push(check(
            Level::Warn,
            format!("電流に対して配線が細いネットがあります: {}", thin.iter().take(4).map(|w| w.net.as_str()).collect::<Vec<_>>().join(", ")),
            format!(
                "例: {} は {:.1} A を流す設定で、{:.2} mm 以上 (銅箔 35µm・温度上昇 10℃ の目安) が必要ですが、細い所は {:.2} mm です。細い配線は熱を持ち、焼けたり基板が傷んだりします。左の「配線の太さ」で「推奨幅にする」を押しましょう",
                first.net, first.amps, first.needed, first.thinnest.unwrap_or(0.0)
            ),
            first.at,
        ));
    } else if !widths.is_empty() {
        out.push(check(Level::Ok, format!("電流を設定したネット {} 本は、配線の太さが足りています", widths.len()), "", None));
    }

    // track widths against the impedance a net class asks for (the field solver's figure; the maker's stack-up is what it rests on)
    let wanted = board.net_classes.iter().filter(|c| c.impedance.is_some() && !c.nets.is_empty()).count();
    if wanted > 0 {
        let off = crate::impedance::check_targets(board, 0.1);
        if let Some(first) = off.first() {
            out.push(
                check(
                    Level::Warn,
                    format!("目標のインピーダンスから外れた配線があります: {}", off.iter().take(4).map(|i| i.net.as_str()).collect::<Vec<_>>().join(", ")),
                    format!(
                        "例: {} は {:.0} Ω を目標にしていますが、{:.2} mm の配線は約 {:.0} Ω です。ネットの設定の窓の「目標の線幅にする」で、そろえられます。値は、層構成 (誘電率・層の間隔・銅箔・レジスト) から電界ソルバで求めたものです。入れた層構成が発注先のものと違えば値も違うので、発注先の積層構成と、そこの計算の値も確かめてください",
                        first.net, first.target, first.worst_width, first.worst_z
                    ),
                    Some(first.at),
                )
                .with_also(off.iter().map(|i| i.at)),
            );
        } else {
            out.push(check(Level::Ok, format!("インピーダンスを決めたネット {} 組の配線は、目標に合っています (電界ソルバ)", wanted), "", None));
        }
    }

    // tracks long enough to act as transmission lines (the delay of the longest way against the edge's rise time)
    let lines = crate::tline::long_lines(board);
    if let Some(first) = lines.first() {
        // a rise time the class gives is the designer's: a warning; the rule of thumb only says where to look
        let level = if lines.iter().any(|l| l.from == crate::tline::RiseFrom::Class) { Level::Warn } else { Level::Info };
        let rise = match first.from {
            crate::tline::RiseFrom::Class => format!("ネットクラスの立ち上がり時間 {} ns", first.rise_ns),
            crate::tline::RiseFrom::Default => format!("立ち上がり時間の目安 {} ns (速いマイコンのピン。ネットの設定の窓の「ルール」で、ドライバのデータシートの値に変えられます)", first.rise_ns),
        };
        out.push(
            check(
                level,
                format!("伝送線路として振る舞う長さの配線があります: {}", lines.iter().take(4).map(|l| l.net.as_str()).collect::<Vec<_>>().join(", ")),
                format!(
                    "例: {} の {} から {} までは {:.0} mm で、信号が届くまで約 {:.0} ps かかります。{}の 1/6 ({:.0} ps、配線で約 {:.0} mm) を超えると、端で跳ね返った信号が重なり、波形が行き過ぎたり揺れたり (リンギング) します。クロックでは 2 回数えることもあります。配線を短くするか、ドライバのそばに 22〜47 Ω ほどの直列の抵抗 (ダンピング抵抗) を入れましょう",
                    first.net, first.ends.0, first.ends.1, first.length, first.delay_ps, rise, first.rise_ns * 1000.0 * crate::tline::FRACTION, first.critical_mm
                ),
                Some(first.at),
            )
            .with_also(lines.iter().map(|l| l.at)),
        );
    }

    // silk screen
    let silk = open(drc::silk_checks(board));
    if let Some(first) = silk.first() {
        out.push(check(Level::Warn, format!("シルク (白い印刷) に気になる所が {} 件あります", silk.len()), format!("例: {}", first.message), Some(first.at)).with_findings(&silk));
    }
    // part outlines drawn by an older version: a polarity mark the footprint has now can be missing
    let stale = board.stale_part_silk();
    if !stale.is_empty() {
        let at: Vec<Point> = stale.iter().filter_map(|r| board.parts.iter().find(|p| &p.refdes == r)).map(|p| p.pos).collect();
        let names: Vec<&str> = stale.iter().take(8).map(String::as_str).collect();
        out.push(
            check(
                Level::Warn,
                format!("{STALE_SILK_TITLE}: {}{}", names.join(", "), if stale.len() > 8 { " ほか" } else { "" }),
                "古い版で置いた部品は、ダイオードのカソードの帯やタンタルコンデンサの + のような、向きを示す印が欠けていることがあります。印がないと、はんだ付けで向きを間違えやすくなります。「部品のシルクを作り直す」(ccad では board silkline refresh) で、いまのフットプリントの形に描き直せます。部品の位置と配線は変わりません",
                at.first().copied(),
            )
            .with_also(at),
        );
    }

    // solder mask strips between pads
    let dams = open(drc::mask_dam_checks(board));
    if let Some(first) = dams.first() {
        out.push(check(Level::Warn, format!("ソルダーマスクの帯が細すぎるパッドの間が {} 箇所あります", dams.len()), format!("例: {}", first.message), Some(first.at)).with_findings(&dams));
    }

    // other copper in the mask openings of the pads
    let windows = open(drc::mask_window_checks(board));
    if let Some(first) = windows.first() {
        out.push(check(Level::Warn, format!("レジストの窓から、ほかのネットの銅がのぞく (ずれるとのぞく) パッドが {} 箇所あります", windows.len()), format!("例: {}", first.message), Some(first.at)).with_findings(&windows));
    }

    // narrow gaps inside one net's copper (a thin branch beside a wide track)
    let slits = open(drc::slit_checks(board));
    if let Some(first) = slits.first() {
        out.push(check(Level::Warn, format!("同じネットの銅箔の間に、最小間隔より狭いすき間が {} 箇所あります", slits.len()), format!("例: {}", first.message), Some(first.at)).with_findings(&slits));
    }

    // differential pairs: length and spacing
    let pairs = open(crate::diffpair::check_pairs(board));
    if let Some(first) = pairs.first() {
        out.push(check(Level::Warn, format!("差動ペアに気になる所が {} 件あります", pairs.len()), format!("例: {}", first.message), Some(first.at)).with_findings(&pairs));
    }

    // heat pads without thermal vias
    let thermal = open(drc::thermal_via_checks(board));
    if let Some(first) = thermal.first() {
        out.push(check(Level::Warn, format!("放熱パッドにサーマルビアが足りない部品が {} 個あります", thermal.len()), format!("例: {}", first.message), Some(first.at)).with_findings(&thermal));
    }

    // vias that drink the solder of a pad, and small chips that stand up in the oven
    let holes = open(drc::via_in_pad_checks(board));
    if let Some(first) = holes.first() {
        out.push(check(Level::Warn, format!("はんだ付けするパッドの中に、ビアの穴があります ({} 箇所)", holes.len()), format!("例: {}", first.message), Some(first.at)).with_findings(&holes));
    }
    let standing = open(drc::tombstone_checks(board));
    if let Some(first) = standing.first() {
        out.push(check(Level::Info, format!("{TOMBSTONE_TITLE} ({} 個)", standing.len()), format!("例: {}", first.message), Some(first.at)).with_findings(&standing));
    }

    // slivers and islands of the copper pours
    let (covered, pours): (Vec<_>, Vec<_>) = open(drc::zone_checks(board)).into_iter().partition(|x| x.message.contains("上書き"));
    if let Some(first) = covered.first() {
        out.push(check(Level::Warn, format!("ベタ (ゾーン) が、あとから置いた別のネットのベタに上書きされている所が {} 個あります", covered.len()), format!("例: {}", first.message), Some(first.at)).with_findings(&covered));
    }
    if let Some(first) = pours.first() {
        out.push(check(Level::Warn, format!("ベタ (ゾーン) に、気になる所が {} 箇所あります (細いかけら・孤立した島・他のネットで分断されて、つながっていないパッド)", pours.len()), format!("例: {}", first.message), Some(first.at)).with_findings(&pours));
    }

    // bypass capacitors next to IC supply pins
    let decoupling = open(drc::decoupling_checks(board));
    if let Some(first) = decoupling.first() {
        out.push(check(Level::Warn, format!("ICの電源ピンのそばのコンデンサに気になる所が {} 件あります", decoupling.len()), format!("例: {}", first.message), Some(first.at)).with_findings(&decoupling));
    }

    // the groups and distances of the schematic's requirements table
    if crate::requirements::any(board) {
        let rep = crate::requirements::check(board);
        let marks = crate::requirements::marks(board);
        let at: Vec<Point> = marks.groups.iter().filter(|g| !g.ok && !g.waived).map(|g| g.at).chain(marks.apart.iter().filter(|a| !a.ok && !a.waived).map(|a| Point::new((a.a.x + a.b.x) / 2.0, (a.a.y + a.b.y) / 2.0))).chain(marks.bypass.iter().filter(|b| !b.ok && !b.waived).map(|b| Point::new((b.a.x + b.b.x) / 2.0, (b.a.y + b.b.y) / 2.0))).collect();
        if let Some(first) = rep.findings.first() {
            out.push(check(Level::Warn, format!("設計の要件を満たしていない所が {} 件あります", rep.findings.len()), format!("例: {}。回路図の「設計の要件」の表にある、近くに置く組と離す組です。部品を動かすか、表の数字を見直してください。発注はできますが、設計の意図から外れています", first.message), at.first().copied()).with_also(at.iter().copied()));
        } else if rep.checked > 0 {
            out.push(check(Level::Ok, format!("設計の要件 {} 件を満たしています", rep.checked), "", None));
        }
        // what the table accepts: not a warning, but the reasons are on the list for whoever orders the board
        if let Some((first, why)) = rep.waived.first() {
            let why = if why.trim().is_empty() { "理由は書かれていません".to_string() } else { why.clone() };
            out.push(check(Level::Info, format!("設計の要件のうち、承知した例外が {} 件あります", rep.waived.len()), format!("例: {} (承知した理由: {})。回路図の「設計の要件」の表の「承知した例外」で、一覧と理由を見られます", first.message, why), None));
        }
    }

    // trace corners
    let acute = open(drc::acute_angle_checks(board));
    if let Some(first) = acute.first() {
        out.push(check(Level::Warn, format!("鋭角に曲がっている配線が {} 箇所あります", acute.len()), format!("例: {}", first.message), Some(first.at)).with_findings(&acute));
    }
    if let Some((first, why)) = kept.first() {
        let why = if why.is_empty() { "理由は書かれていません" } else { why };
        out.push(check(Level::Info, format!("承知した指摘が {} 件あります", kept.len()), format!("例: {} (承知した理由: {why})。数えていませんが、発注の前にもう一度見ておきましょう。一覧は「③ 確認する」の「承知した指摘」にあります", first.message), Some(first.at)).with_also(kept.iter().map(|k| k.0.at)));
    }
    if drc::missing_ground_fill(board) {
        out.push(check(Level::Info, "GND のベタ (銅箔ゾーン) がありません", "2層基板では、裏面などを GND のゾーンで塗ると、信号の戻り道が短くなってノイズが減り、配線もしやすくなります。ツール「ゾーン」でネット GND を選んで囲みましょう", None));
    }

    // the price tier of the fab
    if let Some((cw, ch)) = fab.and_then(|f| f.cheap_size) {
        let (w, h) = (hi.x - lo.x, hi.y - lo.y);
        let fits = (w <= cw && h <= ch) || (w <= ch && h <= cw);
        let name = fab.map_or("", |f| f.name);
        if fits {
            out.push(check(Level::Ok, format!("{name} の最も安い料金の枠 ({cw:.0}×{ch:.0} mm 以内) に入っています"), "", None));
        } else {
            out.push(check(Level::Info, format!("基板が {cw:.0}×{ch:.0} mm より大きいので、{name} では料金の枠が上がります"), format!("いまの大きさは {w:.1}×{h:.1} mm です。{cw:.0}×{ch:.0} mm に収まるように部品を詰めるか、外形を小さくすると安くなります。大きいままでよければ、このまま進めて構いません"), None));
        }
    }

    // the copper's voltage drop, for the nets whose current was declared
    let drops = crate::irdrop::net_drops(board, &crate::irdrop::IrSpec::default());
    let bad: Vec<(&crate::irdrop::NetDrop, &crate::irdrop::PadDrop)> = drops.iter().filter_map(|d| d.worst().map(|w| (d, w))).filter(|(_, w)| w.drop_v.is_some_and(|v| v > MAX_DROP_V)).collect();
    if let Some((d, w)) = bad.first() {
        out.push(check(
            Level::Warn,
            format!("配線の電圧降下が大きいネットがあります: {}", bad.iter().take(4).map(|(d, _)| d.net.as_str()).collect::<Vec<_>>().join(", ")),
            format!(
                "例: {} は {:.1} A を流すと、{} の {} ピンで {:.2} V 落ちます (目安 {} V 以下)。電源が足りなくなり、動作が不安定になります。配線を太く・短くするか、ベタ (ゾーン) で塗りましょう。左の「配線の太さ」で確かめられます",
                d.net, d.amps, w.refdes, w.pin, w.drop_v.unwrap_or(0.0), MAX_DROP_V
            ),
            Some(w.pos),
        ));
    } else if !drops.is_empty() && drops.iter().all(|d| d.worst().is_some()) {
        out.push(check(Level::Ok, format!("配線の電圧降下は、どのネットも {MAX_DROP_V} V 以下です"), "", None));
    }

    // BOM
    let blank: Vec<&str> = board.parts.iter().filter(|p| p.value.trim().is_empty()).map(|p| p.refdes.as_str()).collect();
    if !blank.is_empty() {
        out.push(check(Level::Warn, format!("値が空の部品があります: {}", blank.iter().take(5).copied().collect::<Vec<_>>().join(", ")), "部品表 (BOM) の「値」が空になります。回路図で部品の値を入れましょう", None));
    }

    if !board.unfitted.is_empty() {
        let mut names = board.unfitted.clone();
        names.sort_by_key(|r| crate::assembly::natural_key(r));
        out.push(check(
            Level::Info,
            format!("実装しない部品が {} 個あります: {}{}", names.len(), names.iter().take(5).cloned().collect::<Vec<_>>().join(", "), if names.len() > 5 { " ほか" } else { "" }),
            "パッドは基板に残りますが、部品表・購入リスト・配置データ・はんだペーストには出ません。付けるつもりの部品なら、回路図の部品の設定で「実装しない」を外して、もう一度取り込みます",
            board.parts.iter().find(|p| p.refdes == names[0]).map(|p| p.pos),
        ));
    }

    // the stencil: openings the paste does not come out of
    let small = crate::paste::too_small(board);
    if let Some(first) = small.first() {
        let p = &board.pads[first.pad];
        out.push(check(
            Level::Info,
            format!("ステンシルを使うなら、小さすぎる穴が {} 個あります", small.len()),
            format!(
                "例: {} の {} ピン。板の厚さ {:.2} mm に対して穴が小さく、はんだペーストが抜けずに残りやすい大きさです (穴の面積 ÷ 壁の面積 = {:.2}、目安は {:.2} 以上)。ステンシルを薄く (0.10 mm など) 注文するか、穴を縮める量を小さくします。手はんだだけなら関係ありません",
                p.refdes, p.pin, board.rules.stencil_thickness, first.area_ratio(board.rules.stencil_thickness), crate::paste::MIN_AREA_RATIO
            ),
            Some(first.at),
        ).with_also(small.iter().map(|o| o.at)));
    }

    // land patterns that are an estimate
    let guessed: Vec<String> = board.parts.iter().filter_map(|p| board.land_unverified.get(&p.footprint).map(|n| format!("{} ({n})", p.refdes))).collect();
    if !guessed.is_empty() {
        out.push(check(
            Level::Warn,
            format!("ランドパターンが概算の部品があります: {}{}", guessed.iter().take(5).cloned().collect::<Vec<_>>().join(", "), if guessed.len() > 5 { format!(" ほか {} 個", guessed.len() - 5) } else { String::new() }),
            "部品ライブラリの寸法が、データシートの推奨ランドパターンから読み取ったものではありません。発注の前に、データシートの図面とパッドの位置・大きさ・ピン番号を照らし合わせてください。確認できたら、部品ファイルの land_unverified を消します",
            None,
        ));
    }

    // holes
    let mut smallest = f64::MAX;
    for p in &board.pads {
        if let Some(d) = p.drill {
            smallest = smallest.min(d);
        }
    }
    for v in &board.vias {
        smallest = smallest.min(v.drill);
    }
    if smallest < f64::MAX {
        out.push(check(Level::Info, format!("一番小さい穴は直径 {:.2} mm", smallest), "穴が小さいほど加工が難しく、値段が上がることがあります", None));
    }
    if let Some(spec) = &board.panel {
        match crate::panel::plan(board, spec) {
            Err(e) => out.push(check(Level::Error, "面付けのデータを作れません", e, None)),
            Ok(p) => {
                out.extend(p.warnings.iter().map(|w| check(Level::Warn, "面付けで見ておく所", w.clone(), None)));
                out.push(check(Level::Info, format!("面付け: {}", crate::panel::summary(spec, &p)), "「③ 書き出し」の「面付け」で変えられます。発注先の注文の画面では、面付け済み (Panel by Customer など) を選び、パネルの大きさと、1 枚のパネルに入る基板の数を入れます", None));
            }
        }
    }
    if board.holes.is_empty() {
        out.push(check(Level::Info, "取付穴はありません", "ケースにネジ止めするなら、取付穴 (ツール「取付穴」) を付けておきましょう", None));
    }

    // the full-size print (X4): a footprint that does not fit the part is found with a sheet of paper
    if !board.parts.is_empty() {
        out.push(check(
            Level::Info,
            PRINT_CHECK_TITLE,
            "初めての基板でいちばん多い失敗は、フットプリントが実物の部品と合わないこと (足の間隔・ピンの並び・穴の太さ) です。表の面のパッドと穴を原寸の図 (目盛りつき) にして、「実際のサイズ」(100 %) で印刷し、目盛りの 50 mm を定規で確かめてから、実物の部品を紙の上に置いて足とパッドが合うか見ます。足のある部品は、紙を発泡スチロールに載せて穴に差します",
            None,
        ));
    }
    out
}

/// True when nothing in `checks` blocks an order.
pub fn ready(checks: &[Check]) -> bool {
    !checks.iter().any(|c| c.level == Level::Error)
}
