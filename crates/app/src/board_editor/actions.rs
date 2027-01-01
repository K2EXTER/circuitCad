//! Whole-board actions: autorouting and the DRC.

use super::*;

/// The auto-router's grid pitch for an editor grid of `grid` mm: a divisor of it, so that every point the editor snaps
/// to is also a point the router can use (0.5 mm -> 0.25 mm, 2.54 mm -> 0.231 mm). Without a grid: 0.2 mm.
pub(super) fn route_pitch(grid: f64) -> f64 {
    if grid < 0.1 {
        return 0.2;
    }
    grid / (grid / 0.25).ceil().max(1.0)
}

/// The most seconds the nudging of small parts may take (the editor waits for it).
const NUDGE_SECONDS: u64 = 40;

impl BoardEditor {
    /// Route the airwires of every net, or only of `net`. One undo step. When no currents are declared yet, the schematic's
    /// DC currents are asked for first (so that the nets that carry a lot of current get a track width that fits) and the
    /// route is made when `App` has answered (`route_after_currents`); not during a guided lesson.
    pub fn autoroute(&mut self, net: Option<&str>) {
        if self.board.outline.len() >= 3 && self.board.net_currents.is_empty() && !self.currents_tried && self.lesson.is_none() && !ratsnest(&self.board).is_empty() {
            self.currents_tried = true;
            self.route_after_currents = Some(net.map(str::to_string));
            self.currents_request = Some(CurrentSource::Dc);
            return;
        }
        self.autoroute_now(net);
    }

    /// [`Self::autoroute`] without asking for the currents first.
    pub fn autoroute_now(&mut self, net: Option<&str>) {
        if self.board.outline.len() < 3 {
            self.status = "先に基板の外形を決めてください".into();
            return;
        }
        if !ratsnest(&self.board).iter().any(|w| net.is_none_or(|n| w.net == n)) {
            self.status = "自動配線: 未配線はありません".into();
            return;
        }
        self.checkpoint();
        // neighbouring pads of one net (the two LX pins of a regulator) become one piece of copper first, so that one trunk leaves them
        let bridged = if net.is_none() { pcb_core::bridge::bridge_pads(&mut self.board) } else { 0 };
        let tracks_before = self.board.tracks.len();
        let opt = RouteOptions { track_width: self.track_width, via_diameter: self.via_dia, via_drill: self.via_drill, grid: route_pitch(self.grid), follow: None, clearance: None, pad_lead: self.pad_lead.then_some(self.pad_lead_len), outer_only: false, no_vias: false, ..RouteOptions::default() };
        // differential pairs first, side by side; the rest afterwards
        let mut pair_routed = 0;
        let mut pair_failed = vec![];
        for d in self.board.diff_pairs.clone() {
            if net.is_none_or(|n| n == d.p || n == d.n) {
                let r = autoroute::route_pair(&mut self.board, &d, &opt);
                pair_routed += r.routed;
                pair_failed.extend(r.failed);
            }
        }
        // nets with a declared current ("電流と電圧降下") are routed with the width that current needs
        let mut report = autoroute::autoroute_sized(&mut self.board, &opt, net);
        report.routed += pair_routed;
        // a pair connection that failed is tried again by the plain router above; count only what is still open
        let _ = pair_failed;
        self.violations.clear();
        if report.routed == 0 && bridged == 0 {
            self.undo.pop(); // nothing changed: no undo step
        }
        // the new tracks leave and enter the pads at a right angle, like those drawn by hand
        let aligned = if self.pad_lead && report.routed > 0 { self.align_pad_entries(Some((tracks_before..self.board.tracks.len()).collect())) } else { 0 };
        // the router and the pad leads cut a route into short pieces: join the ones that run in a line
        let joined = if report.routed > 0 { pcb_core::merge::merge_collinear(&mut self.board, tracks_before) } else { 0 };
        // joined into longer runs, more pad ends have room for a lead (and for the move onto the pad's centre line)
        let aligned = aligned + if self.pad_lead && report.routed > 0 { self.align_pad_entries(Some((tracks_before..self.board.tracks.len()).collect())) } else { 0 };
        let joined = joined + if report.routed > 0 { pcb_core::merge::merge_collinear(&mut self.board, tracks_before) } else { 0 };
        // a via or a track end left a hair from a pad of its own net makes a slit the fab may flag: fill it
        let filled = if report.routed > 0 { drc::fill_slits(&mut self.board) } else { 0 };
        // the GND pour of the bottom is there: fill the top between the wires with ground as well
        let top_note = if self.pour_top && report.routed > 0 && self.board.zones.iter().any(|z| z.net == "GND" && z.side == Side::Bottom) {
            match pcb_core::groundpour::top_pour(&mut self.board, None) {
                Ok(true) => "表面も GND のベタで埋めました。",
                Ok(false) => "",
                Err(_) => "表面の GND ベタは、ルール違反が増えるので置きませんでした。",
            }
        } else {
            ""
        };
        self.status = if report.failed.is_empty() {
            let mut tail = if aligned > 0 { format!("パッドの根元 {aligned} か所を垂直にそろえました。") } else { String::new() };
            tail += top_note;
            if bridged > 0 {
                tail += &format!("同じネットの隣り合うパッド {bridged} 組を、先に銅でつなぎました。");
            }
            if filled > 0 {
                tail += &format!("同じネットの銅どうしの狭いすき間 {filled} か所を、銅で埋めました。");
            }
            if !report.wide.is_empty() {
                let list: Vec<String> = report.wide.iter().map(|(n, w)| format!("{n} {w:.2} mm")).collect();
                tail += &format!("電流が大きいネットは、必要な太さで引きました ({})。", list.join("、"));
            }
            if joined > 0 {
                tail += &format!("一直線につながる配線 {joined} か所を1本にまとめました。");
            }
            format!("自動配線: {} 本を配線しました。{tail}(格子 {:.3} mm。手で足すときは、配線や端の点に吸い付きます)。DRC で確認しましょう", report.routed, opt.grid)
        } else {
            format!(
                "自動配線: {} 本を配線、{} 本は通せませんでした (黄色の線のまま)。部品の位置を動かすか、手動で配線してください",
                report.routed,
                report.failed.len()
            )
        };
    }

