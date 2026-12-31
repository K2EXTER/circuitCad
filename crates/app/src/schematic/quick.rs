//! Quick add: press A on the sheet, type a part's name (or what it is), pick with the arrow keys and Enter.
//! Searches the basic parts and the library; favorites and recently used parts come first.

use super::*;
use library::LibPrefs;

/// What a quick-add result puts on the cursor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum QuickTarget {
    Basic(Kind),
    Lib(usize),
}

pub(super) struct QuickHit {
    pub target: QuickTarget,
    pub title: String,
    /// What it is ("オペアンプ"), and its package (empty for a basic part).
    pub what: String,
    pub package: String,
    /// "★" for a favorite, "最近" for one used lately.
    pub tag: &'static str,
}

/// State of the open quick-add box.
#[derive(Default)]
pub(super) struct QuickAdd {
    pub query: String,
    pub sel: usize,
    /// The hits of the query they were found for and the library's reload count and length: going through thousands of parts takes some
    /// 60 ms, too long for every frame.
    found: Option<QuickFound>,
}

type QuickFound = (String, (u64, usize), std::rc::Rc<Vec<QuickHit>>);

const MAX_HITS: usize = 10;
/// The box and its rows.
const WIDTH: f32 = 600.0;
const ROW_H: f32 = 28.0;

/// What people type for a library category (English and short forms; the categories are Japanese).
fn category_aliases(category: &str) -> &'static str {
    match category {
        "オペアンプ" => "op opamp op-amp operational amplifier amp",
        "コンパレータ" => "comparator",
        "レギュレータ" => "regulator ldo vreg 3端子",
        "電圧基準" => "reference vref",
        "MOSFET" => "mosfet mos fet nmos pmos",
        "JFET" => "jfet fet",
        "ツェナー" => "zener",
        "ショットキー" => "schottky sbd",
        "定電流ダイオード" => "crd current regulating diode constant",
        "整流ダイオード" | "スイッチングダイオード" => "diode rectifier",
        "保護" => "tvs esd protection fuse",
        "ノイズ対策" => "bead ferrite choke emi",
        "ロジックIC" => "logic gate 74hc",
        "マイコン" => "mcu microcontroller arduino esp32 pico",
        "センサ" => "sensor",
        "スイッチ" => "switch button sw",
        "アナログスイッチ" => "analog switch mux",
        "コネクタ" => "connector usb jst",
        "通信IC" => "uart can rs485 usb transceiver",
        "アイソレータ" => "isolator",
        "絶縁DC-DC" => "isolated dcdc converter",
        "モータードライバ" => "motor driver h-bridge",
        "電源IC" | "電源管理" => "power dcdc buck boost charger converter",
        "メモリ・時計" => "memory eeprom rtc flash",
        "電池" => "battery",
        "トランス" => "transformer",
        "ADC" => "adc converter",
        "トライアック" => "triac thyristor scr",
        "モーター" => "motor",
        "水晶" => "crystal xtal",
        "ブザー" => "buzzer",
        "リレー" => "relay",
        "タイマ" => "timer 555",
        "オーディオアンプ" => "audio amplifier amp speaker",
        "テストポイント" => "testpoint tp",
        _ => "",
    }
}

/// Other names a basic part answers to (English, symbols, what people type).
fn aliases(k: Kind) -> &'static str {
    match k {
        Kind::Resistor => "resistor r 抵抗 ohm オーム",
        Kind::Capacitor => "capacitor c condenser コンデンサ キャパシタ",
        Kind::Inductor => "inductor l coil コイル インダクタ",
        Kind::Diode => "diode d ダイオード",
        Kind::Led => "led light 発光 ダイオード",
        Kind::VSource => "source supply battery power v 電源 電池 信号",
        Kind::ISource => "current source i load 電流源 定電流 負荷 電子負荷",
        Kind::Pot => "potentiometer pot volume trimmer vr variable resistor knob ボリューム 可変抵抗 半固定 つまみ",
        Kind::Npn => "npn transistor bjt q トランジスタ",
        Kind::Header(_) => "header connector pin socket コネクタ ヘッダ ピン ピンヘッダ ピンソケット ソケット メス オス 2列",
        Kind::Ground => "ground gnd 0v アース グランド",
        Kind::Power => "vcc vdd 3v3 5v rail 電源ネット",
        Kind::Custom => "",
    }
}

