//! Buttons that come up in many windows, so they look and read the same everywhere.
//!
//! The rule for the other buttons: `ui.button` is for what a whole panel, window or step does ("DC動作点を解析", "DRC を実行");
//! `ui.small_button` is for what acts on one row or one item next to it ("削除", "外す", "解除"). Every button gets an
//! `on_hover_text` that says what it does and what it leaves alone.

use eframe::egui;

/// The "閉じる" button at the top of a result window (the waveforms and tables under the schematic, a lesson window). `what` is the
/// thing that closes, for the hover text ("波形" gives "波形を閉じます").
/// A close cross at the right end of the current row (the bottom panels' headings: like a window's cross, where the eye looks for
/// it). It takes no room in the row's layout. True when pressed.
pub fn close_x(ui: &mut egui::Ui, what: &str) -> bool {
    let side = ui.spacing().interact_size.y;
    let right = ui.max_rect().right();
    let rect = egui::Rect::from_min_size(egui::pos2(right - side, ui.cursor().min.y), egui::vec2(side, side));
    let resp = ui.interact(rect, ui.id().with(("close_x", what)), egui::Sense::click());
    let v = ui.style().interact(&resp);
    if resp.hovered() {
        ui.painter().rect_filled(rect, 4, v.weak_bg_fill);
    }
    let c = rect.center();
    let r = side * 0.22;
    let stroke = egui::Stroke::new(1.5, v.text_color());
    ui.painter().line_segment([c + egui::vec2(-r, -r), c + egui::vec2(r, r)], stroke);
    ui.painter().line_segment([c + egui::vec2(-r, r), c + egui::vec2(r, -r)], stroke);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(i18n::trf!("{what}を閉じます")).clicked()
}

#[track_caller]
pub fn close_button(ui: &mut egui::Ui, what: &str) -> bool {
    crate::style::dom::scope(ui, "button.close", |ui| ui.button(i18n::tr("閉じる")).on_hover_text(i18n::trf!("{what}を閉じます")).clicked())
}

/// The one main action of a panel or form ("保存してライブラリに追加", "クイック追加"). Buttons are grey until pressed and the same size, so
/// this looks like any other button; it exists so the main actions stay easy to find in the code (and to restyle in one place).
#[allow(dead_code)] // the documented main-action button (ui-rules.md); the panels use `primary_button_wide` right now
/// A control that cannot be used while `why_not` is `Some`: greyed out, and the reason shows when the pointer rests on
/// it. A greyed-out button never leaves the user guessing (`docs/code-notes/app/ui-rules.md`, 2026-11-17): use this
/// instead of `ui.add_enabled` for buttons.
pub fn unless(ui: &mut egui::Ui, why_not: Option<&str>, w: impl egui::Widget) -> egui::Response {
    let r = ui.add_enabled(why_not.is_none(), w);
    match why_not {
        Some(m) => r.on_disabled_hover_text(i18n::tr_dyn(m)),
        None => r,
    }
}

#[track_caller]
pub fn primary_button(ui: &mut egui::Ui, why_not: Option<&str>, label: &str) -> egui::Response {
    crate::style::dom::scope(ui, "button.primary", |ui| unless(ui, why_not, egui::Button::new(i18n::tr_dyn(label))))
}

/// "回路図で選ぶ": a button with the pick icon (`icons::Icon::Pick`; not a bare label, which reads as text) that stays lit while the
/// pick is on, when it says how to stop. The waveform panels' bars draw the same icon (`segment_row_icons`).
#[track_caller]
pub fn pick_button(ui: &mut egui::Ui, active: bool) -> egui::Response {
    crate::style::dom::scope(ui, "button.pick", |ui| crate::icons::icon_text_button(ui, crate::icons::Icon::Pick, if active { "選択中… (Esc で中止)" } else { "回路図で選ぶ" }, active, ""))
}

/// `primary_button` as wide as the space left in its row (the main action of a side panel, under bars of the same width).
#[track_caller]
pub fn primary_button_wide(ui: &mut egui::Ui, why_not: Option<&str>, label: &str) -> egui::Response {
    crate::style::dom::scope(ui, "button.primary.wide", |ui| {
        let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
        let r = ui.add_enabled_ui(why_not.is_none(), |ui| ui.add_sized(size, egui::Button::new(i18n::tr_dyn(label)))).inner;
        match why_not {
            Some(m) => r.on_disabled_hover_text(i18n::tr_dyn(m)),
            None => r,
        }
    })
}

/// `ui.add_enabled_ui` with the reason: a block of controls that cannot be used while `why_not` is `Some` is greyed out, and the reason
/// shows when the pointer rests anywhere on it.
pub fn unless_ui<R>(ui: &mut egui::Ui, why_not: Option<&str>, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let r = ui.add_enabled_ui(why_not.is_none(), body);
    if let Some(m) = why_not {
        ui.interact(r.response.rect, r.response.id.with("why_not"), egui::Sense::hover()).on_hover_text(i18n::tr_dyn(m));
    }
    r.inner
}

/// The title of a block inside a panel or window ("回路図の記号"): a step stronger than the body, in the light accent, with a little air above.
#[track_caller]
pub fn section_heading(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    ui.add_space(crate::theme::SPACE_S);
    heading_inline(ui, text)
}

/// The same title without the air above, for a title that shares a row with a button (the top row of a result window).
#[track_caller]
pub fn heading_inline(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    // the colour of a `heading` rule (style sheet) when there is one, else the light accent
    crate::style::dom::scope(ui, "heading", |ui| {
        let color = ui.visuals().override_text_color.unwrap_or_else(crate::theme::info);
        ui.label(egui::RichText::new(i18n::tr_dyn(&text.into())).strong().color(color))
    })
}

