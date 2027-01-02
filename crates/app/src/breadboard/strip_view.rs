//! The stripboard and perfboard views of the proto tab (B5): the layout of `sch_core::stripboard` drawn from the parts' side — the
//! copper strips with their cuts (stripboard), or the bare wires that join the holes (perfboard) — with the parts, the wire links and
//! the supplies off the board; and the list to build it from (the parts' holes, the cuts, the links).

use super::*;
use sch_core::mount::{shopping, Mount};
use part_lib::hand_board::hand_rooms;
use sch_core::perfboard::{links_along_pins, lock_first, perf_layout_around, perf_layout_in, perf_route_left, without_wires, LockWhy};
use sch_core::strip_print::{perf_wires, strip_print_svg, Face};
use sch_core::strip_edit::{bare_near, cut_toggled, picked_moved, picked_turned, parts_touching_box, lead_moved, lead_span_mm, leads_bend, link_end_moved, part_moved, part_turned, parts_aligned, parts_in_box, sections_followed, synced_in, wires_in_boxes_removed, with_bare, with_link, with_wire, without_bare, without_link, StripAlign};
use sch_core::stripboard::{hole_name, net_at, strip_check, strip_layout_in, strip_rules, strip_unjoined, At, Stock, StripLayout, StripOptions};

/// What the person builds on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoardKind {
    #[default]
    Breadboard,
    /// Copper strips along the rows, cut where a strip must stop.
    Stripboard,
    /// Plain holes: the strips' work is done by bare wires along the rows.
    Perfboard,
}

/// What a press on the stripboard / perfboard does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StripTool {
    /// Drag a part, a link's end, or a box around a block and then the block; R turns the picked part, Delete takes the picked link away.
    #[default]
    Move,
    /// Click a hole, then another: a wire link between them.
    Link,
    /// Click a hole: the strip is cut there, or joined again (on a perfboard: the automatic bare wire parts there).
    Cut,
    /// Click a hole, then another on its row or column or at 45 degrees: a bare wire drawn on the copper side (perfboard only); a
    /// right click on one takes it away.
    Bare,
    /// Click a wire to take it away: a link on the parts' side, a bare wire drawn by hand on the copper side.
    Erase,
    /// The meter's red probe on the hole clicked first, the black one on the next (on either side of the board).
    Meter,
    /// The scope's probe on the hole clicked.
    Scope,
    /// Drag a pin of a part onto another pin of the same part: their nets trade places, in the schematic too, and the wires on the
    /// two pins are taken away to be wired again (perfboard, `strip_edit::pins_swapped`).
    Swap,
}

/// What is being dragged.
#[derive(Clone, Debug)]
pub(super) enum StripDrag {
    Part { refdes: String, from: At },
    LinkEnd { k: usize, end: usize },
    /// Lead `k` of the picked two-lead part, bent to another hole by the ring on it.
    Lead { refdes: String, k: usize },
    /// The parts picked together (`StripState.chosen`), from the hole the press was on.
    Block { from: At },
    /// A box being drawn from this hole to `now`: the left button picks what it encloses, the right (`touching`) what it touches.
    Select { from: At, now: At, touching: bool },
    /// A section's box (perfboard) by its name, from the hole the press was on to the one the pointer is on: let go, the box stays
    /// there and the others are packed round it (`perf_layout_around`).
    Section { k: usize, from: At, now: At },
    /// A pin of part `refdes` dragged with the swap tool from its hole, its net's name shown beside the pointer.
    Pin { refdes: String, pin: String, from: At, net: String },
}

/// What a layout made on another thread (`StripState::around`) is for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum AroundFor {
    /// The parts placed again round the locked ones and wired.
    #[default]
    Relayout,
    /// "自動配置": its parts kept, its wires left off (wired by "自動配線").
    PlaceOnly,
    /// "自動配線": the nets left apart wired (this many nets were apart before).
    Route { before: usize },
}

/// The stripboard / perfboard view's own state.
#[derive(Default)]
pub struct StripState {
    pub tool: StripTool,
    /// The sections proposed ("区画の案を出す"), shown until kept or let go.
    plan: Option<Vec<sch_core::section_plan::SectionPlan>>,
    /// The layout made from the schematic, by the schematic's edit count, part count and the options it was made with.
    auto: Option<(u64, usize, StripOptions, bool, StripLayout)>,
    /// The saved layout kept in step with the schematic: the key, the saved layout it came from, and the result.
    synced: Option<(u64, usize, StripLayout, StripLayout)>,
    /// A layout being made on another thread (a perfboard's tries take up to 1.5 s: the window does not stop meanwhile).
    job: Option<StripJob>,
    /// "自動配置" (and a box put, parts lined up) or "自動配線" on another thread: the layout round the locked parts, or the board
    /// wired, comes back here.
    pub(super) around: Option<std::sync::mpsc::Receiver<StripLayout>>,
    /// What the layout coming back on `around` is.
    around_for: AroundFor,
    /// A section's box let go where it was dragged, drawn there until the layout round it comes back.
    put_box: Option<(At, At)>,
    pub(super) drag: Option<StripDrag>,
    /// The size and place of the board when the drag began: it stays put while the board grows under the pointer.
    frozen: Option<(Pos2, f32)>,
    /// The parts picked together (two or more, as on the schematic; one alone is `BreadboardView.picked`), and the boxes drawn to pick
    /// them: what lies in those boxes goes along when the parts are moved or turned (`strip_edit::picked_moved`).
    pub(super) chosen: Vec<String>,
    chosen_areas: Vec<(At, At)>,
    /// A box to pick by the names of its corner holes once the layout is there (`--proto-sel`; a perfboard is laid out on another thread).
    pending_box: Option<(String, String)>,
    pub(super) link_start: Option<At>,
    picked_link: Option<usize>,
    /// A bare wire drawn on the copper side, picked with the move tool (Delete takes it away).
    pub(super) picked_bare: Option<usize>,
    /// Where hole (0, 0) was drawn and the pitch, last frame (for the tests' pointer).
    pub(super) drawn: Option<(Pos2, f32)>,
    /// The layouts before each hand edit (None: the automatic one), the latest last, and those undone (to redo).
    undo: Vec<Option<StripLayout>>,
    redo: Vec<Option<StripLayout>>,
    /// The layout the last edit, undo or redo left: when the sheet's differs (another file opened), the history is dropped.
    last: Option<Option<StripLayout>>,
    /// The board seen from below (the copper side, left and right swapped: where to solder), only to look at.
    pub back: bool,
    /// The net of the hole under the pointer on the copper side, by the schematic's edit count and the hole.
    back_net: Option<(u64, At, Option<String>)>,
    /// The meter's probes go on the first supply's wires once the board is laid out (the start argument `--proto-meter`).
    pub probe_supply: bool,
    /// The layers hidden from view ("表示" row: the parts and each kind of wire), on both sides of the board.
    pub hidden: StripHidden,
    /// Open the "表示" box on the next frame (the start argument `--proto-hide`).
    pub open_layers: bool,
    /// The board's size group opened at the next frame (for a screenshot).
    pub open_size: bool,
    /// The meter's probes and the scope's (holes of the layout shown).
    red: Option<At>,
    black: Option<At>,
    scope: Option<At>,
    /// The net of each hole joined to a lead, for the probes (`strip_hole_nets`), by the schematic's edit count and the layout.
    hole_nets: Option<(u64, StripLayout, std::collections::BTreeMap<At, String>)>,
    /// The checks of the layout shown, by the schematic's edit count and the layout (`strip_checks`).
    checks: Option<(u64, StripLayout, StripChecks)>,
}

/// The layers of the stripboard / perfboard view the person has hidden, to see one kind of wire alone (as a board editor's
/// layers): a hidden wire is neither drawn nor taken by the eraser. All shown at first; kept while the app runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StripHidden {
    /// The parts (their bodies on the parts' side, their outlines and the chips on the copper side).
    pub parts: bool,
    /// The insulated wires on the parts' side.
    pub top: bool,
    /// The tinned wires on the parts' side.
    pub tinned: bool,
    /// The bare wires on the copper side (perfboard).
    pub bare: bool,
    /// The insulated wires on the copper side.
    pub under: bool,
}

impl StripHidden {
    /// Whether link `k` is hidden.
    pub(super) fn link(&self, k: &sch_core::stripboard::Link) -> bool {
        if k.back { self.under } else if k.tinned { self.tinned } else { self.top }
    }
}

/// The checks of a layout against the schematic: worked out again only when either changes (on a big perfboard they took about
/// 6 ms a frame in a debug build: half the frame).
#[derive(Clone, Default)]
pub(super) struct StripChecks {
    pub problems: Vec<String>,
    pub rules: Vec<sch_core::stripboard::RuleCheck>,
    pub unjoined: Vec<(String, At, At)>,
    /// The parts that run into each other (`clash.rs`).
    pub clashes: Vec<pcb_core::body_clash::BodyClash>,
}

/// What a layout on another thread is for (the schematic's edit count and part count, the options, perfboard or not, and the saved
/// layout it keeps in step: None for the automatic one), and where it comes back.
struct StripJob {
    key: (u64, usize, StripOptions, bool),
    saved: Option<StripLayout>,
    rx: std::sync::mpsc::Receiver<StripLayout>,
}

const COPPER: Color32 =Color32::from_rgb(196, 128, 72);
/// The picked part, link and box.
const PICK: Color32 = Color32::from_rgb(70, 160, 255);
pub(super) const BOARD: Color32 = Color32::from_rgb(214, 190, 140);
const WIRE: Color32 = Color32::from_rgb(190, 196, 204);
/// An adapter board's green, and a socket's frame.
const ADAPTER: Color32 = Color32::from_rgb(40, 120, 70);
const SOCKET: Color32 = Color32::from_gray(85);
/// A module's board (an Arduino Nano) in its female headers.
const MODULE: Color32 = Color32::from_rgb(30, 85, 150);
/// A locked part's padlock (perfboard).
const LOCK: Color32 = Color32::from_rgb(235, 190, 60);
/// The dashed frame round a part worth placing by hand first (darker than the padlock: it is drawn on the board's tan).
const HINT: Color32 = Color32::from_rgb(190, 110, 0);

/// A colour for a net's links, the supplies red and ground black.
pub(super) fn net_colour(net: &str) -> Color32 {
    let u = net.to_ascii_uppercase();
    if matches!(u.as_str(), "GND" | "0" | "VSS") {
        return Color32::from_gray(30);
    }
    if u.starts_with("VCC") || u.starts_with("VDD") || u.starts_with('+') || u.starts_with("VIN") || u.contains('V') && u.starts_with(|c: char| c.is_ascii_digit()) {
        return Color32::from_rgb(210, 40, 40);
    }
    const PALETTE: [Color32; 5] = [Color32::from_rgb(40, 110, 220), Color32::from_rgb(30, 150, 70), Color32::from_rgb(230, 140, 20), Color32::from_rgb(140, 60, 190), Color32::from_rgb(20, 160, 170)];
    PALETTE[net.bytes().fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % PALETTE.len()]
}

/// How many hand edits are kept to undo.
const UNDO_STEPS: usize = 100;

/// The holes left between parts lined up in a row or a column (room for the wires).
const ALIGN_GAP: u16 = 2;

/// The ways to line up the parts in the picked box: each with its icon, its name and what it does (on hover); in two rows, as the
/// board's align buttons. The order of the pins they are wired to has its name on the button too.
const ALIGNS: [(&str, &[AlignButton]); 2] = [
    (
        "揃える",
        &[
            (StripAlign::Left, crate::icons::Icon::AlignLeft, "左揃え", "いちばん左の部品に、左の端をそろえます"),
            (StripAlign::Right, crate::icons::Icon::AlignRight, "右揃え", "いちばん右の部品に、右の端をそろえます"),
            (StripAlign::Top, crate::icons::Icon::AlignTop, "上揃え", "いちばん上の部品に、上の端をそろえます"),
            (StripAlign::Bottom, crate::icons::Icon::AlignBottom, "下揃え", "いちばん下の部品に、下の端をそろえます"),
        ],
    ),
    (
        "並べる",
        &[
            (StripAlign::Row, crate::icons::Icon::PackX, "横に並べる", "今の左からの順で、横一列に 2 穴ずつ空けて並べます (上の端をそろえます)"),
            (StripAlign::Column, crate::icons::Icon::PackY, "縦に並べる", "今の上からの順で、縦一列に 2 穴ずつ空けて並べます (左の端をそろえます)"),
        ],
    ),
];

/// An align button: what it does, its icon, its name and its hover text.
type AlignButton = (StripAlign, crate::icons::Icon, &'static str, &'static str);

/// "つながる順に並べる": its button's name and what it does.
const NET_ORDER: (&str, &str) = ("つながる順に並べる", "つながる相手の IC やヘッダの足の並びの順に、一列に並べます。ドライバ IC の出力の順にリレーを、ヘッダのピンの順に抵抗を、のように使います (相手の足が横に並んでいれば横一列、縦なら縦一列。列の真ん中は相手の足の真ん中の向かい)");

/// What lining up does, on the label before the buttons.
const ALIGN_HELP: &str = "選んだ部品 (囲むか Shift + クリックで 2 個以上) を揃えて並べます。ユニバーサル基板では、揃えた部品はその穴に固定され、ほかの部品と線は自動で置き直されます。ストリップ基板では部品だけが動くので、帯の上のつながりが変わります (照合とラッツネストで確かめます)。元に戻すで戻せます";

impl BreadboardView {
    /// A hand edit (or "自動で並べ直す"): the layout before it goes on the undo list.
    fn strip_set(&mut self, sch: &mut SchEditor, m: Option<StripLayout>) {
        if sch.stripboard == m {
            return;
        }
        self.strip_history_check(sch);
        // (a bare wire picked by its place in the list: gone once the list changes)
        self.strip.picked_bare = None;
        self.strip.undo.push(std::mem::replace(&mut sch.stripboard, m));
        if self.strip.undo.len() > UNDO_STEPS {
            self.strip.undo.remove(0);
        }
        self.strip.redo.clear();
        self.strip.last = Some(sch.stripboard.clone());
    }

    /// Drops the history when the sheet's layout was changed elsewhere (another file opened, the schematic's undo).
    fn strip_history_check(&mut self, sch: &SchEditor) {
        if self.strip.last.as_ref().is_some_and(|l| *l != sch.stripboard) {
            self.strip.undo.clear();
            self.strip.redo.clear();
            self.strip.last = None;
        }
    }