fn tip_line(k: Kind) -> String {
    match k {
        Kind::Header(n) => format!("基本の部品・{n}ピンのコネクタ"),
        k if k.is_power_symbol() => "基本の部品・配線につなぐ記号".into(),
        _ => "基本の部品".into(),
    }
}

/// How well `text` matches the typed word: start of a word > inside > no match (0).
fn field_score(text: &str, word: &str, weight: u32) -> u32 {
    let t = text.to_lowercase();
    if t.is_empty() {
        0
    } else if t.starts_with(word) {
        weight * 2
    } else if t.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(word)) {
        weight * 3 / 2
    } else if t.contains(word) && (!word.is_ascii() || word.len() >= 3) {
        // (one or two letters inside a word say nothing: "op" listed every SSOP package before the op amps)
        weight
    } else {
        0
    }
}

/// A value as people type it: "2 A 63V" is found by "2a" and "63v", "100 µH (1.1 A)" by "100uh".
fn typed_values(label: &str) -> String {
    let mut out = label.to_string();
    let words: Vec<&str> = label.split(|c: char| c.is_whitespace() || "()、・".contains(c)).filter(|w| !w.is_empty()).collect();
    for (k, w) in words.iter().enumerate() {
        let unit = words.get(k + 1).filter(|u| w.ends_with(|c: char| c.is_ascii_digit()) && u.starts_with(char::is_alphabetic));
        let v = format!("{w}{}", unit.unwrap_or(&""));
        if v.starts_with(|c: char| c.is_ascii_digit()) {
            out += &format!(" {v} {}", v.replace('µ', "u"));
        }
    }
    out
}

/// The capacitor family or the series with a drum a part is one value of: a key of its own, its words, the value, and whether it is the
/// one the parts list shows.
struct OneOf {
    key: (u8, &'static str),
    /// (apart from the words, and worth less: "fuse" is in the name of a maker of other things)
    maker: &'static str,
    words: String,
    value: String,
    default: bool,
}

/// The series whose values are part files of their own (the power inductors of `coils/`, the 1N47xx zeners): the part's name → its series and
/// maker, and whether it is the one shown.
fn filed_series() -> &'static std::collections::HashMap<String, (String, String, bool)> {
    static S: std::sync::OnceLock<std::collections::HashMap<String, (String, String, bool)>> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        let coils = part_lib::coil::Series::bundled().into_iter().map(|s| (s.series, s.maker, s.bundle));
        let zeners = part_lib::zener::Series::bundled().into_iter().map(|s| (s.series, s.maker, s.bundle));
        // the 10 uH of the coils ("100M", "100MJR"), else the one in the middle
        let shown = |b: &[String]| b.iter().position(|n| n.contains("-100M") || n.contains("100MJ")).unwrap_or(b.len() / 2);
        coils.chain(zeners).flat_map(|(series, maker, bundle)| { let d = shown(&bundle); bundle.into_iter().enumerate().map(move |(k, n)| (n, (series.clone(), maker.clone(), k == d))) }).collect()
    })
}

fn one_of(part: &PartDef) -> Option<OneOf> {
    let name = part.name.as_str();
    if let Some((series, maker, default)) = filed_series().get(name) {
        let value = part.value.as_ref().map(|v| format!("{}H", v.replace('u', "µ"))).or_else(|| part.ratings.as_ref()?.rows.first().map(|r| r.value.clone()));
        return Some(OneOf { key: (2, series), maker, words: series.clone(), value: value.unwrap_or_default(), default: *default });
    }
    use part_lib::capfamily::{cap_text, volt_text};
    if let Some((f, m)) = part_lib::drumfam::member(name) {
        return Some(OneOf { key: (0, &f.series), maker: &f.maker, words: format!("{} {} {} {}", f.series, f.kind, f.size, f.search), value: m.label.clone(), default: f.default == name });
    }
    let (f, m) = part_lib::capfamily::member(name)?;
    Some(OneOf { key: (1, &f.series), maker: &f.maker, words: format!("{} {} {}", f.series, f.kind, f.feature), value: format!("{} {} {}", volt_text(m.volts), cap_text(m.cap_uf), m.size), default: f.default.eq_ignore_ascii_case(name) })
}