/// The band of a folded group (`section_header`, `band_header`): its fill, closed or open, with the pointer on it or not (style sheet
/// tokens `section-fill`, `section-hover-fill`, `section-open-fill`, `section-open-hover-fill`).
fn section_fill(open: bool, hovered: bool) -> egui::Color32 {
    let (token, level) = match (open, hovered) {
        (true, false) => ("section-open-fill", 48),
        (true, true) => ("section-open-hover-fill", 54),
        (false, false) => ("section-fill", 38),
        (false, true) => ("section-hover-fill", 46),
    };
    crate::style::color(token, crate::theme::gray(level))
}

/// The band's colour in this scope: the sheet's own `band-fill` for it (`section:open { band-fill: … }`, `band-hover-fill` under
/// the pointer; not `fill`, which is the buttons' in it), else the tokens of `section_fill`.
fn section_fill_in(ui: &egui::Ui, open: bool, hovered: bool) -> egui::Color32 {
    let own = |k: &str| crate::style::dom::own_value(ui, k).and_then(|v| crate::style::sheet::color(&v, crate::theme::gray));
    hovered.then(|| own("band-hover-fill")).flatten().or_else(|| own("band-fill")).unwrap_or_else(|| section_fill(open, hovered))
}

/// The edge of a card and of an open group's box (token `card-border`).
fn card_border() -> egui::Color32 {
    crate::style::color("card-border", crate::theme::gray(75))
}

/// The gap between two groups of controls in a side panel: close controls sit 4 px apart, groups 12 px, with a faint line between.
pub fn group_gap(ui: &mut egui::Ui) {
    ui.add_space(crate::theme::SPACE_S);
    ui.separator();
    ui.add_space(crate::theme::SPACE_S);
}

/// The title of a folded group with the number of items it holds, as a quiet badge after the name ("ADC  1"), so the count does not
/// read as part of the name.
pub fn count_title(ui: &egui::Ui, name: &str, count: usize) -> egui::text::LayoutJob {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    job.append(&i18n::tr_dyn(name), 0.0, egui::TextFormat::simple(font.clone(), ui.visuals().text_color()));
    job.append(&count.to_string(), 8.0, egui::TextFormat::simple(font, ui.visuals().weak_text_color()));
    job
}

/// A top-level folded group of a side panel: its title row sits on a band one step lighter than the panel (lighter again while open), so
/// the groups read as sections and the lists and rows inside them, on the plain panel, as a level below. With `flush` the contents touch
/// the band (no gap), so a box drawn inside (see `well`) joins the band as one piece; the contents restore the row gap themselves.
///
/// Returns the group's response and whether the band was clicked anywhere (the whole band is the target, not just the arrow and the
/// title; `id` tells two bands apart); the caller flips `open` itself.
/// Marked `band#id` for the style sheet.
#[track_caller]
pub fn band_header<R>(
    ui: &mut egui::Ui,
    id: &str,
    title: impl Into<egui::WidgetText>,
    open: bool,
    flush: bool,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> (egui::CollapsingResponse<R>, bool) {
    let state = if open { "open" } else { "closed" };
    crate::style::dom::scope(ui, &format!("band#{id}:{state}"), |ui| band_header_in(ui, id, title, open, flush, body))
}

fn band_header_in<R>(ui: &mut egui::Ui, id: &str, title: impl Into<egui::WidgetText>, open: bool, flush: bool, body: impl FnOnce(&mut egui::Ui) -> R) -> (egui::CollapsingResponse<R>, bool) {
    let slot = ui.painter().add(egui::Shape::Noop);
    // no guide line under the arrow: the band and the indent already show what belongs to the group
    let r = ui
        .scope(|ui| {
            ui.visuals_mut().indent_has_left_vline = false;
            if flush {
                ui.spacing_mut().item_spacing.y = 0.0;
            }
            egui::CollapsingHeader::new(title).open(Some(open)).show(ui, body)
        })
        .inner;
    let rows = r.header_response.rect.y_range();
    let joined = open && flush;
    let band = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), rows).expand2(egui::vec2(0.0, 1.0));
    let band = if joined { egui::Rect::from_min_max(band.min, egui::pos2(band.max.x, rows.max)) } else { band };
    let hit = ui.interact(egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), rows), ui.id().with(("band_header", id)), egui::Sense::click());
    let fill = section_fill_in(ui, open, hit.hovered());
    let hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand);
    let low = if joined { 0 } else { 4 };
    let corners = egui::CornerRadius { nw: 4, ne: 4, sw: low, se: low };
    ui.painter().set(slot, egui::epaint::RectShape::filled(band, corners, fill));
    // a border round the band and the contents under it (they read as one card)
    if let (true, Some(body)) = (joined, &r.body_response) {
        let card = egui::Rect::from_min_max(band.min, egui::pos2(band.max.x, body.rect.bottom()));
        ui.painter().rect_stroke(card, 4, egui::Stroke::new(1.0, card_border()), egui::StrokeKind::Inside);
    }
    (r, hit.clicked())
}

/// One of a long list of folded sections in a side panel (the analyses): every row sits on a band, the open one lighter, bold, and boxed
/// with its contents, so the open ones stand out. The whole row is the click target and
/// shows `hint` on hover. The open state is kept by `id`. Returns what `body` returns while the section is open.
#[track_caller]
pub fn section_header<R>(ui: &mut egui::Ui, id: egui::Id, default_open: bool, title: &str, hint: &str, body: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    section_header_marked(ui, id, default_open, title, hint, None, false, body)
}