    /// Undo (`back`) or redo the last hand edit of the stripboard / perfboard.
    /// For the top bar: whether the proto tab's picture can undo / redo now, or why it has no undo (the breadboard keeps no
    /// history of its moves).
    pub(crate) fn proto_can_undo_redo(&mut self, sch: &SchEditor) -> Result<(bool, bool), &'static str> {
        if self.kind == BoardKind::Breadboard {
            return Err("ブレッドボードの差し替えは、元に戻せません (ストリップ基板・ユニバーサル基板は戻せます)");
        }
        self.strip_history_check(sch);
        Ok((!self.strip.undo.is_empty(), !self.strip.redo.is_empty()))
    }

    /// The top bar's undo (`back`) or redo on the proto tab: the stripboard's or perfboard's edits.
    pub(crate) fn proto_undo(&mut self, sch: &mut SchEditor, back: bool) {
        if self.kind != BoardKind::Breadboard {
            self.strip_undo(sch, back);
        }
    }

    /// The top bar's "全体" on the proto tab: the picture back to the whole board.
    pub(crate) fn proto_fit(&mut self) {
        *self.view() = super::zoom::ZoomPan::default();
    }

    pub(super) fn strip_undo(&mut self, sch: &mut SchEditor, back: bool) {
        self.strip_history_check(sch);
        let (from, to) = if back { (&mut self.strip.undo, &mut self.strip.redo) } else { (&mut self.strip.redo, &mut self.strip.undo) };
        let Some(m) = from.pop() else { return };
        to.push(std::mem::replace(&mut sch.stripboard, m));
        self.strip.last = Some(sch.stripboard.clone());
        self.strip.picked_bare = None;
        self.strip_unpick();
        self.strip.picked_link = None;
        self.strip.drag = None;
    }

    /// The layout shown: the one saved with the sheet (in step with the schematic), else one made from the schematic.
    /// The layout is made on another thread: while it is, the one shown is the saved layout itself (without the parts added to the
    /// schematic since), or the last automatic one for this kind of board (the old schematic's: not to be edited), or none.
    pub(super) fn strip_shown(&mut self, sch: &SchEditor) -> StripLayout {
        let key = (sch.rev, sch.sch.components.len());
        let opt = self.strip_options(sch);
        // a perfboard has a layout of its own (no strips); a layout saved for the other kind of board is not shown on this one
        let perf = self.kind == BoardKind::Perfboard;
        let want = (key.0, key.1, opt, perf);
        let saved = sch.stripboard.as_ref().filter(|s| s.perf == perf).cloned();
        let ready = match &saved {
            Some(s) => self.strip.synced.as_ref().is_some_and(|(r, n, from, _)| (*r, *n) == key && from == s),
            None => self.strip.auto.as_ref().is_some_and(|(r, n, o, p, _)| (*r, *n, *o, *p) == want),
        };
        if ready {
            self.strip.job = None;
        } else {
            let fresh = !self.strip.job.as_ref().is_some_and(|j| j.key == want && j.saved == saved);
            if fresh {
                let (tx, rx) = std::sync::mpsc::channel();
                let (s, from, rooms) = (sch.sch.clone(), saved.clone(), hand_rooms(&sch.sch, sch.library.clone()));
                std::thread::spawn(move || {
                    let l = match &from {
                        Some(f) => synced_in(&s, f, opt, &rooms),
                        None if perf => perf_layout_in(&s, opt, &rooms),
                        None => strip_layout_in(&s, opt, &rooms),
                    };
                    let _ = tx.send(l);
                });
                self.strip.job = Some(StripJob { key: want, saved: saved.clone(), rx });
            }
            // a quick layout (most stripboards) is waited for a moment, not shown a frame late; the tests always wait
            use std::sync::mpsc::RecvTimeoutError;
            let wait = if cfg!(test) { std::time::Duration::from_secs(60) } else if fresh { std::time::Duration::from_millis(40) } else { std::time::Duration::ZERO };
            let got = match self.strip.job.as_ref().map(|j| j.rx.recv_timeout(wait)) {
                Some(Ok(l)) => Some(l),
                // the thread failed: the saved layout as it is (or none), not a wait for ever
                Some(Err(RecvTimeoutError::Disconnected)) => Some(saved.clone().unwrap_or_default()),
                _ => None,
            };
            if let Some(l) = got {
                self.strip.job = None;
                match &saved {
                    Some(from) => self.strip.synced = Some((key.0, key.1, from.clone(), l)),
                    None => self.strip.auto = Some((key.0, key.1, opt, perf, l)),
                }
            }
        }
        match &saved {
            Some(s) => self.strip.synced.as_ref().filter(|c| &c.2 == s).map(|c| c.3.clone()).unwrap_or_else(|| s.clone()),
            None => self.strip.auto.as_ref().filter(|c| c.3 == perf).map(|c| c.4.clone()).unwrap_or_default(),
        }
    }

    /// Whether a layout is being made on another thread, and whether the one shown meanwhile is an old automatic one (not to be edited).
    pub(crate) fn strip_busy(&self) -> (bool, bool) {
        match &self.strip.job {
            Some(j) => (true, j.saved.is_none()),
            None => (self.strip.around.is_some(), false),
        }
    }

    /// The layout round the locked parts, once made on its thread: kept with the sheet (one step to undo).
    fn strip_around_done(&mut self, sch: &mut SchEditor) {
        use std::sync::mpsc::TryRecvError;
        let Some(rx) = &self.strip.around else { return };
        let got = if cfg!(test) { rx.recv().map_err(|_| TryRecvError::Disconnected) } else { rx.try_recv() };
        match got {
            Ok(m) => {
                self.strip.around = None;
                self.strip.put_box = None;
                self.strip_unpick();
                self.strip.picked_link = None;
                match std::mem::take(&mut self.strip.around_for) {
                    AroundFor::PlaceOnly => {
                        self.strip_set(sch, Some(without_wires(&m)));
                        sch.status = i18n::tr("部品を置き直しました (固定した部品・置いた区画の箱はそのまま)。線は消えたので、黄色の線を見て手で引くか「自動配線」で引きます (元に戻すで戻せます)").to_string();
                    }
                    AroundFor::Relayout => {
                        self.strip_set(sch, Some(m));
                        sch.status = i18n::tr("固定した部品・置いた区画の箱はそのままで、ほかの部品を並べ直し、線を引き直しました (元に戻すで戻せます)").to_string();
                    }
                    AroundFor::Route { before } => {
                        let after = strip_unjoined(&sch.sch, &m).iter().map(|x| x.0.clone()).collect::<std::collections::BTreeSet<_>>().len();
                        self.strip_set(sch, Some(m));
                        sch.status = if after == 0 {
                            i18n::trf!("つながっていなかった {} 個のネットに線を引きました。前からある線はそのままです (元に戻すで戻せます)", before)
                        } else {
                            i18n::trf!("{} 個のネットに線を引きました。{} 個は通り道が無く引けませんでした (黄色の線)。部品を少し動かすか、表の線を手で引きます", before - after.min(before), after)
                        };
                    }
                }
            }
            Err(TryRecvError::Disconnected) => {
                self.strip.around = None;
                self.strip.put_box = None;
                self.strip.around_for = AroundFor::Relayout;
            }
            Err(TryRecvError::Empty) => {}
        }
    }

    /// "自動配置": the parts placed again round `l`'s locked parts and pinned boxes, on another thread, the wires left off
    /// (`strip_around_done`).
    pub(super) fn strip_place(&mut self, sch: &SchEditor, l: &StripLayout) {
        self.strip_relayout(sch, l);
        self.strip.around_for = AroundFor::PlaceOnly;
    }

    /// "自動配線": the nets left apart wired, every wire on the board kept (`perf_route_left`), on another thread (a big board's
    /// tries take a second or two; `strip_around_done` keeps the result).
    pub(super) fn strip_route(&mut self, sch: &SchEditor, l: &StripLayout) {
        let before = strip_unjoined(&sch.sch, l).iter().map(|x| x.0.clone()).collect::<std::collections::BTreeSet<_>>().len();
        let (tx, rx) = std::sync::mpsc::channel();
        // (the holes kept free are those of the board picked now, not of the one the layout was made for)
        let (s, from) = (sch.sch.clone(), StripLayout { keepout: self.strip_options(sch).keepout(), ..l.clone() });
        std::thread::spawn(move || {
            let _ = tx.send(perf_route_left(&s, &from));
        });
        self.strip.around = Some(rx);
        self.strip.around_for = AroundFor::Route { before };
    }

    /// The layout round `l`'s locked parts (placed and wired), made on another thread (`strip_around_done` keeps it).
    pub(super) fn strip_relayout(&mut self, sch: &SchEditor, l: &StripLayout) {
        self.strip.around_for = AroundFor::Relayout;
        let (tx, rx) = std::sync::mpsc::channel();
        let (s, from, opt, rooms) = (sch.sch.clone(), l.clone(), self.strip_options(sch), hand_rooms(&sch.sch, sch.library.clone()));
        std::thread::spawn(move || {
            let _ = tx.send(perf_layout_around(&s, opt, &from, &rooms));
        });
        self.strip.around = Some(rx);
    }

    /// A section's box let go at `now` (dragged from `from`): it stays there (`StripLayout::pinned`), its parts are placed afresh
    /// inside and the other boxes are packed round it, on another thread. Not with parts locked (the boxes are not packed round them).
    fn strip_put_box(&mut self, sch: &mut SchEditor, l: &StripLayout, k: usize, from: At, now: At) {
        if !l.locked.is_empty() {
            sch.status = i18n::tr("固定した部品があるときは、区画の箱は置けません (部品の固定を外してから置きます)").to_string();
            return;
        }
        if self.strip.around.is_some() {
            return;
        }
        let mut m = l.clone();
        let (name, a, b) = m.sections[k].clone();
        let (a, b) = box_moved(a, b, from, now);
        m.sections[k] = (name.clone(), a, b);
        m.pinned.insert(name.clone());
        self.strip.put_box = Some((a, b));
        sch.status = i18n::trf!("区画「{}」の箱を {} に置いて、ほかを並べ直しています…", name, hole_name(a));
        self.strip_relayout(sch, &m);
    }

    /// The sections proposed for the schematic, shown in the panel.
    pub(crate) fn strip_propose(&mut self, sch: &SchEditor) {
        self.strip.plan = Some(sch_core::section_plan::propose_sections(&sch.sch));
    }

    /// "区画の案を出す": the parts cut into groups with few nets between them (`sch_core::section_plan`), listed; "この案で区画にする"
    /// puts them in the requirements table as sections (the layout then follows them).
    fn strip_plan_ui(&mut self, ui: &mut egui::Ui, sch: &mut SchEditor) {
        if ui
            .button(i18n::tr("区画の案を出す"))
            .on_hover_text(i18n::tr("部品を役割で分けた案を出します: デジタル (信号の半分以上が SPI・I²C・D22 のようなデジタルの線の IC とヘッダ)・リレー (K1 …)・アナログ・電源 (レギュレータ)。抵抗やコンデンサは、いちばんつながっている組へ、電源だけにつながるものは回路図で近くに描いた IC の組へ入れます。役割が 1 つしか無い回路は、間をつなぐネットが少ない所で分けます (電源と GND のネットは数えません)。ネットの名前で役割を決めるので、案を見てから区画にします"))
            .clicked()
        {
            self.strip_propose(sch);
        }
        let Some(plan) = self.strip.plan.clone() else { return };
        if plan.is_empty() {
            ui.small(egui::RichText::new(i18n::tr("分けられる所が見つかりませんでした (部品が少ないか、部品どうしのつながりが多い回路です)")).color(NOTE));
            return;
        }
        egui::Frame::group(ui.style()).show(ui, |ui| {
            for g in &plan {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(&g.name).strong());
                    ui.small(g.parts.join(", "));
                });
            }
            ui.horizontal(|ui| {
                if ui.button(i18n::tr("この案で区画にする")).on_hover_text(i18n::tr("この組を、設計の要件の「近くに置く組」に「区画」の印を付けて入れます。あとで設計の要件の窓で直したり消したりできます")).clicked() {
                    for g in &plan {
                        sch.sch.requirements.groups.push(design_spec::PlaceGroup { name: g.name.clone(), parts: g.parts.clone(), section: true, note: i18n::tr("区画の案から").to_string(), ..Default::default() });
                    }
                    self.strip.plan = None;
                    sch.status = i18n::trf!("{} 個の区画を設計の要件に入れました。並べ方は区画ごとに作り直されます", plan.len());
                }
                if ui.button(i18n::tr("やめる")).clicked() {
                    self.strip.plan = None;
                }
            });
        });
    }

    /// The picked part locked where it is, or let go (perfboard): a hand edit.
    fn strip_lock_toggle(&mut self, sch: &mut SchEditor, l: &mut StripLayout, refdes: &str) {
        let mut m = l.clone();
        if !m.locked.remove(refdes) {
            m.locked.insert(refdes.to_string());
        }
        self.strip_set(sch, Some(m.clone()));
        *l = m;
    }

    /// Lets go of the parts picked together.
    pub(super) fn strip_unpick(&mut self) {
        self.strip.chosen.clear();
        self.strip.chosen_areas.clear();
    }

    /// Picks `parts` (a box drawn: `area`), or adds them to what is picked (`add`, Shift). One part alone is the picked part.
    pub(super) fn strip_pick(&mut self, parts: Vec<String>, area: Option<(At, At)>, add: bool) {
        let mut all: Vec<String> = if add { self.strip.chosen.iter().cloned().chain(self.picked.clone()).collect() } else { vec![] };
        if !add {
            self.strip.chosen_areas.clear();
        }
        for r in parts {
            if !all.contains(&r) {
                all.push(r);
            }
        }
        self.strip.chosen_areas.extend(area);
        if all.len() >= 2 {
            self.picked = None;
            self.strip.chosen = all;
        } else {
            self.strip_unpick();
            self.picked = all.pop();
        }
    }

    /// The parts picked together or the part picked, by name.
    pub(super) fn strip_picked_parts(&self) -> Vec<String> {
        if self.strip.chosen.is_empty() { self.picked.iter().cloned().collect() } else { self.strip.chosen.clone() }
    }

    /// The parts in a box picked by the names of the holes at two corners ("A1", "AB12"), once the layout is drawn.
    pub(crate) fn strip_pick_box(&mut self, a: &str, b: &str) {
        self.strip.pending_box = Some((a.to_string(), b.to_string()));
    }

    /// A box picked by the names of the holes at two corners ("A1", "AB12": `hole_name`); nothing when a name does not read.
    fn strip_pick_box_now(&mut self, l: &StripLayout, a: &str, b: &str) {
        let read = |s: &str| -> Option<At> {
            let letters: String = s.chars().take_while(|c| c.is_ascii_uppercase()).collect();
            let col: u16 = s[letters.len()..].parse().ok()?;
            let row = letters.bytes().fold(0usize, |r, c| r * 26 + (c - b'A' + 1) as usize).checked_sub(1)?;
            Some((row as u16, col.checked_sub(1)?))
        };
        if let (Some(a), Some(b)) = (read(a), read(b)) {
            self.strip_pick(parts_in_box(l, a, b), Some((a, b)), false);
        }
    }

    /// The parts `picked` lined up as `how` says: on a perfboard they are locked where they go and the rest is laid out again round
    /// them (on another thread); on a stripboard the strips under them change, and the checks say what is joined. The box follows
    /// the parts. When something is in the way nothing moves, and the status line says what.
    pub(super) fn strip_align(&mut self, sch: &mut SchEditor, l: &StripLayout, picked: &[String], how: StripAlign) {
        match parts_aligned(&sch.sch, l, picked, how, ALIGN_GAP) {
            Ok(m) => {
                // the same parts stay picked (the boxes drawn are left behind: the parts are somewhere else now)
                self.strip.chosen_areas.clear();
                self.strip_set(sch, Some(m.clone()));
                if m.perf {
                    sch.status = i18n::trf!("{} 個を揃えて固定し、ほかの部品を並べ直しています…", picked.len());
                    self.strip_relayout(sch, &m);
                } else {
                    sch.status = i18n::trf!("{} 個を揃えました。線は動かしていないので、つながりは照合とラッツネスト (黄色の破線) で確かめてください", picked.len());
                }
            }
            Err(e) => sch.status = i18n::tr_dyn(&e).to_string(),
        }
    }

    /// "まず手で置くとよい部品": the connectors, knobs, relays and big chips not locked yet (`lock_first`), each a button that picks
    /// it (then drag it, L locks it); the reason on hover. Drawn on the board with a dashed frame.
    fn strip_lock_hints_ui(&mut self, ui: &mut egui::Ui, l: &StripLayout) {
        let hints = lock_first(l);
        if hints.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.small(egui::RichText::new(i18n::tr("まず手で置くとよい部品:")).color(LOCK)).on_hover_text(i18n::tr(
                "全体の形を決める部品です。この部品を自分で置いて固定 (L) し、「自動配置」で残りを自動に任せると、全部自動より表の線が少なくなることが多いです (DMM の B 段: 81 本 → 72〜75 本)。ほかの部品は近くに寄せて線をまっすぐ引く自動の方が得意です",
            ));
            for (r, why) in &hints {
                let tip = match why {
                    LockWhy::Connector => "コネクタ・ヘッダ・モジュール: 基板の縁や、ケースの穴に合う所に置きます",
                    LockWhy::Control => "つまみ・スイッチ: ケースの穴に合う所に置きます",
                    LockWhy::Relay => "リレー: 大きくて重い部品です。並べてまとめ、小さい信号の部品から離します",
                    LockWhy::BigChip => "足の多い IC: まわりの部品の置き場所が、この IC の場所で決まります",
                };
                if ui.small_button(r).on_hover_text(i18n::tr(tip)).clicked() {
                    self.picked = Some(r.clone());
                    self.strip.picked_link = None;
                }
            }
        });
    }

    /// The board's size: a few common ones, or typed; and whether the layout fits it.
    fn strip_size_ui(&mut self, ui: &mut egui::Ui, sch: &mut SchEditor, l: &StripLayout) {
        const SIZES: [(f32, f32); 5] = [(72.0, 47.0), (95.0, 72.0), (115.0, 95.0), (150.0, 100.0), (160.0, 100.0)];
        let perf = self.kind == BoardKind::Perfboard;
        let stock = sch.strip_stock.filter(|_| perf);
        let stock_label = |s: Stock| {
            let ((w, h), (c, r)) = (s.mm(), s.holes());
            format!("{}  {w} × {h} mm ({c} × {r} {})", i18n::tr_dyn(s.name()), i18n::tr("穴"))
        };
        let label = |s: Option<(f32, f32)>| match s {
            None => i18n::tr("決めない").to_string(),
            Some((w, h)) => format!("{w:.0} × {h:.0} mm"),
        };
        ui.horizontal(|ui| {
            ui.label(i18n::tr("基板の大きさ")).on_hover_text(i18n::tr(
                "使う基板の横 × 縦 (mm) を選ぶと、IC を横の幅に収まるだけ並べ、はみ出す分は下の段に折り返します。決めないときは IC を横一列に並べます。横長の基板は横に長く置いた向きで選びます",
            ));
            let before = (sch.strip_size, stock);
            egui::ComboBox::from_id_salt("strip_size").selected_text(stock.map_or_else(|| label(sch.strip_size), |s| i18n::tr_dyn(s.name()).to_string())).show_ui(ui, |ui| {
                let mut pick = |ui: &mut egui::Ui, size: Option<(f32, f32)>, s: Option<Stock>, text: String| {
                    if ui.selectable_label(stock == s && (s.is_some() || sch.strip_size == size), text).clicked() {
                        (sch.strip_size, sch.strip_stock) = (size, s);
                    }
                };
                pick(ui, None, None, label(None));
                for s in Stock::ALL.into_iter().filter(|_| perf) {
                    pick(ui, Some(s.mm()), Some(s), stock_label(s));
                }
                for s in SIZES {
                    pick(ui, Some(s), None, label(Some(s)));
                }
            });
            // (a board sold as it is has its size; any other is typed)
            if stock.is_none() && let Some((w, h)) = &mut sch.strip_size {
                ui.add(egui::DragValue::new(w).range(20.0..=400.0).suffix(" mm")).on_hover_text(i18n::tr("横 (mm)"));
                ui.label("×");
                ui.add(egui::DragValue::new(h).range(20.0..=400.0).suffix(" mm")).on_hover_text(i18n::tr("縦 (mm)"));
            }
            if (sch.strip_size, sch.strip_stock.filter(|_| perf)) != before && sch.stripboard.is_some() {
                sch.status = i18n::tr("手で動かした並べ方はそのままです。新しい大きさで並べるには「自動で並べ直す」(ユニバーサル基板は「自動配置」) を押します").to_string();
            }
        });
        let stock = sch.strip_stock.filter(|_| perf);
        {
            let before = sch.strip_mount_holes;
            if stock.is_some() {
                ui.checkbox(&mut sch.strip_mount_holes, i18n::tr("スペーサーの場所をあける")).on_hover_text(i18n::tr(
                    "この基板の取り付け穴に付けるスペーサーやねじの頭 (直径 6 mm) がかかる穴に、部品・線を置かないで並べます。取り付け穴のために穴が無い所は、印を付けなくてもよけます",
                ));
            } else {
                ui.checkbox(&mut sch.strip_mount_holes, i18n::tr("四隅に取り付け穴 (M3)")).on_hover_text(i18n::tr(
                "基板の四隅にスペーサーの取り付け穴 (M3) をあけるとき、隅の 3 × 3 穴 (穴とスペーサーの場所) に部品・線を置かないで並べます。右の隅は基板の横、下の隅は縦を決めたときだけ分かるので、大きさも選んでください。禁止の所は灰色の丸で出ます",
                ));
            }
            if sch.strip_mount_holes != before && sch.stripboard.is_some() {
                sch.status = i18n::tr("手で動かした並べ方はそのままです。取り付け穴をよけて並べるには「自動で並べ直す」(ユニバーサル基板は「自動配置」) を押します").to_string();
            }
        }
        {
            let before = sch.strip_chips_back;
            ui.checkbox(&mut sch.strip_chips_back, i18n::tr("チップ部品を裏に付ける (慣れた人向け)")).on_hover_text(i18n::tr(
                "0805・1206 のチップ抵抗・チップコンデンサを、裏 (はんだの面) で隣り合う 2 つの穴にまたがせてはんだ付けする並べ方にします。ユニバーサル基板では、片方の端を、つなぐ IC の足の穴に一緒にはんだ付けできるので、プルアップやパスコンを足のすぐそばに置けて、表の部品と線が減り、基板が小さくなります。ストリップ基板では、つなぐ 2 つのネットの帯が上下に隣り合う所にまたがせます (そういう所が無いチップは表のまま。全部を表にした並べ方より小さくならないときは、全部を表にした並べ方にします)。小さいチップを手ではんだ付けするのに慣れた人向けです (初めてなら、同じ値のリード部品を表に付ける今の形で)。リード部品は裏に付けません",
            ));
            if sch.strip_chips_back != before && sch.stripboard.is_some() {
                sch.status = i18n::tr("手で動かした並べ方はそのままです。チップ部品を裏に付けて並べるには「自動で並べ直す」(ユニバーサル基板は「自動配置」) を押します").to_string();
            }
        }
        // what sits on the mounting holes' corners (the layout as it is: moved by hand, or laid out before the holes were asked for)
        let keep = self.strip_options(sch).keepout();
        let on_holes = StripLayout { keepout: keep, ..l.clone() }.in_keepout();
        if !on_holes.is_empty() {
            let what: Vec<String> = on_holes.iter().map(|(a, w)| format!("{w} ({})", hole_name(*a))).take(6).collect();
            if stock.is_some() {
                ui.colored_label(crate::theme::warn(), i18n::trf!("穴が無い所・取り付け穴のそばに {} か所: {}", on_holes.len(), what.join("、"))).on_hover_text(i18n::tr("選んだ基板では、そこに穴が無いか、スペーサーがかかります。「自動配置」でよけるか、手で動かしてください"));
            } else {
                ui.colored_label(crate::theme::warn(), i18n::trf!("取り付け穴の隅に {} か所: {}", on_holes.len(), what.join("、"))).on_hover_text(i18n::tr("隅の 3 × 3 穴は、取り付け穴とスペーサーの場所です。「自動で並べ直す」でよけるか、手で動かしてください"));
            }
        }
        if let StripOptions { cols: Some(cols), rows: Some(rows), .. } = self.strip_options(sch) {
            let need = l.extent();
            let (over_c, over_r) = (need.0.saturating_sub(cols), need.1.saturating_sub(rows));
            if over_c == 0 && over_r == 0 {
                ui.colored_label(crate::theme::ok(), i18n::trf!("✔ {} × {} 穴の基板に収まります", cols, rows));
            } else {
                ui.colored_label(
                    crate::theme::warn(),
                    i18n::trf!("{} × {} 穴の基板に収まりません: 横が {} 穴・縦が {} 穴 ({:.0} × {:.0} mm) はみ出します", cols, rows, over_c, over_r, over_c as f32 * 2.54, over_r as f32 * 2.54),
                );
            }
            if stock.is_none() {
                ui.weak(i18n::tr("穴の数は目安です (?)")).on_hover_text(i18n::tr("基板の端の 2.5 mm を空けて数えた数です。端の余白は基板の品で違うので、買う前に穴の数を確かめてください。秋月の A〜D タイプは、一覧から選ぶと実物の穴の数になります (ユニバーサル基板)"));
            }
        }
    }

    /// The right click, as on the schematic and the board: in Select it lets go of what is picked (the part, the link, the box);
    /// in another tool it stops what is begun (a wire's first end), and with nothing begun it goes back to Select.
    fn strip_right_click(&mut self, sch: &mut SchEditor) {
        if self.strip.tool == StripTool::Move {
            self.strip_unpick();
            self.strip.picked_link = None;
            self.strip.picked_bare = None;
            self.picked = None;
        } else if self.strip.link_start.take().is_some() {
            sch.status = i18n::tr("引きかけの線をやめました (もう一度右クリックで選択に戻ります)").to_string();
        } else {
            self.strip.tool = StripTool::Move;
            sch.status = i18n::tr("選択に戻りました").to_string();
        }
    }

    /// The tools and the automatic layout's button.
    fn strip_tools(&mut self, ui: &mut egui::Ui, sch: &mut SchEditor, l: &StripLayout) {
        let strip = self.kind == BoardKind::Stripboard;
        // (the stripboard's copper side has its strips: no tinned wire drawn there; a cut is for strips only)
        if (self.strip.tool == StripTool::Bare && strip && self.strip.back) || (self.strip.tool == StripTool::Cut && !strip) {
            self.strip.tool = StripTool::Move;
        }
        {
            const SIDES: [(bool, &str, &str); 2] = [
                (false, "表 (部品の面)", "部品を差す面から見た絵です。部品と線を動かして並べ方を直せます。穴にカーソルを置くと、そこにつながる穴と線が光ります (F で裏と切り替え)"),
                (true, "裏 (はんだの面)", "基板を裏返して見た絵です (左右が逆)。はんだ付けする穴・すずめっき線・銅の帯と切る穴を、実物を裏返したときと同じ向きで見ます。穴にカーソルを置くと、そこにつながる穴と線が光ります。裏では、すずめっき線を引く・消す (ユニバーサル基板)、帯を切る (ストリップ基板) ができます。部品と表の線は表で動かします (F で切り替え)"),
            ];
            let items: Vec<(&str, Option<&str>)> = SIDES.iter().map(|(_, name, _)| (*name, None)).collect();
            for (r, (back, _, tip)) in crate::widgets::segment_bar(ui, &items, Some(usize::from(self.strip.back))).into_iter().zip(SIDES) {
                if r.on_hover_text(i18n::tr(tip)).clicked() && back != self.strip.back {
                    self.strip_flip(back);
                }
            }
        }
        if self.strip.back {
            ui.label(egui::RichText::new(i18n::tr("裏では銅の面 (すずめっき線・裏の線・帯を切る穴) を直せます。引く線は裏に通ります。部品と表の線は表で動かします")).color(NOTE));
        }
        // one row of tools: the editing ones and the meter and the scope (also from below, as the solder side is probed on a real
        // board); from below, the copper's tools (the bare wire, the cut) and picking a bare wire to take it away
        let back_only = self.strip.back.then_some("表の部品と線は、表で直します (F で表に戻す)");
        {
            let tools = [
                (StripTool::Move, "選択", "回路図・基板の「選択」と同じ (ほかの道具からは Esc か右クリックで戻ります)。部品や線の端を穴ごとにドラッグして動かします。回路図と同じく、何も無い所から左ドラッグで囲むと囲んだ部品を、右ドラッグで触れた部品も選び (Shift で今の選択に足す・Shift + クリックで 1 個ずつ足す・外す)、選んだ部品のどれかをドラッグすると、まとめて動きます (囲んだ所の線の端・切る穴も一緒に)。R で選んだ部品をまとめて回します (ストリップ基板は半回転: 帯は横のままなので、中のつながりは変わりません。ユニバーサル基板は 90°)。選んだ部品は R で回り (2 本足は立てる ↔ 寝かせる、IC はストリップ基板では向きを逆に、ユニバーサル基板では 90°)、選んだ線 (表の線・裏のすずめっき線をクリック) は Delete で消えます。囲んでから Delete を押すと、囲んだ中の線をまとめて消します"),
                (StripTool::Link, "線を引く", "穴をクリックして、つなぐ先の穴をクリックすると、被覆線を足します (W)。表から見ているときは部品の面に、裏から見ているときは銅の面に通します (裏の線は、すずめっき線の上を越えられます)。右クリックか Esc でやめます"),
                (StripTool::Cut, "帯を切る", "穴をクリックすると、そこで銅の帯を切ります。切った穴をもう一度クリックすると、元に戻します"),
                (StripTool::Bare, "すずめっき線", "被覆の無いすずめっき線を手で足します。裏から見ているときは銅の面に、表から見ているときは部品の面に通します (ストリップ基板は表だけ)。穴をクリックして、同じ行・同じ列か、ななめ 45° の穴をクリックします (45° なら途中の穴の真ん中を通ります)。同じ面のほかのななめの線と穴と穴の間で交わる線は引けません (裸の線どうしが触れてショートするため)。線の両端と、途中で部品の足や同じ面の別の線に重なる穴がつながります。消すのは「消す」の道具で。右クリックか Esc で引きかけをやめます"),
                (StripTool::Swap, "ピン交換", "部品のピンを、同じ部品の別のピンへドラッグすると、2 本のピンのネットを入れ替えます (マイコンの GPIO どうし、ドライバのチャンネルどうしなど、配線しやすい方へ)。回路図の線の端とラベルも入れ替わります。2 本のピンに付いていた線は消えるので、つなぐ線を見て引き直します (「自動配線」でも)。基板は元に戻すで、回路図は回路図のタブの元に戻すで戻せます"),
                (StripTool::Erase, "消す", "クリックした線を消します。表から見ているときは表の線 (被覆線・すずめっき線)、裏から見ているときは裏の線とすずめっき線 (手で引いたもの) です。消える線は、カーソルを当てると赤く光ります。元に戻す (Ctrl+Z) で戻せます"),
                (StripTool::Meter, "テスター", "1 回目のクリックで赤い棒、2 回目で黒い棒を穴に当てます (裏から見た絵でも)。レンジは 電圧・電流・抵抗 から選びます。銅の帯・すずめっき線・表の線でつながったとおりの回路を測るので、帯の切り忘れやはんだのブリッジも、そのとおりに読めます"),
                (StripTool::Scope, "オシロ", "探り針を穴に当てると、そのネットの電圧の時間の変化が左に出ます (電源を入れて動かしているときは、動いている波形)"),
            ];
            // the stripboard cuts its strips; the perfboard (no strips) has bare wires drawn by hand
            let tools: Vec<_> = tools.into_iter().filter(|(t, ..)| !((*t == StripTool::Bare && strip && self.strip.back) || (*t == StripTool::Cut && !strip) || (*t == StripTool::Swap && strip))).collect();
            // two bands: the tools that draw and take away wires, and the others (the pins' swap, the meter, the scope: five in one band
            // were cut short)
            let probe = |t: &StripTool| matches!(t, StripTool::Meter | StripTool::Scope);
            let (measure, edit): (Vec<_>, Vec<_>) = tools.into_iter().partition(|(t, ..)| probe(t) || *t == StripTool::Swap);
            for band in [edit, measure] {
                let items: Vec<(&str, Option<&str>)> = band
                    .iter()
                    .map(|(t, name, _)| {
                        let free = probe(t) || matches!(t, StripTool::Bare | StripTool::Cut | StripTool::Move | StripTool::Erase | StripTool::Link);
                        (*name, if free { None } else { back_only })
                    })
                    .collect();
                let now = band.iter().position(|(t, ..)| *t == self.strip.tool);
                for (r, (t, _, tip)) in crate::widgets::segment_bar(ui, &items, now).into_iter().zip(band) {
                    if r.on_hover_text(i18n::tr(tip)).clicked() {
                        self.strip.tool = if probe(&t) && self.strip.tool == t { StripTool::Move } else { t };
                        self.strip.link_start = None;
                    }
                }
            }
        }
        // (undo and redo are on the top bar, as on every tab)
        self.strip_history_check(sch);
        if !strip {
            // the perfboard: placing and wiring apart
            let busy = self.strip.around.is_some();
            // (the checks kept between frames: the lines to join)
            let left = self.strip_checks(sch, l).unjoined.len();
            ui.horizontal_wrapped(|ui| {
                if crate::widgets::unless(ui, busy.then_some("いま並べています。終わるまでお待ちください"), egui::Button::new(i18n::tr("自動配置")))
                    .on_hover_text(i18n::tr("部品だけを自動で置き直します。固定した部品 (L) と、置いた区画の箱はそのままです。線は消えるので、黄色の線を見て手で引くか、「自動配線」で引きます (元に戻すで戻せます)"))
                    .clicked()
                {
                    self.strip_unpick();
                    self.strip.picked_link = None;
                    self.strip_place(sch, l);
                }
                let why = if busy { Some("いま並べています。終わるまでお待ちください") } else if left == 0 { Some("全部つながっていて、引く線がありません") } else { None };
                if crate::widgets::unless(ui, why, egui::Button::new(i18n::tr("自動配線")))
                    .on_hover_text(i18n::tr("まだつながっていないネット (黄色の線) にだけ線を引きます。手で引いた線も、前に引いた線も、そのまま残ります。通り道の無いネットは黄色の線のまま残ります (元に戻すで戻せます)"))
                    .clicked()
                {
                    self.strip_route(sch, l);
                }
            });
            if sch.stripboard.is_none() {
                ui.label(egui::RichText::new(i18n::tr("(自動で並べた形)")).color(NOTE)).on_hover_text(i18n::tr(
                    "まだ手で動かしていないので、回路図を変えると並べ直されます。動かすと、その並べ方が回路図のファイルに入り、回路図を変えたときは、足した部品だけが基板の右に加わり、そのネットへの線も引かれます",
                ));
            }
        } else if sch.stripboard.is_some() {
            if ui.button(i18n::tr("自動で並べ直す")).on_hover_text(i18n::tr("回路図から並べ方を作り直します。手で動かした分は消えます (元に戻すで戻せます)")).clicked() {
                self.strip_set(sch, None);
                self.strip_unpick();
                self.strip.picked_link = None;
            }
        } else {
            ui.label(egui::RichText::new(i18n::tr("(自動で並べた形)")).color(NOTE)).on_hover_text(i18n::tr(
                "まだ手で動かしていないので、回路図を変えると並べ直されます。動かすと、その並べ方が回路図のファイルに入り、回路図を変えたときは、足した部品だけが基板の右に加わり、そのネットへの線も引かれます (帯の片に空いた穴が無くて引けない線は、照合が言います)",
            ));
        }
        // the parts picked together lined up (`strip_edit::parts_aligned`)
        {
            let picked = self.strip.chosen.clone();
            if picked.len() >= 2 {
                let busy = self.strip.around.is_some();
                let mut chosen: Option<StripAlign> = None;
                ui.label(i18n::trf!("選んだ {} 個を (?)", picked.len())).on_hover_text(i18n::tr(ALIGN_HELP));
                for (i, (name, buttons)) in ALIGNS.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(i18n::tr(name));
                        for (k, (how, icon, label, tip)) in buttons.iter().enumerate() {
                            // a little room between left / right and top / bottom
                            if i == 0 && k == 2 {
                                ui.add_space(6.0);
                            }
                            if crate::icons::icon_square(ui, *icon, label, !busy, tip).clicked() {
                                chosen = Some(*how);
                            }
                        }
                        if i == 1 && crate::icons::icon_button_key(ui, crate::icons::Icon::NetOrder, NET_ORDER.0, "", false, !busy, NET_ORDER.1).clicked() {
                            chosen = Some(StripAlign::NetOrder);
                        }
                    });
                }
                if let Some(how) = chosen {
                    self.strip_align(sch, l, &picked, how);
                }
            }
        }
        // the perfboard: lock the parts the person placed, and lay the rest out round them
        if !strip {
            ui.horizontal_wrapped(|ui| {
                if let Some(r) = self.picked.clone().filter(|r| l.parts.iter().any(|p| &p.refdes == r)) {
                    let locked = l.locked.contains(&r);
                    let label = if locked { i18n::trf!("{} の固定を外す", r) } else { i18n::trf!("{} を固定する", r) };
                    if ui.button(label).on_hover_text(i18n::tr("選んだ部品を今の穴に固定します (L)。「自動配置」で、固定した部品は動かさず、ほかの部品を並べ直します。コネクタやつまみのようにケースの穴に合わせる部品、大きい IC など、置き場所を自分で決めたい部品に使います")).clicked() {
                        let mut m = l.clone();
                        self.strip_lock_toggle(sch, &mut m, &r);
                    }
                }
                if !l.pinned.is_empty() {
                    let busy = self.strip.around.is_some();
                    if crate::widgets::unless(ui, busy.then_some("いま並べています。終わるまでお待ちください"), egui::Button::new(i18n::trf!("置いた区画の箱 ({} 個) を自動に戻す", l.pinned.len())))
                        .on_hover_text(i18n::tr("区画の名前をドラッグして置いた箱の場所を自動に任せ、箱を詰め直して線を引き直します (元に戻すで戻せます)"))
                        .clicked()
                    {
                        let mut m = l.clone();
                        m.pinned.clear();
                        self.strip_relayout(sch, &m);
                    }
                }
            });
            self.strip_lock_hints_ui(ui, l);
        }
    }

    /// The "表示" box floating over the board (top right), as the board tab's "表示とロック": an eye, the wire's look and the name
    /// for the parts and each kind of wire this board has, and an eye for all of them. Folded at first, to one line that says how
    /// many are hidden.
    fn strip_layers_overlay(&mut self, ui: &egui::Ui, rect: Rect, strip: bool) {
        use crate::icons::{fold_header, fold_remember_width, icon_switch, Icon};
        let id = egui::Id::new("strip_view_box_fold");
        if std::mem::take(&mut self.strip.open_layers) {
            ui.ctx().data_mut(|d| d.insert_persisted(id, true));
        }
        let h = &mut self.strip.hidden;
        let rows: [(&mut bool, &str, Color32, bool, &str); 5] = [
            (&mut h.parts, "部品", Color32::from_rgb(230, 205, 160), true, "部品の絵を表示します。隠すと線だけが見え、線の通り道を追いやすくなります"),
            (&mut h.top, "表の被覆線", Color32::from_rgb(220, 60, 60), true, "部品の面に通す被覆線を表示します (色はネットの色)"),
            (&mut h.tinned, "表のすずめっき線", WIRE, true, "部品の面に通す、被覆の無いすずめっき線を表示します"),
            (&mut h.bare, "裏のすずめっき線", Color32::from_gray(125), !strip, "銅の面 (裏) のすずめっき線を表示します。表から見ているときは点線で透けて見えます"),
            (&mut h.under, "裏の被覆線", Color32::from_rgb(120, 60, 60), true, "銅の面 (裏) に這わせる被覆線を表示します"),
        ];
        let rows: Vec<_> = rows.into_iter().filter(|r| r.3).collect();
        let hidden = rows.iter().filter(|r| *r.0).count();
        let pos = rect.right_top() + Vec2::new(-14.0, 46.0);
        egui::Area::new(egui::Id::new("strip_layer_overlay")).order(egui::Order::Foreground).pivot(egui::Align2::RIGHT_TOP).fixed_pos(pos).show(ui.ctx(), |ui| {
            egui::Frame::NONE.fill(Color32::from_rgba_unmultiplied(238, 242, 246, 150)).stroke(Stroke::new(1.0, Color32::from_white_alpha(70))).corner_radius(6.0).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                // dark text on the whitish glass
                ui.visuals_mut().override_text_color = Some(Color32::from_rgb(25, 35, 45));
                let open = fold_header(ui, id, "表示", false, "クリックでたたみます / ひらきます。部品と線の種類ごとの目で、画面に出すかを切り替えます (基板の層のように。表と裏のどちらから見ても同じ)。隠した線は「消す」でも消えません。明るい四角が「オン」(見えている) です");
                if !open && hidden > 0 {
                    let w = ui.min_rect().width();
                    ui.scope(|ui| {
                        ui.set_max_width(w);
                        ui.add(egui::Label::new(egui::RichText::new(i18n::trf!("{hidden} 個を隠し中")).small().color(crate::theme::warn())).wrap())
                            .on_hover_text(i18n::tr("隠している部品や線があります。開くと、どれかが分かります"));
                    });
                }
                if !open {
                    return;
                }
                let w = ui.scope(|ui| {
                    let mut rows = rows;
                    // the switch for all of them: lit only when everything is shown
                    let mut all = hidden == 0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if icon_switch(ui, Icon::Eye, Icon::EyeOff, &mut all, "下の部品と線を、まとめて出す / 隠す。全部が出ているときだけ明るくなります").changed() {
                            for r in rows.iter_mut() {
                                *r.0 = !all;
                            }
                        }
                        ui.label(i18n::tr("すべて"));
                    });
                    for (hidden, name, colour, _, tip) in rows {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let mut shown = !*hidden;
                            if icon_switch(ui, Icon::Eye, Icon::EyeOff, &mut shown, tip).changed() {
                                *hidden = !shown;
                            }
                            // the wire's own look, as the board's layer colour
                            let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 12.0), egui::Sense::hover());
                            ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(4.0, colour));
                            ui.label(i18n::tr(name));
                        });
                    }
                }).response.rect.width();
                fold_remember_width(ui, id, w);
            });
        });
    }

    /// What the tool does, on one line at the top of the board (as the breadboard has it).
    fn strip_legend(&self) -> &'static str {
        let strip = self.kind == BoardKind::Stripboard;
        match self.strip.tool {
            StripTool::Move if strip => "部品・線の端をドラッグ / 何も無い所から囲んで選ぶ (右ドラッグは触れた物も・Shift で足す)・選んだ部品をまとめて動かす・R で半回転 / Delete で線を消す / 右クリックで選択を外す / Ctrl+Z で戻す",
            StripTool::Move => "部品・線の端をドラッグ / 何も無い所から囲んで選ぶ (右ドラッグは触れた物も・Shift で足す)・選んだ部品をまとめて動かす・R で 90° 回す / L で部品を固定 / 区画の名前をドラッグで箱を置く / 線をクリックして Delete で消す (囲んで Delete で中の線を全部) / 右クリックで選択を外す / Ctrl+Z で戻す",
            StripTool::Link => "穴をクリックして、つなぐ先の穴をクリックします (右クリックか Esc でやめる。もう一度で選択に戻る)",
            StripTool::Cut => "帯を切る穴をクリックします (切った穴はもう一度で戻ります)",
            StripTool::Bare => "穴をクリックして、同じ行・同じ列か、ななめ 45° の穴をクリックします / 消すのは「消す」で / 右クリックか Esc でやめる",
            StripTool::Erase => "消す線をクリックします (表では表の線、裏ではすずめっき線)。消える線は赤く光ります / Ctrl+Z で戻せます",
            StripTool::Meter => "穴をクリックして赤い棒、もう一度で黒い棒 (裏からも当てられます)",
            StripTool::Scope => "探り針を当てる穴をクリックします (裏からも当てられます)",
            StripTool::Swap => "部品のピンを、同じ部品の別のピンへドラッグすると、ネットを入れ替えます (回路図も)。2 本のピンの線は消えます / Ctrl+Z で基板を戻す",
        }
    }

    /// The checks of `l` (`strip_check`, `strip_rules`, `strip_unjoined`), kept while the schematic and the layout stay the same.
    pub(super) fn strip_checks(&mut self, sch: &SchEditor, l: &StripLayout) -> StripChecks {
        if let Some((r, k, c)) = &self.strip.checks
            && *r == sch.rev
            && k == l
            && sch.settled()
        {
            return c.clone();
        }
        let c = StripChecks { problems: strip_check(&sch.sch, l), rules: strip_rules(&sch.sch, l), unjoined: strip_unjoined(&sch.sch, l), clashes: super::clash::strip_clashes(l, &sch.sch, &sch.library) };
        self.strip.checks = Some((sch.rev, l.clone(), c.clone()));
        c
    }

    /// The left panel of the stripboard / perfboard views (below the board kind; in the same order as the breadboard's).
    pub(super) fn strip_panel(&mut self, ui: &mut egui::Ui, sch: &mut SchEditor) {
        let l = self.strip_shown(sch);
        let strip = self.kind == BoardKind::Stripboard;
        if self.strip_busy().0 {
            let wiring = matches!(self.strip.around_for, AroundFor::Route { .. }) && self.strip.around.is_some();
            ui.horizontal(|ui| {
                ui.spinner();
                if wiring {
                    ui.label(i18n::tr("線を引いています…")).on_hover_text(i18n::tr(
                        "ネットを引く順番をいくつも試し、そのあと 1 本ずつ外して引き直し、短くなる道を選んでいます (大きい基板で 2 秒ほど)。終わるまでは前の基板を見せます",
                    ));
                } else {
                    ui.label(i18n::tr("並べています…")).on_hover_text(i18n::tr(
                        "部品の置き方と線の引き方をいくつも試して、表の線がいちばん少ない形を選んでいます (ユニバーサル基板で最長 1.5 秒)。終わるまでは前の並べ方を見せ、自動の並べ方は動かせません",
                    ));
                }
            });
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
            // nothing to show yet: no check, size or list of an empty board
            if l.parts.is_empty() {
                return;
            }
        }
        self.strip_around_done(sch);
        let StripChecks { problems, rules, clashes, .. } = self.strip_checks(sch, &l);
        Self::check_ui(ui, &problems);
        self.clash_ui(ui, &clashes);
        if !strip {
            self.mate_ui(ui, sch, &l);
        }
        // a perfboard's wires on top that lie along a chip's row of pins (the automatic layout lays one so where nothing else gets through)
        if !strip {
            for (k, part) in links_along_pins(&l) {
                let w = &l.links[k];
                ui.colored_label(crate::theme::warn(), i18n::trf!("▲ 表の線 {}–{} が {} の足の列の上を通ります", hole_name(w.a), hole_name(w.b), part)).on_hover_text(i18n::tr(
                    "表の線が IC やヘッダの足の上に沿って走っていて、ソケットの上をまたぐ形になります。電気的には被覆があるのでつながりませんが、組みにくく、絵では足とつながって見えます。線の端をドラッグして足の列を避けるか、そのままにします (自動の並べ方は、ほかに通れる所が無いときにこう引きます)",
                ));
            }
        }
        crate::widgets::group_gap(ui);
        self.strip_tools(ui, sch, &l);
        crate::widgets::group_gap(ui);
        ui.horizontal_wrapped(|ui| {
            self.power_button(ui, "並べたとおりに組んだ基板に電源を入れて、時間とともに動かします (ブレッドボードと同じ)。計算するのは銅の帯・すずめっき線・表の線でつながったとおりの回路なので、帯の切り忘れや線の付け違いがあれば、そのとおりに動いたり壊れたりします。LED は流れる電流で光り、スイッチと押しボタンは基板の上でクリックで切り替わります。定格を超えた部品は焦げた印と理由が出ます");
            self.build_ui(ui, sch, &l);
            if crate::widgets::unless(ui, l.parts.is_empty().then_some("基板に部品がありません"), egui::Button::new(i18n::tr("3Dで見る")))
                .on_hover_text(i18n::tr("並べたとおりに組んだ基板を立体で見ます。部品の高さ、表と裏の線、はんだの具合が分かり、回して裏からも見られます。並べ方を直すと、開いたままの窓にもすぐ出ます。基板の絵の「表示」で隠した物は 3D にも出ません"))
                .clicked()
            {
                self.open_board3d();
            }
        });
        self.strip_power_ui(ui, sch, &l, problems.is_empty());
        // the meter with the power off reads the schematic's DC point (what the board will read once it is switched on)
        if !self.powered && self.strip.tool == StripTool::Meter && sch.bench_voltages().is_none() && !self.dc_asked && problems.is_empty() {
            self.dc_asked = true;
            sch.analyze_dc();
        }
        match self.strip.tool {
            StripTool::Meter => {
                if std::mem::take(&mut self.strip.probe_supply)
                    && let Some((_, pins)) = l.off.first()
                    && pins.len() >= 2
                {
                    (self.strip.red, self.strip.black) = (Some(pins[0].2), Some(pins[1].2));
                }
                let (red, black) = (self.strip.red.map(|h| self.strip_probe(sch, &l, h)), self.strip.black.map(|h| self.strip_probe(sch, &l, h)));
                self.meter_panel(ui, sch, &RunBoard::Strip(l.clone()), red, black, problems.is_empty());
            }
            StripTool::Scope => {
                let probe = self.strip.scope.map(|h| self.strip_probe(sch, &l, h));
                self.scope_panel(ui, sch, probe);
            }
            _ => {}
        }
        crate::widgets::group_gap(ui);
        // the size in the title, so it reads with the group folded
        let size = match sch.strip_stock.filter(|_| self.kind == BoardKind::Perfboard) {
            Some(s) => i18n::trf!("基板  {} ({} × {} 穴を使用)", i18n::tr_dyn(s.name()), l.extent().0, l.extent().1),
            None => i18n::trf!("基板の大きさ  {} × {} 穴 ({:.0} × {:.0} mm)", l.cols, l.rows, l.cols as f32 * 2.54, l.rows as f32 * 2.54),
        };
        if std::mem::take(&mut self.strip.open_size) {
            ui.data_mut(|d| d.insert_temp(egui::Id::new(("proto_fold", "strip_size")), true));
        }
        Self::fold(ui, "strip_size", size, false, |ui| {
            self.strip_size_ui(ui, sch, &l);
            if ui
                .button(i18n::tr("印刷用の図を保存 (表と裏)"))
                .on_hover_text(i18n::tr("穴の格子に部品・線・切る穴を実寸で描いた図を、表 (部品の面) と裏 (銅の面。左右が逆) の 2 つの SVG に保存します。ブラウザで開いて 100 % (実寸) で印刷すると、図の穴が基板の穴に重なります。右下の 10 mm の線で大きさを確かめられます"))
                .clicked()
            {
                let whole = l.clone().on_stock(sch.strip_stock.filter(|_| self.kind == BoardKind::Perfboard));
                self.save_strip_print(sch, &whole);
            }
        });
        // a proposal just made is shown (the group opens for it)
        if self.strip.plan.is_some() {
            ui.data_mut(|d| d.insert_temp(egui::Id::new(("proto_fold", "strip_sections")), true));
        }
        let sections = if l.sections.is_empty() { i18n::tr("区画").to_string() } else { i18n::trf!("区画  {}", l.sections.len()) };
        Self::fold(ui, "strip_sections", sections, false, |ui| {
            if !l.sections.is_empty() || !rules.is_empty() {
                ui.label(egui::RichText::new(i18n::tr("区画とつなぎ方の決まり")).strong()).on_hover_text(i18n::tr(
                    "回路図の「設計の要件」の表から: 「近くに置く組」で「区画」に印を付けた組ごとにまとめて置き、区画の間は帯を切ります。GND は区画ごとに 1 本の線で、表のいちばん上の区画の GND の帯 (1 点) へ戻します。「… mm 以内に集める」の行は、組の部品のうちいちばん遠い 2 つ (足の真ん中どうし) の距離、「… mm 以上離す」の行は、いちばん近い 2 つの穴どうしの距離で確かめ、その 2 つの名前と、あと何 mm かを出します。行をクリックすると、その 2 つの部品を選びます。「ケルビン」の行は、測定の「分かれ目」: 抵抗の足から電流の線とセンスの線への道が、帯の上を一緒に走る長さです (自動の並べ方は、足が 2 本の線の間に来るように部品や線の端をずらします)",
                ));
                if !l.sections.is_empty() {
                    ui.small(l.sections.iter().map(|(n, a, b)| format!("{n} ({} – {})", hole_name(*a), hole_name(*b))).collect::<Vec<_>>().join("、"));
                }
                for r in &rules {
                    let color = if r.ok { crate::theme::ok() } else { crate::theme::warn() };
                    let text = egui::RichText::new(format!("{} {}", if r.ok { "✔" } else { "▲" }, i18n::tr_dyn(&r.message))).color(color);
                    if r.parts.is_empty() {
                        ui.label(text);
                        continue;
                    }
                    // a click picks the parts the line names (the two too far apart, the two too near), to move them
                    let resp = ui.add(egui::Label::new(text).sense(egui::Sense::click())).on_hover_text(i18n::trf!("クリックで {} を選びます (基板の上で光ります)", r.parts.join(" と ")));
                    if resp.clicked() {
                        if let [one] = r.parts.as_slice() {
                            self.strip_unpick();
                            self.picked = Some(one.clone());
                        } else {
                            self.picked = None;
                            self.strip_pick(r.parts.clone(), None, false);
                        }
                    }
                }
            } else {
                crate::icons::help_small(
                    ui,
                    "区画はまだありません",
                    "区画に分けるには、回路図の「設計の要件」→「近くに置く組」で組を作り、「区画」に印を付けます",
                );
            }
            // no sections yet: the proposal (also when the table has other rules)
            if l.sections.is_empty() {
                self.strip_plan_ui(ui, sch);
            }
        });
        Self::fold(ui, "strip_parts", i18n::tr("部品と差す穴"), true, |ui| {
            for p in &l.parts {
                ui.horizontal_top(|ui| {
                    ui.add_sized([44.0, 18.0], egui::Label::new(egui::RichText::new(&p.refdes).strong()));
                    if l.locked.contains(&p.refdes) {
                        ui.label(egui::RichText::new(i18n::tr("固定")).color(LOCK).small()).on_hover_text(i18n::tr("この部品は固定してあります。「自動配置」で動きません"));
                    }
                    ui.vertical(|ui| {
                        ui.add(egui::Label::new(p.leads.iter().map(|(pin, at)| format!("{pin}:{}", hole_name(*at))).collect::<Vec<_>>().join("  ")).wrap());
                        // a socket or an adapter under the part (a leaded twin is in the list below, once for all)
                        let how = if p.mount == Mount::Leaded { String::new() } else { p.mount.describe() };
                        if !how.is_empty() {
                            ui.small(egui::RichText::new(i18n::tr_dyn(&how)).color(NOTE));
                        }
                        // the way on, chosen part by part (L12): the layout is made again with it
                        if let Some(c) = sch.sch.part_mut(&p.refdes) {
                            let before = (c.mount, c.adapter.clone());
                            crate::breadboard::mount_choice_ui(ui, c, ("strip_mount", &p.refdes));
                            if (c.mount, c.adapter.clone()) != before && sch.stripboard.is_some() {
                                sch.status = i18n::tr("付け方を変えました。手で動かした並べ方はそのままです。新しい付け方で並べるには「自動で並べ直す」(ユニバーサル基板は「自動配置」) を押します").to_string();
                            }
                        }
                    });
                });
            }
            let list = shopping(&l.parts.iter().map(|p| (p.refdes.clone(), p.mount.clone())).collect::<Vec<_>>());
            if !list.is_empty() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(i18n::tr("ソケットと変換基板")).strong()).on_hover_text(i18n::tr(
                    "IC は基板に直接はんだ付けせず、丸ピンのソケットに差します。こての熱で傷めず、壊れたら差し替えられます。足の細かい表面実装の IC (SOP・QFN・QFP・SOT-23) は、変換基板にはんだ付けしてから、そのピンを丸ピンの連結ソケットに差します。変換基板はチップの 1 番ピンが変換基板の 1 番ピン (DIP の数え方) になるので、上の穴の表は、部品のピンの番号のままで差せます。チップ抵抗・コンデンサは、同じ値のリード部品で組めます",
                ));
                for (item, n, refs) in &list {
                    ui.small(format!("{}  ×{n}  ({})", i18n::tr_dyn(item), refs.join(", ")));
                }
            }
            if strip && !l.cuts.is_empty() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(i18n::trf!("帯を切る穴 ({} か所)", l.cuts.len())).strong()).on_hover_text(i18n::tr("この穴で銅の帯を切り、左右を分けます。切ったら、テスターの抵抗のレンジで、左右がつながっていないことを確かめます"));
                ui.add(egui::Label::new(l.cuts.iter().map(|c| hole_name(*c)).collect::<Vec<_>>().join(" ")).wrap());
            }
            if !strip {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(i18n::tr("裏のすずめっき線")).strong()).on_hover_text(i18n::tr("同じ行の穴を、端から端まで 1 本の線でつないで、はんだ付けします"));
                for (a, b) in perf_wires(&l) {
                    ui.small(format!("{} – {}", hole_name(a), hole_name(b)));
                }
            }
            // the wires by kind and side: insulated on top, tinned on top, insulated on the copper side
            for (back, tinned, hover) in [
                (false, false, "部品の面に通す被覆線。両端を穴に通して、裏ではんだ付けします"),
                (false, true, "部品の面に通す、被覆の無いすずめっき線。通り道の部品の足や、ほかの表のすずめっき線に触れるとつながります"),
                (true, false, "銅の面 (裏) に這わせる被覆線。裏のすずめっき線の上を越えられます"),
            ] {
                let ws: Vec<&sch_core::stripboard::Link> = l.links.iter().filter(|k| k.back == back && (k.tinned && !k.back) == tinned).collect();
                if ws.is_empty() {
                    continue;
                }
                ui.add_space(6.0);
                ui.label(egui::RichText::new(i18n::trf!("{} ({} 本)", i18n::tr(ws[0].kind_name()), ws.len())).strong()).on_hover_text(i18n::tr(hover));
                for k in ws {
                    ui.small(format!("{} – {}  ({})", hole_name(k.a), hole_name(k.b), k.net));
                }
            }
            if !l.off.is_empty() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(i18n::tr("基板の外 (電源・電池・信号源)")).strong());
                for (r, pins) in &l.off {
                    ui.small(format!("{r}  {}", pins.iter().map(|(pin, net, at)| format!("{pin} ({net}) → {}", hole_name(*at))).collect::<Vec<_>>().join("、")));
                }
            }
            // the simulation-only parts that stand in for what the board is joined to: not built, no wire
            let stand_ins: Vec<String> = sch.sch.flat().components.iter().filter(|c| sch_core::breadboard::stands_in(c) && !c.dnp).map(|c| c.refdes.clone()).collect();
            if !stand_ins.is_empty() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(i18n::tr("シミュレーション専用 (置かない・線なし)")).strong()).on_hover_text(i18n::tr(
                    "回路図で「シミュレーション専用」にした部品 (測る相手や、別の基板に載る部品の代わり) は、この基板には置かず、線も引きません。電源を入れて動かすときは、同じ名前のネット (つないだ端子) につながっているものとして計算します",
                ));
                ui.small(stand_ins.join("、"));
            }
            let left_out = sch.sch.unfitted();
            if !left_out.is_empty() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(i18n::tr("実装しない (置かない・線なし)")).strong()).on_hover_text(i18n::tr("回路図で「実装しない」にした部品です。電源を入れて動かすときも、付いていないものとして計算します"));
                ui.small(left_out.join("、"));
            }
        });
    }

    /// The board drawn.
    pub(super) fn strip_canvas(&mut self, ui: &mut egui::Ui, sch: &mut SchEditor) {
        let mut l = self.strip_shown(sch);
        let (response, painter) = ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
        let rect = response.rect;
        painter.rect_filled(rect, 0.0, crate::canvas_theme::col(crate::canvas_theme::Role::Bg));
        let (busy, stale) = self.strip_busy();
        if busy {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
        if l.parts.is_empty() {
            let msg = if busy { "並べています…" } else { "回路図に部品がありません" };
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, i18n::tr(msg), egui::FontId::proportional(16.0), Color32::from_gray(200));
            return;
        }
        if !busy && let Some((a, b)) = self.strip.pending_box.take() {
            self.strip_pick_box_now(&l, &a, &b);
        }
        // a margin on the left for the strips' names and the supplies off the board
        let left = 9.0;
        // (a board sold as it is is shown whole, its free part too)
        let whole = self.whole_board(sch, l.clone());
        let w = left + whole.cols as f32 + 1.0;
        // (its edge may be further out than the sheet drawn round other boards)
        let top = sch.strip_stock.filter(|_| self.kind == BoardKind::Perfboard).map_or(0.0, |s| s.margin().1);
        let h = whole.rows as f32 + 1.5 + 2.0 * top;
        let pitch = ((rect.width() - 40.0) / w).min((rect.height() - 56.0) / h).clamp(5.0, 30.0);
        // (the copper side has the margin at the right: the board's left edge is there now)
        let back = self.strip.back;
        let origin = Pos2::new(rect.left() + (rect.width() - w * pitch) / 2.0 + if back { 1.0 } else { left } * pitch, rect.top() + 46.0 + pitch * (1.0 + top));
        // the view: zoomed and moved from the fitted picture (not while a part is being dragged: the board stays put under it)
        if self.strip.drag.is_none() {
            let right_pans = self.strip.back || self.strip.tool != StripTool::Move;
            self.view().input(ui, &response, rect, true, right_pans);
        }
        let (pitch, origin) = self.view().apply(rect, pitch, origin);
        let painter = painter.with_clip_rect(rect);
        self.strip_layers_overlay(ui, rect, self.kind == BoardKind::Stripboard);
        if response.hovered() && self.strip.drag.is_none() && !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::F) && i.modifiers.is_none()) {
            self.strip_flip(!back);
        }
        // what the tool does, on one line at the top (the breadboard's place for it)
        // (one line: from below it says first that the picture is the other way round)
        let legend = match self.strip.tool {
            StripTool::Move if back => i18n::tr("裏 (はんだの面) から見た絵です。左右が逆で、表の左の端がここでは右の端です。穴にカーソルを置くと、つながる穴と線が光ります。裏のチップは端をドラッグして動かせます。表の部品と表の線は表で直します (F)").to_string(),
            _ if back => format!("{} {}", i18n::tr("裏 (はんだの面、左右が逆):"), i18n::tr(self.strip_legend())),
            _ if self.lead_grips() && self.picked.as_ref().is_some_and(|r| l.parts.iter().any(|p| &p.refdes == r && leads_bend(p))) => i18n::tr("足の丸をドラッグ: 足を伸ばす・縮める / 胴をドラッグ: 動かす / R で 90° 回す / L で固定 / 何も無い所をクリック: 選択を外す").to_string(),
            _ => i18n::tr(self.strip_legend()).to_string(),
        };
        crate::canvas_theme::legend(&painter, rect, &legend);
        if self.strip.back {
            self.strip_back(sch, &whole, &response, &painter, origin, pitch, stale);
            self.view().buttons(ui, rect);
            return;
        }
        // while dragging, the board keeps the size and place it had when the drag began (it may grow under the pointer)
        let (origin, pitch) = self.strip.frozen.unwrap_or((origin, pitch));
        let to = |a: At| origin + Vec2::new(a.1 as f32, a.0 as f32) * pitch;
        self.strip.drawn = Some((origin, pitch));
        // an old automatic layout shown while the new one is made is not edited (its parts are the old schematic's)
        let held = self.strip_switch_press(ui, &response, &l, |a: At| origin + Vec2::new(a.1 as f32, a.0 as f32) * pitch, pitch);
        if !stale && !held {
            self.strip_interact(ui, &response, sch, &mut l, origin, pitch);
        }
        let l = self.whole_board(sch, l);
        let board = Rect::from_min_max(to((0, 0)) - Vec2::splat(pitch * 0.8), to((l.rows - 1, l.cols - 1)) + Vec2::splat(pitch * 0.8));
        let stock = sch.strip_stock.filter(|_| self.kind == BoardKind::Perfboard);
        // (past the real board's edge, when the layout does not fit it, only a faint sheet)
        if stock.is_none_or(|s| (l.cols, l.rows) != s.holes()) {
            painter.rect_filled(board, 3.0, if stock.is_some() { BOARD.gamma_multiply(0.35) } else { BOARD });
        }
        let no_hole = stock.map(Stock::missing).unwrap_or_default();
        if let Some(s) = stock {
            stock_board(&painter, s, &|r, c| origin + Vec2::new(c, r) * pitch, pitch);
        }
        let font = egui::FontId::monospace((pitch * 0.55).clamp(8.0, 13.0));
        let strip = self.kind == BoardKind::Stripboard;
        if strip {
            for (r, a, b) in l.pieces() {
                painter.rect_filled(Rect::from_min_max(to((r, a)) - Vec2::new(pitch * 0.45, pitch * 0.32), to((r, b)) + Vec2::new(pitch * 0.45, pitch * 0.32)), 1.0, COPPER.gamma_multiply(0.75));
            }
        }
        for r in 0..l.rows {
            for c in (0..l.cols).filter(|c| !no_hole.contains(&(r, *c))) {
                painter.circle_filled(to((r, c)), pitch * 0.13, Color32::from_gray(70));
            }
        }
        if strip {
            for cut in &l.cuts {
                let p = to(*cut);
                let d = pitch * 0.3;
                let s = Stroke::new(2.0, Color32::from_rgb(200, 30, 30));
                painter.line_segment([p - Vec2::splat(d), p + Vec2::splat(d)], s);
                painter.line_segment([p + Vec2::new(-d, d), p + Vec2::new(d, -d)], s);
            }
        } else {
            // the bare wires on the copper side, seen through the board: faint and dashed, told at a glance from the tinned wires on
            // top (bright, edged in dark, over the parts)
            let under = Stroke::new(pitch * 0.13, Color32::from_gray(125).gamma_multiply(0.85));
            for (a, b) in perf_wires(&l).into_iter().filter(|_| !self.strip.hidden.bare) {
                painter.extend(egui::Shape::dashed_line(&[to(a), to(b)], under, pitch * 0.3, pitch * 0.2));
            }
        }
        // the insulated wires on the copper side, seen through the board (faint, under the parts)
        for k in l.links.iter().filter(|k| k.back && !self.strip.hidden.under) {
            painter.line_segment([to(k.a), to(k.b)], Stroke::new(pitch * 0.12, net_colour(&k.net).gamma_multiply(0.45)));
        }
        // the home strips' names, and the row letters and column numbers
        for (r, net) in l.homes.iter().enumerate() {
            // ground's black would not show on the dark canvas: its name in grey
        let named = if net_colour(net) == Color32::from_gray(30) { Color32::from_gray(170) } else { net_colour(net) };
        painter.text(to((r as u16, 0)) - Vec2::new(pitch * 1.0, 0.0), egui::Align2::RIGHT_CENTER, net, font.clone(), named);
        }
        for c in (0..l.cols).step_by(5) {
            painter.text(to((0, c)) - Vec2::new(0.0, pitch * stock.map_or(1.0, |s| s.margin().1 + 0.2)), egui::Align2::CENTER_BOTTOM, format!("{}", c + 1), font.clone(), Color32::from_gray(150));
        }
        // the parts
        for p in l.parts.iter().filter(|_| !self.strip.hidden.parts) {
            let pts: Vec<Pos2> = p.leads.iter().map(|(_, a)| to(*a)).collect();
            if pts.is_empty() {
                continue;
            }
            // a chip on the copper side: seen through the board, dashed, with its name
            if matches!(p.mount, Mount::Back { .. }) {
                let r = Rect::from_points(&pts).expand(pitch * 0.3);
                let c = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                painter.extend(egui::Shape::dashed_line(&c, Stroke::new(1.2, Color32::from_gray(70)), pitch * 0.25, pitch * 0.18));
                painter.text(r.right_top() + Vec2::new(1.0, 0.0), egui::Align2::LEFT_BOTTOM, format!("{} ({})", p.refdes, i18n::tr("裏")), egui::FontId::proportional((pitch * 0.4).clamp(7.0, 11.0)), Color32::from_gray(50));
                continue;
            }
            let bb = Rect::from_points(&pts);
            // an adapter board (green) or a socket's frame under the chip
            if p.mount.width().is_some() || p.mount.one_row() {
                let fill = match p.mount {
                    Mount::Socket { .. } => SOCKET,
                    Mount::Module { .. } => MODULE,
                    _ => ADAPTER,
                };
                painter.rect_filled(bb.expand2(Vec2::new(pitch * 0.45, pitch * 0.5)), 2.0, fill);
            }
            match p.look {
                sch_core::breadboard::Look::Dip | sch_core::breadboard::Look::Row => {
                    let body = bb.expand2(Vec2::new(pitch * 0.35, pitch * 0.45));
                    match &p.mount {
                        // the small chip in the middle of its adapter, the package's name under the reference
                        // a module: its name under the reference, on its own board (no chip body: the module is the board)
                        Mount::Module { name, .. } => {
                            painter.text(body.center(), egui::Align2::CENTER_BOTTOM, &p.refdes, font.clone(), Color32::WHITE);
                            painter.text(body.center() + Vec2::new(0.0, 2.0), egui::Align2::CENTER_TOP, name, egui::FontId::proportional((pitch * 0.5).clamp(8.0, 13.0)), Color32::from_gray(225));
                        }
                        Mount::Adapter { package, .. } => {
                            let side = (body.width().min(body.height()) * 0.5).clamp(pitch * 0.8, pitch * 2.5);
                            let chip = Rect::from_center_size(body.center(), Vec2::splat(side));
                            painter.rect_filled(chip, 1.0, Color32::from_gray(30));
                            painter.text(chip.center(), egui::Align2::CENTER_CENTER, &p.refdes, font.clone(), Color32::WHITE);
                            painter.text(chip.center_bottom() + Vec2::new(0.0, 2.0), egui::Align2::CENTER_TOP, package, egui::FontId::proportional((pitch * 0.45).clamp(7.0, 11.0)), Color32::from_gray(225));
                        }
                        _ => {
                            // a DIP's body between its two rows of pins (side by side, or above and below when turned on a perfboard)
                            let distinct = |f: &dyn Fn(&At) -> u16| p.leads.iter().map(|(_, a)| f(a)).collect::<std::collections::BTreeSet<u16>>().len();
                            let turned = distinct(&|a| a.1) != 2 && distinct(&|a| a.0) == 2;
                            let across = if turned { Vec2::new(0.0, pitch * 0.55) } else { Vec2::new(pitch * 0.55, 0.0) };
                            painter.rect_filled(if p.look == sch_core::breadboard::Look::Dip { body.shrink2(across) } else { body }, 2.0, Color32::from_gray(35));
                            painter.text(body.center(), egui::Align2::CENTER_CENTER, &p.refdes, font.clone(), Color32::WHITE);
                        }
                    }
                }
                _ if p.leads.len() == 2 => {
                    // a two-lead part as the real one (bands, the cathode's mark, an LED's dome, a capacitor's disc or can)
                    let comp = sch.sch.part(&p.refdes);
                    let (a, b) = super::looks::ends(&p.leads).unwrap_or((p.leads[0].1, p.leads[1].1));
                    let body = super::looks::draw_two_lead(&painter, to(a), to(b), comp, pitch, Stroke::new(1.0, Color32::from_gray(60)));
                    painter.text(body.right_center() + Vec2::new(3.0, 0.0), egui::Align2::LEFT_CENTER, &p.refdes, font.clone(), Color32::from_gray(20));
                }
                _ => {
                    for w in pts.windows(2) {
                        painter.line_segment([w[0], w[1]], Stroke::new(1.5, Color32::from_gray(110)));
                    }
                    let mid = bb.center();
                    let body = if bb.height() >= bb.width() { Rect::from_center_size(mid, Vec2::new(pitch * 0.55, (bb.height() * 0.5).clamp(pitch * 0.8, pitch * 3.0))) } else { Rect::from_center_size(mid, Vec2::new((bb.width() * 0.5).max(pitch * 0.8), pitch * 0.55)) };
                    painter.rect_filled(body, 3.0, Color32::from_rgb(230, 205, 160));
                    painter.rect_stroke(body, 3.0, Stroke::new(1.0, Color32::from_gray(80)), egui::StrokeKind::Inside);
                    painter.text(body.right_center() + Vec2::new(2.0, 0.0), egui::Align2::LEFT_CENTER, &p.refdes, font.clone(), Color32::from_gray(20));
                }
            }
            for q in &pts {
                painter.circle_filled(*q, pitch * 0.18, Color32::from_gray(150));
            }
            // a locked part: a small padlock at its top-left corner
            if l.locked.contains(&p.refdes) {
                // (outside the picked part's frame, which is 0.6 of a hole out)
                padlock(&painter, bb.left_top() + Vec2::new(-pitch * 1.0, -pitch * 1.05), pitch * 0.62);
            }
        }
        // the links over the parts (one along a chip's pins marked orange beneath), and the supplies off the board
        if !strip {
            for (k, _) in links_along_pins(&l).into_iter().filter(|(k, _)| !self.strip.hidden.link(&l.links[*k])) {
                let w = &l.links[k];
                painter.line_segment([to(w.a), to(w.b)], Stroke::new(pitch * 0.42, crate::theme::warn().gamma_multiply(0.7)));
            }
        }
        // (a tinned wire bare and thinner; the wires on the copper side are drawn faint under the parts)
        for k in l.links.iter().filter(|k| !k.back && !self.strip.hidden.link(k)) {
            let (c, w) = if k.tinned { (WIRE, pitch * 0.14) } else { (net_colour(&k.net), pitch * 0.16) };
            if k.tinned {
                // a dark edge round the bright metal: it stands out from the faint copper-side wires under it
                painter.line_segment([to(k.a), to(k.b)], Stroke::new(w + pitch * 0.08, Color32::from_gray(40)));
            }
            painter.line_segment([to(k.a), to(k.b)], Stroke::new(w, c));
            for e in [k.a, k.b] {
                painter.circle_filled(to(e), pitch * 0.17, c);
            }
        }
        self.strip_draw_running(&painter, sch, &l, to, pitch, &font);
        self.strip_draw_probes(&painter, to, pitch, &font);
        // the sections: a frame and the name above it, and the strips' names at each section's left end
        for (name, a, b) in &l.sections {
            let r = Rect::from_two_pos(to(*a), to(*b)).expand(pitch * 0.45);
            painter.rect_stroke(r, 2.0, Stroke::new(1.5, Color32::from_rgb(90, 90, 200)), egui::StrokeKind::Outside);
            let tag = painter.text(r.left_top() + Vec2::new(2.0, -2.0), egui::Align2::LEFT_BOTTOM, name, font.clone(), Color32::from_rgb(150, 160, 255));
            // a box put by hand: a padlock after its name
            if l.pinned.contains(name) {
                padlock(&painter, Pos2::new(tag.right() + pitch * 0.35, tag.center().y), pitch * 0.5);
            }
        }
        // a section's box being dragged, or let go and waiting for the layout round it
        let ghost = match &self.strip.drag {
            Some(StripDrag::Section { k, from, now }) => l.sections.get(*k).map(|(_, a, b)| box_moved(*a, *b, *from, *now)),
            _ => self.strip.put_box,
        };
        if let Some((a, b)) = ghost {
            let r = Rect::from_two_pos(to(a), to(b)).expand(pitch * 0.45);
            painter.rect_filled(r, 2.0, PICK.gamma_multiply(0.1));
            painter.rect_stroke(r, 2.0, Stroke::new(2.0, PICK), egui::StrokeKind::Outside);
        }
        for (a, n) in &l.names {
            let named = if net_colour(n) == Color32::from_gray(30) { Color32::from_gray(20) } else { net_colour(n) };
            painter.text(to(*a) + Vec2::new(-pitch * 0.4, -pitch * 0.32), egui::Align2::LEFT_BOTTOM, n, egui::FontId::proportional((pitch * 0.42).clamp(7.0, 11.0)), named);
        }
        // what is still to be joined (as a board's ratsnest), and the parts that run into each other
        let checks = self.strip_checks(sch, &l);
        for (_, a, b) in checks.unjoined {
            super::rats_line(&painter, to(a), to(b), pitch);
        }
        if !self.strip.hidden.parts {
            super::clash::draw_clashes(&painter, &l, &checks.clashes, to, pitch);
        }
        // the parts worth placing by hand first (perfboard): a dashed frame
        if !strip && self.strip.tool == StripTool::Move {
            let hinted: BTreeSet<String> = lock_first(&l).into_iter().map(|x| x.0).collect();
            for p in l.parts.iter().filter(|p| hinted.contains(&p.refdes)) {
                let pts: Vec<Pos2> = p.leads.iter().map(|(_, a)| to(*a)).collect();
                let r = Rect::from_points(&pts).expand(pitch * 0.75);
                let c = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                painter.extend(egui::Shape::dashed_line(&c, Stroke::new(2.0, HINT), pitch * 0.4, pitch * 0.3));
            }
        }
        if let Some(m) = self.build_marks(&l) {
            super::build_steps::draw_build_marks(&painter, &l, &m, to, pitch);
        }
        // the picked part and link, the box, the first end of a link being drawn
        if let Some(p) = self.picked.as_ref().and_then(|r| l.parts.iter().find(|p| &p.refdes == r)) {
            let pts: Vec<Pos2> = p.leads.iter().map(|(_, a)| to(*a)).collect();
            painter.rect_stroke(Rect::from_points(&pts).expand(pitch * 0.6), 3.0, Stroke::new(2.0, PICK), egui::StrokeKind::Outside);
            // rings on the leads that bend: dragged, one lead goes to another hole
            if self.lead_grips() && leads_bend(p) {
                for at in pts {
                    painter.circle(at, pitch * 0.26, Color32::WHITE, Stroke::new(2.0, PICK));
                }
            }
        }
        if let Some(k) = self.strip.picked_link.and_then(|k| l.links.get(k)) {
            painter.line_segment([to(k.a), to(k.b)], Stroke::new(pitch * 0.34, PICK.gamma_multiply(0.6)));
        }
        if let Some((a, b)) = self.strip.picked_bare.and_then(|k| l.bare.get(k)) {
            painter.line_segment([to(*a), to(*b)], Stroke::new(pitch * 0.34, PICK.gamma_multiply(0.6)));
        }
        for p in l.parts.iter().filter(|p| self.strip.chosen.contains(&p.refdes)) {
            let pts: Vec<Pos2> = p.leads.iter().map(|(_, a)| to(*a)).collect();
            painter.rect_stroke(Rect::from_points(&pts).expand(pitch * 0.6), 3.0, Stroke::new(2.0, PICK), egui::StrokeKind::Outside);
        }
        // the hole under the pointer (no drag going on): what it is joined to, lit (the leads and wires' ends, the bare wires and the
        // wires on top of its net), and its net named, as on the copper side
        if self.strip.drag.is_none()
            && let Some(p) = response.hover_pos()
        {
            let v = (p - origin) / pitch;
            let (r, c) = (v.y.round(), v.x.round());
            if r >= 0.0 && c >= 0.0 && r < l.rows as f32 && c < l.cols as f32 {
                let h = (r as u16, c as u16);
                let joined = l.joined_to(h);
                let used = l.used();
                if used.iter().any(|(a, _)| joined.contains(a)) {
                    let lit = Stroke::new(pitch * 0.12, PICK.gamma_multiply(0.8));
                    if self.kind == BoardKind::Perfboard {
                        for (a, b) in perf_wires(&l).iter().filter(|(a, b)| joined.contains(a) && joined.contains(b)) {
                            painter.line_segment([to(*a), to(*b)], lit);
                        }
                    }
                    for k in l.links.iter().filter(|k| joined.contains(&k.a) && joined.contains(&k.b)) {
                        painter.line_segment([to(k.a), to(k.b)], lit);
                    }
                    for (a, _) in used.iter().filter(|(a, _)| joined.contains(a)) {
                        painter.circle_stroke(to(*a), pitch * 0.34, Stroke::new(2.0, PICK));
                    }
                    if !self.strip.back_net.as_ref().is_some_and(|(rv, a, _)| *rv == sch.rev && *a == h && sch.settled()) {
                        self.strip.back_net = Some((sch.rev, h, net_at(&sch.sch, &l, h)));
                    }
                    if let Some(n) = self.strip.back_net.as_ref().and_then(|x| x.2.clone()) {
                        response.clone().on_hover_text_at_pointer(i18n::trf!("{}: ネット {} (つながる穴 {} 個)", hole_name(h), n, joined.len()));
                    }
                }
            }
        }
        // a box being drawn: blue encloses (left button), green touches (right), as on the schematic
        if let Some(StripDrag::Select { from, now, touching }) = &self.strip.drag {
            let r = Rect::from_two_pos(to(*from), to(*now)).expand(pitch * 0.5);
            let (fill, line) = if *touching { (Color32::from_rgba_unmultiplied(40, 160, 60, 40), Color32::from_rgb(30, 140, 50)) } else { (Color32::from_rgba_unmultiplied(40, 100, 230, 40), Color32::from_rgb(30, 80, 210)) };
            painter.rect_filled(r, 0.0, fill);
            painter.rect_stroke(r, 0.0, Stroke::new(1.2, line), egui::StrokeKind::Inside);
        }
        if self.strip.tool == StripTool::Erase
            && let Some(w) = response.hover_pos().and_then(|p| erase_target(&l, &self.strip.hidden, p, origin, pitch))
        {
            let (a, b) = match w {
                Wire::Link(k) => (l.links[k].a, l.links[k].b),
                Wire::Bare(k) => l.bare[k],
            };
            painter.line_segment([to(a), to(b)], Stroke::new(pitch * 0.3, ERASE));
        }
        if let Some(a) = self.strip.link_start {
            painter.circle_stroke(to(a), pitch * 0.35, Stroke::new(2.0, PICK));
            // the bare wire it would draw, while the pointer is on the start's row or column
            if self.strip.tool == StripTool::Bare
                && let Some(p) = response.hover_pos()
            {
                let v = (p - origin) / pitch;
                let h = (v.y.round().max(0.0) as u16, v.x.round().max(0.0) as u16);
                if h != a {
                    bare_preview(&painter, with_wire(&sch.sch, &l, a, h, false, true).is_ok(), to(a), to(h), pitch);
                }
            }
        }
        // a pin being dragged with the swap tool: the part's other pins ringed (where it can go), a line to the pointer and the net's
        // name beside it
        if let Some(StripDrag::Pin { refdes, pin, from, net }) = &self.strip.drag
            && let Some(p) = l.parts.iter().find(|p| &p.refdes == refdes)
        {
            for (q, at) in p.leads.iter().filter(|(q, _)| q != pin && !q.starts_with(sch_core::mount::EMPTY_PAD)) {
                let _ = q;
                painter.circle_stroke(to(*at), pitch * 0.36, Stroke::new(1.5, PICK.gamma_multiply(0.7)));
            }
            if let Some(ptr) = response.hover_pos().or(ui.ctx().pointer_latest_pos()) {
                painter.line_segment([to(*from), ptr], Stroke::new(pitch * 0.12, net_colour(net)));
                painter.circle_stroke(to(*from), pitch * 0.36, Stroke::new(2.0, PICK));
                let label = format!("{} {}: {}", refdes, pin, net);
                let galley = painter.layout_no_wrap(label, egui::FontId::proportional((pitch * 0.55).clamp(10.0, 14.0)), Color32::WHITE);
                let tag = Rect::from_min_size(ptr + Vec2::new(12.0, -galley.size().y - 6.0), galley.size() + Vec2::new(8.0, 4.0));
                painter.rect_filled(tag, 3.0, Color32::from_black_alpha(200));
                painter.galley(tag.min + Vec2::new(4.0, 2.0), galley, Color32::WHITE);
            }
        }
        // the mounting holes' corners: kept free (a grey disc on each hole, the hole itself in the middle of its 3 × 3)
        let keep = self.strip_options(sch).keepout();
        for a in keep.iter().filter(|a| !no_hole.contains(a)) {
            painter.circle_filled(to(*a), pitch * 0.48, Color32::from_rgba_unmultiplied(150, 150, 150, 70));
            if stock.is_none() && keep.contains(&(a.0.wrapping_sub(1), a.1)) && keep.contains(&(a.0 + 1, a.1)) && keep.contains(&(a.0, a.1.wrapping_sub(1))) && keep.contains(&(a.0, a.1 + 1)) {
                painter.circle_stroke(to(*a), pitch * 1.2, Stroke::new(1.5, Color32::from_gray(170)));
            }
        }
        for (k, (r, pins)) in l.off.iter().enumerate() {
            let box_at = origin + Vec2::new(-left * pitch + pitch * 0.5, (k as f32 * 2.2 - 0.8) * pitch);
            let body = Rect::from_min_size(box_at, Vec2::new(pitch * 3.0, pitch * 1.6));
            painter.rect_filled(body, 3.0, Color32::from_gray(60));
            painter.text(body.center(), egui::Align2::CENTER_CENTER, r, font.clone(), Color32::WHITE);
            for (pin, net, at) in pins {
                let _ = pin;
                painter.line_segment([body.right_center(), to(*at)], Stroke::new(pitch * 0.12, net_colour(net)));
            }
        }
        self.view().buttons(ui, rect);
    }
}