    /// Pack the parts into rows (connected ones together) and fit the outline. One undo step.
    pub fn autoplace(&mut self) {
        self.checkpoint();
        let tuning = pcb_core::autoplace::Tuning { sheets: self.place_by_sheet, ..pcb_core::autoplace::Tuning::for_board(&self.board) };
        match pcb_core::autoplace::autoplace_with(&mut self.board, &tuning) {
            Ok(r) => {
                self.violations.clear();
                self.selected = None;
                self.multi.clear();
                self.fit_pending = true;
                self.group_notes = r.group_notes.clone();
                let mut poured = if r.poured.is_empty() { String::new() } else { format!("ベタのある {} は配置の計算から外し、部品の間隔を詰めました。ベタも新しい外形に合わせました。", r.poured.join("・")) };
                if r.repoured > 0 {
                    poured += &format!("ベタへのビア {} 個は置き直しました。", r.repoured);
                }
                let locked = if r.locked > 0 { format!("固定した {} 個はそのままにして、そのまわりに並べました。", r.locked) } else { String::new() };
                self.status = format!("自動配置: {} 個を並べ、外形を {} × {} mm にしました。{locked}{poured}位置は手で動かして調整できます", r.placed, r.width, r.height);
            }
            Err(e) => {
                self.undo.pop();
                self.status = e;
            }
        }
    }

    /// Turn the parts that have no wiring yet to the way that shortens and untangles their airwires (`pcb_core::orient`). One undo step.
    pub fn orient_parts(&mut self) {
        self.checkpoint();
        let r = pcb_core::orient::run(&mut self.board, None, 0, false);
        if r.turned.is_empty() {
            self.undo.pop();
            self.status = format!("部品の向き: 回すと短く・交差が減る部品は見つかりませんでした (配線の付いていない部品 {} 個を調べました)", r.tried);
            return;
        }
        self.violations.clear();
        let list: Vec<String> = r.turned.iter().take(6).map(|t| format!("{} ({}→{}°)", t.refdes, u32::from(t.from) * 90, u32::from(t.to) * 90)).collect();
        let (a, b) = r.turned.iter().fold((0.0, 0.0), |(a, b), t| (a + t.length.0, b + t.length.1));
        self.status = format!("部品の向き: {} 個を回しました: {}{}。この部品の未配線の長さ {:.0} → {:.0} mm。気に入らなければ「元に戻す」", r.turned.len(), list.join("・"), if r.turned.len() > 6 { " ほか" } else { "" }, a, b);
    }