/// `section_header` with a green ✓ at the right end of the band when `done` (the analysis has a result), and a slot for an icon
/// before the title (`Some(None)`: the slot is kept empty, so the titles of a list line up).
#[allow(clippy::too_many_arguments)]
#[track_caller]
pub fn section_header_marked<R>(ui: &mut egui::Ui, id: egui::Id, default_open: bool, title: &str, hint: &str, icon: Option<Option<crate::icons::Icon>>, done: bool, body: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    // open or closed, for the sheet's rules of a state (`section:open { … }`); before the first frame: as it will begin
    let is_open = egui::collapsing_header::CollapsingState::load(ui.ctx(), id).map_or(default_open, |s| s.is_open());
    crate::style::dom::scope(ui, if is_open { "section:open" } else { "section:closed" }, |ui| {
        // the style sheet may say otherwise (`section { open: false; }`)
        let default_open = crate::style::dom::own_value(ui, "open").and_then(|v| crate::style::switch_of(&v)).unwrap_or(default_open);
        section_band(ui, id, default_open, title, hint, icon, done, body)
    })
}

/// The band of a fold and its contents; also the fold the style sheet asks for (`collapsible`, `dom::scope`). In an accordion (an
/// ancestor with `accordion: true` in the style sheet) opening one closes the others.
#[allow(clippy::too_many_arguments)]
pub(crate) fn section_band<R>(ui: &mut egui::Ui, id: egui::Id, default_open: bool, title: &str, hint: &str, icon: Option<Option<crate::icons::Icon>>, done: bool, body: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    // the contents are indented, which egui allows only in a column: a fold the style sheet puts in a row (a heading beside its
    // (?) mark) is laid out as a column of its own there
    if !ui.layout().is_vertical() {
        return ui.vertical(|ui| section_band(ui, id, default_open, title, hint, icon, done, body)).inner;
    }
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
    let accordion = crate::style::dom::accordion(ui);
    if let Some(group) = accordion
        && state.is_open()
    {
        // the open one of the group: the first open one claims it, the one opened last takes it over
        match ui.ctx().data(|d| d.get_temp::<egui::Id>(group)) {
            Some(other) if other != id => state.set_open(false),
            Some(_) => {}
            None => ui.ctx().data_mut(|d| {
                d.insert_temp(group, id);
            }),
        }
    }
    let open = state.is_open();
    let (row, hit) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ui.spacing().interact_size.y), egui::Sense::click());
    let fill = section_fill_in(ui, open, hit.hovered());
    // an open section's band joins the box under it: square at the bottom, no air below
    let low = if open { 0 } else { 4 };
    let band = if open { row.expand2(egui::vec2(0.0, 0.0)) } else { row.expand2(egui::vec2(0.0, 1.0)) };
    ui.painter().rect_filled(band, egui::CornerRadius { nw: 4, ne: 4, sw: low, se: low }, fill);
    // the fold arrow turns from pointing right to pointing down as the section opens
    let colour = if open { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
    let spin = egui::emath::Rot2::from_angle(state.openness(ui.ctx()) * std::f32::consts::FRAC_PI_2);
    let centre = egui::pos2(row.min.x + 4.0 + ui.spacing().icon_width / 2.0, row.center().y);
    let r = 4.5;
    let points = [egui::vec2(-r * 0.5, -r), egui::vec2(r, 0.0), egui::vec2(-r * 0.5, r)].map(|p| centre + spin * p).to_vec();
    ui.painter().add(egui::Shape::convex_polygon(points, colour, egui::Stroke::NONE));
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(i18n::tr_dyn(title), font, colour);
    let mut text_x = row.min.x + 4.0 + ui.spacing().icon_width + 6.0;
    if let Some(slot) = icon {
        let side = row.height() - 6.0;
        if let Some(icon) = slot {
            let r = egui::Rect::from_min_size(egui::pos2(text_x, row.center().y - side / 2.0), egui::vec2(side, side));
            crate::icons::paint(ui.painter(), r, icon, colour);
        }
        text_x += side + 6.0;
    }
    let pos = egui::pos2(text_x, row.center().y - galley.size().y / 2.0);
    // bold while open: draw twice, a pixel apart (the font has no bold face)
    if open {
        ui.painter().galley(pos + egui::vec2(0.6, 0.0), galley.clone(), colour);
    }
    ui.painter().galley(pos, galley, colour);
    if done {
        let font = egui::TextStyle::Button.resolve(ui.style());
        ui.painter().text(egui::pos2(row.max.x - 8.0, row.center().y), egui::Align2::RIGHT_CENTER, "✓", font, crate::theme::ok());
    }
    let hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(i18n::tr_dyn(hint));
    // the band already shows what belongs to the section: no guide line, and a narrow indent (the panel is only so wide)
    let mut bottom = row.bottom();
    let out = ui
        .scope(|ui| {
            ui.visuals_mut().indent_has_left_vline = false;
            let indent = ui.spacing().indent;
            ui.spacing_mut().indent = 8.0;
            ui.spacing_mut().item_spacing.y = 0.0;
            state
                .show_body_indented(&hit, ui, |ui| {
                    // the contents stand on the panel's own ground, as wide as the band, inside a border drawn round band and contents
                    let framed = egui::Frame::new()
                        .outer_margin(egui::Margin { left: -(ui.spacing().indent as i8), right: 0, top: 0, bottom: 0 })
                        .inner_margin(egui::Margin::symmetric(6, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = crate::theme::ROW_GAP;
                            ui.spacing_mut().indent = indent;
                            body(ui)
                        });
                    bottom = framed.response.rect.bottom();
                    framed.inner
                })
                .map(|r| r.inner)
        })
        .inner;
    if out.is_some() {
        let frame = egui::Rect::from_min_max(row.min, egui::pos2(row.max.x, bottom));
        ui.painter().rect_stroke(frame, 4, egui::Stroke::new(1.0, card_border()), egui::StrokeKind::Inside);
    }
    if hit.clicked() {
        state.toggle(ui);
        if let Some(group) = accordion
            && state.is_open()
        {
            ui.ctx().data_mut(|d| {
                d.insert_temp(group, id);
            });
        }
    }
    state.store(ui.ctx());
    out
}