impl BreadboardView {
    /// The layout's options for the board picked (a board sold as it is counts on the perfboard only).
    fn strip_options(&self, sch: &SchEditor) -> StripOptions {
        let stock = sch.strip_stock.filter(|_| self.kind == BoardKind::Perfboard);
        StripOptions { chips_back: sch.strip_chips_back, ..StripOptions::for_board(sch.strip_size, stock, sch.strip_mount_holes) }
    }

    /// `l` on the whole of the board picked when it is one sold as it is (to draw it; the layout kept ends past its last part).
    fn whole_board(&self, sch: &SchEditor, l: StripLayout) -> StripLayout {
        match sch.strip_stock.filter(|_| self.kind == BoardKind::Perfboard) {
            None => l,
            stock => l.on_stock(stock),
        }
    }

    /// Whether the picked part's leads can be dragged one at a time now: the move tool, from the parts' side, one part picked.
    fn lead_grips(&self) -> bool {
        self.strip.tool == StripTool::Move && !self.strip.back && self.strip.chosen.is_empty()
    }

    /// The running circuit's panel of a stripboard or perfboard (the time, the speed, the knobs, the parts burnt; the switch is
    /// `power_button`): the circuit is the board's own (`strip_board_nets`), so a cut left out or a wire in the wrong hole runs as built.
    pub(super) fn strip_power_ui(&mut self, ui: &mut egui::Ui, sch: &SchEditor, l: &StripLayout, matches: bool) {
        self.live_frame(ui, sch, &RunBoard::Strip(l.clone()), matches);
        self.power_issues_ui(ui);
    }