    /// Trade the nets of alike gates and alike inputs of the logic ICs (`pcb_core::swap`) where that shortens and untangles the airwires. One undo step.
    pub fn swap_gates(&mut self) {
        self.checkpoint();
        let r = pcb_core::swap::run(&mut self.board, false);
        if r.plans.is_empty() {
            self.undo.pop();
            self.status = if r.locked.is_empty() {
                "ゲートの入れ替え: これ以上、未配線が短くなる割り当ては見つかりませんでした".into()
            } else {
                format!("ゲートの入れ替え: {} は、どのゲートにも配線が付いているので動かせません。入れ替えたいゲートの配線を消してから、もう一度押してください", r.locked.join("・"))
            };
            return;
        }
        self.violations.clear();
        let parts: Vec<String> = r.plans.iter().map(|p| format!("{} (未配線 {:.0} → {:.0} mm、交差 {} → {}。長さを優先して選びます)", p.refdes, p.length.0, p.length.1, p.crossings.0, p.crossings.1)).collect();
        self.status = format!("ゲートの入れ替え: {}。回路は同じです。配線はこれからです", parts.join(" / "));
    }

    /// The answer of the schematic to "入れ替えを回路図に反映": the traded parts are in the drawing now, so the board has nothing left to remember.
    /// The new part numbers by position (`pcb_core::renumber`), for the schematic to take first.
    pub fn renumber_plan(&self) -> std::collections::BTreeMap<String, String> {
        pcb_core::renumber::renumber_plan(&self.board)
    }

    /// The schematic answered the renumbering (`answer`: how many parts it renamed, or why not): on success the board takes the numbers too.
    pub fn renumber_applied(&mut self, plan: &std::collections::BTreeMap<String, String>, answer: Result<usize, String>) {
        match answer {
            Err(e) => self.status = format!("部品番号の振り直しを取りやめました: {e}"),
            Ok(_) if plan.is_empty() => self.status = "部品番号は、すでに位置の順に並んでいます".into(),
            Ok(in_schematic) => {
                self.checkpoint();
                let n = self.board.rename_parts(plan);
                self.status = format!("部品番号を位置の順に振り直しました: 基板 {n} 個、回路図 {in_schematic} 個。回路図の側を元に戻すときは、回路図で「元に戻す」を押してください");
            }
        }
    }

    pub fn trades_applied(&mut self, answer: Result<sch_core::BackAnnotation, String>) {
        match answer {
            Ok(rep) if rep.parts.is_empty() && !rep.copies.is_empty() => {
                self.status = format!("{} は、階層のコピー (同じ子シートから作った部品) なので、回路図には反映しません。1つ直すと全部のコピーに効いてしまうためです。入れ替えは基板だけに残ります", rep.copies.join("・"));
            }
            Ok(rep) if rep.parts.is_empty() => self.status = "回路図に反映する入れ替えが見つかりませんでした (回路図にその部品がありません)".into(),
            Ok(rep) => {
                self.checkpoint();
                for r in &rep.parts {
                    self.board.pin_map.remove(r);
                }
                self.status = format!("回路図に反映しました: {} (配線の端 {} 本を動かしました。ピンの間で配線が交差して見えるときは、回路図で描き直せます)", rep.parts.join("・"), rep.moved);
            }
            Err(e) => self.status = e,
        }
    }