/// A bordered box without a heading, square on top, for what hangs from the bar just above it (the settings of the picked tool) and goes
/// away with it: the same border and inner margin as the cards of the folds, no band and no arrow.
#[track_caller]
pub fn plain_card<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    card_with_corners(ui, egui::CornerRadius { nw: 0, ne: 0, sw: 4, se: 4 }, body)
}

/// The same box standing on its own (round on all four corners): the settings of the picked tool under the board's tool bars.
#[track_caller]
pub fn round_card<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    card_with_corners(ui, egui::CornerRadius::same(4), body)
}

#[track_caller]
fn card_with_corners<R>(ui: &mut egui::Ui, corners: egui::CornerRadius, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    crate::style::dom::scope(ui, "card", |ui| card_frame(ui, corners, body))
}

fn card_frame<R>(ui: &mut egui::Ui, corners: egui::CornerRadius, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let framed = egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, card_border()))
        .corner_radius(corners)
        .inner_margin(egui::Margin::symmetric(6, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = crate::theme::ROW_GAP;
            body(ui)
        });
    framed.inner
}

/// A row of text buttons joined into one bar (equal widths, square where they meet, a faint line between): the buttons of one purpose
/// ("make or reuse a part"). `items` is `(label, why_not)`: `None` for a usable button, else why it cannot be pressed now (shown on hover,
/// like `unless`). The responses come back in the same order, for the caller's hover text and clicks.
#[track_caller]
pub fn segment_row(ui: &mut egui::Ui, items: &[(&str, Option<&str>)]) -> Vec<egui::Response> {
    segment_bar(ui, items, None)
}

/// `segment_row` with an icon before some labels (`(icon, label, why_not)`), and `lit` the one shown pressed (the pick while it is
/// on).
#[track_caller]
pub fn segment_row_icons(ui: &mut egui::Ui, items: &[(Option<crate::icons::Icon>, &str, Option<&str>)], lit: Option<usize>) -> Vec<egui::Response> {
    segment_bar_icons(ui, items, lit)
}

/// The same bar for choosing one of several: `selected` is the one in effect (filled with the selection colour, bold). The responses come
/// back in order; a click on one is the choice.
#[track_caller]
pub fn segment_bar(ui: &mut egui::Ui, items: &[(&str, Option<&str>)], selected: Option<usize>) -> Vec<egui::Response> {
    let items: Vec<_> = items.iter().map(|(l, w)| (None, *l, *w)).collect();
    crate::style::dom::scope(ui, "segment", |ui| {
        // the style sheet may ask for a pull-down in place of the bar (`segment { as: dropdown; }`): the same choice, less room
        match selected.filter(|_| as_dropdown(ui)) {
            Some(now) => segment_dropdown(ui, &items, now),
            None => segment_buttons(ui, &items, selected),
        }
    })
}

/// Whether the style sheet turns the scope this `ui` is in into a pull-down (`as: dropdown`).
fn as_dropdown(ui: &egui::Ui) -> bool {
    crate::style::dom::own_value(ui, "as").is_some_and(|v| v.trim() == "dropdown")
}

/// The choice of a `segment_bar` as a pull-down. The responses are the rows of the open list (a click on one is the choice, as on
/// the bar's buttons); while the list is closed they are of nothing on the screen, never clicked.
fn segment_dropdown(ui: &mut egui::Ui, items: &[(Option<crate::icons::Icon>, &str, Option<&str>)], now: usize) -> Vec<egui::Response> {
    let id = ui.next_auto_id();
    let mut out = Vec::new();
    let text = items.get(now).map(|(_, l, _)| i18n::tr_dyn(l)).unwrap_or_default();
    egui::ComboBox::from_id_salt(("segment_dropdown", id)).selected_text(text).width(ui.available_width()).show_ui(ui, |ui| {
        for (n, (_, label, why_not)) in items.iter().enumerate() {
            out.push(match why_not {
                // (not to be chosen now: its words faint, the reason on hover, as on the bar)
                Some(m) => ui.add(egui::Label::new(egui::RichText::new(i18n::tr_dyn(label)).weak()).sense(egui::Sense::hover())).on_hover_text(egui::RichText::new(i18n::tr_dyn(m)).color(crate::theme::warn())),
                None => ui.selectable_label(n == now, i18n::tr_dyn(label)),
            });
        }
    });
    if out.is_empty() {
        out = (0..items.len()).map(|n| ui.interact(egui::Rect::NOTHING, id.with(n), egui::Sense::hover())).collect();
    }
    out
}