    /// With the circuit running, a press on a switch's part moves it (a push button closes while held) instead of the tool's
    /// press. True while a switch is held (the board is not edited then).
    fn strip_switch_press(&mut self, ui: &egui::Ui, response: &egui::Response, l: &StripLayout, to: impl Fn(At) -> Pos2, pitch: f32) -> bool {
        let Some(lv) = self.live.as_mut().filter(|v| v.error.is_none()) else { return false };
        if !self.powered {
            return false;
        }
        if response.hovered()
            && ui.input(|i| i.pointer.primary_pressed())
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
            && let Some(k) = l.parts.iter().filter(|x| strip_part_rect(x, &to, pitch).contains(p)).find_map(|x| lv.switch_index(&x.refdes))
        {
            lv.press(k);
            self.switch_down = true;
        }
        let held = self.switch_down;
        if ui.input(|i| i.pointer.primary_released()) {
            lv.release();
            self.switch_down = false;
        }
        held
    }

    /// The running circuit over the parts: the LEDs' glow, each switch's state, the parts burnt (soot and a cross) or near their
    /// ratings (an orange frame).
    fn strip_draw_running(&self, painter: &egui::Painter, sch: &SchEditor, l: &StripLayout, to: impl Fn(At) -> Pos2, pitch: f32, font: &egui::FontId) {
        if !self.powered {
            return;
        }
        let running = self.live.as_ref().filter(|v| v.error.is_none());
        let issues = self.issues();
        let burnt = |r: &str| issues.iter().any(|x| x.refdes == r && x.level == sim_core::RatingLevel::Over);
        for p in &l.parts {
            let rect = strip_part_rect(p, &to, pitch);
            let led = sch.sch.part(&p.refdes).is_some_and(|c| c.kind == sch_core::Kind::Led);
            let current = match (running, &self.board) {
                (Some(lv), _) => lv.current(&p.refdes),
                (None, Some(Board { dc: Ok((c, _)), .. })) => c.iter().find(|(n, _)| *n == p.refdes).map(|(_, i)| *i),
                _ => None,
            };
            if led && !burnt(&p.refdes) {
                // the eye sees an LED bright at a few mA: the glow follows the square root of the current (1 at 20 mA)
                let glow = (current.unwrap_or(0.0).max(0.0) / 0.02).sqrt().clamp(0.0, 1.3) as f32;
                if glow > 0.05 {
                    for k in 0..4 {
                        painter.circle_filled(rect.center(), pitch * (0.8 + 0.5 * k as f32) * glow.max(0.5), Color32::from_rgb(255, 80, 60).gamma_multiply(0.25 * glow.min(1.0)));
                    }
                }
            }
            if let Some(s) = running.and_then(|lv| lv.switch_index(&p.refdes).map(|k| &lv.switches[k])) {
                let (c, text) = match (s.push, s.on) {
                    (true, true) => (crate::theme::ok(), i18n::tr("押している")),
                    (true, false) => (Color32::from_gray(90), i18n::tr("押す")),
                    (false, true) => (crate::theme::ok(), i18n::tr("入")),
                    (false, false) => (Color32::from_gray(90), i18n::tr("切")),
                };
                painter.rect_stroke(rect.expand(pitch * 0.15), 3.0, Stroke::new(2.5, c), egui::StrokeKind::Middle);
                let galley = painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
                let tag = Rect::from_center_size(rect.center_top() - Vec2::new(0.0, pitch * 0.7), galley.size() + Vec2::new(10.0, 4.0));
                painter.rect_filled(tag, 4.0, c);
                painter.galley(tag.center() - galley.size() / 2.0, galley, Color32::WHITE);
            }
        }
        for r in &issues {
            let Some(p) = l.parts.iter().find(|p| p.refdes == r.refdes) else { continue };
            let rect = strip_part_rect(p, &to, pitch);
            if r.level == sim_core::RatingLevel::Over {
                for k in 0..3 {
                    painter.circle_filled(rect.center() + Vec2::new((k as f32 - 1.0) * pitch * 0.4, -pitch * 0.5 - k as f32 * pitch * 0.2), pitch * (0.5 + 0.15 * k as f32), Color32::from_gray(60).gamma_multiply(0.5));
                }
                let d = pitch * 0.5;
                for (a, b) in [(Vec2::new(-d, -d), Vec2::new(d, d)), (Vec2::new(-d, d), Vec2::new(d, -d))] {
                    painter.line_segment([rect.center() + a, rect.center() + b], Stroke::new(3.0, BAD));
                }
            } else {
                painter.rect_stroke(rect.expand(pitch * 0.2), 3.0, Stroke::new(2.0, crate::theme::warn()), egui::StrokeKind::Middle);
            }
        }
    }
}

