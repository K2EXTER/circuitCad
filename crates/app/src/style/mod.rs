//! The look of the panels and windows from a style sheet (`assets/ui.css`, CSS-like: `sheet.rs`), changed while the app runs: the
//! file is looked at twice a second and read again when it changes, and the next frame is drawn with it. Nothing is rebuilt.
//!
//! - The tokens (`:root { accent: …; row-gap: …; }`) are the whole screen's: egui's spacing, corners and colours (`theme::apply`) and
//!   the meaning colours (`theme::error()` …). A token the sheet does not give keeps the value written in `theme.rs`.
//! - The rules for elements (`button.primary { … }`) apply inside the scopes the code marks (`dom.rs`): the panels, the shared
//!   widgets of `widgets.rs`. The marks are tags on egui's own `Ui` stack, so a scope knows its ancestors and a selector can name
//!   them (`panel#schematic button`).
//! - The inspector (`inspect.rs`, F12) shows what applies to the widget clicked and writes a changed value back into the file.
//!
//! The sheet in the exe is the one of the build (`include_str!`). The file read live: `--style FILE`, else the source's
//! `crates/app/assets/ui.css` when it is there (a developer's checkout), else `ui.css` in the app data folder when the inspector made one.

pub mod aids;
pub mod dom;
pub mod inspect;
pub mod sheet;
pub mod text;

use eframe::egui::{self, Color32};
use sheet::Sheet;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Instant, SystemTime};

/// The sheet built into the exe.
pub const BUILT_IN: &str = include_str!("../../assets/ui.css");

/// The sheet in use and its tokens for the theme in use.
struct State {
    sheet: Arc<Sheet>,
    tokens: Arc<HashMap<String, String>>,
    light: bool,
}

static STATE: RwLock<Option<State>> = RwLock::new(None);

/// Counts the sheets put in use: what is set from the tokens only now and then (the text sizes: `theme::keep_minus_signs`) is set
/// again when it changes.
static GENERATION: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn generation() -> u32 {
    GENERATION.load(std::sync::atomic::Ordering::Relaxed)
}

/// The file read live and when it was last looked at.
struct Live {
    path: Option<PathBuf>,
    modified: Option<SystemTime>,
    checked: Option<Instant>,
}

static LIVE: Mutex<Live> = Mutex::new(Live { path: None, modified: None, checked: None });

fn with_state<R>(f: impl FnOnce(&State) -> R) -> R {
    let light = crate::theme::is_light();
    {
        let guard = STATE.read().unwrap_or_else(|e| e.into_inner());
        if let Some(s) = guard.as_ref().filter(|s| s.light == light) {
            return f(s);
        }
    }
    // first use, or the panels changed between dark and light: the tokens of the other theme
    let mut guard = STATE.write().unwrap_or_else(|e| e.into_inner());
    let sheet = guard.as_ref().map_or_else(|| Arc::new(Sheet::parse(BUILT_IN)), |s| s.sheet.clone());
    let tokens = Arc::new(sheet.tokens(light));
    *guard = Some(State { sheet, tokens, light });
    f(guard.as_ref().expect("just set"))
}

/// The sheet in use.
pub fn sheet() -> Arc<Sheet> {
    with_state(|s| s.sheet.clone())
}

/// Put `text` in use (the live file, or a test's).
pub fn use_text(text: &str) -> Arc<Sheet> {
    let sheet = Arc::new(Sheet::parse(text));
    let light = crate::theme::is_light();
    *STATE.write().unwrap_or_else(|e| e.into_inner()) = Some(State { tokens: Arc::new(sheet.tokens(light)), sheet: sheet.clone(), light });
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    sheet
}

pub fn tokens() -> Arc<HashMap<String, String>> {
    with_state(|s| s.tokens.clone())
}

/// A colour value (`var(…)` resolved).
pub fn color_of(value: &str) -> Option<Color32> {
    let t = tokens();
    sheet::color(&sheet::resolve(value, &t), crate::theme::gray)
}

/// The numbers of a value (`var(…)` resolved).
pub fn numbers_of(value: &str) -> Vec<f32> {
    let t = tokens();
    sheet::numbers(&sheet::resolve(value, &t))
}

/// The token's colour, or `default` when the sheet does not give one (or gives something that is not a colour).
pub fn color(name: &str, default: Color32) -> Color32 {
    tokens().get(name).and_then(|v| color_of(v)).unwrap_or(default)
}