#[track_caller]
fn segment_bar_icons(ui: &mut egui::Ui, items: &[(Option<crate::icons::Icon>, &str, Option<&str>)], selected: Option<usize>) -> Vec<egui::Response> {
    crate::style::dom::scope(ui, "segment", |ui| segment_buttons(ui, items, selected))
}

fn segment_buttons(ui: &mut egui::Ui, items: &[(Option<crate::icons::Icon>, &str, Option<&str>)], selected: Option<usize>) -> Vec<egui::Response> {
    let mut out = Vec::new();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let width = ui.available_width() / items.len() as f32;
        let height = ui.spacing().interact_size.y;
        for (n, (icon, label, why_not)) in items.iter().enumerate() {
            let enabled = &why_not.is_none();
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), if *enabled { egui::Sense::click() } else { egui::Sense::hover() });
            let widgets = &ui.visuals().widgets;
            let chosen = selected == Some(n);
            let (fill, stroke) = if chosen {
                (ui.visuals().selection.bg_fill, widgets.inactive.bg_stroke)
            } else if *enabled && (resp.hovered() || resp.has_focus()) {
                (widgets.hovered.weak_bg_fill, widgets.hovered.bg_stroke)
            } else {
                (widgets.inactive.weak_bg_fill, widgets.inactive.bg_stroke)
            };
            let first = if n == 0 { 4 } else { 0 };
            let last = if n + 1 == items.len() { 4 } else { 0 };
            let corners = egui::CornerRadius { nw: first, sw: first, ne: last, se: last };
            ui.painter().rect(rect, corners, fill, stroke, egui::StrokeKind::Inside);
            if last == 0 {
                ui.painter().vline(rect.max.x - 0.5, rect.y_range().shrink(4.0), egui::Stroke::new(1.0, widgets.noninteractive.bg_stroke.color));
            }
            let colour = if chosen { ui.visuals().selection.stroke.color } else if *enabled { ui.style().interact(&resp).text_color() } else { widgets.noninteractive.text_color().gamma_multiply(0.5) };
            // a label longer than its cell (English is often longer than the Japanese it was sized for) first gets a size or two
            // smaller (never a size at which this font loses its thin minus: `theme::readable_size`), then is cut with "…"
            let text = i18n::tr_dyn(label);
            let base = egui::TextStyle::Button.resolve(ui.style());
            let side = height - 6.0;
            let room = width - 8.0 - if icon.is_some() { side + 2.0 } else { 0.0 };
            let ppp = ui.ctx().pixels_per_point();
            let smaller = |by: f32| crate::theme::readable_size((base.size - by).round(), ppp);
            let mut galley = ui.painter().layout_no_wrap(text.clone(), base.clone(), colour);
            for by in [1.0, 2.0] {
                if galley.size().x <= room {
                    break;
                }
                galley = ui.painter().layout_no_wrap(text.clone(), egui::FontId::new(smaller(by), base.family.clone()), colour);
            }
            if galley.size().x > room {
                let mut job = egui::text::LayoutJob::simple_singleline(text, egui::FontId::new(smaller(2.0), base.family.clone()), colour);
                job.wrap = egui::text::TextWrapping { max_width: room, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
                galley = ui.painter().layout_job(job);
            }
            // the icon before the label, the two centred together
            let iw = if icon.is_some() { side + 2.0 } else { 0.0 };
            let left = rect.center().x - (iw + galley.size().x) / 2.0;
            if let Some(i) = icon {
                crate::icons::paint(ui.painter(), egui::Rect::from_min_size(egui::pos2(left, rect.center().y - side / 2.0), egui::vec2(side, side)), *i, colour);
            }
            ui.painter().galley(egui::pos2(left + iw, rect.center().y - galley.size().y / 2.0), galley, colour);
            out.push(match why_not {
                Some(m) => resp.on_hover_text(egui::RichText::new(i18n::tr_dyn(m)).color(crate::theme::warn())),
                None => resp,
            });
        }
    });
    out
}

/// The contents of an open `band_header(.., flush: true, ..)`: on the panel's own ground, as wide as the band (it steps back out over the
/// indent), with a little air inside; `band_header` draws the border round band and contents.
#[track_caller]
pub fn well<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    crate::style::dom::scope(ui, "well", |ui| well_frame(ui, body))
}

fn well_frame<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .outer_margin(egui::Margin { left: -(ui.spacing().indent as i8), right: 0, top: 0, bottom: 0 })
        .inner_margin(egui::Margin::symmetric(6, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = crate::theme::ROW_GAP;
            body(ui)
        })
        .inner
}

/// Where a guide or table window first opens: just right of the left panel, so the panel it talks about ("左の…") stays in view
/// and the buttons in it can still be pressed (egui would open it in the top-left corner, on top of the panel).
pub fn beside_panel() -> egui::Pos2 {
    egui::pos2(crate::panel_width() + 14.0, 56.0)
}

/// The contents of a window, marked for the style sheet (`body`): what the sheet says of the window (`window#設定 { … }`, by its
/// title) reaches everything in it, and `window#設定 body { … }` is the contents alone.
#[track_caller]
pub fn window_body<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    crate::style::dom::scope(ui, "body", body)
}

/// A row of tabs: each tab is a button, the chosen one is filled and underlined, and a line runs under the row, so it reads as tabs and
/// not as a few words. `tabs` is `(value, label, hover text)`; an empty hover text shows none. The row wraps when the window is narrow.
#[track_caller]
pub fn tab_bar<T: PartialEq + Copy>(ui: &mut egui::Ui, current: &mut T, tabs: &[(T, &str, &str)]) {
    crate::style::dom::scope(ui, "tabs", |ui| if as_dropdown(ui) { tab_dropdown(ui, current, tabs) } else { tab_row(ui, current, tabs) })
}

