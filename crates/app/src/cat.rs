//! The cat at the bottom right: the author's own grey long-haired cat (a bit of fun) that says what to do next. Clicked, it offers the
//! guide ("何を作る?", `guide.rs`), the next check of the guide, and the glossary. In "talk" mode it also speaks up by itself at a
//! few moments: the first start, a tab opened for the first time, the board tab before anything was simulated, an analysis of the
//! guide done (what comes next), a new sheet left empty for a minute. One remark at a time, in a small bubble that never stops the
//! work; each can be told "もう言わない", and the cat can be told to speak only when clicked, or to go away (right click, or the
//! settings). Its words are plain; only its greetings sound like a cat.

use super::*;
use std::time::Duration;

/// The modes: (key in the settings, name, what it does).
pub const MODES: [(&str, &str, &str); 3] = [
    ("talk", "自分から話す", "区切り (初めてのタブ・解析が済んだとき・空のまま 1 分) に、次にやることを吹き出しで知らせます。押すと案内も出します"),
    ("click", "押したら話す", "ふだんは寝ています。話すことがあると耳が動き、押すと話します"),
    ("off", "いない", "猫を出しません (設定の「表示」から戻せます)"),
];

/// Seconds between two remarks the cat makes by itself.
const QUIET: f64 = 60.0;
/// Seconds a remark stays when nobody looks at it.
const STAY: f64 = 30.0;
/// Seconds of an empty new sheet (with the window in front) before the cat asks what is being made.
const EMPTY_ASK: f64 = 60.0;
/// The size of the cat (points).
const SIZE: f32 = 72.0;

/// What a button of the bubble does.
#[derive(Clone, Debug, PartialEq)]
pub enum CatAction {
    Guide,
    Open(&'static str),
    Glossary,
    Schematic,
}

/// A remark: its kind (for "もう言わない" and the one-time remarks), its text and its buttons.
#[derive(Clone, Debug)]
pub struct Remark {
    pub kind: &'static str,
    pub text: String,
    pub buttons: Vec<(String, CatAction)>,
}

/// The cat's state.
#[derive(Default)]
pub struct Cat {
    /// The remark in the bubble (shown), or kept for a click ("押したら話す"), and when it came (UI seconds).
    bubble: Option<(Remark, f64)>,
    /// A remark is waiting for a click (the ears move).
    waiting: bool,
    /// The menu of a click is open.
    menu: bool,
    /// Where the cat was dragged to, from its place at the bottom right.
    offset: egui::Vec2,
    last_spoke: f64,
    /// Until when it wags its tail (an analysis just finished).
    happy_until: f64,
    // what it watches
    last_mode: Option<Mode>,
    last_done: Option<Vec<&'static str>>,
    empty_for: f64,
    empty_asked: bool,
    /// Where the bubble was last frame (it stays while the pointer is on it).
    bubble_rect: Option<egui::Rect>,
    /// The menu of a click opened from the command line (`--cat-menu`, for screenshots).
    pub open_menu: bool,
    /// The sheet of frames, loaded on first use.
    sheet: Option<egui::TextureHandle>,
    /// When the cat began to fall asleep (the yawn plays from here).
    sleep_since: Option<f64>,
}

/// The cat's frames: drawn with an image generator from a photo of the author's cat (a GIF, yawning and
/// falling asleep), edges softened and packed 8 to a row, 256 px each.
/// 0 sits, 3 blinks, 0..=17 sit, blink and yawn, 18..=23 curled up asleep.
const SHEET: &[u8] = include_bytes!("../assets/cat_frames.png");
const COLS: usize = 8;
const ROWS: usize = 3;
/// Seconds per frame of the yawn, and per frame of the sleeping loop.
const STEP: f64 = 0.12;
const SLEEP_STEP: f64 = 0.4;
const FALL_ASLEEP: usize = 18;

/// The frame to show: awake (blinking every 4.3 s), or yawning and then asleep since `sleep_since`.
fn frame(now: f64, sleep_since: Option<f64>) -> usize {
    match sleep_since {
        None if now % 4.3 < 0.15 => 3,
        None => 0,
        Some(t0) => {
            let k = ((now - t0).max(0.0) / STEP) as usize;
            if k < FALL_ASLEEP {
                k
            } else {
                let looped = ((now - t0 - FALL_ASLEEP as f64 * STEP) / SLEEP_STEP) as usize;
                FALL_ASLEEP + looped % (COLS * ROWS - FALL_ASLEEP)
            }
        }
    }
}

impl Cat {
    fn sheet(&mut self, ctx: &egui::Context) -> egui::TextureHandle {
        self.sheet
            .get_or_insert_with(|| {
                let img = image::load_from_memory_with_format(SHEET, image::ImageFormat::Png).expect("the bundled cat frames are a PNG").to_rgba8();
                let size = [img.width() as usize, img.height() as usize];
                ctx.load_texture("cat", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)
            })
            .clone()
    }
}

/// The checks the cat watches for "done": the guide's, or the three basic analyses when nothing is picked.
fn watched(guide: &crate::guide::GuideWindow) -> Vec<&'static str> {
    let list: Vec<&'static str> = crate::guide::checklist(&guide.picked).into_iter().map(|c| c.0).collect();
    if list.is_empty() { vec!["dc", "tran", "ac"] } else { list }
}

