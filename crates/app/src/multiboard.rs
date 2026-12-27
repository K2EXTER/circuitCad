//! Several boards in one project (E5, multi-board): which board is in the editors, the others parked aside (`project::System`), and the
//! window of the boards and the links between their connectors: the check that both sides carry the same signals pin by pin
//! (`sch_core::system::check`) and the parts list of the whole system.

use crate::project::Design;
use eframe::egui;
use crate::App;
use sch_core::system::{BoardLink, LinkEnd};
use sch_core::Schematic;

/// The tabs of the window of the boards.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum BoardsTab {
    #[default]
    Links,
    Place,
    Simulate,
    Files,
}

impl BoardsTab {
    pub(crate) const ALL: [BoardsTab; 4] = [BoardsTab::Links, BoardsTab::Place, BoardsTab::Simulate, BoardsTab::Files];
}

/// The boards window: open or not, the name for a new board, and the link being written (board and connector of each end, pin pairs).
#[derive(Default)]
pub struct BoardsWindow {
    pub open: bool,
    pub(crate) tab: BoardsTab,
    pub new_name: String,
    draft_a: (usize, String),
    draft_b: (usize, String),
    draft_pairs: String,
    message: Option<Result<String, String>>,
    /// Stacking a board on another: the gap above the first board's top face (0: the height of its connector), and whether the second is
    /// turned over (connectors facing each other); what runs into what between the boards placed (as of the last stacking or look).
    gap: f64,
    over: bool,
    /// Laying a board beside another for a cable: the space between their edges (mm; 0 is taken as 20 on the first frame).
    spacing: f64,
    clashes: Option<Vec<(String, String, String, String)>>,
    /// The whole system's operating point, pin by pin (as of the last run).
    readings: Option<Result<Vec<sim_core::system::PinReading>, String>>,
    /// The whole system's transient or AC run (as of the last run), its plot, and the boxes of its range (empty: the default).
    wave: Option<Result<SystemWave, String>>,
    plot: Option<crate::plot::PlotState>,
    tstop: String,
    fstart: String,
    fstop: String,
    /// The link whose cable's wire list is shown (E11).
    wires_of: Option<usize>,
}

/// The undo and redo steps of a parked board's schematic and board.
pub type Histories = ((Vec<Schematic>, Vec<Schematic>), (Vec<pcb_core::Board>, Vec<pcb_core::Board>));

/// A run of the whole system shown as curves in the boards window.
pub enum SystemWave {
    Tran(sim_core::system::SystemTran),
    Ac(sim_core::system::SystemAc),
}

/// A box of the window as a value: the default when empty, an error naming the box when it is not a number.
fn value_or(text: &str, default: f64, what: &str) -> Result<f64, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(default);
    }
    sim_core::parse_value(t).ok_or_else(|| i18n::trf!("{what}「{t}」を数値にできません (例: 10m、1k、1Meg)"))
}