    /// Rip up and route again the nets that detour or carry vias that are not needed (`pcb_core::reroute`), among all the
    /// wiring or just `net`. One undo step; nothing changes when nothing gets better.
    pub fn shorten_routes(&mut self, net: Option<&str>) {
        if self.board.tracks.is_empty() {
            self.status = "配線がまだありません。先に配線してください".into();
            return;
        }
        self.checkpoint();
        let opt = RouteOptions { track_width: self.track_width, via_diameter: self.via_dia, via_drill: self.via_drill, grid: route_pitch(self.grid), follow: None, clearance: None, pad_lead: self.pad_lead.then_some(self.pad_lead_len), outer_only: false, no_vias: false, ..RouteOptions::default() };
        let (len, vias) = (self.board.tracks.iter().map(|t| t.a.dist(t.b)).sum::<f64>(), self.board.vias.len());
        let r = pcb_core::reroute::improve_routes(&mut self.board, &opt, None, net);
        if r.improved == 0 {
            self.undo.pop();
            self.status = "配線を短くする: これ以上短くできる配線は見つかりませんでした (引き直して、短く・きれいになるものだけ採用します)".into();
            return;
        }
        self.violations.clear();
        let after = self.board.tracks.iter().map(|t| t.a.dist(t.b)).sum::<f64>();
        self.status = format!(
            "配線を短くする: {} 本を引き直しました。配線の長さ {:.0} → {:.0} mm、ビア {} → {} 個。DRC で確認しましょう (気に入らなければ「元に戻す」)",
            r.improved,
            len,
            after,
            vias,
            self.board.vias.len()
        );
    }

    /// For each connection that stays open, move the small parts near it a little and route again (`pcb_core::nudge`); a move
    /// is kept only when fewer connections are open and the DRC finds nothing more. One undo step, at most `NUDGE_SECONDS`.
    pub fn nudge_parts(&mut self) {
        if ratsnest(&self.board).is_empty() {
            self.status = "通らない接続はありません".into();
            return;
        }
        self.checkpoint();
        let opt = RouteOptions { track_width: self.track_width, via_diameter: self.via_dia, via_drill: self.via_drill, grid: route_pitch(self.grid), follow: None, clearance: None, pad_lead: self.pad_lead.then_some(self.pad_lead_len), outer_only: false, no_vias: false, ..RouteOptions::default() };
        let r = pcb_core::nudge::route_with_nudging(&mut self.board, &opt, std::time::Duration::from_secs(NUDGE_SECONDS));
        if r.moved.is_empty() {
            self.undo.pop();
            self.status = format!("小さい部品の押しのけ: 動かして通せる接続は見つかりませんでした (試した {} 通り)。大きな部品の位置を変えるか、手で配線してください", r.tried);
            return;
        }
        self.violations.clear();
        let list: Vec<String> = r.moved.iter().map(|(p, dx, dy)| format!("{p} ({dx:+.1}, {dy:+.1} mm)")).collect();
        let more = if r.out_of_time && r.open_after > 0 { "時間切れで、まだ試していない接続があります。もう一度押すと続きをします。" } else { "" };
        self.status = format!("小さい部品の押しのけ: {} を動かし、通らない接続が {} → {} 本になりました。{more}DRC で確認しましょう (気に入らなければ「元に戻す」)", list.join("・"), r.open_before, r.open_after);
    }

    /// The GND pour on the bottom layer with a via for every surface ground pad (see `pcb_core::groundpour`). One undo step.
    pub fn ground_pour(&mut self) {
        self.checkpoint();
        let opt = pcb_core::groundpour::PourOptions { net: None, track_width: self.track_width.max(0.3), via_diameter: self.via_dia, via_drill: self.via_drill, top: self.pour_top, side: Side::Bottom };
        match pcb_core::groundpour::ground_pour(&mut self.board, &opt) {
            Ok(r) if r.zone_added || r.vias > 0 => {
                self.violations.clear();
                let left = if r.left > 0 { format!("ビアを置けなかったパッドが {} 個あります (自動配線が線でつなぎます)。", r.left) } else { String::new() };
                self.status = format!(
                    "GND ベタ: 裏面{}を GND の銅箔にして、表面の GND パッド {} 個を短い線とビアでつなぎました ({} 個は元からつながっていました)。{left}このあと「自動配線」で GND 以外の線を引きます",
                    if r.top_added { "と表面の空いた所" } else { "" }, r.vias, r.already
                );
            }
            Ok(_) => {
                self.undo.pop(); // nothing changed: no undo step
                self.status = "GND ベタは、もう置いてあります".into();
            }
            Err(e) => {
                self.undo.pop();
                self.status = e;
            }
        }
    }