impl App {
    fn cat_mode(&self) -> &str {
        self.prefs.cat.as_str()
    }

    /// Saves the cat's part of the settings (the rest of the file stays as it is).
    fn save_cat_prefs(&mut self) {
        // a screenshot run must not change the user's settings (the greeting would be marked as made)
        if self.auto_shot.is_some() || cfg!(test) {
            return;
        }
        let file = prefs::Prefs::default_file();
        let p = prefs::Prefs { cat: self.prefs.cat.clone(), cat_muted: self.prefs.cat_muted.clone(), cat_seen: self.prefs.cat_seen.clone(), ..prefs::Prefs::load(&file) };
        if let Err(e) = p.save(&file) {
            self.sch.status = e;
        }
    }

    /// A remark the cat would make by itself: shown in "talk" mode, kept for a click in "click" mode; not when it was told
    /// "もう言わない", when a one-time remark (`once`) was made before, or too soon after the last one (unless `now_ok`).
    fn cat_say(&mut self, r: Remark, now: f64, once: bool, now_ok: bool) -> bool {
        if self.cat_mode() == "off" || self.prefs.cat_muted.iter().any(|m| m == r.kind) || (once && self.prefs.cat_seen.iter().any(|m| m == r.kind)) {
            return false;
        }
        if !now_ok && now - self.cat.last_spoke < QUIET {
            return false;
        }
        if once {
            self.prefs.cat_seen.push(r.kind.to_string());
            self.save_cat_prefs();
        }
        self.cat.last_spoke = now;
        self.cat.menu = false;
        self.cat.waiting = self.cat_mode() == "click";
        self.cat.bubble = Some((r, now));
        true
    }