/// The token's number.
pub fn num(name: &str, default: f32) -> f32 {
    tokens().get(name).and_then(|v| numbers_of(v).first().copied()).unwrap_or(default)
}

/// The token's pair of numbers (one number is both).
pub fn pair(name: &str, default: egui::Vec2) -> egui::Vec2 {
    match tokens().get(name).map(|v| numbers_of(v)).as_deref() {
        Some([a]) => egui::vec2(*a, *a),
        Some([a, b, ..]) => egui::vec2(*a, *b),
        _ => default,
    }
}

/// `--style FILE`: that file is the one read live.
pub fn set_live_file(path: PathBuf) {
    let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    live.path = Some(path);
    live.modified = None;
    live.checked = None;
}

/// Tests: back to no file chosen (the next look finds it again).
#[cfg(test)]
pub fn forget_live_file() {
    *LIVE.lock().unwrap_or_else(|e| e.into_inner()) = Live { path: None, modified: None, checked: None };
}

/// The file read live, if any (see the module's notes).
pub fn live_file() -> Option<PathBuf> {
    let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    if live.path.is_none() {
        let source = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ui.css"));
        let user = part_lib::default_dir().parent().map(|d| d.join("ui.css"));
        live.path = [Some(source), user].into_iter().flatten().find(|p| p.is_file());
    }
    live.path.clone()
}

/// The file the inspector writes to: the live one, or a copy of the built-in sheet made in the app data folder.
pub fn writable_file() -> Result<PathBuf, String> {
    if let Some(p) = live_file() {
        return Ok(p);
    }
    let p = part_lib::default_dir().parent().map(|d| d.join("ui.css")).ok_or("アプリのデータのフォルダが分かりません")?;
    std::fs::write(&p, sheet().text.as_bytes()).map_err(|e| format!("{} に書けません: {e}", p.display()))?;
    set_live_file(p.clone());
    Ok(p)
}

/// The inspector's change: the new text written to the file and put in use at once (every window restyled).
pub fn save_text(ctx: &egui::Context, text: &str) -> Result<PathBuf, String> {
    let path = writable_file()?;
    std::fs::write(&path, text).map_err(|e| format!("見た目の表を書けません ({}): {e}", path.display()))?;
    use_text(text);
    crate::startup::apply_panel_theme(ctx);
    // already read: the next look at the file finds nothing new
    let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    live.modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    Ok(path)
}

/// Twice a second: when the live file changed, read it, restyle every window and say so (the problems of the sheet, if any).
/// Returns the message for the status line.
pub fn tick(ctx: &egui::Context) -> Option<String> {
    let path = live_file()?;
    {
        let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        if live.checked.is_some_and(|t| t.elapsed().as_millis() < 500) {
            return None;
        }
        live.checked = Some(Instant::now());
        // the wording file beside the sheet (`text.rs`)
        if let Some(m) = text::check(&path) {
            ctx.request_repaint();
            return Some(m);
        }
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let first = live.modified.is_none();
        if modified == live.modified {
            return None;
        }
        live.modified = modified;
        // the first look at start-up: read it, and say something only of a mistake (the status line stays as a launch leaves it,
        // so the screenshots of two sheets differ only in their looks: tools/style_compare.py)
        if first {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            if sheet().text != text {
                let s = use_text(&text);
                crate::startup::apply_panel_theme(ctx);
                return s.errors.first().map(|e| format!("見た目の表に読めない所があります ({} か所。最初: {e})", s.errors.len()));
            }
            return None;
        }
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => return Some(format!("見た目の表を読めません ({}): {e}", path.display())),
    };
    let sheet = use_text(&text);
    crate::startup::apply_panel_theme(ctx);
    ctx.request_repaint();
    Some(match sheet.errors.first() {
        None => format!("見た目の表を読み直しました: {}", path.display()),
        Some(e) => format!("見た目の表に読めない所があります ({} か所。最初: {e})。そこは前の値のまま", sheet.errors.len()),
    })
}