/// Where a part is on the stripboard's drawing: round its leads.
fn strip_part_rect(p: &sch_core::stripboard::StripPart, to: &impl Fn(At) -> Pos2, pitch: f32) -> Rect {
    let pts: Vec<Pos2> = p.leads.iter().map(|(_, a)| to(*a)).collect();
    if pts.is_empty() {
        return Rect::NOTHING;
    }
    Rect::from_points(&pts).expand(pitch * 0.5)
}

impl BreadboardView {
    /// A probe of the tool in hand put on hole `h`: the meter's red, then its black (a third click starts over with the red), or the
    /// scope's.
    fn strip_put_probe(&mut self, h: At) {
        match self.strip.tool {
            StripTool::Scope => self.strip.scope = Some(h),
            _ if self.strip.red.is_none() || self.strip.black.is_some() => (self.strip.red, self.strip.black) = (Some(h), None),
            _ => self.strip.black = Some(h),
        }
    }

    /// A probe on hole `h`: its name and the net the board joins it to (the running circuit's name).
    fn strip_probe(&mut self, sch: &SchEditor, l: &StripLayout, h: At) -> super::Probe {
        if !self.strip.hole_nets.as_ref().is_some_and(|(r, k, _)| *r == sch.rev && k == l && sch.settled()) {
            self.strip.hole_nets = Some((sch.rev, l.clone(), sch_core::stripboard::strip_hole_nets(&sch.sch, l)));
        }
        (hole_name(h), self.strip.hole_nets.as_ref().and_then(|(_, _, m)| m.get(&h).cloned()))
    }