/// The connectors of a schematic (designators of J, P, CN ... and pin headers), for picking the ends of a link.
fn connectors(s: &Schematic) -> Vec<String> {
    let flat = s.flat();
    let mut v: Vec<String> = flat
        .components
        .iter()
        .filter(|c| !c.kind.is_power_symbol() && !c.sim_only)
        .filter(|c| matches!(c.kind, sch_core::Kind::Header(_)) || ["J", "P", "CN", "X", "K"].iter().any(|p| c.refdes.starts_with(p) && c.refdes[p.len()..].chars().next().is_some_and(|ch| ch.is_ascii_digit())))
        .map(|c| c.refdes.clone())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Pin pairs written as "1-1 2-2 3-4" (or with ':' or '='): empty = the same numbers.
fn parse_pairs(text: &str) -> Result<Vec<(String, String)>, String> {
    text.split([' ', ',', ';', '\n'])
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(|w| match w.split_once(['-', ':', '=']) {
            Some((a, b)) if !a.trim().is_empty() && !b.trim().is_empty() => Ok((a.trim().to_string(), b.trim().to_string())),
            _ => Err(i18n::trf!("ピンの組「{w}」が読めません。「1-1 2-2 3-4」のように、こちらのピン-相手のピンで書きます")),
        })
        .collect()
}

impl App {
    /// The board in the editors, as a design.
    pub(crate) fn current_design(&self) -> Design {
        Design { schematic: self.sch.sch.clone(), board: self.board_ed.board.clone(), specs: self.sch.spec_items(), bench: self.sch.bench_data().clone(), settings: self.sch.sheet_settings() }
    }

    /// Puts a design into the editors.
    fn adopt_design(&mut self, d: Design) {
        self.sch.adopt(d.schematic, None);
        self.sch.set_spec_items(&d.specs);
        self.sch.set_bench(d.bench);
        self.sch.set_sheet_settings(d.settings);
        self.board_ed.adopt(d.board, None);
        // another board of the same project
        self.note_project_docs();
    }

    /// The other boards plugged into the one in the editors, for the prototype tab's check of the connectors' holes (L4): rebuilt when
    /// the board in the editors, the boards or the links change. Each link to this board's connector gives its pin pairs, the other
    /// board's side first.
    pub(crate) fn update_mates(&mut self) {
        let key = (self.system.active, self.system.names.len(), self.system.links.iter().map(|l| l.pairs.len() + 1).sum::<usize>());
        if self.breadboard.mates_key == Some(key) {
            return;
        }
        self.breadboard.mates_key = Some(key);
        self.breadboard.mates.clear();
        let here = self.system.names.get(self.system.active).cloned().unwrap_or_default();
        for (k, name) in self.system.names.iter().enumerate() {
            if k == self.system.active {
                continue;
            }
            let Some(d) = self.system.parked.get(k).and_then(Option::as_ref) else { continue };
            let mut links = vec![];
            for l in &self.system.links {
                let (mine, theirs, flip) = if l.a.design == here && l.b.design == *name {
                    (&l.a, &l.b, false)
                } else if l.b.design == here && l.a.design == *name {
                    (&l.b, &l.a, true)
                } else {
                    continue;
                };
                let (Some(pa), Some(pb)) = (sch_core::system::pins_of(if flip { &d.schematic } else { &self.sch.sch }, &l.a.refdes), sch_core::system::pins_of(if flip { &self.sch.sch } else { &d.schematic }, &l.b.refdes)) else { continue };
                let pairs = sch_core::system::pin_pairs(l, &pa, &pb);
                // (the other board's pin, this board's pin)
                let pairs = pairs.into_iter().map(|(x, y)| if flip { (x, y) } else { (y, x) }).collect();
                links.push(sch_core::stripboard::MateLink { a: theirs.refdes.clone(), b: mine.refdes.clone(), pairs });
            }
            if links.is_empty() {
                continue;
            }
            let holes = |v: f32| (v / 2.54).floor().max(1.0) as u16;
            let s = &d.settings;
            let opt = sch_core::stripboard::StripOptions { cols: s.strip_size.map(|x| holes(x.0)), rows: s.strip_size.map(|x| holes(x.1)), mount_holes: s.strip_mount_holes, ..Default::default() };
            let layout = s.stripboard.clone().filter(|l| l.perf);
            self.breadboard.mates.push(crate::breadboard::MateBoard { name: name.clone(), links, sch: d.schematic.clone(), layout, opt, found: None });
        }
    }

    /// The schematic of a board of the project (the one in the editors, or parked).
    pub(crate) fn design_schematic(&self, k: usize) -> Option<&Schematic> {
        if k == self.system.active { Some(&self.sch.sch) } else { self.system.parked.get(k)?.as_ref().map(|d| &d.schematic) }
    }

    /// Changes the board in the editors: the one there is parked with its changes and its undo steps, and the next one comes back with
    /// its own (undo goes on where it was left on that board).
    pub(crate) fn switch_board(&mut self, k: usize) {
        if k == self.system.active || k >= self.system.names.len() {
            return;
        }
        let Some(next) = self.system.parked[k].take() else { return };
        if self.sch.dirty() || self.board_ed.dirty() {
            self.system_dirty = true;
        }
        let here = self.current_design();
        self.park_history();
        self.system.parked[self.system.active] = Some(here);
        self.system.active = k;
        self.adopt_design(next);
        if let Some((s, b)) = self.histories.remove(&self.system.names[k]) {
            self.sch.put_history(s);
            self.board_ed.put_history(b);
        }
        self.refresh_stack();
        let msg = i18n::trf!("基板「{}」に切り替えました", self.system.names[k]);
        self.sch.status = msg.clone();
        self.board_ed.status = msg;
    }

    /// Keeps the undo steps of the board in the editors under its name (it is being parked).
    fn park_history(&mut self) {
        let h = (self.sch.take_history(), self.board_ed.take_history());
        if !(h.0.0.is_empty() && h.0.1.is_empty() && h.1.0.is_empty() && h.1.1.is_empty()) {
            self.histories.insert(self.system.names[self.system.active].clone(), h);
        }
    }

    /// Adds an empty board (schematic and board) to the project and opens it.
    pub(crate) fn add_board(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(i18n::tr("基板の名前を入れてください").into());
        }
        if self.system.names.iter().any(|n| n == name) {
            return Err(i18n::trf!("「{name}」という基板はもうあります"));
        }
        if self.sch.dirty() || self.board_ed.dirty() {
            self.system_dirty = true;
        }
        // the first board gets a name of its own (its board's, else 基板1) the first time a second one is added
        let here = self.current_design();
        self.park_history();
        self.system.parked[self.system.active] = Some(here);
        self.system.names.push(name.to_string());
        self.system.copies.push(1);
        self.system.parked.push(None);
        self.system.places.push(None);
        self.system.active = self.system.names.len() - 1;
        self.adopt_design(Design { schematic: Schematic::default(), board: pcb_core::Board::new(name, 50.0, 40.0), specs: vec![], bench: Default::default(), settings: Default::default() });
        self.system_dirty = true;
        Ok(())
    }

    /// Takes a board out of the project (not the last one); its links go too.
    pub(crate) fn remove_board(&mut self, k: usize) {
        if self.system.names.len() < 2 || k >= self.system.names.len() {
            return;
        }
        if k == self.system.active {
            self.switch_board(if k == 0 { 1 } else { 0 });
        }
        let name = self.system.names.remove(k);
        self.histories.remove(&name);
        self.system.copies.remove(k);
        self.system.parked.remove(k);
        self.system.places.remove(k);
        if self.system.active > k {
            self.system.active -= 1;
        }
        self.system.links.retain(|l| l.a.design != name && l.b.design != name);
        self.system_dirty = true;
    }

    /// Renames a board (its links follow).
    fn rename_board(&mut self, k: usize, new: &str) -> Result<(), String> {
        let new = new.trim();
        if new.is_empty() || self.system.names.iter().enumerate().any(|(i, n)| i != k && n == new) {
            return Err(i18n::tr("ほかの基板と違う名前にしてください").into());
        }
        let old = std::mem::replace(&mut self.system.names[k], new.to_string());
        if let Some(h) = self.histories.remove(&old) {
            self.histories.insert(new.to_string(), h);
        }
        for l in &mut self.system.links {
            for e in [&mut l.a, &mut l.b] {
                if e.design == old {
                    e.design = new.to_string();
                }
            }
        }
        self.system_dirty = true;
        Ok(())
    }

    /// The board of a board of the project (the one in the editor, or parked).
    fn design_board(&self, k: usize) -> Option<&pcb_core::Board> {
        if k == self.system.active { Some(&self.board_ed.board) } else { self.system.parked.get(k)?.as_ref().map(|d| &d.board) }
    }

    /// The boards placed in 3D: (name, board, where it stands).
    fn placed_boards(&self) -> Vec<(&str, &pcb_core::Board, pcb_core::stack::Place)> {
        (0..self.system.names.len()).filter_map(|k| Some((self.system.names[k].as_str(), self.design_board(k)?, self.system.places.get(k).copied().flatten()?))).collect()
    }

    /// The other placed boards drawn in the 3D view of the board in the editor (in its frame), and what collides between the boards.
    pub(crate) fn refresh_stack(&mut self) {
        let here = self.system.places.get(self.system.active).copied().flatten();
        let mut others = vec![];
        if let Some(here) = here {
            let back = here.inverse();
            for k in 0..self.system.names.len() {
                if k == self.system.active {
                    continue;
                }
                let (Some(b), Some(pl)) = (self.design_board(k), self.system.places.get(k).copied().flatten()) else { continue };
                match pcb_core::stack::board_mesh(b) {
                    Ok(mesh) => others.push(pcb_core::stack::placed_mesh(&mesh, &back.then(&pl))),
                    Err(e) => self.boards.message = Some(Err(i18n::trf!("基板「{}」の 3D の形を作れません: {e}", self.system.names[k]))),
                }
            }
            // the cables between boards laid side by side, from connector top to connector top
            for l in self.system.links.iter().filter(|l| l.cable.is_some()) {
                let end = |d: &str, r: &str| {
                    let k = self.system.names.iter().position(|n| n == d)?;
                    let p = pcb_core::stack::connector_point(self.design_board(k)?, r)?;
                    Some(back.then(&self.system.places.get(k).copied().flatten()?).apply(p))
                };
                if let (Some(p), Some(q)) = (end(&l.a.design, &l.a.refdes), end(&l.b.design, &l.b.refdes)) {
                    others.push(pcb_core::stack::cable_mesh(p, q));
                }
            }
        }
        self.board_ed.set_view3d_others(others);
        let placed = self.placed_boards();
        self.boards.clashes = (placed.len() > 1).then(|| pcb_core::stack::clashes(&placed));
    }

    /// Stacks the second board of link `k` on the first by their connectors (the first stays where it is, or at the origin).
    fn stack_link(&mut self, k: usize) -> Result<String, String> {
        let l = self.system.links.get(k).ok_or("つなぎがありません")?.clone();
        let find = |n: &str| self.system.names.iter().position(|x| x == n);
        let (Some(ia), Some(ib)) = (find(&l.a.design), find(&l.b.design)) else { return Err(i18n::tr("つなぎの基板がプロジェクトにありません").into()) };
        if ia == ib {
            return Err(i18n::tr("同じ基板のコネクタどうしは重ねられません").into());
        }
        let (Some(a), Some(b)) = (self.design_board(ia), self.design_board(ib)) else { return Err(i18n::tr("基板が見つかりません").into()) };
        let gap = if self.boards.gap > 0.0 { self.boards.gap } else { pcb_core::stack::connector_height(a, &l.a.refdes).unwrap_or(8.5) };
        let mated = pcb_core::stack::mate(a, &l.a.refdes, b, &l.b.refdes, &l.pairs, gap, self.boards.over)?;
        let base = self.system.places[ia].unwrap_or_default();
        self.system.places[ia] = Some(base);
        self.system.places[ib] = Some(base.then(&mated.place));
        self.system.links[k].cable = None;
        self.system_dirty = true;
        self.refresh_stack();
        let msg = i18n::trf!("「{}」を「{}」の {} の上 {gap:.1} mm に重ねました ({} ピン、ずれは最大 {:.2} mm)", l.b.design, l.a.design, l.a.refdes, mated.pins, mated.worst);
        if mated.worst > 0.2 {
            Err(i18n::trf!("{msg}。ピンがそろいません: コネクタの位置かピンの組を確かめてください"))
        } else {
            Ok(msg)
        }
    }

    /// Lays the second board of link `k` beside the first for a cable (the first stays where it is, or at the origin) and keeps the cable's
    /// length on the link.
    fn cable_link(&mut self, k: usize) -> Result<String, String> {
        let l = self.system.links.get(k).ok_or("つなぎがありません")?.clone();
        let find = |n: &str| self.system.names.iter().position(|x| x == n);
        let (Some(ia), Some(ib)) = (find(&l.a.design), find(&l.b.design)) else { return Err(i18n::tr("つなぎの基板がプロジェクトにありません").into()) };
        if ia == ib {
            return Err(i18n::tr("同じ基板のコネクタどうしは、ケーブルで並べられません").into());
        }
        let (Some(a), Some(b)) = (self.design_board(ia), self.design_board(ib)) else { return Err(i18n::tr("基板が見つかりません").into()) };
        let gap = self.boards.spacing;
        let s = pcb_core::stack::beside(a, &l.a.refdes, b, &l.b.refdes, gap)?;
        let base = self.system.places[ia].unwrap_or_default();
        self.system.places[ia] = Some(base);
        self.system.places[ib] = Some(base.then(&s.place));
        self.system.links[k].cable = Some(s.cable);
        self.system_dirty = true;
        self.refresh_stack();
        Ok(i18n::trf!("「{}」を「{}」の横 {gap:.0} mm に並べました。コネクタの間は {:.0} mm、ケーブルの長さの目安は {:.0} mm です", l.b.design, l.a.design, s.distance, s.cable))
    }

    /// Pairs link `k`'s pins the other way round (1 with the last ...), or back to the same numbers when they already are.
    fn mirror_link(&mut self, k: usize) -> Result<String, String> {
        use sch_core::system::Mirror;
        let l = &self.system.links[k];
        let sheet = |d: &str| self.system.names.iter().position(|n| n == d).and_then(|i| self.design_schematic(i));
        let (Some(sa), Some(sb)) = (sheet(&l.a.design), sheet(&l.b.design)) else { return Err(i18n::tr("つなぎの基板が見つかりません").into()) };
        let (Some(pa), Some(pb)) = (sch_core::system::pins_of(sa, &l.a.refdes), sch_core::system::pins_of(sb, &l.b.refdes)) else {
            return Err(i18n::tr("つなぎのコネクタが回路図に見つかりません").into());
        };
        let rows = sch_core::system::two_rows(sa, &l.a.refdes) && sch_core::system::two_rows(sb, &l.b.refdes);
        let (way, pairs) = sch_core::system::next_mirror(&l.pairs, &pa, &pb, rows);
        self.system.links[k].pairs = pairs;
        self.system_dirty = true;
        let n = pa.len().min(pb.len());
        Ok(match way {
            None => i18n::tr("ピンの組を同じ番号どうしに戻しました").into(),
            Some(Mirror::Reversed) => i18n::trf!("ピンの組を逆順にしました (1 番 ↔ {n} 番)"),
            Some(Mirror::RowsSwapped) => i18n::tr("2 列の列を入れ替えた組にしました (1 番 ↔ 2 番、3 番 ↔ 4 番 …)").into(),
            Some(Mirror::EndToEnd) => i18n::trf!("2 列の並びを前後逆にした組にしました (1 番 ↔ {} 番、2 番 ↔ {n} 番 …)", n.saturating_sub(1)),
        })
    }

    /// The whole system as one schematic, saved to a file (asks for it): to run any analysis on it in the schematic editor.
    fn save_merged(&mut self) {
        let designs = self.designs();
        match sch_core::system::merge(&designs, &self.system.links) {
            Err(e) => self.boards.message = Some(Err(e)),
            Ok((s, _)) => {
                if let Some(p) = rfd::FileDialog::new().add_filter(i18n::tr("回路図"), &["schjson"]).set_file_name("system.schjson").save_file() {
                    self.boards.message = Some(
                        serde_json::to_string_pretty(&s)
                            .map_err(|e| e.to_string())
                            .and_then(|t| std::fs::write(&p, t).map_err(|e| e.to_string()))
                            .map(|_| i18n::trf!("全体の回路図を保存しました: {}。「ファイル → 開く」で開くと、過渡解析や AC 解析も全体でできます (コネクタのピンには 0 V の電源 VLINK… が入っていて、その電流がピンを流れる電流です)", p.display())),
                    );
                }
            }
        }
    }

    /// The boards placed in 3D as one STEP (asks for the file).
    fn save_system_step(&mut self) {
        let placed = self.placed_boards();
        if placed.is_empty() {
            self.boards.message = Some(Err(i18n::tr("3D に置いた基板がありません。つなぎの「3D で重ねる」で、まず基板を重ねてください").into()));
            return;
        }
        let name = self.project.as_ref().and_then(|p| p.file_stem()).map_or_else(|| "system".to_string(), |s| s.to_string_lossy().to_string());
        let text = pcb_core::step_out::write_system(&name, &placed);
        let n = placed.len();
        if let Some(p) = rfd::FileDialog::new().add_filter("STEP", &["step", "stp"]).set_file_name(format!("{name}.step")).save_file() {
            self.boards.message = Some(std::fs::write(&p, text).map(|_| i18n::trf!("{n} 枚の基板を 1 つの STEP にしました: {}", p.display())).map_err(|e| e.to_string()));
        }
    }

    /// Every board's name and schematic, for the check and the parts list.
    fn designs(&self) -> Vec<(&str, &Schematic)> {
        (0..self.system.names.len()).filter_map(|k| self.design_schematic(k).map(|s| (self.system.names[k].as_str(), s))).collect()
    }

    /// The parts of the whole system as CSV (asks for the file).
    fn save_system_bom(&mut self) {
        let designs = self.designs();
        let mut rows = sch_core::system::system_bom(&designs, &self.system.copies);
        rows.extend(sch_core::harness::harness_bom(&sch_core::harness::harnesses(&designs, &self.system.links, &self.system.copies)));
        let names: Vec<&str> = designs.iter().map(|d| d.0).collect();
        let csv = sch_core::system::bom_csv(&rows, &names);
        if let Some(p) = rfd::FileDialog::new().add_filter("CSV", &["csv"]).set_file_name("system_bom.csv").save_file() {
            self.boards.message = Some(std::fs::write(&p, csv).map(|_| i18n::trf!("全体の部品表を保存しました ({} 行): {}", rows.len(), p.display())).map_err(|e| e.to_string()));
        }
    }

    /// The cables' drawing (`svg`) or wire list (CSV), saved to a file (asks for it).
    fn save_harness(&mut self, svg: bool) {
        let hs = sch_core::harness::harnesses(&self.designs(), &self.system.links, &self.system.copies);
        let (text, ext, name) = if svg { (sch_core::harness::harness_svg(&hs), "svg", "harness.svg") } else { (sch_core::harness::harness_csv(&hs), "csv", "harness.csv") };
        if let Some(p) = rfd::FileDialog::new().add_filter(ext.to_uppercase(), &[ext]).set_file_name(name).save_file() {
            let n = hs.len();
            self.boards.message = Some(std::fs::write(&p, text).map(|_| i18n::trf!("{n} 本のケーブルを保存しました: {}", p.display())).map_err(|e| e.to_string()));
        }
    }

    /// The whole system's operating point into the window (`--system-dc`, for screenshots).
    pub(crate) fn run_system_dc(&mut self) {
        let designs = self.designs();
        self.boards.readings = Some(sim_core::system::system_dc(&designs, &self.system.links));
    }

    /// The whole system's transient run (`tran`) or AC sweep into the window, with a fresh plot over its range.
    pub(crate) fn run_system_wave(&mut self, tran: bool) {
        let designs = self.designs();
        let b = &self.boards;
        let r = if tran {
            value_or(&b.tstop, 10e-3, i18n::tr("期間")).and_then(|t| sim_core::system::system_tran(&designs, &self.system.links, t).map(SystemWave::Tran))
        } else {
            value_or(&b.fstart, 10.0, i18n::tr("開始周波数"))
                .and_then(|f0| value_or(&b.fstop, 1e6, i18n::tr("終了周波数")).map(|f1| (f0, f1)))
                .and_then(|(f0, f1)| sim_core::system::system_ac(&designs, &self.system.links, f0, f1).map(SystemWave::Ac))
        };
        self.boards.plot = match &r {
            Ok(SystemWave::Tran(t)) => Some(crate::plot::PlotState::new(t.time.last().copied().unwrap_or(1.0))),
            Ok(SystemWave::Ac(a)) => Some(crate::plot::PlotState::log(a.freq.first().copied().unwrap_or(1.0), a.freq.last().copied().unwrap_or(10.0))),
            Err(_) => None,
        };
        self.boards.wave = Some(r);
    }

    /// The curves of the whole system's last transient or AC run: a coloured name per pin, then voltage over current (transient) or gain
    /// over phase (AC), x axis shared.
    fn system_wave_ui(&mut self, ui: &mut egui::Ui) {
        use crate::plot::{self, Style, Trace};
        let Some(w) = &self.boards.wave else { return };
        let w = match w {
            Err(e) => {
                ui.colored_label(crate::theme::error(), i18n::trf!("全体の回路を解けませんでした: {e}"));
                return;
            }
            Ok(w) => w,
        };
        let Some(st) = self.boards.plot.as_mut() else { return };
        let links = &self.system.links;
        let name = |p: &sch_core::system::LinkProbe| {
            let l = &links[p.link];
            let net = p.net_a.split_once('.').map_or(p.net_a.as_str(), |(_, n)| n);
            format!("{}.{}-{} {net}", l.a.design, l.a.refdes, p.pins.0)
        };
        let names: Vec<String> = match w {
            SystemWave::Tran(t) => t.pins.iter().map(|p| name(&p.probe)).collect(),
            SystemWave::Ac(a) => a.pins.iter().map(|p| name(&p.probe)).collect(),
        };
        if names.is_empty() {
            ui.label(egui::RichText::new(i18n::tr("つないだピンに、どちらかの基板で何もつながっていません")).weak());
            return;
        }
        let color = |k: usize| crate::plot::series(k);
        ui.horizontal_wrapped(|ui| {
            for (k, n) in names.iter().enumerate() {
                ui.colored_label(color(k), format!("━ {n}"));
            }
        });
        let warnings = match w {
            SystemWave::Tran(t) => &t.warnings,
            SystemWave::Ac(a) => &a.warnings,
        };
        for m in warnings.iter().take(3) {
            ui.colored_label(crate::theme::warn(), i18n::tr_dyn(m));
        }
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(300.0), 260.0), egui::Sense::hover());
        let h = rect.height() / 2.0;
        let top = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), h - 2.0));
        let bottom = egui::Rect::from_min_size(egui::pos2(rect.left(), rect.top() + h), egui::vec2(rect.width(), h - 2.0));
        match w {
            SystemWave::Tran(t) => {
                let v: Vec<Trace> = t.pins.iter().enumerate().map(|(k, p)| Trace { name: &names[k], color: color(k), t: &t.time, v: &p.v, dots: false }).collect();
                let i: Vec<Trace> = t.pins.iter().enumerate().filter_map(|(k, p)| p.i.as_ref().map(|i| Trace { name: &names[k], color: color(k), t: &t.time, v: i, dots: false })).collect();
                let vs = Style { unit: "V", x_unit: "s", x_name: "t", plain_y: false, db_ref: None };
                let is = Style { unit: "A", x_unit: "s", x_name: "t", plain_y: false, db_ref: None };
                plot::draw_group(ui, top, egui::Id::new("system_tran_v"), &v, st, 0, &vs, false);
                plot::draw_group(ui, bottom, egui::Id::new("system_tran_i"), &i, st, 1, &is, true);
            }
            SystemWave::Ac(a) => {
                let m: Vec<Trace> = a.pins.iter().enumerate().map(|(k, p)| Trace { name: &names[k], color: color(k), t: &a.freq, v: &p.db, dots: false }).collect();
                let ph: Vec<Trace> = a.pins.iter().enumerate().map(|(k, p)| Trace { name: &names[k], color: color(k), t: &a.freq, v: &p.phase, dots: false }).collect();
                let ms = Style { unit: " dB", x_unit: "Hz", x_name: "f", plain_y: true, db_ref: None };
                let ps = Style { unit: "°", x_unit: "Hz", x_name: "f", plain_y: true, db_ref: None };
                plot::draw_group(ui, top, egui::Id::new("system_ac_mag"), &m, st, 0, &ms, false);
                plot::draw_group(ui, bottom, egui::Id::new("system_ac_phase"), &ph, st, 1, &ps, true);
            }
        }
        let note = match w {
            SystemWave::Tran(_) => i18n::tr("上: ピンの電圧 (A の側、GND から)。下: ピンを流れる電流 (A から B へが正)。ホイールで拡大、ドラッグで移動、ダブルクリックで全体"),
            SystemWave::Ac(_) => i18n::tr("上: ピンの電圧の大きさ (dB、1 V が 0 dB)。下: 位相。入力の信号源は基板の電源の「AC 振幅」"),
        };
        ui.label(egui::RichText::new(note).weak().small());
    }

    /// Opens the multi-board sample (two boards linked by their headers) with its window.
    pub(crate) fn open_multiboard_sample(&mut self) {
        self.open_system_sample(include_str!("../../../docs/examples/multiboard_i2c.ccproj"), None);
    }

    /// Opens the cable sample (the same two boards side by side, joined by a cable) with its window and the cable's wire list.
    pub(crate) fn open_cable_sample(&mut self) {
        self.open_system_sample(include_str!("../../../docs/examples/multiboard_cable.ccproj"), Some(0));
    }

    /// Opens a multi-board sample project with its window (`wires_of`: the link whose wire list is shown).
    fn open_system_sample(&mut self, text: &str, wires_of: Option<usize>) {
        match crate::project::parse(text) {
            Ok(p) => {
                self.sch.adopt(p.schematic, None);
                self.sch.set_spec_items(&p.specs);
                self.sch.set_bench(p.bench);
                self.sch.set_sheet_settings(p.settings);
                self.board_ed.adopt(p.board, None);
                self.system = p.system;
                self.system_dirty = false;
                self.histories.clear();
                self.project = None;
                self.boards.open = true;
                self.boards.wires_of = wires_of;
                // (the wire list is with the placing)
                self.boards.tab = if wires_of.is_some() { BoardsTab::Place } else { BoardsTab::Links };
                // the sample's I2C clock is 100 kHz: two periods to see the bus rise
                self.boards.tstop = "20u".into();
                self.mode = crate::Mode::Schematic;
                self.refresh_stack();
            }
            Err(e) => self.sch.status = i18n::trf!("サンプルを開けませんでした: {e}"),
        }
    }

    /// The window of the boards of the project and the links between them.
    pub(crate) fn boards_window(&mut self, ctx: &egui::Context) {
        if !self.boards.open {
            return;
        }
        let mut open = true;
        let mut switch = None;
        let mut remove = None;
        let mut rename: Option<(usize, String)> = None;
        let mut add = false;
        let mut add_link = false;
        let mut drop_link = None;
        let mut bom = false;
        let mut harness_save: Option<bool> = None;
        let mut set_color: Option<(usize, String, Option<String>)> = None;
        // the cables (links joined by a cable) as harnesses: their wires and colours, for the lists under the links
        let harnesses = sch_core::harness::harnesses(&self.designs(), &self.system.links, &self.system.copies);
        let mut stack = None;
        let mut cable = None;
        if self.boards.spacing <= 0.0 {
            self.boards.spacing = 20.0;
        }
        let mut look = false;
        let mut step = false;
        let mut run = false;
        let mut merged = false;
        let mut wave_run = None;
        let mut apply_fix: Option<(usize, sch_core::system::Fix)> = None;
        let mut mirror = None;
        let mut drop_aliases = None;
        egui::Window::new(i18n::tr("基板どうしのつなぎ")).open(&mut open).default_pos(crate::widgets::beside_panel()).default_width(560.0).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
            let tab = &mut self.boards.tab;
            crate::widgets::tab_bar(ui, tab, &[
                (BoardsTab::Links, "つなぎ", "プロジェクトの基板と、コネクタどうしのつなぎ・信号の照合"),
                (BoardsTab::Place, "3D での置き方", "基板を重ねるか、ケーブルで並べて、ぶつかる所を調べます"),
                (BoardsTab::Simulate, "全体の計算", "すべての基板をつないだ 1 つの回路を計算します"),
                (BoardsTab::Files, "書き出し", "全体の部品表・回路図・STEP・ケーブルの図"),
            ]);
            let no_links = self.system.links.is_empty().then_some("基板どうしのつなぎがまだありません。「つなぎ」のタブでつなぎを足すと押せます");
            match self.boards.tab {
                BoardsTab::Links => {
                    ui.horizontal(|ui| {
                        crate::widgets::heading_inline(ui, "基板");
                        crate::icons::help(ui, "ひとつのプロジェクトに、いくつかの基板 (回路図と基板の組) を入れて、コネクタどうしのつなぎを調べます。編集できるのは選んでいる 1 枚です (切り替えても、元に戻す履歴は基板ごとに残ります)");
                    });
                    egui::Grid::new("boards_list").num_columns(4).show(ui, |ui| {
                        for k in 0..self.system.names.len() {
                            let here = k == self.system.active;
                            if ui.selectable_label(here, &self.system.names[k]).on_hover_text(i18n::tr("この基板を回路図と基板の画面で開きます")).clicked() && !here {
                                switch = Some(k);
                            }
                            let mut n = self.system.copies[k] as u32;
                            if ui.add(egui::DragValue::new(&mut n).range(1..=10000).prefix(i18n::tr("× ")).suffix(i18n::tr(" 枚"))).on_hover_text(i18n::tr("この基板を何枚作るか (全体の部品表の数に掛けます)")).changed() {
                                self.system.copies[k] = n.max(1) as usize;
                                self.system_dirty = true;
                            }
                            let mut name = self.system.names[k].clone();
                            if ui.add_sized([120.0, 20.0], egui::TextEdit::singleline(&mut name)).on_hover_text(i18n::tr("基板の名前 (つなぎにも使います)")).lost_focus() && name != self.system.names[k] {
                                rename = Some((k, name));
                            }
                            if crate::widgets::unless(ui, (!(self.system.names.len() > 1)).then_some("基板が 1 つだけなので外せません"), egui::Button::new(i18n::tr("外す")).small()).on_hover_text(i18n::tr("この基板をプロジェクトから外します (その基板のつなぎも消えます)")).clicked() {
                                remove = Some(k);
                            }
                            ui.end_row();
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.boards.new_name).hint_text(i18n::tr("新しい基板の名前")).desired_width(160.0));
                        if ui.button(i18n::tr("基板を足す")).on_hover_text(i18n::tr("空の回路図と基板を、この名前で足して開きます。いまの基板は、変更ごとプロジェクトの中にとっておきます")).clicked() {
                            add = true;
                        }
                    });
                    crate::widgets::section_heading(ui, "つなぎ (コネクタ ↔ コネクタ)");
                    for (k, l) in self.system.links.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let pairs = if l.pairs.is_empty() { i18n::tr("同じ番号どうし").to_string() } else { l.pairs.iter().map(|(a, b)| format!("{a}-{b}")).collect::<Vec<_>>().join(" ") };
                            ui.label(format!("{}.{} ↔ {}.{}  ({pairs})", l.a.design, l.a.refdes, l.b.design, l.b.refdes));
                            if ui.small_button(i18n::tr("番号を逆に")).on_hover_text(i18n::tr("ピンの組を 1 番 ↔ 最後の番号の逆順にします (ソケットを向かい合わせに差す、フラットケーブルを折り返すとき)。2 列のコネクタは、押すたびに 180° 回す → 列を入れ替える → 前後逆、の順。最後に同じ番号どうしに戻ります")).clicked() {
                                mirror = Some(k);
                            }
                            if ui.small_button(i18n::tr("消す")).clicked() {
                                drop_link = Some(k);
                            }
                        });
                        if !l.aliases.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                ui.add_space(16.0);
                                let list = l.aliases.iter().map(|(a, b)| format!("{}.{a} = {}.{b}", l.a.design, l.b.design)).collect::<Vec<_>>().join("、");
                                ui.label(egui::RichText::new(i18n::trf!("同じ信号: {list}")).weak()).on_hover_text(i18n::tr("名前は違っても同じ信号として照合する組です (照合の注意の「同じ信号にする」で足します)"));
                                if ui.small_button(i18n::tr("対応を消す")).on_hover_text(i18n::tr("このつなぎの名前の対応をすべて消し、名前どうしで照合し直します")).clicked() {
                                    drop_aliases = Some(k);
                                }
                            });
                }
            }
            // the check, every frame (it is quick: the netlists of the boards)
            let designs = self.designs();
            let findings = sch_core::system::check(&designs, &self.system.links);
            if self.system.links.is_empty() {
                ui.label(egui::RichText::new(i18n::tr("つなぎを足すと、ここに照合の結果が出ます")).weak());
            } else if findings.is_empty() {
                ui.colored_label(crate::theme::ok(), i18n::tr("✔ どのつなぎも、両側の信号の名前が合っています"));
            } else {
                for f in &findings {
                    let col = if f.severity == sch_core::Severity::Error { crate::theme::error() } else { crate::theme::warn() };
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(col, i18n::tr_dyn(&f.message)).on_hover_text(i18n::tr_dyn(&f.hint));
                        let Some(x) = &f.fix else { return };
                        let (label, tip) = match x {
                            sch_core::system::Fix::Alias(a, b) => (i18n::tr("同じ信号にする").to_string(), i18n::trf!("「{a}」と「{b}」は名前が違うだけで同じ信号、とこのつなぎに登録します (回路図の名前は変えません)")),
                            sch_core::system::Fix::Pairs(_) => (i18n::tr("直す").to_string(), i18n::tr("このつなぎのピンの組を逆順 (1 番 ↔ 最後の番号) にします").to_string()),
                        };
                        if ui.small_button(label).on_hover_text(tip).clicked() {
                            apply_fix = Some((f.link, x.clone()));
                        }
                    });
                }
            }
            crate::widgets::section_heading(ui, "新しいつなぎ");
            // a new link: the board and the connector of each end (the second end starts on another board)
            let names = self.system.names.clone();
            if names.len() > 1 && self.boards.draft_b.1.is_empty() && self.boards.draft_b.0 == self.boards.draft_a.0 {
                self.boards.draft_b.0 = (self.boards.draft_a.0 + 1) % names.len();
            }
            ui.horizontal_wrapped(|ui| {
                for (side, which) in [("A", 0), ("B", 1)] {
                    let (d, r) = if which == 0 { self.boards.draft_a.clone() } else { self.boards.draft_b.clone() };
                    let d = d.min(names.len().saturating_sub(1));
                    let mut nd = d;
                    egui::ComboBox::from_id_salt(("link_board", which)).selected_text(names.get(d).cloned().unwrap_or_default()).show_ui(ui, |ui| {
                        for (k, n) in names.iter().enumerate() {
                            ui.selectable_value(&mut nd, k, n);
                        }
                    });
                    let list = self.design_schematic(nd).map(connectors).unwrap_or_default();
                    let mut nr = if list.contains(&r) { r.clone() } else { list.first().cloned().unwrap_or_default() };
                    egui::ComboBox::from_id_salt(("link_part", which)).selected_text(if nr.is_empty() { i18n::tr("(コネクタなし)").to_string() } else { nr.clone() }).show_ui(ui, |ui| {
                        for c in &list {
                            ui.selectable_value(&mut nr, c.clone(), c);
                        }
                    });
                    if which == 0 {
                        self.boards.draft_a = (nd, nr);
                        ui.label("↔");
                    } else {
                        self.boards.draft_b = (nd, nr);
                    }
                    let _ = side;
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.boards.draft_pairs).hint_text(i18n::tr("ピンの組 (空なら同じ番号どうし。例: 1-1 2-2 3-4 4-3)")).desired_width(300.0))
                    .on_hover_text(i18n::tr("ケーブルが入れ替わっているときや、相手のコネクタの番号の付け方が逆のときに、こちらのピン-相手のピンを並べます"));
                if ui.button(i18n::tr("つなぎを足す")).on_hover_text(i18n::tr("上の 2 つのコネクタがつながることを登録して、ピンごとに信号を照合します")).clicked() {
                    add_link = true;
                }
            });
                }
                BoardsTab::Place => {
                    if no_links.is_some() {
                        ui.label(egui::RichText::new(i18n::tr("まだつなぎがありません。「つなぎ」のタブでコネクタどうしをつなぐと、ここで置き方を選べます")).weak());
                    }
                    for (k, l) in self.system.links.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("{}.{} ↔ {}.{}", l.a.design, l.a.refdes, l.b.design, l.b.refdes));
                            if ui.small_button(i18n::tr("3D で重ねる")).on_hover_text(i18n::tr("2 枚目の基板を、コネクタのピンが 1 枚目のピンの真上に来るように回して、下の「すき間」だけ上に重ねます (シールドのような積み重ね)。3D の窓に、ほかの基板も出ます")).clicked() {
                                stack = Some(k);
                            }
                            if ui.small_button(i18n::tr("ケーブルでつなぐ")).on_hover_text(i18n::tr("2 枚目の基板を、1 枚目のコネクタに近い辺の外に、下の「間隔」だけ離して同じ高さに並べ、コネクタどうしが向かい合うように回します。コネクタの間の距離から、ケーブルの長さの目安 (2 割の余裕と、差し込む曲がりの 20 mm を足して 10 mm 単位に切り上げ) を出し、3D の窓にケーブルを描きます")).clicked() {
                                cable = Some(k);
                            }
                        });
                        if let Some(mm) = l.cable {
                            ui.horizontal(|ui| {
                                ui.add_space(16.0);
                                ui.label(egui::RichText::new(i18n::trf!("ケーブル {mm:.0} mm でつなぐ")).weak()).on_hover_text(i18n::tr("「ケーブルでつなぐ」で置いたときの長さの目安です。「3D で重ねる」にすると、ケーブルなし (直接差す) に戻ります"));
                                let shown = self.boards.wires_of == Some(k);
                                if ui.selectable_label(shown, i18n::tr("線の表")).on_hover_text(i18n::tr("このケーブルの線ごとに、両端のピン・信号・線の色・太さを表にします。色は信号で決まります (GND は黒、電源は赤、信号は順に黄・緑・青 …)。表の色を選ぶと変えられます")).clicked() {
                                    self.boards.wires_of = if shown { None } else { Some(k) };
                                }
                            });
                            if self.boards.wires_of == Some(k)
                                && let Some(h) = harnesses.iter().find(|h| h.link == k)
                            {
                                wire_table(ui, h, &mut set_color);
                            }
                }
            }
            egui::Grid::new("boards_place").num_columns(2).show(ui, |ui| {
                ui.label(i18n::tr("3D で重ねるとき"));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.boards.gap).range(0.0..=100.0).speed(0.1).prefix(i18n::tr("すき間 ")).suffix(" mm"))
                        .on_hover_text(i18n::tr("1 枚目の基板の表の面から、2 枚目の基板までの高さ。0 なら 1 枚目のコネクタの高さ (ピンヘッダにソケットを差す積み重ね)"));
                    ui.checkbox(&mut self.boards.over, i18n::tr("向かい合わせ")).on_hover_text(i18n::tr("2 枚目を裏返して、表の面どうしを向かい合わせます (両方の表にあるコネクタを差し合わせるとき)。すき間は 2 枚目の表の面まで"));
                });
                ui.end_row();
                ui.label(i18n::tr("ケーブルのとき"));
                ui.add(egui::DragValue::new(&mut self.boards.spacing).range(1.0..=1000.0).speed(0.5).prefix(i18n::tr("間隔 ")).suffix(" mm"))
                    .on_hover_text(i18n::tr("「ケーブルでつなぐ」で、1 枚目の基板の辺から 2 枚目の基板の辺までをどれだけ離すか (ケースの中で置く距離)"));
                ui.end_row();
            });
            ui.horizontal(|ui| {
                if ui.button(i18n::tr("3D で全体を見る")).on_hover_text(i18n::tr("いま開いている基板の 3D の窓に、重ねたほかの基板も出します (ほかの基板は選べません)")).clicked() {
                    look = true;
                }
            });
            if let Some(c) = &self.boards.clashes {
                if c.is_empty() {
                    ui.colored_label(crate::theme::ok(), i18n::tr("✔ 重ねた基板どうしでぶつかる所はありません"));
                } else {
                    let what = |b: &str, p: &str| if p.is_empty() { i18n::trf!("{b} の基板") } else { format!("{b}.{p}") };
                    let list: Vec<String> = c.iter().take(6).map(|(a, pa, b, pb)| format!("{} ↔ {}", what(a, pa), what(b, pb))).collect();
                    let more = if c.len() > 6 { i18n::trf!(" ほか {} 組", c.len() - 6) } else { String::new() };
                    ui.colored_label(crate::theme::error(), i18n::trf!("⚠ ぶつかるかもしれません: {}{more}", list.join(", ")))
                        .on_hover_text(i18n::tr("3D で描く箱どうしで調べています。すき間を広げるか、部品の位置を変えます"));
                }
            }
                }
                BoardsTab::Simulate => {
                    egui::Grid::new("system_runs").num_columns(2).show(ui, |ui| {
                        if crate::widgets::unless(ui, no_links, egui::Button::new(i18n::tr("全体をシミュレーション (DC)"))).on_hover_text(i18n::tr("すべての基板の回路図をつないで 1 つの回路にし、DC 動作点を計算します。つないだコネクタのピンごとに、両側の電圧と、ピンを流れる電流 (A から B へ) が出ます。電源の基板からほかの基板へ、どれだけ電流が流れるかが分かります")).clicked() {
                            run = true;
                        }
                        ui.label("");
                        ui.end_row();
                        if crate::widgets::unless(ui, no_links, egui::Button::new(i18n::tr("全体の過渡解析"))).on_hover_text(i18n::tr("すべての基板をつないだ 1 つの回路で過渡解析をして、つないだピンごとの電圧と、ピンを流れる電流の時間の変化をグラフにします。電源を入れたときの突入や、ほかの基板へ送るクロックの形が分かります")).clicked() {
                            wave_run = Some(true);
                        }
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.boards.tstop).hint_text("10m").desired_width(56.0)).on_hover_text(i18n::tr("過渡解析の期間 (秒。10m = 10 ms)。空なら 10 ms"));
                            ui.label("s");
                        });
                        ui.end_row();
                        if crate::widgets::unless(ui, no_links, egui::Button::new(i18n::tr("全体の AC 解析"))).on_hover_text(i18n::tr("すべての基板をつないだ 1 つの回路で AC 解析をして、つないだピンごとの電圧の大きさと位相をグラフにします。どれかの基板の電源に「AC 振幅」(AC 1 など) が要ります。基板にまたがるフィルタや、ケーブルの先での信号の落ち方が分かります")).clicked() {
                            wave_run = Some(false);
                        }
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.boards.fstart).hint_text("10").desired_width(48.0)).on_hover_text(i18n::tr("AC 解析の開始周波数 (Hz)。空なら 10 Hz"));
                            ui.label("〜");
                            ui.add(egui::TextEdit::singleline(&mut self.boards.fstop).hint_text("1Meg").desired_width(48.0)).on_hover_text(i18n::tr("AC 解析の終了周波数 (Hz。1Meg = 1 MHz)。空なら 1 MHz"));
                            ui.label("Hz");
                        });
                        ui.end_row();
                    });
                    match &self.boards.readings {
                        Some(Ok(list)) if !list.is_empty() => {
                            egui::Grid::new("system_dc").striped(true).num_columns(5).show(ui, |ui| {
                                for h in ["ピン", "A のネット", "B のネット", "電圧", "電流 (A → B)"] {
                                    ui.label(egui::RichText::new(i18n::tr(h)).strong());
                                }
                                ui.end_row();
                                for r in list {
                                    let l = &self.system.links[r.probe.link];
                                    ui.label(format!("{}.{}-{} ↔ {}.{}-{}", l.a.design, l.a.refdes, r.probe.pins.0, l.b.design, l.b.refdes, r.probe.pins.1));
                                    ui.label(&r.probe.net_a);
                                    ui.label(&r.probe.net_b);
                                    ui.label(format!("{:.3} V", r.v_a));
                                    let total = if r.probe.shared > 1 { i18n::trf!(" ({} ピンの合計)", r.probe.shared) } else { String::new() };
                                    ui.label(match r.current {
                                        Some(i) if i.abs() >= 1e-3 => format!("{:.2} mA{total}", i * 1e3),
                                        Some(i) => format!("{:.1} µA{total}", i * 1e6),
                                        None => i18n::tr("(GND どうし)").to_string(),
                                    });
                                    ui.end_row();
                                }
                            });
                        }
                        Some(Ok(_)) => {
                            ui.label(egui::RichText::new(i18n::tr("つないだピンに、どちらかの基板で何もつながっていません")).weak());
                        }
                        Some(Err(e)) => {
                            ui.colored_label(crate::theme::error(), i18n::trf!("全体の回路を解けませんでした: {e}"));
                        }
                        None => {}
                    }
                    self.system_wave_ui(ui);
                }
                BoardsTab::Files => {
                    ui.vertical(|ui| {
                        let no_cable = harnesses.is_empty().then_some("ケーブルでつなぐつなぎがありません。つなぎの「ケーブルでつなぐ」で長さを決めると押せます");
                        if ui.button(i18n::tr("全体の部品表 (CSV) を保存…")).on_hover_text(i18n::tr("すべての基板の部品を、種類ごとに数えた表です (基板ごとの部品番号と、作る枚数を掛けた合計)。ケーブルでつなぐつなぎがあれば、ケーブルのハウジング・コンタクト・電線 (色ごとの長さ) も入ります。まとめて買うときに使います")).clicked() {
                            bom = true;
                        }
                        if crate::widgets::unless(ui, no_links, egui::Button::new(i18n::tr("全体の回路図を保存…"))).on_hover_text(i18n::tr("すべての基板をつないだ 1 枚の回路図 (.schjson) を保存します。開くと、過渡解析・AC 解析も全体でできます。部品番号には基板の名前が付きます (R1_main)")).clicked() {
                            merged = true;
                        }
                        if ui.button(i18n::tr("全体の STEP を保存…")).on_hover_text(i18n::tr("重ねた基板をすべて、それぞれの位置に置いた 1 つの STEP にします (基板ごとに部品が分かれた組み立て)。ケースの CAD で全体を確かめるのに使います")).clicked() {
                            step = true;
                        }
                        if crate::widgets::unless(ui, no_cable, egui::Button::new(i18n::tr("ケーブルの図 (SVG) を保存…"))).on_hover_text(i18n::tr("ケーブルごとに、両端のコネクタとピン・信号、線の色と長さ、相手のハウジングとコンタクトを描いた配線図です。印刷して、ケーブルを作るときと確かめるときに使います")).clicked() {
                            harness_save = Some(true);
                        }
                        if crate::widgets::unless(ui, no_cable, egui::Button::new(i18n::tr("線の表 (CSV) を保存…"))).on_hover_text(i18n::tr("ケーブルの線ごとに 1 行 (色・AWG・長さ・両端のピンと信号) の表です。切る・圧着する・テスターで確かめるときの一覧に")).clicked() {
                            harness_save = Some(false);
                        }
                    });
                }
            }
            match &self.boards.message {
                Some(Ok(m)) => {
                    ui.colored_label(crate::theme::ok(), m);
                }
                Some(Err(e)) => {
                    ui.colored_label(crate::theme::error(), e);
                }
                None => {}
            }
        }));
        if let Some(k) = switch {
            self.switch_board(k);
        }
        if let Some((k, n)) = rename {
            self.boards.message = self.rename_board(k, &n).err().map(Err);
        }
        if let Some(k) = remove {
            self.remove_board(k);
        }
        if add {
            let name = std::mem::take(&mut self.boards.new_name);
            self.boards.message = Some(self.add_board(&name).map(|_| i18n::trf!("基板「{name}」を足しました。回路図から描き始めます")));
        }
        if let Some(k) = drop_link {
            self.system.links.remove(k);
            self.system_dirty = true;
        }
        if add_link {
            let ((da, ra), (db, rb)) = (self.boards.draft_a.clone(), self.boards.draft_b.clone());
            self.boards.message = Some(match parse_pairs(&self.boards.draft_pairs) {
                Err(e) => Err(e),
                Ok(_) if ra.is_empty() || rb.is_empty() => Err(i18n::tr("両側のコネクタを選んでください (回路図に J1 などのコネクタが要ります)").into()),
                Ok(_) if da == db && ra == rb => Err(i18n::tr("同じコネクタどうしはつなげません").into()),
                Ok(pairs) => {
                    let end = |d: usize, r: String| LinkEnd { design: self.system.names[d].clone(), refdes: r };
                    self.system.links.push(BoardLink { a: end(da, ra), b: end(db, rb), pairs, aliases: vec![], cable: None, colors: vec![] });
                    self.system_dirty = true;
                    self.boards.draft_pairs.clear();
                    Ok(i18n::tr("つなぎを足しました").into())
                }
            });
        }
        if bom {
            self.save_system_bom();
        }
        if let Some(svg) = harness_save {
            self.save_harness(svg);
        }
        if let Some((k, pin, color)) = set_color
            && let Some(l) = self.system.links.get_mut(k)
        {
            l.colors.retain(|(p, _)| *p != pin);
            if let Some(c) = color {
                l.colors.push((pin, c));
            }
            self.system_dirty = true;
        }
        if let Some(k) = stack {
            self.boards.message = Some(self.stack_link(k));
            self.board_ed.open_view3d();
            self.mode = crate::Mode::Board;
        }
        if let Some(k) = cable {
            self.boards.message = Some(self.cable_link(k));
            self.board_ed.open_view3d();
            self.mode = crate::Mode::Board;
        }
        if look {
            self.refresh_stack();
            self.board_ed.open_view3d();
            self.mode = crate::Mode::Board;
        }
        if step {
            self.save_system_step();
        }
        if run {
            self.run_system_dc();
        }
        if merged {
            self.save_merged();
        }
        if let Some(tran) = wave_run {
            self.run_system_wave(tran);
        }
        if let Some((k, fix)) = apply_fix
            && let Some(l) = self.system.links.get_mut(k)
        {
            match fix {
                sch_core::system::Fix::Alias(a, b) => l.aliases.push((a, b)),
                sch_core::system::Fix::Pairs(p) => l.pairs = p,
            }
            self.system_dirty = true;
        }
        if let Some(k) = drop_aliases {
            self.system.links[k].aliases.clear();
            self.system_dirty = true;
        }
        if let Some(k) = mirror {
            self.boards.message = Some(self.mirror_link(k));
        }
        if !open {
            self.boards.open = false;
        }
    }
}