/// What the declarations of an element change in egui's style (the cascade is egui's own: a scope's style is its children's).
/// Returns the frame to draw around the scope (`background`, `box-padding`, `box-rounding`, `box-border`), if any.
pub fn apply_declarations(style: &mut egui::Style, applied: &HashMap<String, sheet::Applied>) -> Option<egui::Frame> {
    let get = |k: &str| applied.get(k).map(|a| a.value.as_str());
    let col = |k: &str| get(k).and_then(color_of);
    let nums = |k: &str| get(k).map(numbers_of).unwrap_or_default();
    let v2 = |n: &[f32]| match n {
        [a] => Some(egui::vec2(*a, *a)),
        [a, b, ..] => Some(egui::vec2(*a, *b)),
        _ => None,
    };
    let stroke = |k: &str| {
        let v = get(k)?;
        let (w, c) = v.trim().split_once(' ')?;
        Some(egui::Stroke::new(numbers_of(w).first().copied()?, color_of(c)?))
    };
    let w = &mut style.visuals.widgets;
    if let Some(c) = col("color") {
        style.visuals.override_text_color = Some(c);
    }
    if let Some(c) = col("fill") {
        w.inactive.weak_bg_fill = c;
        w.inactive.bg_fill = c;
    }
    if let Some(c) = col("hover-fill") {
        w.hovered.weak_bg_fill = c;
        w.hovered.bg_fill = c;
    }
    if let Some(c) = col("active-fill") {
        w.active.weak_bg_fill = c;
        w.active.bg_fill = c;
    }
    if let Some(s) = stroke("border") {
        w.inactive.bg_stroke = s;
    }
    if let Some(r) = nums("rounding").first() {
        let r = egui::CornerRadius::same(r.clamp(0.0, 255.0) as u8);
        for x in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            x.corner_radius = r;
        }
    }
    let sp = &mut style.spacing;
    if let Some(p) = v2(&nums("padding")) {
        sp.button_padding = p;
    }
    if let Some(g) = v2(&nums("gap")) {
        sp.item_spacing = g;
    }
    if let Some(h) = nums("min-height").first() {
        sp.interact_size.y = *h;
    }
    if let Some(i) = nums("indent").first() {
        sp.indent = *i;
    }
    if let Some(&size) = nums("font-size").first() {
        let small = size * 12.0 / 14.0;
        for (ts, s) in [(egui::TextStyle::Body, size), (egui::TextStyle::Button, size), (egui::TextStyle::Small, small)] {
            style.text_styles.insert(ts, egui::FontId::proportional(s));
        }
    }
    let background = col("background");
    let border = stroke("box-border");
    if background.is_none() && border.is_none() {
        return None;
    }
    let mut f = egui::Frame::NONE.fill(background.unwrap_or(Color32::TRANSPARENT));
    if let Some(m) = v2(&nums("box-padding")) {
        f = f.inner_margin(egui::Margin::symmetric(m.x as i8, m.y as i8));
    }
    if let Some(r) = nums("box-rounding").first() {
        f = f.corner_radius(egui::CornerRadius::same(r.clamp(0.0, 255.0) as u8));
    }
    if let Some(s) = border {
        f = f.stroke(s);
    }
    Some(f)
}

/// The properties the inspector offers to add, with what they do (its list and hover texts).
/// The values in effect in a style, as the sheet would write them: the other way of `apply_declarations`, for the properties of
/// a widget (the inspector's "いまの値").
pub fn computed(style: &egui::Style) -> Vec<(&'static str, String)> {
    let (v, sp) = (&style.visuals, &style.spacing);
    let w = &v.widgets;
    let (c, n) = (sheet::color_text, sheet::number_text);
    let size = style.text_styles.get(&egui::TextStyle::Body).map_or(14.0, |f| f.size);
    vec![
        ("color", c(v.override_text_color.unwrap_or(w.noninteractive.fg_stroke.color))),
        ("fill", c(w.inactive.weak_bg_fill)),
        ("hover-fill", c(w.hovered.weak_bg_fill)),
        ("active-fill", c(w.active.weak_bg_fill)),
        ("border", format!("{} {}", n(w.inactive.bg_stroke.width), c(w.inactive.bg_stroke.color))),
        ("rounding", n(w.inactive.corner_radius.nw as f32)),
        ("padding", format!("{} {}", n(sp.button_padding.x), n(sp.button_padding.y))),
        ("gap", format!("{} {}", n(sp.item_spacing.x), n(sp.item_spacing.y))),
        ("min-height", n(sp.interact_size.y)),
        ("indent", n(sp.indent)),
        ("font-size", n(size)),
    ]
}

/// The tokens `theme::apply` and `theme::set_text_sizes` take a property's value from, when no rule gives it.
pub const TOKEN_OF: &[(&str, &[&str])] = &[
    ("color", &["text"]),
    ("fill", &["widget-fill"]),
    ("hover-fill", &["widget-hover-fill"]),
    ("active-fill", &["accent"]),
    ("rounding", &["rounding"]),
    ("padding", &["button-padding"]),
    ("gap", &["item-gap", "row-gap"]),
    ("min-height", &["interact-height"]),
    ("indent", &["indent"]),
    ("font-size", &["font-size"]),
];