    /// Looks at what happened this frame and speaks up if there is something to say.
    fn cat_watch(&mut self, ctx: &egui::Context, now: f64) {
        // a tab opened
        let mode = self.mode;
        let came = self.cat.last_mode.replace(mode).filter(|m| *m != mode).map(|_| mode);
        let first_frame = self.cat.last_done.is_none();
        if let Some(m) = came {
            let parts = self.sch.sch.components.iter().filter(|c| !c.kind.is_power_symbol()).count();
            let untested = !["dc", "tran", "ac"].iter().any(|k| self.sch.check_done(k));
            if m == Mode::Board && untested && parts >= 3 {
                self.cat_say(
                    Remark {
                        kind: "board_untested",
                        text: i18n::tr("まだ一度も解析していません。基板にする前に、回路が思ったとおりに動くか、DC 動作点で電圧を見ておくと安心です").into(),
                        buttons: vec![(i18n::tr("回路図で DC を開く").into(), CatAction::Open("dc"))],
                    },
                    now,
                    false,
                    true,
                );
            } else {
                let (kind, text) = match m {
                    Mode::Proto => ("tab_proto", "試作のタブです。回路図の部品をブレッドボードやユニバーサル基板に並べて、組む前に配置と配線を確かめます"),
                    Mode::Board => ("tab_board", "基板のタブです。部品を並べて配線し、DRC で点検してから、ガーバーを出して発注します"),
                    Mode::Bench => ("tab_bench", "実機のタブです。届いた基板の組み立て・最初の電源投入・測定・修理を、手順に沿って進めます"),
                    Mode::Schematic => ("", ""),
                };
                if !kind.is_empty() {
                    self.cat_say(Remark { kind, text: i18n::tr(text).into(), buttons: vec![] }, now, true, true);
                }
            }
        }
        // an analysis done: wag, and say what comes next
        let watch = watched(&self.guide);
        let done: Vec<&'static str> = watch.iter().copied().filter(|k| self.sch.check_done(k)).collect();
        let before = self.cat.last_done.replace(done.clone()).unwrap_or_else(|| done.clone());
        if !first_frame && let Some(k) = done.iter().find(|k| !before.contains(k)) {
            self.cat.happy_until = now + 3.0;
            let title = crate::guide::check_title(k);
            if self.guide.picked.is_empty() {
                self.cat_say(
                    Remark {
                        kind: "ask_make",
                        text: i18n::trf!("「{}」が済みました。何を作っているかを選ぶと、次に確かめることを順に出します", title).to_string(),
                        buttons: vec![(i18n::tr("何を作る?").into(), CatAction::Guide)],
                    },
                    now,
                    true,
                    true,
                );
            } else if let Some((next, why)) = self.guide.next_check(&self.sch) {
                self.cat_say(
                    Remark {
                        kind: "next",
                        text: i18n::trf!("「{}」が済みました。次は「{}」: {}", title, crate::guide::check_title(next), i18n::tr(why)).to_string(),
                        buttons: vec![(i18n::tr("開く").into(), CatAction::Open(next)), (i18n::tr("案内を見る").into(), CatAction::Guide)],
                    },
                    now,
                    false,
                    true,
                );
            } else {
                self.cat_say(
                    Remark { kind: "all_done", text: i18n::tr("案内の確かめる順が、全部済みました。基板のタブへ進めます").into(), buttons: vec![(i18n::tr("案内を見る").into(), CatAction::Guide)] },
                    now,
                    false,
                    true,
                );
            }
        }
        // a new sheet left empty (the time counts only with the window in front)
        let empty = self.mode == Mode::Schematic && self.sch.sch.components.is_empty() && !self.sch.in_lesson();
        if empty && ctx.input(|i| i.focused) {
            self.cat.empty_for += ctx.input(|i| i.stable_dt).min(0.5) as f64;
        } else if !empty {
            self.cat.empty_for = 0.0;
        }
        if empty && !self.cat.empty_asked && self.cat.empty_for > EMPTY_ASK {
            self.cat.empty_asked = true;
            self.cat_say(
                Remark {
                    kind: "empty",
                    text: i18n::tr("何を作りますか? 選ぶと、確かめる解析の順と、関連のレッスンを出します").into(),
                    buttons: vec![(i18n::tr("何を作る?").into(), CatAction::Guide)],
                },
                now,
                false,
                false,
            );
        }
        if empty {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    /// The cat and its bubble (every frame).
    pub(super) fn cat_frame(&mut self, ctx: &egui::Context) {
        if self.cat_mode() == "off" {
            return;
        }
        let now = ctx.input(|i| i.time);
        if self.welcome {
            return;
        }
        // the first start: introduce itself
        self.cat_say(
            Remark {
                kind: "hello",
                text: i18n::tr("にゃ。右下の猫です。押すと「何を作る?」の案内と、次にやることを出します。右クリックで、話しかけない・いなくなる、を選べます").into(),
                buttons: vec![(i18n::tr("何を作る?").into(), CatAction::Guide)],
            },
            now,
            true,
            true,
        );
        self.cat_watch(ctx, now);
        if std::mem::take(&mut self.cat.open_menu) {
            self.cat.menu = true;
            self.cat.bubble = None;
        }
        let screen = ctx.content_rect();
        let home = egui::pos2(screen.max.x - SIZE - 16.0, screen.max.y - SIZE - 64.0);
        let pos = home + self.cat.offset;
        let mut clicked = false;
        let area = egui::Area::new(egui::Id::new("cat")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(SIZE, SIZE), egui::Sense::click_and_drag());
            let asleep = self.cat_mode() == "click" && !self.cat.menu && self.cat.bubble.as_ref().is_none_or(|_| self.cat.waiting);
            let ears = self.cat.waiting && (now * 2.0).fract() < 0.15;
            let wag = (now < self.cat.happy_until).then(|| (now * 9.0).sin() as f32);
            let sleeping = asleep && !self.cat.waiting;
            if sleeping != self.cat.sleep_since.is_some() {
                self.cat.sleep_since = sleeping.then_some(now);
            }
            let k = frame(now, self.cat.sleep_since);
            let tex = self.cat.sheet(ctx);
            let (cw, ch) = (1.0 / COLS as f32, 1.0 / ROWS as f32);
            let uv = egui::Rect::from_min_size(egui::pos2((k % COLS) as f32 * cw, (k / COLS) as f32 * ch), egui::vec2(cw, ch));
            // waiting: a small hop now and then; happy: a quick bounce
            let lift = if ears { 2.0 } else { wag.map_or(0.0, |w| w.abs() * 2.5) };
            ui.painter().image(tex.id(), rect.translate(egui::vec2(0.0, -lift)), uv, egui::Color32::WHITE);
            let yawning = self.cat.sleep_since.is_some_and(|t0| now - t0 < FALL_ASLEEP as f64 * STEP);
            let ms = if yawning || wag.is_some() || self.cat.waiting {
                50
            } else if sleeping {
                (SLEEP_STEP * 1000.0) as u64
            } else {
                150
            };
            ctx.request_repaint_after(Duration::from_millis(ms));
            if resp.dragged() {
                self.cat.offset += resp.drag_delta();
                self.cat.offset = self.cat.offset.clamp(egui::vec2(-screen.width() + SIZE + 40.0, -screen.height() + SIZE + 120.0), egui::vec2(0.0, 40.0));
            }
            clicked = resp.clicked();
            let resp = resp.on_hover_text(i18n::tr("猫です。押すと、何を作るかの案内と次にやることを出します。右クリックで話し方を変える・いなくする。ドラッグで動かせます"));
            resp.context_menu(|ui| {
                for (k, name, tip) in MODES {
                    if ui.selectable_label(self.prefs.cat == k, i18n::tr(name)).on_hover_text(i18n::tr(tip)).clicked() {
                        self.prefs.cat = k.to_string();
                        self.save_cat_prefs();
                        if k == "off" {
                            self.sch.status = i18n::tr("猫はいなくなりました。設定の「表示」の「猫」から戻せます").into();
                        }
                        ui.close();
                    }
                }
                if self.cat.offset != egui::Vec2::ZERO && ui.button(i18n::tr("右下に戻す")).clicked() {
                    self.cat.offset = egui::Vec2::ZERO;
                    ui.close();
                }
            });
        });
        if clicked {
            if self.cat.waiting {
                self.cat.waiting = false;
                if let Some(b) = &mut self.cat.bubble {
                    b.1 = now;
                }
            } else {
                self.cat.menu = !self.cat.menu;
                self.cat.bubble = None;
            }
        }
        let cat_rect = area.response.rect;
        let mut act: Option<CatAction> = None;
        let mut close = false;
        let mut mute: Option<&'static str> = None;
        let menu_remark = self.cat.menu.then(|| self.cat_menu_remark());
        let shown = match (&menu_remark, &self.cat.bubble) {
            (Some(r), _) => Some((r.clone(), false)),
            (None, Some((r, at))) if !self.cat.waiting => {
                if now - at > STAY && !self.cat.bubble_rect.is_some_and(|b| ctx.pointer_hover_pos().is_some_and(|p| b.contains(p))) {
                    close = true;
                }
                Some((r.clone(), true))
            }
            _ => None,
        };
        if let Some((r, can_mute)) = shown {
            let w = 300.0;
            let bubble_pos = egui::pos2((cat_rect.max.x - w).max(screen.min.x + 8.0), cat_rect.min.y - 8.0);
            let shown_area = egui::Area::new(egui::Id::new("cat_bubble")).order(egui::Order::Foreground).fixed_pos(bubble_pos).pivot(egui::Align2::LEFT_BOTTOM).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).corner_radius(10.0).inner_margin(10.0).show(ui, |ui| {
                    ui.set_width(w - 20.0);
                    ui.add(egui::Label::new(egui::RichText::new(&r.text)).wrap());
                    ui.horizontal_wrapped(|ui| {
                        for (label, a) in &r.buttons {
                            if ui.button(label).on_hover_text(i18n::tr("猫の案内のとおりに開きます")).clicked() {
                                act = Some(a.clone());
                            }
                        }
                        if ui.small_button("×").on_hover_text(i18n::tr("閉じます")).clicked() {
                            close = true;
                        }
                        if can_mute && ui.small_button(i18n::tr("もう言わない")).on_hover_text(i18n::tr("この話は、もう出しません (設定の「表示」の「猫」から戻せます)")).clicked() {
                            mute = Some(r.kind);
                        }
                    });
                });
            });
            self.cat.bubble_rect = Some(shown_area.response.rect);
        } else {
            self.cat.bubble_rect = None;
        }
        if let Some(k) = mute {
            self.prefs.cat_muted.push(k.to_string());
            self.save_cat_prefs();
            close = true;
        }
        if act.is_some() || close {
            self.cat.bubble = None;
            self.cat.menu = false;
            self.cat.waiting = false;
        }
        match act {
            Some(CatAction::Guide) => self.guide.show_for(&self.sch.sch),
            Some(CatAction::Open(k)) => {
                self.mode = Mode::Schematic;
                self.cat.last_mode = Some(Mode::Schematic);
                self.sch.open_check(k);
            }
            Some(CatAction::Glossary) => self.glossary.open = true,
            Some(CatAction::Schematic) => self.mode = Mode::Schematic,
            None => {}
        }
    }

    /// What a click says: a greeting, the next check of the guide (or the guide itself), the glossary.
    fn cat_menu_remark(&self) -> Remark {
        let mut buttons = vec![(i18n::tr("何を作る?").into(), CatAction::Guide)];
        let text = match self.guide.next_check(&self.sch) {
            Some((k, why)) => {
                buttons.insert(0, (i18n::trf!("次: {}", crate::guide::check_title(k)).to_string(), CatAction::Open(k)));
                i18n::trf!("にゃ。次は「{}」です: {}", crate::guide::check_title(k), i18n::tr(why)).to_string()
            }
            None if !self.guide.picked.is_empty() => i18n::tr("にゃ。案内の確かめる順は、全部済んでいます").into(),
            None => i18n::tr("にゃ。何を作っているかを選ぶと、確かめる順とレッスンを出します").into(),
        };
        buttons.push((i18n::tr("用語集").into(), CatAction::Glossary));
        if self.mode != Mode::Schematic {
            buttons.push((i18n::tr("回路図へ").into(), CatAction::Schematic));
        }
        Remark { kind: "menu", text, buttons }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remark(kind: &'static str) -> Remark {
        Remark { kind, text: "x".into(), buttons: vec![] }
    }

    /// Awake it sits and blinks; falling asleep it yawns once, then loops the curled-up frames. The sheet has every frame.
    #[test]
    fn the_frames_follow_the_cat() {
        assert_eq!(frame(1.0, None), 0);
        assert_eq!(frame(4.35, None), 3, "a blink");
        assert_eq!(frame(10.0, Some(10.0)), 0, "the yawn starts at the top");
        assert_eq!(frame(10.0 + 9.5 * STEP, Some(10.0)), 9);
        let asleep: Vec<usize> = (0..40).map(|i| frame(13.0 + i as f64 * 0.37, Some(10.0))).collect();
        assert!(asleep.iter().all(|&k| (FALL_ASLEEP..COLS * ROWS).contains(&k)), "{asleep:?}");
        assert!(asleep.iter().any(|&k| k != asleep[0]), "it breathes");
        let png = image::load_from_memory(SHEET).unwrap();
        assert_eq!((png.width() as usize, png.height() as usize), (COLS * 256, ROWS * 256));
    }

    /// The cat keeps quiet when told to, makes a one-time remark once, waits between remarks of its own, and in "click" mode keeps
    /// what it has to say for a click.
    #[test]
    fn the_cat_speaks_by_its_rules() {
        let mut app = App { auto_shot: Some(("x.png".into(), 1)), ..Default::default() };
        assert!(app.cat_say(remark("hello"), 0.0, true, true));
        assert!(!app.cat_say(remark("hello"), 100.0, true, true), "once");
        assert!(!app.cat_say(remark("empty"), 10.0, false, false), "too soon after the last");
        assert!(app.cat_say(remark("empty"), 10.0 + QUIET, false, false));
        app.prefs.cat_muted.push("next".into());
        assert!(!app.cat_say(remark("next"), 500.0, false, true), "told not to");
        app.prefs.cat = "click".into();
        assert!(app.cat_say(remark("board_untested"), 600.0, false, true));
        assert!(app.cat.waiting, "kept for a click");
        app.prefs.cat = "off".into();
        assert!(!app.cat_say(remark("all_done"), 700.0, false, true), "not there");
        // the menu tells the next check of the guide
        app.prefs.cat = "talk".into();
        app.guide.picked = vec!["filter"];
        let m = app.cat_menu_remark();
        assert!(m.text.starts_with("にゃ") && m.buttons[0].1 == CatAction::Open("ac"), "{m:?}");
    }
}