    /// The meter's two probes (with the meter in hand) and the scope's (with the scope), where `to` puts the holes.
    fn strip_draw_probes(&self, painter: &egui::Painter, to: impl Fn(At) -> Pos2, pitch: f32, font: &egui::FontId) {
        let probes: Vec<(At, Color32, &str)> = match self.strip.tool {
            StripTool::Meter => [(self.strip.red, Color32::from_rgb(214, 56, 50), "+"), (self.strip.black, Color32::from_gray(20), "−")].into_iter().filter_map(|(h, c, t)| Some((h?, c, t))).collect(),
            StripTool::Scope => self.strip.scope.map(|h| (h, crate::theme::highlight(), "")).into_iter().collect(),
            _ => vec![],
        };
        for (h, c, label) in probes {
            let p = to(h);
            let tip = p + Vec2::new(pitch * 0.8, -pitch * 1.6);
            painter.line_segment([p, tip], Stroke::new(pitch * 0.25, c));
            painter.circle_filled(p, pitch * 0.3, c);
            if !label.is_empty() {
                painter.text(tip + Vec2::new(pitch * 0.1, -pitch * 0.2), egui::Align2::CENTER_CENTER, label, font.clone(), c);
            }
        }
    }

    /// Turns the board over (`back`: the copper side): what was being dragged or drawn is let go.
    fn strip_flip(&mut self, back: bool) {
        self.strip.back = back;
        self.strip.drag = None;
        self.strip.frozen = None;
        self.strip.link_start = None;
        self.strip_unpick();
    }