/// Where a value in effect comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    /// A rule of the sheet: its selector, its line, and whether it is a rule of the picked place itself (not of an ancestor).
    Rule(String, usize, bool),
    /// Tokens of `:root`.
    Token(Vec<&'static str>),
    /// Neither: the value written in the code (`theme.rs`, or egui's own).
    Code,
}

/// Where `prop` of the scope at the end of `chain` comes from: the nearest rule (its own, else an ancestor's, as the values pass
/// down), else the tokens of the sheet, else the code.
pub fn origin(sheet: &Sheet, chain: &[sheet::El], prop: &str) -> Origin {
    for i in (0..chain.len()).rev() {
        if let Some(a) = sheet.applied(&chain[..=i]).get(prop) {
            let r = &sheet.rules[a.rule];
            return Origin::Rule(r.selector.text.clone(), r.line, i + 1 == chain.len());
        }
    }
    let tokens = tokens();
    let named: Vec<&'static str> = TOKEN_OF.iter().find(|(p, _)| *p == prop).map_or(vec![], |(_, t)| t.iter().copied().filter(|t| tokens.contains_key(*t)).collect());
    if named.is_empty() { Origin::Code } else { Origin::Token(named) }
}

pub const PROPERTIES: &[(&str, &str, Kind)] = &[
    ("color", "文字の色", Kind::Color),
    ("fill", "ボタンなどの地の色", Kind::Color),
    ("hover-fill", "マウスを当てたときの地の色", Kind::Color),
    ("active-fill", "押している間の地の色", Kind::Color),
    ("border", "ボタンなどの縁 (太さ 色)", Kind::Text),
    ("rounding", "角の丸み (px)", Kind::Number),
    ("padding", "ボタンの中の余白 (横 縦)", Kind::Pair),
    ("gap", "部品どうしの間 (横 縦)", Kind::Pair),
    ("min-height", "ボタンや入力欄の高さ", Kind::Number),
    ("indent", "字下げの幅", Kind::Number),
    ("font-size", "文字の大きさ (小さい文字はその 12/14)", Kind::Number),
    ("background", "この範囲の地の色 (枠で囲む)", Kind::Color),
    ("box-padding", "枠の内側の余白 (横 縦)", Kind::Pair),
    ("box-rounding", "枠の角の丸み", Kind::Number),
    ("box-border", "枠の縁 (太さ 色)", Kind::Text),
    // the layout of a scope (`dom::Lay`)
    ("direction", "中身を並べる向き: row (横)・row-wrap (横、はみ出したら折り返す)・column (縦)", Kind::Text),
    ("align", "縦に並んだ中身のそろえ方: left・center・right", Kind::Text),
    ("width", "この範囲の幅", Kind::Number),
    ("min-width", "この範囲の幅の下限", Kind::Number),
    ("max-width", "この範囲の幅の上限", Kind::Number),
    ("space-before", "この範囲の前に空けるすき間 (縦に並ぶ所では上)", Kind::Number),
    ("space-after", "この範囲の後に空けるすき間 (縦に並ぶ所では下)", Kind::Number),
    ("order", "縦に並んだ範囲の順 (小さい数が上。同じ親の中で order を書いた範囲どうしが入れ替わる)", Kind::Number),
    // the shape, not the look (`dom::scope`, `widgets::section_header_marked`)
    ("band-fill", "区切りと帯の色 (section・band・折りたたみにした範囲。section:open のように状態ごとに書ける)", Kind::Color),
    ("band-hover-fill", "区切りと帯の、カーソルを置いたときの色", Kind::Color),
    ("collapsible", "true で、この範囲を開け閉めできる帯の中に入れる", Kind::Switch),
    ("title", "開け閉めの帯の題 (collapsible のとき。無ければ範囲の名前)", Kind::Text),
    ("open", "最初に開いておくか (区切りと collapsible の範囲)", Kind::Switch),
    ("accordion", "true で、中の区切りを開くとほかの区切りを閉じる", Kind::Switch),
    ("fold-group", "同じ名前を書いた範囲を 1 つの折りたたみにまとめる (帯は最初の 1 つの上、題は title か組の名前)", Kind::Text),
    ("display", "none で、この範囲を隠す", Kind::Text),
    ("as", "dropdown で、切り替えの列 (segment) とタブ (tabs) をプルダウンにする", Kind::Text),
];