/// A cable's wires as a table under its link: the wire, the pins at both ends, the signal, the colour (a menu to change it; `set`
/// gets (link, pin of A, the colour or `None` for the one by the signal)) and the wire size; then the mating parts of both ends.
fn wire_table(ui: &mut egui::Ui, h: &sch_core::harness::Harness, set: &mut Option<(usize, String, Option<String>)>) {
    use sch_core::harness::{color_hex, color_name, COLORS};
    let swatch = |ui: &mut egui::Ui, key: &str| {
        let c = egui::Color32::from_hex(color_hex(key)).unwrap_or(egui::Color32::GRAY);
        let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 10.0), egui::Sense::hover());
        ui.painter().rect_filled(r, 2.0, c);
        ui.painter().rect_stroke(r, 2.0, egui::Stroke::new(1.0, egui::Color32::from_gray(150)), egui::StrokeKind::Inside);
    };
    ui.indent(("wires", h.link), |ui| {
        egui::Grid::new(("harness_wires", h.link)).striped(true).num_columns(5).show(ui, |ui| {
            for t in ["線", "A のピン", "B のピン", "信号", "色"] {
                ui.label(egui::RichText::new(i18n::tr(t)).strong());
            }
            ui.end_row();
            for w in &h.wires {
                ui.label(w.n.to_string());
                ui.label(format!("{}-{}", h.end_a, w.pin_a));
                ui.label(format!("{}-{}", h.end_b, w.pin_b));
                ui.label(if w.signal().is_empty() { i18n::tr("(空き)").to_string() } else { w.signal() });
                ui.horizontal(|ui| {
                    swatch(ui, &w.color);
                    let label = if w.chosen { i18n::tr_dyn(color_name(&w.color)).to_string() } else { i18n::trf!("{} (信号で)", i18n::tr_dyn(color_name(&w.color))) };
                    egui::ComboBox::from_id_salt(("wire_color", h.link, w.n)).selected_text(label).show_ui(ui, |ui| {
                        if ui.selectable_label(!w.chosen, i18n::tr("信号で決める")).on_hover_text(i18n::tr("GND は黒、電源は赤・橙、信号は順に黄・緑・青 … (フラットケーブルは 1 番が赤、ほかは灰)")).clicked() {
                            *set = Some((h.link, w.pin_a.clone(), None));
                        }
                        for (key, name, _) in COLORS {
                            if ui.selectable_label(w.chosen && w.color == *key, i18n::tr_dyn(name)).clicked() {
                                *set = Some((h.link, w.pin_a.clone(), Some(key.to_string())));
                            }
                        }
                    });
                });
                ui.end_row();
            }
        });
        let kind = if h.ribbon { i18n::trf!("フラットケーブル {} 芯", h.wires.len()) } else { i18n::trf!("電線 {} 本", h.wires.len()) };
        ui.label(egui::RichText::new(i18n::trf!("{kind}・AWG{}・{:.0} mm・× {} 本 (作る枚数の多いほうの基板に合わせる)", h.awg(), h.length_mm, h.copies)).weak());
        for (end, m) in [(&h.end_a, &h.mate_a), (&h.end_b, &h.mate_b)] {
            let contact = m.contact.as_ref().map_or_else(String::new, |c| format!(" + {} × {}", i18n::tr_dyn(c), h.wires.len()));
            if m.known {
                ui.label(egui::RichText::new(format!("{end}: {}{contact}", i18n::tr_dyn(&m.housing))).weak()).on_hover_text(i18n::trf!("基板のコネクタ ({}) から決めた、ケーブル側の相手です", i18n::tr_dyn(&m.family)));
            } else {
                ui.colored_label(crate::theme::warn(), format!("{end}: {}", i18n::tr_dyn(&m.housing))).on_hover_text(i18n::tr("フットプリントから相手が分かりませんでした。基板のコネクタのデータシートで、相手のハウジングとコンタクトの型番を選んでください"));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_pairs_are_read() {
        assert_eq!(parse_pairs("").unwrap(), vec![]);
        assert_eq!(parse_pairs("1-1 2:3, 4=4").unwrap(), vec![("1".into(), "1".into()), ("2".into(), "3".into()), ("4".into(), "4".into())]);
        assert!(parse_pairs("1-").is_err());
    }

    #[test]
    fn every_tab_of_the_window_draws() {
        let mut app = App::default();
        app.open_cable_sample();
        assert_eq!(app.boards.tab, BoardsTab::Place, "the sample opens at its wire list");
        let ctx = egui::Context::default();
        for tab in BoardsTab::ALL {
            app.boards.tab = tab;
            let mut out = ctx.run_ui(Default::default(), |ui| app.boards_window(ui.ctx()));
            out.textures_delta.clear();
        }
        assert!(app.boards.open);
    }

    /// An edit on a board, a switch to another and back: the edit can still be undone there. A renamed board keeps its steps; a project
    /// opened afresh starts without them.
    #[test]
    fn undo_steps_stay_with_their_board() {
        let mut app = App::default();
        app.add_board("sensor").unwrap();
        app.sch.sch.add(sch_core::Kind::Resistor, (0, 0), 0);
        app.sch.commit_history_for_test();
        app.switch_board(0);
        assert!(app.sch.sch.components.is_empty(), "the first board is empty");
        app.rename_board(1, "probe").unwrap();
        app.switch_board(1);
        assert_eq!(app.sch.sch.components.len(), 1);
        app.sch.undo();
        assert!(app.sch.sch.components.is_empty(), "the resistor's step came back with the board");
        app.sch.redo();
        assert_eq!(app.sch.sch.components.len(), 1);
        app.switch_board(0);
        assert!(app.histories.contains_key("probe"));
        app.remove_board(1);
        assert!(app.histories.is_empty());
    }
}