/// Results for `query`, best first. An empty query lists favorites, then recent parts, then the basic parts.
pub(super) fn quick_matches(query: &str, basic: &[Kind], library: &[PartDef], prefs: &LibPrefs) -> Vec<QuickHit> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
    let fav_pos = |name: &str| prefs.fav.iter().position(|n| n == name);
    let recent_pos = |name: &str| prefs.recent.iter().position(|n| n == name);
    let mut scored: Vec<(u32, usize, QuickHit)> = vec![];
    let mut order = 0usize;
    // of each family the member that matches best (its place in `scored`, whether it is the family's default)
    let mut best_of: std::collections::HashMap<(u8, &'static str), (usize, bool)> = Default::default();
    for &k in basic {
        let label = k.label();
        let score = score_all(&words, &[(&label, 100), (aliases(k), 70)]);
        // with no query the basic parts come after the favorites and recent parts
        if let Some(s) = score.or(words.is_empty().then_some(1)) {
            scored.push((s, order, QuickHit { target: QuickTarget::Basic(k), title: label, what: tip_line(k), package: String::new(), tag: "" }));
        }
        order += 1;
    }
    // values typed as resistances ("4.7k", "220"): they pick a series' part of that value
    let typed: Vec<f64> = words.iter().filter_map(|w| part_lib::series::parse_ohms(w)).collect();
    // the one value each series shows, worked out once (a series has hundreds of parts): the value typed when the series makes
    // it, else its default value
    let shown_value: std::collections::HashMap<&str, f64> = part_lib::series::all()
        .map(|s| (s.series.as_str(), typed.iter().copied().find(|t| s.makes(*t)).unwrap_or_else(|| s.default_value())))
        .collect();
    for (i, d) in library.iter().enumerate() {
        // a series (one part per value) shows one part
        let member = part_lib::series::member(&d.name);
        if let Some((s, v)) = member {
            let shown = shown_value.get(s.series.as_str()).is_some_and(|x| (v / x - 1.0).abs() < 5e-4);
            if !(shown || fav_pos(&d.name).is_some() || recent_pos(&d.name).is_some()) {
                order += 1;
                continue;
            }
        }
        // a library part in the category of a basic part ("抵抗", "コンデンサ", "トランジスタ"...) is found by that part's words too:
        // "res" found the basic resistor but not the library ones, whose category is only in Japanese
        let kind_words = basic.iter().filter(|k| d.category.contains(k.label().as_str())).map(|k| aliases(*k)).chain([category_aliases(&d.category)]).collect::<Vec<_>>().join(" ");
        let family = if member.is_none() { one_of(d) } else { None };
        // (a family's other values are not searched by their descriptions: thousands of them say the same)
        if words.is_empty() && fav_pos(&d.name).is_none() && recent_pos(&d.name).is_none() {
            order += 1;
            continue;
        }
        let family_value = family.as_ref().map(|f| typed_values(&f.value)).unwrap_or_default();
        let series_words = member.map(|(s, v)| format!("{} {} {}", s.series, s.maker, part_lib::series::ohms_text(v))).unwrap_or_default();
        let footprint = d.footprint_name();
        let family_words = family.as_ref().map_or("", |f| f.words.as_str());
        let fields = [
            (d.name.as_str(), 100),
            (d.category.as_str(), 40),
            (kind_words.as_str(), 40),
            (footprint.as_str(), 30),
            (series_words.as_str(), 90),
            (family_words, 60),
            (family.as_ref().map_or("", |f| f.maker), 30),
            (family_value.as_str(), 90),
        ];
        // a series part has already matched the value typed for it ("4k7" is its 4.7k): the other words decide
        let own: Vec<String> = match member {
            Some((_, v)) => words.iter().filter(|w| part_lib::series::parse_ohms(w).is_none_or(|t| (t / v - 1.0).abs() >= 5e-4)).cloned().collect(),
            None => words.clone(),
        };
        let value_only = !words.is_empty() && own.is_empty();
        // pin names count only when one is typed in full, and the description only at the start of its words: "res" listed every
        // chip with a RESET pin (an ADC, the microcontrollers, the 555) and nothing about resistors
        let score = score_all(&own, &fields).or_else(|| {
            if family.as_ref().is_some_and(|f| !f.default) {
                return None;
            }
            let mut text = d.description.to_lowercase();
            if !i18n::is_ja() {
                text = format!("{text}\n{}", i18n::tr_text(&d.description).to_lowercase());
            }
            // Japanese has no spaces between words: a Japanese word may sit anywhere in the text
            let in_text = |w: &str| if w.is_ascii() { text.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t.starts_with(w)) } else { text.contains(w) };
            let pin_or_text = |w: &String| {
                if d.pins.iter().any(|p| p.name.to_lowercase() == *w) {
                    40
                } else if in_text(w) {
                    15
                } else {
                    0
                }
            };
            let mut total = 0;
            for w in &own {
                let best = fields.iter().map(|(t, weight)| field_score(t, w, *weight)).max().unwrap_or(0).max(pin_or_text(w));
                if best == 0 {
                    return None;
                }
                total += best;
            }
            (!own.is_empty()).then_some(total)
        });
        let boost = fav_pos(&d.name).map(|_| 400).or(recent_pos(&d.name).map(|p| 300 - p as u32)).unwrap_or(0);
        let base = if words.is_empty() { (boost > 0).then_some(1) } else if value_only { Some(180) } else { score.map(|s| if own.len() < words.len() { s + 180 } else { s }) };
        if let Some(s) = base {
            let tag = if fav_pos(&d.name).is_some() { "★" } else if recent_pos(&d.name).is_some() { "最近" } else { "" };
            // (a series' part says its value: the number in "ERJ-3EKF5602V" is not read at a glance)
            let what = match member {
                Some((_, v)) => format!("{} {}Ω", i18n::tr_dyn(&d.category), format_value(v)),
                None if family.is_some() => format!("{} {}", i18n::tr_dyn(&d.category), family.as_ref().map_or("", |f| &f.value)),
                None if d.category.is_empty() => "その他".to_string(),
                None => d.category.clone(),
            };
            // equal otherwise, a series comes before a single part: "res" listed the digital potentiometers and no resistor
            let series = u32::from(member.is_some() && !words.is_empty());
            let hit = (s + boost + series, order, QuickHit { target: QuickTarget::Lib(i), title: d.name.clone(), what, package: d.footprint_name().to_string(), tag });
            // a family shows one part: "fuse" listed the values of the first series and none of the others
            match family.filter(|_| boost == 0) {
                Some(f) => match best_of.get(&f.key).copied() {
                    Some((k, default)) if scored[k].0 > hit.0 || (scored[k].0 == hit.0 && (default || !f.default)) => {}
                    Some((k, _)) => {
                        scored[k] = hit;
                        best_of.insert(f.key, (k, f.default));
                    }
                    None => {
                        best_of.insert(f.key, (scored.len(), f.default));
                        scored.push(hit);
                    }
                },
                None => scored.push(hit),
            }
        }
        order += 1;
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().take(MAX_HITS).map(|(_, _, h)| h).collect()
}