    /// The copper side, seen from below with left and right swapped (as the board is held to solder): the copper (the strips and
    /// their cuts, or the bare wires), a ring of solder at every hole with a lead or a wire's end (a square one at a chip's pin 1),
    /// the parts above as faint outlines. The hole under the pointer lights what it is joined to and names its net; a click on a
    /// lead picks its part. The copper is edited here as on the real board: the bare wires (perfboard: the bare wire tool draws
    /// one hole to hole and a right click takes one away; a click picks one and Delete takes it away) and the strips' cuts
    /// (stripboard). The parts and the wires on top are moved on the parts' side.
    #[allow(clippy::too_many_arguments)]
    fn strip_back(&mut self, sch: &mut SchEditor, l: &StripLayout, response: &egui::Response, painter: &egui::Painter, origin: Pos2, pitch: f32, stale: bool) {
        let last = l.cols.saturating_sub(1);
        let to = |a: At| origin + Vec2::new((last - a.1.min(last)) as f32, a.0 as f32) * pitch;
        let hole_at = |p: Pos2| -> Option<At> {
            let v = (p - origin) / pitch;
            let (r, c) = (v.y.round(), v.x.round());
            (r >= 0.0 && c >= 0.0 && r < l.rows as f32 && c < l.cols as f32).then(|| (r as u16, last - c as u16))
        };
        self.strip.drawn = Some((origin, pitch));
        let strip = self.kind == BoardKind::Stripboard;
        let font = egui::FontId::monospace((pitch * 0.55).clamp(8.0, 13.0));
        let board = Rect::from_two_pos(to((0, 0)), to((l.rows.saturating_sub(1), last))).expand(pitch * 0.8);
        let stock = sch.strip_stock.filter(|_| !strip);
        if stock.is_none_or(|s| (l.cols, l.rows) != s.holes()) {
            painter.rect_filled(board, 3.0, if stock.is_some() { BOARD.gamma_multiply(0.35) } else { BOARD });
        }
        let no_hole = stock.map(Stock::missing).unwrap_or_default();
        if let Some(s) = stock {
            stock_board(painter, s, &|r, c| origin + Vec2::new(last as f32 - c, r) * pitch, pitch);
        }
        // the copper: the strips and their cuts, or a perfboard's pads round every hole and its bare wires
        if strip {
            for (r, a, b) in l.pieces() {
                painter.rect_filled(Rect::from_two_pos(to((r, a)), to((r, b))).expand2(Vec2::new(pitch * 0.45, pitch * 0.32)), 1.0, COPPER);
            }
        }
        for r in 0..l.rows {
            for c in (0..l.cols).filter(|c| !no_hole.contains(&(r, *c))) {
                if !strip {
                    painter.circle_filled(to((r, c)), pitch * 0.3, COPPER.gamma_multiply(0.55));
                }
                painter.circle_filled(to((r, c)), pitch * 0.13, Color32::from_gray(70));
            }
        }
        let wires = if strip || self.strip.hidden.bare { vec![] } else { perf_wires(l) };
        for (a, b) in &wires {
            painter.line_segment([to(*a), to(*b)], Stroke::new(pitch * 0.22, WIRE));
        }
        if strip {
            for cut in &l.cuts {
                let (p, d) = (to(*cut), pitch * 0.3);
                let s = Stroke::new(2.0, Color32::from_rgb(200, 30, 30));
                painter.line_segment([p - Vec2::splat(d), p + Vec2::splat(d)], s);
                painter.line_segment([p + Vec2::new(-d, d), p + Vec2::new(d, -d)], s);
            }
        }
        // the rows' home strips named at the right (the board's left edge), the columns numbered every five
        for (r, net) in l.homes.iter().enumerate() {
            let named = if net_colour(net) == Color32::from_gray(30) { Color32::from_gray(170) } else { net_colour(net) };
            painter.text(to((r as u16, 0)) + Vec2::new(pitch * 1.0, 0.0), egui::Align2::LEFT_CENTER, net, font.clone(), named);
        }
        for c in (0..l.cols).step_by(5) {
            painter.text(to((0, c)) - Vec2::new(0.0, pitch * stock.map_or(1.0, |s| s.margin().1 + 0.2)), egui::Align2::CENTER_BOTTOM, format!("{}", c + 1), font.clone(), Color32::from_gray(150));
        }
        // the parts above, faint: a frame round a chip's pins (a line between a two-lead part's), the name in the middle
        let faint = Color32::from_black_alpha(120);
        for p in l.parts.iter().filter(|_| !self.strip.hidden.parts) {
            let pts: Vec<Pos2> = p.leads.iter().map(|(_, a)| to(*a)).collect();
            if pts.is_empty() {
                continue;
            }
            let bb = Rect::from_points(&pts);
            if p.leads.len() > 2 {
                painter.rect_stroke(bb.expand(pitch * 0.45), 2.0, Stroke::new(1.0, faint), egui::StrokeKind::Outside);
            } else {
                for w in pts.windows(2) {
                    painter.line_segment([w[0], w[1]], Stroke::new(1.0, faint));
                }
            }
            painter.text(bb.center(), egui::Align2::CENTER_CENTER, &p.refdes, font.clone(), Color32::from_black_alpha(190));
        }
        for (name, a, b) in &l.sections {
            let r = Rect::from_two_pos(to(*a), to(*b)).expand(pitch * 0.45);
            painter.rect_stroke(r, 2.0, Stroke::new(1.0, Color32::from_rgb(90, 90, 200).gamma_multiply(0.6)), egui::StrokeKind::Outside);
            painter.text(r.left_top() + Vec2::new(2.0, -2.0), egui::Align2::LEFT_BOTTOM, name, font.clone(), Color32::from_rgb(150, 160, 255));
        }
        // the holes to solder: a lead, a link's end or a supply's wire in it
        let used = l.used();
        let solder = Color32::from_gray(205);
        for (a, _) in &used {
            painter.circle_filled(to(*a), pitch * 0.24, solder);
            painter.circle_stroke(to(*a), pitch * 0.24, Stroke::new(1.0, Color32::from_gray(90)));
        }
        for k in l.links.iter().filter(|k| !self.strip.hidden.link(k)) {
            for e in [k.a, k.b] {
                painter.circle_filled(to(e), pitch * 0.1, net_colour(&k.net));
            }
        }
        // the insulated wires on this side: the net's colour with a light middle (told from the bare wires)
        for k in l.links.iter().filter(|k| k.back && !self.strip.hidden.under) {
            painter.line_segment([to(k.a), to(k.b)], Stroke::new(pitch * 0.18, net_colour(&k.net)));
            painter.line_segment([to(k.a), to(k.b)], Stroke::new(pitch * 0.05, Color32::from_gray(235)));
        }
        // the chips on this side: a body across their two pads, the metal ends on the pads
        for p in l.parts.iter().filter(|p| matches!(p.mount, Mount::Back { .. }) && !self.strip.hidden.parts) {
            let ends: Vec<Pos2> = p.leads.iter().map(|(_, a)| to(*a)).collect();
            if ends.len() != 2 {
                continue;
            }
            let along = (ends[1] - ends[0]).normalized();
            let across = Vec2::new(-along.y, along.x) * pitch * 0.28;
            let (a, b) = (ends[0] - along * pitch * 0.32, ends[1] + along * pitch * 0.32);
            let resistor = p.refdes.to_ascii_uppercase().starts_with('R');
            let body = if resistor { Color32::from_gray(30) } else { Color32::from_rgb(190, 150, 100) };
            painter.add(egui::Shape::convex_polygon(vec![a + across, b + across, b - across, a - across], body, Stroke::new(1.0, Color32::from_gray(20))));
            for (e, d) in [(a, along), (b, -along)] {
                let cap = [e + across, e + d * pitch * 0.25 + across, e + d * pitch * 0.25 - across, e - across];
                painter.add(egui::Shape::convex_polygon(cap.to_vec(), Color32::from_gray(205), Stroke::NONE));
            }
            painter.text((ends[0] + ends[1].to_vec2()) / 2.0 + across * 1.9, egui::Align2::CENTER_CENTER, &p.refdes, egui::FontId::proportional((pitch * 0.4).clamp(7.0, 11.0)), Color32::from_gray(20));
        }
        // a chip's pin 1: a square round it (the mark to find the chip's way round from below)
        for p in l.parts.iter().filter(|p| p.leads.len() > 2) {
            if let Some((_, a)) = p.leads.iter().find(|(pin, _)| pin == "1") {
                painter.rect_stroke(Rect::from_center_size(to(*a), Vec2::splat(pitch * 0.66)), 0.0, Stroke::new(1.5, Color32::from_gray(40)), egui::StrokeKind::Middle);
            }
        }
        for (_, a, b) in self.strip_checks(sch, l).unjoined {
            super::rats_line(painter, to(a), to(b), pitch);
        }
        if let Some(m) = self.build_marks(l) {
            super::build_steps::draw_build_marks(painter, l, &m, to, pitch);
        }
        // the picked part (in the list, or by a click on one of its leads here)
        if let Some(p) = self.picked.as_ref().and_then(|r| l.parts.iter().find(|p| &p.refdes == r)) {
            let pts: Vec<Pos2> = p.leads.iter().map(|(_, a)| to(*a)).collect();
            painter.rect_stroke(Rect::from_points(&pts).expand(pitch * 0.6), 3.0, Stroke::new(2.0, PICK), egui::StrokeKind::Outside);
        }
        self.strip_draw_probes(painter, to, pitch, &font);
        if let Some((a, b)) = self.strip.picked_bare.and_then(|k| l.bare.get(k)) {
            painter.line_segment([to(*a), to(*b)], Stroke::new(pitch * 0.34, PICK.gamma_multiply(0.6)));
        }
        // the copper edited from below (not on an old automatic layout shown while the new one is made)
        if !stale {
            self.strip_back_edit(sch, l, response, painter, &to, &hole_at, pitch);
        }
        let Some(h) = response.hover_pos().and_then(hole_at) else { return };
        // the hole under the pointer: what it is joined to, lit, and its net named
        let joined = l.joined_to(h);
        let lit = Stroke::new(pitch * 0.3, PICK.gamma_multiply(0.8));
        for (a, b) in wires.iter().filter(|(a, b)| joined.contains(a) && joined.contains(b)) {
            painter.line_segment([to(*a), to(*b)], lit);
        }
        if strip {
            for (r, a, b) in l.pieces().into_iter().filter(|(r, a, _)| joined.contains(&(*r, *a))) {
                painter.rect_stroke(Rect::from_two_pos(to((r, a)), to((r, b))).expand2(Vec2::new(pitch * 0.45, pitch * 0.32)), 1.0, Stroke::new(2.0, PICK), egui::StrokeKind::Outside);
            }
        }
        for (a, _) in used.iter().filter(|(a, _)| joined.contains(a)) {
            painter.circle_stroke(to(*a), pitch * 0.34, Stroke::new(2.0, PICK));
        }
        painter.circle_stroke(to(h), pitch * 0.42, Stroke::new(1.5, Color32::WHITE));
        if !self.strip.back_net.as_ref().is_some_and(|(r, a, _)| *r == sch.rev && *a == h && sch.settled()) {
            self.strip.back_net = Some((sch.rev, h, net_at(&sch.sch, l, h)));
        }
        let net = self.strip.back_net.as_ref().and_then(|x| x.2.clone());
        let here: Vec<String> = used
            .iter()
            .filter(|(a, _)| *a == h)
            .map(|(_, who)| match who.split_once('.') {
                Some((r, pin)) => i18n::trf!("{} の {} 番ピン", r, pin),
                None => i18n::tr("表の線の端").to_string(),
            })
            .collect();
        let mut tip = hole_name(h);
        if !here.is_empty() {
            tip = format!("{tip}: {}", here.join("、"));
        }
        if let Some(n) = &net {
            tip = format!("{tip}\n{}", i18n::trf!("ネット {} (つながる穴 {} 個)", n, joined.len()));
        }
        response.clone().on_hover_text_at_pointer(tip);
        if response.clicked() && matches!(self.strip.tool, StripTool::Meter | StripTool::Scope) {
            self.strip_put_probe(h);
        } else if response.clicked()
            && self.strip.tool == StripTool::Move
            && let Some(p) = l.parts.iter().find(|p| p.leads.iter().any(|(_, a)| *a == h))
        {
            self.picked = if self.picked.as_deref() == Some(p.refdes.as_str()) { None } else { Some(p.refdes.clone()) };
        }
    }

    /// The copper edited from below (`strip_back`): the bare wire tool draws a bare wire from the hole clicked to the next one on its
    /// row or column and a right click takes the hand-drawn wires over that hole away (perfboard); the cut tool cuts a strip there
    /// or joins it again (stripboard); with the move tool a click picks a bare wire and Delete takes it away. `to` and `hole_at`
    /// are the copper side's (left and right swapped).
    #[allow(clippy::too_many_arguments)]
    fn strip_back_edit(&mut self, sch: &mut SchEditor, l: &StripLayout, response: &egui::Response, painter: &egui::Painter, to: &dyn Fn(At) -> Pos2, hole_at: &dyn Fn(Pos2) -> Option<At>, pitch: f32) {
        let tool = self.strip.tool;
        let perf = self.kind == BoardKind::Perfboard;
        // the first end of a wire on this side being drawn
        if tool == StripTool::Link
            && let Some(a) = self.strip.link_start
        {
            painter.circle_stroke(to(a), pitch * 0.35, Stroke::new(2.0, PICK));
            if let Some(h) = response.hover_pos().and_then(hole_at) {
                painter.line_segment([to(a), to(h)], Stroke::new(pitch * 0.14, PICK.gamma_multiply(0.7)));
            }
        }
        // the first end of a bare wire being drawn, and the wire it would draw while the pointer is on its row or column
        if tool == StripTool::Bare
            && let Some(a) = self.strip.link_start
        {
            painter.circle_stroke(to(a), pitch * 0.35, Stroke::new(2.0, PICK));
            if let Some(h) = response.hover_pos().and_then(hole_at)
                && h != a
            {
                bare_preview(painter, with_bare(l, a, h).is_ok(), to(a), to(h), pitch);
            }
        }
        let mut edit: Option<StripLayout> = None;
        // a chip on this side (on the copper, across two pads) dragged by one of its ends with the move tool: it moves here, where it
        // is seen and soldered (the parts on top are moved on the parts' side). `hole_at` gives the layout's holes, so the move is
        // the layout's own (left and right come out right on the board).
        if tool == StripTool::Move
            && response.drag_started_by(egui::PointerButton::Primary)
            && let Some(h) = response.ctx.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos()).and_then(hole_at)
            && let Some(p) = l.parts.iter().find(|p| matches!(p.mount, Mount::Back { .. }) && p.leads.iter().any(|(_, a)| *a == h))
        {
            self.picked = Some(p.refdes.clone());
            self.strip.drag = Some(StripDrag::Part { refdes: p.refdes.clone(), from: h });
        }
        if let Some(StripDrag::Part { refdes, from }) = self.strip.drag.clone() {
            let now = response.interact_pointer_pos().or(response.ctx.pointer_latest_pos()).and_then(hole_at);
            let moved = now.and_then(|h| part_moved(l, &refdes, h.0 as i32 - from.0 as i32, h.1 as i32 - from.1 as i32));
            // where it would go, until let go
            if let Some(p) = moved.as_ref().and_then(|m| m.parts.iter().find(|p| p.refdes == refdes)) {
                let pts: Vec<Pos2> = p.leads.iter().map(|(_, a)| to(*a)).collect();
                painter.rect_stroke(Rect::from_points(&pts).expand(pitch * 0.45), 3.0, Stroke::new(2.0, PICK), egui::StrokeKind::Outside);
            }
            if response.drag_stopped() || !response.ctx.input(|i| i.pointer.any_down()) {
                self.strip.drag = None;
                if let Some(m) = moved.filter(|m| m.parts != l.parts) {
                    edit = Some(if perf { sections_followed(&sch.sch, l, m) } else { m });
                    sch.status = i18n::trf!("裏のチップ {} を動かしました (元に戻すで戻せます)", refdes);
                }
            }
        }
        if response.clicked()
            && let Some(p) = response.interact_pointer_pos()
            && let Some(h) = hole_at(p)
        {
            match tool {
                StripTool::Bare if perf => match self.strip.link_start.take() {
                    None => self.strip.link_start = Some(h),
                    Some(a) if a == h => {}
                    Some(a) => match with_bare(l, a, h) {
                        Ok(m) => edit = Some(m),
                        Err(why) => {
                            self.strip.link_start = Some(a);
                            sch.status = i18n::tr(why).to_string();
                        }
                    },
                },
                StripTool::Cut if !perf => edit = Some(cut_toggled(l, h)),
                // an insulated wire on the copper side
                StripTool::Link => match self.strip.link_start.take() {
                    None => self.strip.link_start = Some(h),
                    Some(a) if a == h => {}
                    Some(a) => match with_wire(&sch.sch, l, a, h, true, false) {
                        Ok(m) => edit = Some(m),
                        Err(why) => {
                            self.strip.link_start = Some(a);
                            sch.status = i18n::tr(why).to_string();
                        }
                    },
                },
                StripTool::Move if perf => {
                    // the copper side's point in the layout's rows and columns (fractions), for the wire nearest it
                    let o = to((0, l.cols.saturating_sub(1)));
                    let v = (p - o) / pitch;
                    self.strip.picked_bare = bare_near(l, (v.y, l.cols.saturating_sub(1) as f32 - v.x), 0.3);
                }
                _ => {}
            }
        }
        if response.secondary_clicked() {
            self.strip_right_click(sch);
        }
        // the eraser from below: a wire on this side under the pointer first, lit red, gone with a click
        let back_link = |p: Pos2| {
            l.links.iter().position(|k| {
                let (a, b) = (to(k.a), to(k.b));
                let t = ((p - a).dot(b - a) / (b - a).length_sq().max(1.0)).clamp(0.0, 1.0);
                k.back && !self.strip.hidden.under && (a + (b - a) * t).distance(p) < pitch * 0.35
            })
        };
        let mut took_link = false;
        if tool == StripTool::Erase
            && let Some(k) = response.hover_pos().and_then(back_link)
        {
            took_link = true;
            painter.line_segment([to(l.links[k].a), to(l.links[k].b)], Stroke::new(pitch * 0.3, ERASE));
            if response.clicked() {
                edit = Some(without_link(l, k));
                sch.status = i18n::tr("裏の線を 1 本消しました (元に戻すで戻せます)").to_string();
            }
        }
        // then the bare wire drawn by hand nearest the pointer
        if tool == StripTool::Erase && perf && !took_link && !self.strip.hidden.bare {
            let o = to((0, l.cols.saturating_sub(1)));
            let near = |p: Pos2| {
                let v = (p - o) / pitch;
                bare_near(l, (v.y, l.cols.saturating_sub(1) as f32 - v.x), 0.35)
            };
            if let Some(k) = response.hover_pos().and_then(near) {
                let (a, b) = l.bare[k];
                painter.line_segment([to(a), to(b)], Stroke::new(pitch * 0.3, ERASE));
                if response.clicked() {
                    edit = Some(without_bare(l, k));
                    sch.status = i18n::tr("すずめっき線を 1 本消しました (元に戻すで戻せます)").to_string();
                }
            }
        }
        if response.hovered()
            && ui_key_delete(response)
            && let Some(k) = self.strip.picked_bare.take()
        {
            edit = Some(without_bare(l, k));
        }
        if let Some(m) = edit {
            self.strip_set(sch, Some(m));
        }
    }
}

/// Delete (or Backspace) pressed this frame.
fn ui_key_delete(response: &egui::Response) -> bool {
    response.ctx.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
}