    /// The "ビアを縫う" row: stitching vias of GND over the overlap of its pours, or a fence along the edge.
    pub(super) fn panel_stitch(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let grid = ui.button(i18n::tr("ビアを縫う")).on_hover_text(i18n::tr("表と裏の両方に GND のベタがある所に、GND のビアを格子に並べて、表と裏のベタを何か所もつなぎます (ビアの縫い付け)。
信号の帰りの電流が近くで反対の面へ移れ、ベタの中の孤立した銅もつながります。配線と表面のベタのあとに押します。
ビアがベタの中に収まり、ルール違反が増えない所だけに置きます。気に入らなければ「元に戻す」で取り消せます"));
            let fence = ui.button(i18n::tr("ふちに柵")).on_hover_text(i18n::tr("基板の外形に沿って、GND のビアを1列に並べます (ビアの柵)。表と裏のベタのふちが同じ電位になり、基板のふちから出る雑音が減ります。高い周波数を使う基板や、ふちに沿って信号が走る基板で使います"));
            ui.add(egui::DragValue::new(&mut self.stitch_pitch).speed(0.1).range(1.0..=20.0).prefix(i18n::tr("間隔 ")).suffix(" mm"))
                .on_hover_text(i18n::tr("となりのビアとの間隔。狭いほどよくつながりますが、穴の数が増えます。目安は 3〜10 mm (速い信号ほど狭く)。柵は 2〜3 mm がよく使われます"));
            if grid.clicked() {
                self.stitch_vias(pcb_core::stitch::StitchMode::Grid);
            }
            if fence.clicked() {
                self.stitch_vias(pcb_core::stitch::StitchMode::Fence);
            }
        });
    }

    /// The fiducial row of the finishing section: put three marks near the corners, or take them off.
    pub(super) fn panel_fiducials(&mut self, ui: &mut egui::Ui) {
        self.panel_dimensions(ui);
        ui.separator();
        let has = self.board.pads.iter().any(|p| pcb_core::fiducial::is_fiducial(p) && p.side == Side::Top);
        ui.horizontal(|ui| {
            if !has {
                if ui.button(i18n::tr("フィデューシャルを置く")).on_hover_text(i18n::tr("基板の3つの角の近くに、実装機のカメラが基板の位置を合わせるための丸い印 (直径 1 mm の銅、まわり直径 3 mm はレジストなし) を置きます。
部品の実装を工場に頼むときに使います (手はんだなら要りません)。必要かどうか・大きさは、頼む工場の説明で確かめてください。
角に部品や配線があるときは、少し内側の空いた所に置きます。印の円の中には、ベタも入りません")).clicked() {
                    self.place_fiducials();
                }
            } else if ui.button(i18n::tr("フィデューシャルを取り除く")).on_hover_text(i18n::tr("表面のフィデューシャル (位置合わせの印) を全部取り除きます")).clicked() {
                self.checkpoint();
                let n = pcb_core::fiducial::remove_fiducials(&mut self.board, Side::Top);
                self.status = format!("フィデューシャルを {n} 個取り除きました");
            }
        });
    }

    /// Put three fiducials on the top (see `pcb_core::fiducial`). One undo step.
    pub fn place_fiducials(&mut self) {
        self.checkpoint();
        match pcb_core::fiducial::place_fiducials(&mut self.board, &Default::default()) {
            Ok(r) => {
                self.violations.clear();
                let missed = if r.missed.is_empty() { String::new() } else { format!("{}の角の近くには空きがありませんでした (3 個が勧められます。角を空けてから置き直してください)。", r.missed.join("・")) };
                self.status = format!("フィデューシャルを {} 個置きました。{missed}印のまわりの円の中には、配線やビアを通さないでください", r.put);
            }
            Err(e) => {
                self.undo.pop();
                self.status = e;
            }
        }
    }

    /// Put stitching vias of GND (see `pcb_core::stitch`). One undo step.
    pub fn stitch_vias(&mut self, mode: pcb_core::stitch::StitchMode) {
        self.checkpoint();
        let opt = pcb_core::stitch::StitchOptions { net: None, pitch: self.stitch_pitch, via_diameter: self.via_dia, via_drill: self.via_drill, mode, ..Default::default() };
        match pcb_core::stitch::stitch_vias(&mut self.board, &opt) {
            Ok(r) => {
                self.violations.clear();
                let what = if mode == pcb_core::stitch::StitchMode::Grid { "格子に" } else { "外形に沿って" };
                let dropped = if r.dropped > 0 { format!(" (ルール違反になる {} か所は外しました)", r.dropped) } else { String::new() };
                let layers: Vec<String> = r.layers.iter().map(|s| s.label()).collect();
                self.status = format!("ビアの縫い付け: GND のビアを{what} {} 個置き、{} のベタをつなぎました{dropped}", r.added, layers.join("・"));
            }
            Err(e) => {
                self.undo.pop();
                self.status = e;
            }
        }
    }

    pub fn run_drc(&mut self) {
        self.violations = drc::check_final(&self.board);
        self.violations.extend(pcb_core::diffpair::check_pairs(&self.board));
        self.violations.extend(drc::slit_checks(&self.board));
        // the yellow lines count as findings too (a ground pad or via a cut pour leaves out is on them)
        self.violations.extend(pcb_core::ratsnest::open_violations(&self.board));
        self.violations.extend(drc::via_in_pad_checks(&self.board));
        let (open, kept) = drc::split_accepted(&self.board, std::mem::take(&mut self.violations));
        self.violations = open;
        self.drc_ran = true;
        self.status = format!("DRC: 違反 {} 件", self.violations.len());
        if !kept.is_empty() {
            self.status += &format!(" (ほかに、承知した指摘 {} 件)", kept.len());
        }
    }
}

#[cfg(test)]
mod renumber_tests {
    use super::*;