/// The tabs as a pull-down (`tabs { as: dropdown; }` in the style sheet): for a row of many tabs in a narrow place.
fn tab_dropdown<T: PartialEq + Copy>(ui: &mut egui::Ui, current: &mut T, tabs: &[(T, &str, &str)]) {
    let id = ui.next_auto_id();
    let text = tabs.iter().find(|t| t.0 == *current).map(|t| i18n::tr_dyn(t.1)).unwrap_or_default();
    egui::ComboBox::from_id_salt(("tab_dropdown", id)).selected_text(egui::RichText::new(text).strong()).show_ui(ui, |ui| {
        for &(value, label, hover) in tabs {
            let r = ui.selectable_label(*current == value, i18n::tr_dyn(label));
            let r = if hover.is_empty() { r } else { r.on_hover_text(i18n::tr_dyn(hover)) };
            if r.clicked() {
                *current = value;
            }
        }
    });
    ui.add_space(6.0);
}

fn tab_row<T: PartialEq + Copy>(ui: &mut egui::Ui, current: &mut T, tabs: &[(T, &str, &str)]) {
    let accent = crate::theme::info();
    let row = ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for &(value, label, hover) in tabs {
            let selected = *current == value;
            let text = egui::RichText::new(i18n::tr_dyn(label)).size(14.0);
            let (text, fill) = if selected {
                (text.strong().color(ui.visuals().selection.stroke.color), ui.visuals().selection.bg_fill)
            } else {
                (text, ui.visuals().widgets.inactive.weak_bg_fill)
            };
            let r = ui.add(egui::Button::new(text).fill(fill).min_size(egui::vec2(72.0, 26.0)).corner_radius(egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }));
            let r = if hover.is_empty() { r } else { r.on_hover_text(i18n::tr_dyn(hover)) };
            if selected {
                ui.painter().hline(r.rect.x_range(), r.rect.bottom(), egui::Stroke::new(3.0, accent));
            }
            if r.clicked() {
                *current = value;
            }
        }
    });
    // the line under the whole row (the chosen tab's underline sits on it)
    let y = row.response.rect.bottom() + 1.0;
    let x = ui.max_rect().x_range();
    ui.painter().hline(x, y, egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color));
    ui.add_space(6.0);
}

/// The warning lines of an analysis: one line is shown as it is; several are folded under "⚠ 警告 N 件" (closed), so a long list
/// does not push the result down. A line that `calm` accepts is a note, not a warning (blue, not counted).
#[track_caller]
pub fn warning_lines(ui: &mut egui::Ui, id: &str, lines: &[String], calm: impl Fn(&str) -> bool) {
    crate::style::dom::scope(ui, "warnings", |ui| warning_lines_in(ui, id, lines, calm))
}

fn warning_lines_in(ui: &mut egui::Ui, id: &str, lines: &[String], calm: impl Fn(&str) -> bool) {
    let (notes, warns): (Vec<&String>, Vec<&String>) = lines.iter().partition(|w| calm(w));
    for w in notes {
        ui.colored_label(crate::theme::info(), format!("ⓘ {}", i18n::tr_dyn(w)));
    }
    match warns.len() {
        0 => {}
        1 => {
            ui.colored_label(crate::theme::warn(), i18n::tr_dyn(warns[0]));
        }
        n => {
            egui::CollapsingHeader::new(egui::RichText::new(i18n::trf!("⚠ 警告 {n} 件")).color(crate::theme::warn()))
                .id_salt(id)
                .default_open(false)
                .show(ui, |ui| {
                    for w in warns {
                        ui.colored_label(crate::theme::warn(), i18n::tr_dyn(w));
                    }
                })
                .header_response
                .on_hover_text(i18n::tr("解析で見つかった注意です。押すと全部を出します"));
        }
    }
}


/// The turning of a drum of `n` rows `row` high: the mouse wheel over it (whole rows, the panel under it not scrolling as well) and a
/// drag (a row for every row's height moved).
fn drum_turn(ui: &mut egui::Ui, id: egui::Id, resp: &egui::Response, selected: &mut usize, n: usize, row: f32) {
    let turn = |sel: &mut usize, k: i32| *sel = (*sel as i32 + k).clamp(0, n as i32 - 1) as usize;
    // the wheel: whole rows, from deltas added up (a touchpad sends many small ones); the panel under it must not scroll as well
    let acc_id = id.with("wheel");
    if resp.hovered() {
        // the wheel as it turns (the smoothed delta arrives over several frames, which made the drum lag behind the wheel); the
        // smoothed one is used up too, so the panel under the drum does not scroll
        let dy: f32 = ui.input(|i| {
            i.raw
                .events
                .iter()
                .map(|e| match e {
                    egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, .. } => delta.y,
                    // a notch of a wheel: one row, like the 40 points of a smoothed notch
                    egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta, .. } => delta.y * 40.0,
                    egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Page, delta, .. } => delta.y * 40.0 * 5.0,
                    _ => 0.0,
                })
                .sum()
        });
        ui.input_mut(|i| {
            i.smooth_scroll_delta = egui::Vec2::ZERO;
        });
        if dy != 0.0 {
            let mut acc = ui.data(|d| d.get_temp::<f32>(acc_id)).unwrap_or(0.0) + dy;
            while acc.abs() >= 40.0 {
                // the wheel turned up shows the rows above: the smaller values
                turn(selected, if acc > 0.0 { -1 } else { 1 });
                acc -= 40.0 * acc.signum();
            }
            ui.data_mut(|d| d.insert_temp(acc_id, acc));
        }
    }
    // a drag: one row for every row's height moved, the drum following the hand
    let drag_id = id.with("drag");
    if resp.dragged() {
        let mut acc = ui.data(|d| d.get_temp::<f32>(drag_id)).unwrap_or(0.0) + resp.drag_delta().y;
        while acc.abs() >= row {
            turn(selected, if acc > 0.0 { -1 } else { 1 });
            acc -= row * acc.signum();
        }
        ui.data_mut(|d| d.insert_temp(drag_id, acc));
    } else {
        ui.data_mut(|d| d.remove::<f32>(drag_id));
    }
}