impl BreadboardView {
    /// Asks where to save, and writes the parts' side and the copper side as two SVG files beside each other (`…_表.svg`, `…_裏.svg`).
    fn save_strip_print(&mut self, sch: &mut SchEditor, l: &StripLayout) {
        let perf = self.kind == BoardKind::Perfboard;
        let stem = sch.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "board".into());
        let name = format!("{stem}_{}", if perf { "perfboard" } else { "stripboard" });
        let Some(path) = rfd::FileDialog::new().add_filter("SVG画像", &["svg"]).set_file_name(format!("{name}.svg")).save_file() else { return };
        let base = path.with_extension("");
        let title = format!("{stem} — {}", if perf { "ユニバーサル基板" } else { "ストリップ基板" });
        let mut written = vec![];
        for (face, tag) in [(Face::Parts, "表"), (Face::Copper, "裏")] {
            let file = base.with_file_name(format!("{}_{tag}.svg", base.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()));
            if let Err(e) = std::fs::write(&file, strip_print_svg(&sch.sch, l, face, perf, &title)) {
                sch.status = format!("印刷用の図を保存できませんでした: {e}。保存先のフォルダに書き込めるか確認してください");
                return;
            }
            written.push(file.display().to_string());
        }
        sch.status = format!("印刷用の図を保存しました: {}", written.join("、"));
    }

    /// The presses and drags on the board: a change is drawn while dragging (`l` becomes it) and kept with the sheet when let go.
    fn strip_interact(&mut self, ui: &egui::Ui, response: &egui::Response, sch: &mut SchEditor, l: &mut StripLayout, origin: Pos2, pitch: f32) {
        let to = |a: At| origin + Vec2::new(a.1 as f32, a.0 as f32) * pitch;
        let hole_at = |p: Pos2| -> Option<At> {
            let v = (p - origin) / pitch;
            let (r, c) = (v.y.round(), v.x.round());
            (r >= 0.0 && c >= 0.0 && r < 2000.0 && c < 2000.0).then_some((r as u16, c as u16))
        };
        // for a drag: the nearest hole on the board, so a box can start (or reach) left of or above the board's first hole
        let hole_near = |p: Pos2| -> Option<At> {
            let v = (p - origin) / pitch;
            let (r, c) = (v.y.round().max(0.0), v.x.round().max(0.0));
            (r < 2000.0 && c < 2000.0).then_some((r as u16, c as u16))
        };
        let link_end_at = |l: &StripLayout, p: Pos2| l.links.iter().enumerate().filter(|(_, w)| !w.back).flat_map(|(k, w)| [(k, 0, w.a), (k, 1, w.b)]).find(|(_, _, h)| to(*h).distance(p) < pitch * 0.4).map(|(k, e, _)| (k, e));
        let part_at = |l: &StripLayout, p: Pos2| {
            l.parts
                .iter()
                .find(|x| {
                    let pts: Vec<Pos2> = x.leads.iter().map(|(_, a)| to(*a)).collect();
                    !pts.is_empty() && Rect::from_points(&pts).expand(pitch * 0.5).contains(p)
                })
                .map(|x| x.refdes.clone())
        };
        // a section's name above its frame (perfboard): dragged, the box goes there
        let perf = self.kind == BoardKind::Perfboard;
        let section_at = |l: &StripLayout, p: Pos2| {
            l.sections.iter().position(|(name, a, b)| {
                let r = Rect::from_two_pos(to(*a), to(*b)).expand(pitch * 0.45);
                let w = (name.chars().count() as f32 * pitch * 0.6 + pitch * 1.5).min(r.width());
                perf && Rect::from_min_max(r.left_top() - Vec2::new(0.0, pitch * 0.9), r.left_top() + Vec2::new(w, pitch * 0.2)).contains(p)
            })
        };
        let tool = self.strip.tool;
        // the left button (not with Alt: that moves the picture) drags what is under it, or draws a box; the right button (or Shift)
        // draws a box, the right one picking what it touches (as on the schematic)
        let (alt, shift) = ui.input(|i| (i.modifiers.alt, i.modifiers.shift));
        let left = response.drag_started_by(egui::PointerButton::Primary) && !alt;
        let right = response.drag_started_by(egui::PointerButton::Secondary);
        if tool == StripTool::Move
            && (left || right)
            // where the button went down (the drag starts a few points later)
            && let Some(p) = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos())
            && let Some(h) = hole_near(p)
        {
            self.strip.frozen = Some((origin, pitch));
            let under = if right || shift { None } else { part_at(l, p) };
            let lead = if self.lead_grips() { self.picked.as_ref().and_then(|r| l.parts.iter().find(|x| &x.refdes == r && leads_bend(x))).and_then(|x| (0..2).find(|k| to(x.leads[*k].1).distance(p) < pitch * 0.32).map(|k| (x.refdes.clone(), k))) } else { None };
            self.strip.drag = Some(if right || shift {
                StripDrag::Select { from: h, now: h, touching: right }
            } else if let Some((refdes, k)) = lead {
                StripDrag::Lead { refdes, k }
            } else if let Some((k, end)) = link_end_at(l, p) {
                self.strip.picked_link = Some(k);
                StripDrag::LinkEnd { k, end }
            } else if under.as_ref().is_some_and(|r| self.strip.chosen.contains(r)) {
                StripDrag::Block { from: h }
            } else if let Some(k) = section_at(l, p) {
                self.strip_unpick();
                StripDrag::Section { k, from: h, now: h }
            } else if let Some(r) = under {
                self.picked = Some(r.clone());
                self.strip_unpick();
                StripDrag::Part { refdes: r, from: h }
            } else {
                StripDrag::Select { from: h, now: h, touching: false }
            });
        }
        // the swap tool: a press on a part's pin (not a chip on the copper side, not an adapter's empty pad) takes the pin's net along
        if tool == StripTool::Swap
            && left
            && let Some(h) = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos()).and_then(hole_near)
            && let Some((p, pin)) = l.parts.iter().filter(|p| !matches!(p.mount, Mount::Back { .. })).find_map(|p| p.leads.iter().find(|x| x.1 == h).map(|x| (p, x.0.clone())))
            && !pin.starts_with(sch_core::mount::EMPTY_PAD)
        {
            self.strip.frozen = Some((origin, pitch));
            let net = net_at(&sch.sch, l, h).unwrap_or_else(|| i18n::tr("(つながり無し)").to_string());
            self.picked = Some(p.refdes.clone());
            self.strip.drag = Some(StripDrag::Pin { refdes: p.refdes.clone(), pin, from: h, net });
        }
        if let Some(d) = self.strip.drag.clone()
            && let Some(h) = response.interact_pointer_pos().or(ui.ctx().pointer_latest_pos()).and_then(hole_near)
        {
            let delta = |from: At| (h.0 as i32 - from.0 as i32, h.1 as i32 - from.1 as i32);
            let changed = match &d {
                StripDrag::Pin { refdes, pin, .. } => {
                    // let go on another pin of the same part: the two nets trade places (schematic and board)
                    let target = l.parts.iter().find(|p| &p.refdes == refdes).and_then(|p| p.leads.iter().find(|x| x.1 == h)).map(|x| x.0.clone());
                    if response.drag_stopped()
                        && let Some(other) = target.filter(|o| o != pin)
                    {
                        match sch_core::strip_edit::pins_swapped(&sch.sch, l, refdes, pin, &other) {
                            Ok((s, m)) => {
                                sch.sch = s;
                                sch.status = i18n::trf!("{} のピン {} と {} のネットを入れ替えました (回路図も)。2 本のピンの線は消したので、つなぐ線を見て引き直してください。基板は Ctrl+Z、回路図は回路図のタブの元に戻すで戻せます", refdes, pin, other);
                                self.strip_set(sch, Some(m.clone()));
                                *l = m;
                            }
                            Err(e) => sch.status = i18n::tr_dyn(&e).to_string(),
                        }
                    }
                    None
                }
                StripDrag::LinkEnd { k, end } => Some(link_end_moved(&sch.sch, l, *k, *end, h)),
                StripDrag::Lead { refdes, k } => match lead_moved(l, refdes, *k, h) {
                    Ok(m) => {
                        if let Some(p) = m.parts.iter().find(|p| &p.refdes == refdes) {
                            let (a, b) = (p.leads[0].1, p.leads[1].1);
                            sch.status = i18n::trf!("{} の足: {} と {} ({:.1} mm)", refdes, hole_name(a), hole_name(b), lead_span_mm(a, b));
                        }
                        Some(m)
                    }
                    Err(e) => {
                        sch.status = i18n::tr_dyn(e).to_string();
                        None
                    }
                },
                StripDrag::Part { refdes, from } => {
                    let (dr, dc) = delta(*from);
                    part_moved(l, refdes, dr, dc)
                }
                StripDrag::Block { from } => {
                    let (dr, dc) = delta(*from);
                    picked_moved(l, &self.strip.chosen, &self.strip.chosen_areas, dr, dc)
                }
                StripDrag::Select { from, touching, .. } => {
                    let (from, touching) = (*from, *touching);
                    self.strip.drag = Some(StripDrag::Select { from, now: h, touching });
                    if response.drag_stopped() {
                        let parts = if touching { parts_touching_box(l, from, h) } else { parts_in_box(l, from, h) };
                        let n = parts.len();
                        self.strip_pick(parts, Some((from, h)), shift);
                        sch.status = i18n::trf!("{} 個を選択 ({})", n, if touching { i18n::tr("触れた物を含む範囲") } else { i18n::tr("完全に囲んだ範囲") });
                    }
                    None
                }
                StripDrag::Section { k, from, .. } => {
                    self.strip.drag = Some(StripDrag::Section { k: *k, from: *from, now: h });
                    if response.drag_stopped() && h != *from {
                        self.strip_put_box(sch, l, *k, *from, h);
                    }
                    None
                }
            };
            if let Some(m) = changed {
                // the sections' boxes follow their parts (perfboard)
                let m = if perf { sections_followed(&sch.sch, l, m) } else { m };
                if response.drag_stopped() && m != *l {
                    if let StripDrag::Block { from } = d {
                        let (dr, dc) = delta(from);
                        let moved = |a: At| ((a.0 as i32 + dr).max(0) as u16, (a.1 as i32 + dc).max(0) as u16);
                        self.strip.chosen_areas = self.strip.chosen_areas.iter().map(|(a, b)| (moved(*a), moved(*b))).collect();
                    }
                    self.strip_set(sch, Some(m.clone()));
                }
                *l = m;
            }
        }
        if response.drag_stopped() || !ui.input(|i| i.pointer.any_down()) {
            self.strip.drag = None;
            self.strip.frozen = None;
        }
        // clicks
        if tool == StripTool::Erase
            && response.clicked()
            && let Some(w) = response.interact_pointer_pos().and_then(|p| erase_target(l, &self.strip.hidden, p, origin, pitch))
        {
            let (m, said) = match w {
                Wire::Link(k) => (without_link(l, k), i18n::tr("表の線を 1 本消しました (元に戻すで戻せます)")),
                Wire::Bare(k) => (without_bare(l, k), i18n::tr("すずめっき線を 1 本消しました (元に戻すで戻せます)")),
            };
            sch.status = said.to_string();
            self.strip.picked_link = None;
            self.strip.picked_bare = None;
            self.strip_set(sch, Some(m.clone()));
            *l = m;
        }
        if response.clicked()
            && let Some(p) = response.interact_pointer_pos()
            && let Some(h) = hole_at(p)
        {
            match tool {
                StripTool::Erase | StripTool::Swap => {}
                StripTool::Move => {
                    self.strip.picked_link = link_end_at(l, p).map(|(k, _)| k).or_else(|| {
                        // a click on a link's middle picks it too
                        l.links.iter().enumerate().position(|(_, k)| {
                            let (a, b) = (to(k.a), to(k.b));
                            let t = ((p - a).dot(b - a) / (b - a).length_sq().max(1.0)).clamp(0.0, 1.0);
                            !k.back && (a + (b - a) * t).distance(p) < pitch * 0.3
                        })
                    });
                    // a bare wire on the copper side under the pointer (when no link is), picked to take away with Delete
                    let v = (p - origin) / pitch;
                    self.strip.picked_bare = if self.strip.picked_link.is_none() && part_at(l, p).is_none() { bare_near(l, (v.y, v.x), 0.3) } else { None };
                    // (with Shift the part wins over a wire end on its lead: Shift picks parts)
                    let under = if self.strip.picked_link.is_some() && !shift { None } else { part_at(l, p) };
                    if shift && let Some(r) = under {
                        self.strip.picked_link = None;
                        // Shift + click adds the part to what is picked, or takes it out
                        let mut now = self.strip_picked_parts();
                        if let Some(k) = now.iter().position(|x| *x == r) {
                            now.remove(k);
                        } else {
                            now.push(r);
                        }
                        let areas = std::mem::take(&mut self.strip.chosen_areas);
                        self.strip_pick(now, None, false);
                        self.strip.chosen_areas = areas;
                    } else {
                        self.picked = under;
                        self.strip_unpick();
                    }
                }
                StripTool::Link => match self.strip.link_start.take() {
                    None => self.strip.link_start = Some(h),
                    Some(a) if a != h => {
                        let m = with_link(&sch.sch, l, a, h);
                        self.strip_set(sch, Some(m.clone()));
                        *l = m;
                    }
                    Some(_) => {}
                },
                StripTool::Cut => {
                    let m = cut_toggled(l, h);
                    self.strip_set(sch, Some(m.clone()));
                    *l = m;
                }
                StripTool::Meter | StripTool::Scope => self.strip_put_probe(h),
                StripTool::Bare => match self.strip.link_start.take() {
                    None => self.strip.link_start = Some(h),
                    Some(a) if a == h => {}
                    Some(a) => match with_wire(&sch.sch, l, a, h, false, true) {
                        Ok(m) => {
                            self.strip_set(sch, Some(m.clone()));
                            *l = m;
                        }
                        Err(why) => {
                            self.strip.link_start = Some(a);
                            sch.status = i18n::tr(why).to_string();
                        }
                    },
                },
            }
        }
        if response.secondary_clicked() {
            self.strip_right_click(sch);
        }
        // W: the link tool (the schematic's and the board's wire key)
        if response.hovered() && !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::W) && i.modifiers.is_none()) {
            self.strip.tool = StripTool::Link;
            self.strip.link_start = None;
        }
        // keys: R turns the box (half a turn) or else the picked part, Delete takes the picked link away, Esc lets go
        if response.hovered() {
            if tool == StripTool::Move
                && ui.input(|i| i.key_pressed(egui::Key::R))
                && self.strip.chosen.len() >= 2
                && let Some(m) = picked_turned(l, &self.strip.chosen, &self.strip.chosen_areas)
            {
                // the boxes drawn are not where the parts are now
                self.strip.chosen_areas.clear();
                let m = if self.kind == BoardKind::Perfboard { sections_followed(&sch.sch, l, m) } else { m };
                self.strip_set(sch, Some(m.clone()));
                *l = m;
            } else if tool == StripTool::Move
                && ui.input(|i| i.key_pressed(egui::Key::R))
                && let Some(r) = self.picked.clone()
            {
                match part_turned(l, &r) {
                    Some(m) => {
                        let m = if self.kind == BoardKind::Perfboard { sections_followed(&sch.sch, l, m) } else { m };
                        self.strip_set(sch, Some(m.clone()));
                        *l = m;
                    }
                    None => sch.status = format!("{r} は、ここでは回せません (基板の上か左にはみ出す向き)"),
                }
            }
            if tool == StripTool::Move
                && self.kind == BoardKind::Perfboard
                && ui.input(|i| i.key_pressed(egui::Key::L))
                && let Some(r) = self.picked.clone().filter(|r| l.parts.iter().any(|p| &p.refdes == r))
            {
                self.strip_lock_toggle(sch, l, &r);
            }
            // Delete: the picked link, else the picked bare wire, else the wires wholly inside the boxes drawn to pick
            if ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)) {
                let m = if let Some(k) = self.strip.picked_link.take() {
                    Some(without_link(l, k))
                } else if let Some(k) = self.strip.picked_bare.take() {
                    Some(without_bare(l, k))
                } else if !self.strip.chosen_areas.is_empty() {
                    let m = wires_in_boxes_removed(l, &self.strip.chosen_areas);
                    if m.is_none() {
                        sch.status = i18n::tr("囲んだ範囲に、消せる線 (表の線・裏のすずめっき線) がありません").to_string();
                    }
                    m
                } else {
                    None
                };
                if let Some(m) = m {
                    let n = l.links.len() + l.bare.len() - (m.links.len() + m.bare.len());
                    sch.status = i18n::trf!("線を {} 本消しました (元に戻すで戻せます)", n);
                    self.strip_set(sch, Some(m.clone()));
                    *l = m;
                }
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.strip.link_start = None;
            self.strip_unpick();
            if self.strip.tool != StripTool::Move {
                self.strip.tool = StripTool::Move;
                sch.status = i18n::tr("選択に戻りました").to_string();
            }
        }
        // Ctrl+Z undoes a hand edit, Ctrl+Y (or Ctrl+Shift+Z) redoes it; the layout shown follows next frame
        if !ui.ctx().egui_wants_keyboard_input() && self.strip.drag.is_none() {
            let (cmd, shift, z, y) = ui.input(|i| (i.modifiers.command, i.modifiers.shift, i.key_pressed(egui::Key::Z), i.key_pressed(egui::Key::Y)));
            if cmd && (z || y) {
                self.strip_undo(sch, z && !shift);
                ui.ctx().request_repaint();
            }
        }
    }
}

/// A padlock (a locked part, a section's box put by hand) centred at `at`, about `size` high.
fn padlock(painter: &egui::Painter, at: Pos2, size: f32) {
    let s = size.clamp(7.0, 16.0);
    painter.circle_stroke(at + Vec2::new(0.0, -s * 0.15), s * 0.42, Stroke::new((s * 0.22).max(1.2), LOCK));
    painter.rect_filled(Rect::from_center_size(at + Vec2::new(0.0, s * 0.35), Vec2::new(s * 1.1, s * 0.8)), 1.5, LOCK);
}

/// A section's box (corners `a`, `b`) dragged from hole `from` to `now`: its corners there, the top-left kept on the board.
fn box_moved(a: At, b: At, from: At, now: At) -> (At, At) {
    let top = ((a.0 as i32 + now.0 as i32 - from.0 as i32).max(0) as u16, (a.1 as i32 + now.1 as i32 - from.1 as i32).max(0) as u16);
    (top, (b.0 - a.0 + top.0, b.1 - a.1 + top.1))
}

/// A board sold as it is: its real edge and its mounting holes (`at`: where a row and a column, whole or not, are on the screen).
fn stock_board(painter: &egui::Painter, s: Stock, at: &dyn Fn(f32, f32) -> Pos2, pitch: f32) {
    let ((mx, my), (cols, rows)) = (s.margin(), s.holes());
    let edge = Rect::from_two_pos(at(-my, -mx), at((rows - 1) as f32 + my, (cols - 1) as f32 + mx));
    painter.rect(edge, 2.0, BOARD, Stroke::new(1.5, Color32::from_gray(150)), egui::StrokeKind::Inside);
    for (r, c) in s.mounts() {
        painter.circle(at(r, c), pitch * 1.6 / 2.54, crate::canvas_theme::col(crate::canvas_theme::Role::Bg), Stroke::new(1.0, Color32::from_gray(150)));
    }
}

/// The colour of the wire the eraser would take away.
const ERASE: Color32 = Color32::from_rgb(235, 70, 60);

/// The bare wire about to be drawn from `a` to `h` (`pa`, `ph` on the screen): as it will be when it can be drawn, a thin red line
/// when not (not on a row, a column or 45 degrees, or crossing a slanting wire between the holes).
/// The tinned wire being drawn from `pa` to `ph`: blue where it may go (`ok`), a thin red line where not.
fn bare_preview(painter: &egui::Painter, ok: bool, pa: Pos2, ph: Pos2, pitch: f32) {
    if ok {
        painter.line_segment([pa, ph], Stroke::new(pitch * 0.18, PICK.gamma_multiply(0.7)));
    } else {
        painter.line_segment([pa, ph], Stroke::new(1.5, ERASE.gamma_multiply(0.8)));
    }
}

/// A wire the eraser can take away: a link (on the side looked at), or a bare wire drawn by hand.
#[derive(Clone, Copy)]
enum Wire {
    Link(usize),
    Bare(usize),
}

/// The wire under the point `p` of the parts' side (the board drawn from `origin`, `pitch` a hole): a link along it (within a
/// third of a hole), else a bare wire drawn by hand.
fn erase_target(l: &StripLayout, hidden: &StripHidden, p: Pos2, origin: Pos2, pitch: f32) -> Option<Wire> {
    let to = |a: At| origin + Vec2::new(a.1 as f32, a.0 as f32) * pitch;
    let link = l.links.iter().position(|k| {
        let (a, b) = (to(k.a), to(k.b));
        let t = ((p - a).dot(b - a) / (b - a).length_sq().max(1.0)).clamp(0.0, 1.0);
        !k.back && !hidden.link(k) && (a + (b - a) * t).distance(p) < pitch * 0.35
    });
    let v = (p - origin) / pitch;
    link.map(Wire::Link).or_else(|| bare_near(l, (v.y, v.x), 0.35).filter(|_| !hidden.bare).map(Wire::Bare))
}

#[cfg(test)]
mod layer_tests {
    use super::*;
    use sch_core::stripboard::Link;

    #[test]
    fn a_hidden_wire_is_not_taken_by_the_eraser() {
        let mut l = StripLayout { rows: 5, cols: 10, perf: true, ..Default::default() };
        l.links.push(Link::new((1, 1), (1, 8), "N1"));
        l.bare.push(((3, 1), (3, 8)));
        let (origin, pitch) = (Pos2::ZERO, 10.0);
        let on_link = Pos2::new(45.0, 10.0);
        let on_bare = Pos2::new(45.0, 30.0);
        let shown = StripHidden::default();
        assert!(matches!(erase_target(&l, &shown, on_link, origin, pitch), Some(Wire::Link(0))));
        assert!(matches!(erase_target(&l, &shown, on_bare, origin, pitch), Some(Wire::Bare(0))));
        let hidden = StripHidden { top: true, bare: true, ..Default::default() };
        assert!(erase_target(&l, &hidden, on_link, origin, pitch).is_none());
        assert!(erase_target(&l, &hidden, on_bare, origin, pitch).is_none());
        // the kind decides: a tinned wire on top follows "表のすずめっき線", one on the copper side "裏の被覆線"
        let tinned = Link { tinned: true, ..Link::new((0, 0), (0, 1), "N") };
        let under = Link { back: true, ..Link::new((0, 0), (0, 1), "N") };
        assert!(!StripHidden { top: true, ..Default::default() }.link(&tinned));
        assert!(StripHidden { tinned: true, ..Default::default() }.link(&tinned));
        assert!(StripHidden { under: true, ..Default::default() }.link(&under));
    }
}