    fn editors() -> (crate::schematic::SchEditor, BoardEditor) {
        let mut sch = crate::schematic::SchEditor::default();
        sch.sch.add(sch_core::Kind::Resistor, (0, 0), 0);
        sch.sch.add(sch_core::Kind::Resistor, (10, 0), 0);
        let mut b = BoardEditor::default();
        // R1 sits to the right of R2 on the same row
        for (r, x) in [("R1", 30.0), ("R2", 10.0)] {
            b.board.parts.push(pcb_core::model::Part { refdes: r.into(), value: "1k".into(), footprint: "R_0603".into(), pos: pcb_core::model::Point { x, y: 5.0 }, rot: 0, side: pcb_core::model::Side::Top });
        }
        (sch, b)
    }

    #[test]
    fn the_schematic_and_the_board_take_the_same_numbers_and_the_board_can_be_undone() {
        let (mut sch, mut b) = editors();
        let plan = b.renumber_plan();
        let answer = sch.sch.rename_parts(&plan);
        b.renumber_applied(&plan, answer);
        let names = |v: Vec<&str>| v.into_iter().map(String::from).collect::<Vec<_>>();
        assert_eq!(b.board.parts.iter().map(|p| p.refdes.as_str()).collect::<Vec<_>>(), vec!["R2", "R1"]);
        assert_eq!(sch.sch.components.iter().map(|c| c.refdes.clone()).collect::<Vec<_>>(), names(vec!["R2", "R1"]));
        assert!(b.status.contains("振り直しました"), "{}", b.status);
        b.undo();
        assert_eq!(b.board.parts[0].refdes, "R1");
    }

    #[test]
    fn a_refusal_from_the_schematic_leaves_the_board_alone() {
        let (mut sch, mut b) = editors();
        // a second R2 in the schematic: after the swap of R1 and R2 two parts would be called R1, so the schematic refuses
        sch.sch.add(sch_core::Kind::Resistor, (20, 0), 0);
        sch.sch.components[2].refdes = "R2".into();
        let plan = b.renumber_plan();
        let answer = sch.sch.rename_parts(&plan);
        assert!(answer.is_err());
        b.renumber_applied(&plan, answer);
        assert_eq!(b.board.parts[0].refdes, "R1");
        assert!(b.status.contains("取りやめました"), "{}", b.status);
    }
}