/// A drum of named rows to open one from (the analysis tab's "すべての解析"): `rows` shown at once, each item `(name, side)` with the
/// name on the left and `side` (its group) dim on the right; `lit` the item drawn in the accent colour (the open one), `marked` the
/// items with a ★ at their right. The wheel or a drag turns it and opens nothing; a click on a row turns to it and
/// opens it, Enter over the drum opens the middle item (the second value). `star` is the room kept at the middle row's right for a button the caller puts there.
#[allow(clippy::too_many_arguments)]
pub fn drum_list(ui: &mut egui::Ui, id: egui::Id, items: &[(String, String)], selected: &mut usize, rows: usize, lit: Option<usize>, marked: &[bool], star: f32) -> (egui::Response, bool) {
    const ROW: f32 = 22.0;
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, ROW * rows as f32), egui::Sense::click_and_drag());
    let n = items.len();
    if n == 0 {
        return (resp, false);
    }
    *selected = (*selected).min(n - 1);
    drum_turn(ui, id, &resp, selected, n, ROW);
    let mut open = false;
    if resp.clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        let k = ((p.y - rect.center().y) / ROW).round() as i32;
        // (a click past the first or the last item is on nothing)
        if let Some(i) = selected.checked_add_signed(k as isize).filter(|i| *i < n) {
            *selected = i;
            open = true;
        }
    }
    if resp.hovered() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        open = true;
    }
    let pos = ui.ctx().animate_value_with_time(id.with("anim"), *selected as f32, 0.12);
    let painter = ui.painter_at(rect);
    let v = ui.visuals();
    painter.rect_filled(rect, 4.0, v.extreme_bg_color);
    let band = egui::Rect::from_center_size(rect.center(), egui::vec2(width, ROW));
    painter.rect_filled(band, 3.0, v.selection.bg_fill.gamma_multiply(0.45));
    painter.rect_stroke(band, 3.0, egui::Stroke::new(1.0, v.selection.stroke.color.gamma_multiply(0.6)), egui::StrokeKind::Inside);
    let half = rows as f32 / 2.0;
    let first = (pos - half - 1.0).floor().max(0.0) as usize;
    let last = ((pos + half + 1.0).ceil() as usize).min(n - 1);
    for (i, (name, side)) in items.iter().enumerate().take(last + 1).skip(first) {
        let off = i as f32 - pos;
        // (never so dim that the outer rows cannot be read: they are there to be clicked)
        let fade = 0.55 + 0.45 * (1.0 - off.abs() / (half + 0.5)).clamp(0.0, 1.0);
        let middle = off.abs() < 0.5;
        let y = rect.center().y + off * ROW;
        let base = if lit == Some(i) { crate::theme::info() } else { v.text_color() };
        let size = if middle { 15.0 } else { 14.0 };
        // the group dim at the right, left of the ★ (the middle row's star button, or the mark of a kept one): on the first row of
        // its group only, so it reads as a heading and leaves the names their room
        let right = rect.max.x - 6.0 - star;
        let first_of_group = i == 0 || items[i - 1].1 != *side;
        let mut room = right - rect.min.x - 8.0;
        if first_of_group {
            let g = painter.layout_no_wrap(side.clone(), egui::FontId::proportional(12.0), v.weak_text_color().gamma_multiply(fade));
            room -= g.size().x + 10.0;
            painter.galley(egui::pos2(right - g.size().x, y - g.size().y / 2.0), g, egui::Color32::PLACEHOLDER);
        }
        // the name, cut with "…" where it would run into the group
        let mut job = egui::text::LayoutJob::simple_singleline(name.clone(), egui::FontId::proportional(size), base.gamma_multiply(fade));
        job.wrap = egui::text::TextWrapping { max_width: room.max(20.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
        let g = painter.layout_job(job);
        painter.galley(egui::pos2(rect.min.x + 8.0, y - g.size().y / 2.0), g, egui::Color32::PLACEHOLDER);
        if !middle && marked.get(i).copied().unwrap_or(false) {
            painter.text(egui::pos2(rect.max.x - 6.0 - star / 2.0, y), egui::Align2::CENTER_CENTER, "★", egui::FontId::proportional(13.0), crate::theme::warn().gamma_multiply(fade));
        }
    }
    painter.rect_stroke(rect, 4.0, egui::Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color), egui::StrokeKind::Inside);
    (resp, open)
}