/// A switch's value: `true` / `false` (also `yes` / `no`, `1` / `0`).
pub fn switch_of(value: &str) -> Option<bool> {
    match value.trim() {
        "true" | "yes" | "1" => Some(true),
        "false" | "no" | "0" => Some(false),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Color,
    Number,
    Pair,
    Text,
    /// true / false: a tick box.
    Switch,
}

/// How a value is edited: by its property when it is one of `PROPERTIES`, else by what it looks like (the tokens).
pub fn kind_of(prop: &str, value: &str) -> Kind {
    if let Some((_, _, k)) = PROPERTIES.iter().find(|(p, _, _)| *p == prop) {
        return *k;
    }
    if color_of(value).is_some() {
        Kind::Color
    } else {
        match numbers_of(value).len() {
            1 => Kind::Number,
            2 => Kind::Pair,
            _ => Kind::Text,
        }
    }
}

/// The tests that put a sheet in use take turns (the sheet in use is one for the whole program).
#[cfg(test)]
pub static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    /// A saved file is read on the next look, and its tokens are in the style at once; a mistake is named and the rest still read.
    #[test]
    fn a_saved_file_is_read_again() {
        let _turn = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("ccad_style_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ui.css");
        std::fs::write(&path, ":root { row-gap: 9; }").unwrap();
        set_live_file(path.clone());
        let ctx = egui::Context::default();
        assert_eq!(tick(&ctx), None, "the first look reads it and says nothing (no mistake)");
        assert_eq!(ctx.style_of(egui::Theme::Dark).spacing.item_spacing.y, 9.0);
        assert_eq!(tick(&ctx), None, "not again within half a second");
        std::fs::write(&path, ":root { row-gap: 3; }\nbutton { color }").unwrap();
        LIVE.lock().unwrap().checked = None;
        // a file system may keep the time to the second: make it newer
        LIVE.lock().unwrap().modified = Some(SystemTime::UNIX_EPOCH);
        let second = tick(&ctx).unwrap_or_default();
        assert!(second.contains("読めない所") && second.contains("2 行目"), "{second}");
        assert_eq!(ctx.style_of(egui::Theme::Dark).spacing.item_spacing.y, 3.0);
        *LIVE.lock().unwrap() = Live { path: None, modified: None, checked: None };
        use_text(BUILT_IN);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The built-in sheet reads without a mistake, and its tokens are the values `theme.rs` has written in it (the sheet changes
    /// nothing until someone edits it).
    #[test]
    fn the_built_in_sheet_matches_the_theme() {
        let s = Sheet::parse(BUILT_IN);
        assert!(s.errors.is_empty(), "{:?}", s.errors);
        let t = s.tokens(false);
        let c = |k: &str| sheet::color(&sheet::resolve(&t[k], &t), Color32::from_gray).unwrap_or_else(|| panic!("{k}"));
        assert_eq!(c("accent"), crate::theme::ACCENT);
        assert_eq!(c("accent-hover"), crate::theme::ACCENT_HOVER);
        assert_eq!(c("selected-bg"), crate::theme::SELECTED_BG);
        assert_eq!(c("info"), crate::theme::INFO);
        assert_eq!(c("highlight"), crate::theme::HIGHLIGHT);
        assert_eq!(c("error"), crate::theme::ERROR);
        assert_eq!(c("warn"), crate::theme::WARN);
        assert_eq!(c("ok"), crate::theme::OK);
        assert_eq!(sheet::numbers(&t["row-gap"]), vec![crate::theme::ROW_GAP]);
        // the text sizes and the panel width the code falls back to (`theme::keep_minus_signs`, `panel_width`)
        let n = |k: &str| sheet::numbers(&t[k])[0];
        assert_eq!([n("font-size"), n("small-font-size"), n("heading-font-size"), n("panel-width")], [14.0, 12.0, 18.0, crate::PANEL_WIDTH]);
        // the motion as egui has it when the sheet says nothing (0.2 s)
        assert!((n("animation-time") / 1000.0 - egui::Style::default().animation_time).abs() < 0.001);
        // the grey levels the widgets fall back to (`widgets.rs`: `section_fill`, `card_border`)
        let level = |k: &str| t[k].trim().strip_prefix("gray(").and_then(|v| v.strip_suffix(')')).and_then(|v| v.parse::<u8>().ok());
        assert_eq!(["section-fill", "section-hover-fill", "section-open-fill", "section-open-hover-fill", "card-border"].map(level), [38, 46, 48, 54, 75].map(Some));
        assert_eq!(sheet::numbers(&t["indent"]), vec![crate::theme::INDENT]);
    }

    /// The text sizes follow the sheet when it changes (and stay off the sizes where the minus vanishes).
    #[test]
    fn the_text_sizes_follow_the_sheet() {
        let _turn = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = egui::Context::default();
        let body = |ctx: &egui::Context| ctx.style_of(egui::Theme::Dark).text_styles[&egui::TextStyle::Body].size;
        use_text(":root { font-size: 16; small-font-size: 13; }");
        crate::theme::keep_minus_signs(&ctx);
        assert_eq!(body(&ctx), 16.0);
        assert_eq!(ctx.style_of(egui::Theme::Dark).text_styles[&egui::TextStyle::Small].size, 13.5, "13 px loses the minus: just above");
        use_text(BUILT_IN);
        crate::theme::keep_minus_signs(&ctx);
        assert_eq!(body(&ctx), 14.0);
    }

    /// What is read back from a style is what the rules put in; and each value knows the rule, the token or the code it is from.
    #[test]
    fn the_values_in_effect_are_read_back_with_their_origin() {
        let _turn = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let text = "panel#left { gap: 9 7; }\npanel#left button { color: #102030; fill: #405060; hover-fill: #445566; active-fill: #556677; border: 2 #778899; rounding: 6; padding: 11 5; min-height: 30; indent: 13; font-size: 16; }";
        let sheet = use_text(text);
        let chain = [sheet::El::parse("panel#left"), sheet::El::parse("button")];
        let mut style = egui::Style::default();
        let _ = apply_declarations(&mut style, &sheet.applied(&chain[..1]));
        let _ = apply_declarations(&mut style, &sheet.applied(&chain));
        let now: HashMap<_, _> = computed(&style).into_iter().collect();
        for (prop, value) in [("color", "#102030"), ("fill", "#405060"), ("hover-fill", "#445566"), ("active-fill", "#556677"), ("border", "2 #778899"), ("rounding", "6"), ("padding", "11 5"), ("gap", "9 7"), ("min-height", "30"), ("indent", "13"), ("font-size", "16")] {
            assert_eq!(now[prop], value, "{prop}");
        }
        assert_eq!(origin(&sheet, &chain, "fill"), Origin::Rule("panel#left button".into(), 2, true));
        assert_eq!(origin(&sheet, &chain, "gap"), Origin::Rule("panel#left".into(), 1, false), "from the ancestor");
        // without a rule: the token of the built-in sheet, and the code where the sheet has none
        let sheet = use_text(BUILT_IN);
        assert_eq!(origin(&sheet, &chain, "fill"), Origin::Token(vec!["widget-fill"]));
        assert_eq!(origin(&sheet, &chain, "gap"), Origin::Token(vec!["item-gap", "row-gap"]));
        assert_eq!(origin(&sheet, &chain, "border"), Origin::Code);
        // every property read back is one the sheet can set
        for (p, _) in computed(&style) {
            assert!(PROPERTIES.iter().any(|(q, _, _)| *q == p), "{p}");
        }
    }

    #[test]
    fn declarations_change_the_style_of_a_scope() {
        let s = Sheet::parse("button.primary { fill: #102030; rounding: 7; padding: 10 4; color: #fff; }\nsection { background: #222; box-padding: 6; }");
        let mut style = egui::Style::default();
        let chain = [sheet::El::parse("button.primary")];
        assert!(apply_declarations(&mut style, &s.applied(&chain)).is_none(), "no frame for a button");
        assert_eq!(style.visuals.widgets.inactive.bg_fill, Color32::from_rgb(0x10, 0x20, 0x30));
        assert_eq!(style.visuals.widgets.hovered.corner_radius, egui::CornerRadius::same(7));
        assert_eq!(style.spacing.button_padding, egui::vec2(10.0, 4.0));
        assert_eq!(style.visuals.override_text_color, Some(Color32::WHITE));
        let frame = apply_declarations(&mut egui::Style::default(), &s.applied(&[sheet::El::parse("section")])).expect("a frame");
        assert_eq!(frame.fill, Color32::from_gray(0x22));
        assert_eq!(frame.inner_margin, egui::Margin::same(6));
    }
}