/// Every word must be found in some field; the score adds up the best field of each word. None = a word is missing.
fn score_all(words: &[String], fields: &[(&str, u32)]) -> Option<u32> {
    let mut total = 0;
    for w in words {
        let best = fields.iter().map(|(t, weight)| field_score(t, w, *weight)).max().unwrap_or(0);
        if best == 0 {
            return None;
        }
        total += best;
    }
    (!words.is_empty()).then_some(total)
}

impl SchEditor {
    pub(super) fn open_quick_add(&mut self) {
        self.quick = Some(QuickAdd::default());
    }

    /// Open the box with `text` typed in (startup flag `--quick`).
    pub fn open_quick_add_with(&mut self, text: &str) {
        self.quick = Some(QuickAdd { query: text.to_string(), ..Default::default() });
    }

    fn pick_quick(&mut self, t: QuickTarget) {
        match t {
            QuickTarget::Basic(k) => {
                self.tool = Tool::Place;
                self.place_lib = None;
                self.place = k;
                self.pending = None;
            }
            QuickTarget::Lib(i) => self.choose_library_part(i),
        }
        self.quick = None;
    }

    /// One result: the symbol, the name, what it is and its package in columns.
    fn quick_row(&self, ui: &mut egui::Ui, h: &QuickHit, sel: bool) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_H), Sense::click());
        let v = ui.visuals();
        let (strong, weak) = if sel { (Color32::WHITE, Color32::from_gray(200)) } else { (v.text_color(), v.weak_text_color()) };
        let p = ui.painter();
        if sel {
            p.rect_filled(rect, 4.0, crate::theme::SELECTED_BG);
        }
        let pic = Rect::from_center_size(Pos2::new(rect.left() + 26.0, rect.center().y), egui::vec2(40.0, 20.0));
        let sim = match h.target {
            QuickTarget::Basic(k) => {
                symbols::paint_kind_preview(p, pic, k, strong);
                !k.is_power_symbol()
            }
            QuickTarget::Lib(i) => self.library.get(i).is_some_and(|d| {
                symbols::paint_lines_preview(p, pic, &symbol_lines(&d.symbol()), strong);
                d.sim.is_some()
            }),
        };
        // each text cut with "…" at its column's end
        let cell = |x: f32, w: f32, text: &str, size: f32, color: Color32| {
            let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), FontId::proportional(size), color);
            job.wrap = egui::text::TextWrapping { max_width: w, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
            let g = p.layout_job(job);
            p.galley(Pos2::new(rect.left() + x, rect.center().y - g.size().y / 2.0), g, color);
        };
        cell(56.0, 170.0, &h.title, 14.0, strong);
        cell(236.0, 130.0, &i18n::tr_dyn(&h.what), 14.0, weak);
        cell(374.0, 150.0, &h.package, 12.0, weak);
        if !h.tag.is_empty() {
            cell(530.0, 34.0, &i18n::tr_dyn(h.tag), 12.0, if h.tag == "★" { crate::theme::warn() } else { weak });
        }
        if sim {
            cell(WIDTH - 24.0, 20.0, "◎", 13.0, weak);
        }
        resp
    }

    /// The quick-add box: a search field and up to ten results under it.
    pub(super) fn quick_add_ui(&mut self, ui: &mut egui::Ui) {
        let Some(mut q) = self.quick.take() else { return };
        let ctx = ui.ctx().clone();
        let key = (self.lib_rev, self.library.len());
        let hits = match &q.found {
            Some((query, k, hits)) if *query == q.query && *k == key => hits.clone(),
            _ => {
                let hits = std::rc::Rc::new(quick_matches(&q.query, Kind::PALETTE, &self.library, &self.lib.prefs));
                q.found = Some((q.query.clone(), key, hits.clone()));
                hits
            }
        };
        let (down, up, enter, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        if down && !hits.is_empty() {
            q.sel = (q.sel + 1) % hits.len();
        }
        if up && !hits.is_empty() {
            q.sel = (q.sel + hits.len() - 1) % hits.len();
        }
        q.sel = q.sel.min(hits.len().saturating_sub(1));
        if esc {
            return;
        }
        if enter
            && let Some(h) = hits.get(q.sel) {
                self.pick_quick(h.target);
                return;
            }
        let mut chosen = None;
        let mut keep = true;
        egui::Area::new(egui::Id::new("quick_add")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_TOP, [0.0, 70.0]).show(&ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                ui.set_width(WIDTH);
                let before = q.query.clone();
                let r = ui.add(egui::TextEdit::singleline(&mut q.query).desired_width(f32::INFINITY).font(FontId::proportional(16.0)).hint_text(i18n::tr("置きたい部品の名前 (例: 抵抗、LM358、0603、op amp)")));
                r.request_focus();
                r.on_hover_text(i18n::tr("名前・種類・説明・ピン名・パッケージで探せます。↑↓で選び、Enter で置く部品にします。Esc でやめます"));
                if q.query != before {
                    q.sel = 0;
                }
                ui.add_space(crate::theme::SPACE_S);
                if hits.is_empty() {
                    ui.label(egui::RichText::new(i18n::tr("見つかりません。別の言葉で探すか、左の「部品を作る…」で部品を作れます")).weak());
                }
                ui.spacing_mut().item_spacing.y = 1.0;
                for (n, h) in hits.iter().enumerate() {
                    let r = self.quick_row(ui, h, n == q.sel);
                    if r.clicked() {
                        chosen = Some(h.target);
                    }
                    // the pointer picks the row it is moved over (not the one it happens to rest on while typing)
                    if r.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                        q.sel = n;
                    }
                }
                ui.add_space(crate::theme::SPACE_S);
                ui.separator();
                // what the picked part is, in a line of its own (always there, so that the box does not jump)
                let about = match hits.get(q.sel).map(|h| h.target) {
                    Some(QuickTarget::Lib(i)) => self.library.get(i).map_or("", |d| i18n::first_sentence(&d.description)).trim_end_matches('。').to_string(),
                    Some(QuickTarget::Basic(_)) => i18n::tr("値を自由に決められる部品です。買える型番は、ライブラリの部品にあります").to_string(),
                    None => String::new(),
                };
                ui.add(egui::Label::new(egui::RichText::new(if about.is_empty() { " ".to_string() } else { i18n::tr_dyn(&about).to_string() }).small()).truncate());
                ui.horizontal(|ui| {
                    ui.small(i18n::tr("↑↓ 選ぶ   Enter 置く部品にする   Esc やめる"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.small(egui::RichText::new(i18n::tr("◎ = シミュレーションで動く")).weak());
                    });
                });
            });
            // a click outside closes it
            if ui.input(|i| i.pointer.any_pressed()) && !ui.rect_contains_pointer(ui.min_rect()) {
                keep = false;
            }
        });
        if let Some(t) = chosen {
            self.pick_quick(t);
        } else if keep {
            self.quick = Some(q);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> Vec<PartDef> {
        part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<PartDef>(t).unwrap()).collect()
    }

    fn titles(q: &str, prefs: &LibPrefs) -> Vec<String> {
        quick_matches(q, Kind::PALETTE, &lib(), prefs).into_iter().map(|h| h.title).collect()
    }

    #[test]
    fn names_aliases_and_japanese_all_find_the_part() {
        let p = LibPrefs::default();
        assert_eq!(titles("抵抗", &p)[0], "抵抗");
        assert_eq!(titles("resistor", &p)[0], "抵抗");
        assert_eq!(titles("coil", &p)[0], "コイル");
        assert_eq!(titles("lm358", &p)[0], "LM358");
        // a category's short form finds its parts, not the packages with the letters inside (SSOP, ESOP)
        let l = lib();
        let first = |q: &str| quick_matches(q, Kind::PALETTE, &l, &p).into_iter().next().map(|h| h.what).unwrap_or_default();
        for (q, what) in [("op", "オペアンプ"), ("opamp", "オペアンプ"), ("mosfet", "MOSFET"), ("zener", "ツェナー"), ("ldo", "レギュレータ"), ("relay", "リレー")] {
            assert!(first(q).starts_with(what), "{q}: {}", first(q));
        }
        assert!(titles("0603", &p).iter().any(|t| t == "C_100n_0603"), "found through its package");
        assert!(titles("zzzz-no-such", &p).is_empty());
    }

    #[test]
    fn a_series_shows_one_part_the_value_typed_or_its_default() {
        let p = LibPrefs::default();
        let mut l = lib();
        l.extend(part_lib::series::bundled_parts().iter().cloned());
        let titles = |q: &str| quick_matches(q, Kind::PALETTE, &l, &p).into_iter().map(|h| h.title).collect::<Vec<_>>();
        let erj = |t: &Vec<String>| t.iter().filter(|x| x.starts_with("ERJ-3EKF")).cloned().collect::<Vec<_>>();
        assert_eq!(erj(&titles("erj-3ekf")), ["ERJ-3EKF1002V"]);
        assert_eq!(erj(&titles("erj-3ekf 4.7k")), ["ERJ-3EKF4701V"]);
        assert_eq!(erj(&titles("抵抗 4k7")), ["ERJ-3EKF4701V"]);
        // a value the series does not make: its default part stays, as with no value
        assert_eq!(erj(&titles("erj-3ekf 4.8k")), Vec::<String>::new(), "4.8k is in no field of the 10k part");
        // one part for each series (the four sizes of ERJ), not one for each value
        let erj_series = part_lib::series::bundled().iter().filter(|s| s.series.starts_with("ERJ")).count();
        assert_eq!(titles("erj").iter().filter(|x| x.starts_with("ERJ")).count(), erj_series);
        // "res" finds the series too, never two parts of one series
        let res = titles("res");
        let series_of = |x: &String| part_lib::series::member(x).map(|(s, _)| s.series.clone());
        let found: Vec<String> = res.iter().filter_map(series_of).collect();
        assert!(!found.is_empty());
        assert_eq!(found.len(), found.iter().collect::<std::collections::HashSet<_>>().len(), "{res:?}");
    }

    /// A family with a drum (fuses, coils, zeners) and a capacitor family show one part each: the value typed, else the one of the
    /// parts list; a part number typed in full is that part.
    #[test]
    fn a_family_shows_one_part_the_value_typed_or_its_default() {
        let p = LibPrefs::default();
        let mut l = lib();
        l.extend(part_lib::sources::SOURCES.iter().filter(|s| s.name != "series").flat_map(|s| (s.parts)().iter().cloned()));
        let hits = |q: &str| quick_matches(q, Kind::PALETTE, &l, &p);
        let titles = |q: &str| hits(q).into_iter().map(|h| h.title).collect::<Vec<_>>();
        for q in ["fuse", "ヒューズ", "coil", "zener", "tvs", "電解"] {
            let keys: Vec<_> = titles(q).iter().filter_map(|t| one_of(l.iter().find(|d| d.name == *t)?)).map(|f| f.key).collect();
            assert_eq!(keys.len(), keys.iter().collect::<std::collections::HashSet<_>>().len(), "{q}: {keys:?}");
        }
        assert!(titles("fuse")[1..].iter().take(5).all(|t| t.starts_with("SF-") || t.starts_with("5S")), "real fuses before Bel Fuse's PTCs: {:?}", titles("fuse"));
        let fuse = hits("fuse 2a");
        let sf = fuse.iter().find(|h| h.title.starts_with("SF-1206F")).unwrap_or_else(|| panic!("{:?}", titles("fuse 2a")));
        assert_eq!((sf.title.as_str(), sf.what.as_str()), ("SF-1206F200-2", "保護 2 A 63V"));
        assert!(titles("rlb 100uh").contains(&"RLB0914-101KL".to_string()), "{:?}", titles("rlb 100uh"));
        assert_eq!(titles("0zcj0110")[0], "0ZCJ0110FF2E");
        // the series kept as files too, by their value
        assert!(titles("srn6045").contains(&"SRN6045-100M".to_string()) && titles("srn6045 47uh")[0] == "SRN6045-470M", "{:?}", titles("srn6045 47uh"));
        assert_eq!(titles("srn6045").len(), 1);
        assert_eq!(typed_values("100 µH (1.1 A)"), "100 µH (1.1 A) 100µH 100uH 1.1A 1.1A");
    }

    #[test]
    fn every_word_has_to_match() {
        let p = LibPrefs::default();
        let both = titles("100n 0603", &p);
        assert_eq!(both.first().map(String::as_str), Some("C_100n_0603"));
        assert!(!both.iter().any(|t| t == "R_10k_0603"));
    }

    #[test]
    fn an_empty_query_lists_favorites_then_recent_then_basic_parts() {
        let mut p = LibPrefs::default();
        p.toggle_fav("2N7000");
        p.touch("LM358");
        let t = titles("", &p);
        assert_eq!(&t[..2], ["2N7000", "LM358"]);
        assert_eq!(t[2], Kind::PALETTE[0].label());
        assert_eq!(t.len(), MAX_HITS);
    }

    #[test]
    fn picking_a_result_puts_the_part_on_the_cursor() {
        let mut e = SchEditor::default();
        e.open_quick_add();
        assert!(e.quick.is_some());
        e.pick_quick(QuickTarget::Basic(Kind::Led));
        assert!(e.quick.is_none() && e.tool == Tool::Place && e.place == Kind::Led && e.place_lib.is_none());
        let i = e.library.iter().position(|d| d.name == "LM358").unwrap();
        e.open_quick_add_with("lm");
        e.pick_quick(QuickTarget::Lib(i));
        assert!(e.tool == Tool::Place && e.place_lib == Some(i));
        assert_eq!(e.lib.prefs.recent.first().map(String::as_str), Some("LM358"), "it counts as recently used");
    }

    /// "res" lists resistors (the basic one, then the library ones found through their category), not every chip with a RESET pin;
    /// a pin typed in full still finds its chips.
    #[test]
    fn a_short_word_finds_the_kind_not_chips_with_a_pin_of_that_start() {
        let p = LibPrefs::default();
        let t = titles("res", &p);
        assert_eq!(t[0], "抵抗");
        assert!(t.iter().any(|t| t == "R_10k_0603"), "the library resistor: {t:?}");
        assert!(!t.iter().any(|t| t == "NE555" || t.starts_with("ATmega")), "chips only by their RESET pin: {t:?}");
        assert!(titles("reset", &p).iter().any(|t| t == "NE555"), "the whole pin name still finds them");
    }

    #[test]
    fn a_favorite_wins_a_tie() {
        let mut p = LibPrefs::default();
        let plain = titles("diode", &p);
        let last = plain.iter().find(|t| t.starts_with("1N")).cloned().unwrap_or_default();
        p.toggle_fav(&last);
        assert!(titles("diode", &p).iter().position(|t| *t == last) <= plain.iter().position(|t| *t == last));
    }
}