/// A drum roll (the wheel of a slot machine or a phone's date picker): `items` stacked on a drum, the middle row is the chosen one.
/// The mouse wheel, a drag up or down and a click on a row above or below turn it; it eases to the new row. Items that `usable`
/// marks false are drawn faint (they can still be reached, so the drum never jumps over a row); while one of them is chosen the
/// frame is the warning colour. Returns true when `selected` changed.
pub fn drum(ui: &mut egui::Ui, id: egui::Id, items: &[String], usable: &[bool], selected: &mut usize, width: f32) -> egui::Response {
    const ROW: f32 = 22.0;
    const ROWS: f32 = 5.0;
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(width, ROW * ROWS), egui::Sense::click_and_drag());
    let n = items.len();
    if n == 0 {
        return resp;
    }
    *selected = (*selected).min(n - 1);
    let before = *selected;
    let turn = |sel: &mut usize, k: i32| *sel = (*sel as i32 + k).clamp(0, n as i32 - 1) as usize;
    drum_turn(ui, id, &resp, selected, n, ROW);
    if resp.clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        turn(selected, ((p.y - rect.center().y) / ROW).round() as i32);
    }
    // drawing: the rows around the eased position, fading away from the middle
    let pos = ui.ctx().animate_value_with_time(id.with("anim"), *selected as f32, 0.12);
    let painter = ui.painter_at(rect);
    let v = ui.visuals();
    painter.rect_filled(rect, 4.0, v.extreme_bg_color);
    let band = egui::Rect::from_center_size(rect.center(), egui::vec2(width, ROW));
    painter.rect_filled(band, 3.0, v.selection.bg_fill.gamma_multiply(0.45));
    painter.rect_stroke(band, 3.0, egui::Stroke::new(1.0, v.selection.stroke.color.gamma_multiply(0.6)), egui::StrokeKind::Inside);
    let first = (pos - ROWS / 2.0 - 1.0).floor().max(0.0) as usize;
    let last = ((pos + ROWS / 2.0 + 1.0).ceil() as usize).min(n - 1);
    for (i, item) in items.iter().enumerate().take(last + 1).skip(first) {
        let off = i as f32 - pos;
        let fade = (1.0 - off.abs() / (ROWS / 2.0 + 0.5)).clamp(0.0, 1.0);
        let base = if usable.get(i).copied().unwrap_or(true) { v.text_color() } else { v.weak_text_color().gamma_multiply(0.6) };
        let size = if off.abs() < 0.5 { 15.0 } else { 14.0 };
        painter.text(
            egui::pos2(rect.center().x, rect.center().y + off * ROW),
            egui::Align2::CENTER_CENTER,
            item,
            egui::FontId::proportional(size),
            base.gamma_multiply(0.25 + 0.75 * fade),
        );
    }
    // a chosen row that is not made: the frame turns the warning colour (the card says why in a short line)
    let frame = if usable.get(*selected).copied().unwrap_or(true) { egui::Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color) } else { egui::Stroke::new(2.0, crate::theme::warn()) };
    painter.rect_stroke(rect, 4.0, frame, egui::StrokeKind::Inside);
    if *selected != before {
        resp.mark_changed();
    }
    resp
}

#[cfg(test)]
mod why_not_tests {
    /// Every greyed-out control says why (ui-rules.md, 2026-11-17): `ui.add_enabled` / `add_enabled_ui` only inside this file's helpers
    /// (`unless`, `unless_ui`, `primary_button_wide`); everywhere else they take the reason.
    #[test]
    fn no_greyed_out_control_without_a_reason() {
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") && p.file_name().is_some_and(|n| n != "widgets.rs") {
                    let text = std::fs::read_to_string(&p).unwrap();
                    for (k, line) in text.lines().enumerate() {
                        if line.contains(".add_enabled(") || line.contains(".add_enabled_ui(") {
                            out.push(format!("{}:{}", p.display(), k + 1));
                        }
                    }
                }
            }
        }
        let mut found = vec![];
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        assert!(found.is_empty(), "use crate::widgets::unless / unless_ui with the reason instead of add_enabled: {found:?}");
    }
}

#[cfg(test)]
mod drum_list_tests {
    use super::*;

    /// One frame of a 200 × 300 panel with the drum at its top; returns the drum's rectangle and whether it opened its middle row.
    fn frame(ctx: &egui::Context, selected: &mut usize, events: Vec<egui::Event>) -> (egui::Rect, bool) {
        let items: Vec<(String, String)> = (0..12).map(|i| (format!("item {i}"), if i < 6 { "A".into() } else { "B".into() })).collect();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 300.0))), events, ..Default::default() };
        let mut out = (egui::Rect::NOTHING, false);
        let mut f = ctx.run_ui(input, |ui| {
            let (r, open) = drum_list(ui, egui::Id::new("t"), &items, selected, 9, None, &[], 20.0);
            out = (r.rect, open);
        });
        f.textures_delta.clear();
        out
    }

    fn click(p: egui::Pos2) -> Vec<Vec<egui::Event>> {
        let b = |pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        vec![vec![egui::Event::PointerMoved(p)], vec![b(true)], vec![b(false)]]
    }

    /// A click on a row opens that row, at the middle or off it; past the last item it opens nothing.
    #[test]
    fn a_click_opens_the_row_under_it() {
        let ctx = egui::Context::default();
        let mut sel = 5;
        let (rect, _) = frame(&ctx, &mut sel, vec![]);
        let mut opened = false;
        for ev in click(rect.center() + egui::vec2(0.0, 2.0 * 22.0)) {
            opened |= frame(&ctx, &mut sel, ev).1;
        }
        assert_eq!((sel, opened), (7, true), "two rows down");
        (sel, opened) = (11, false);
        for ev in click(rect.center() + egui::vec2(0.0, 2.0 * 22.0)) {
            opened |= frame(&ctx, &mut sel, ev).1;
        }
        assert_eq!((sel, opened), (11, false), "past the last item");
    }
}
