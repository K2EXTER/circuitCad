//! 「写した表を貼る…」(候補 Q26): a pin table copied out of a spreadsheet, a web page or a PDF as text, pasted as it is. The text is cut into
//! cells (tabs, commas, bars, wide spaces, single spaces, or one cell a line), the columns are guessed and can be changed over the
//! table, and the pins go into the pin table.

use super::PartForm;
use super::origin::Field;
use super::pintable::{PinRow, csv_cells, csv_column, csv_kind, csv_side, text_of};
use datasheet::Table;
use eframe::egui;
use sch_core::PinKind;

/// What a column of the pasted table holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Role {
    Skip,
    Number,
    Name,
    /// Number and name in one cell ("1 OUT").
    Both,
    Kind,
    Side,
}

const ROLES: &[(Role, &str, &str)] = &[
    (Role::Skip, "使わない", "説明など、ピン表に入れない列"),
    (Role::Number, "番号", "ピンの番号 (1・2・3 … か A1・B2 …)。「1, 5」のように 2 つ書いてあれば、2 本のピンにします"),
    (Role::Name, "名前", "ピンの名前 (VCC・GND・IN+ …)。空白のあとは使いません"),
    (Role::Both, "番号と名前", "1 つのセルに番号と名前の両方がある列 (1 OUT)"),
    (Role::Kind, "種類", "入力・出力・電源など (I・O・I/O・P・Input・Power …)。分からない書き方のときは、名前から決まるものだけ入れます"),
    (Role::Side, "向き", "記号のどちらの辺に出すか (left・right・top・bottom、左・右・上・下)"),
];

/// How the text was cut into cells, in words for the person.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Cut {
    Tabs,
    Bars,
    Commas,
    WideSpaces,
    Spaces,
    OneALine,
}

impl Cut {
    fn label(self) -> &'static str {
        match self {
            Cut::Tabs => "タブで区切られた表として読みました",
            Cut::Bars => "縦棒 (|) で区切られた表として読みました",
            Cut::Commas => "コンマで区切られた表として読みました",
            Cut::WideSpaces => "2 つ以上の空白で区切られた表として読みました",
            Cut::Spaces => "1 つの空白で区切られた文字として読みました (4 列目からあとは 1 つにまとめます)",
            Cut::OneALine => "1 行に 1 つのセルが並んだ文字として読みました",
        }
    }
}

/// The cells of tab-separated text as a spreadsheet copies it: a cell with a line break in it is in quotes.
fn tab_cells(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![vec![String::new()]];
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let cell = rows.last_mut().unwrap().last_mut().unwrap();
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            // (a quote inside a cell is a quote: 0.1")
            '"' if cell.is_empty() => quoted = true,
            '\t' if !quoted => rows.last_mut().unwrap().push(String::new()),
            '\n' if !quoted => rows.push(vec![String::new()]),
            '\n' => cell.push(' '),
            c => cell.push(c),
        }
    }
    rows
}

/// The cells of a line of words: a list of numbers ("1, 5") stays one cell, and from the fourth word on it is one (the description).
fn word_cells(line: &str) -> Vec<String> {
    let mut cells: Vec<String> = vec![];
    for w in line.split_whitespace() {
        let full = cells.len() == 4;
        match cells.last_mut() {
            Some(c) if full || c.ends_with(',') && w.starts_with(|c: char| c.is_ascii_alphanumeric()) => {
                c.push(' ');
                c.push_str(w);
            }
            _ => cells.push(w.to_string()),
        }
    }
    cells
}

/// One cell a line (a PDF viewer copies some tables so): the number of columns that puts 1, 2, 3 … into one of them.
fn folded(lines: &[&str]) -> Option<Vec<Vec<String>>> {
    (2..=5usize).filter(|n| lines.len() >= 2 * n).find_map(|n| {
        (0..n).find_map(|at| {
            // (a heading's cells may stand before the first number)
            let first = lines.iter().position(|l| *l == "1").filter(|p| p % n == at)?;
            let numbers: Vec<&str> = lines[first..].iter().step_by(n).copied().collect();
            let runs = numbers.iter().enumerate().all(|(k, s)| s.parse::<usize>() == Ok(k + 1));
            (numbers.len() >= 2 && runs).then(|| lines.chunks(n).map(|c| c.iter().map(|s| s.to_string()).collect()).collect())
        })
    })
}

/// Cuts pasted text into a table; every row gets as many cells as the widest.
pub(super) fn cut(text: &str) -> (Table, Cut) {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n").replace(['\u{a0}', '\u{3000}'], " ");
    let lines: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect();
    let most = |f: &dyn Fn(&str) -> bool| !lines.is_empty() && lines.iter().filter(|l| f(l)).count() * 2 > lines.len();
    let commas = |l: &str| l.matches(',').count();
    let (mut cells, how): (Vec<Vec<String>>, Cut) = if text.contains('\t') {
        (tab_cells(&text), Cut::Tabs)
    } else if most(&|l| l.matches('|').count() >= 2) {
        let row = |l: &&str| l.trim().trim_matches('|').split('|').map(str::to_string).collect();
        // (the rule under a Markdown table's heading)
        (lines.iter().filter(|l| l.contains(|c: char| c.is_alphanumeric())).map(row).collect(), Cut::Bars)
    } else if !lines.is_empty() && commas(lines[0]) >= 1 && lines.iter().all(|l| csv_cells(l).len() == csv_cells(lines[0]).len() && commas(l) >= 1) {
        (lines.iter().map(|l| csv_cells(l)).collect(), Cut::Commas)
    } else if most(&|l| l.trim().contains("  ")) {
        (lines.iter().map(|l| l.trim().split("  ").filter(|c| !c.trim().is_empty()).map(str::to_string).collect()).collect(), Cut::WideSpaces)
    } else if let Some(rows) = folded(&lines.iter().map(|l| l.trim()).collect::<Vec<_>>()) {
        (rows, Cut::OneALine)
    } else {
        (lines.iter().map(|l| word_cells(l)).collect(), Cut::Spaces)
    };
    for r in &mut cells {
        for c in r.iter_mut() {
            *c = c.split_whitespace().collect::<Vec<_>>().join(" ");
        }
    }
    cells.retain(|r| r.iter().any(|c| !c.is_empty()));
    let columns = cells.iter().map(Vec::len).max().unwrap_or(0);
    for r in &mut cells {
        r.resize(columns, String::new());
    }
    (Table { cells, columns }, how)
}

/// The kind a cell of a type column says: the data sheet's short words (I, O, P), else the longer ones and our own.
fn kind_of(cell: &str) -> Option<PinKind> {
    PinKind::from_io_cell(cell).or_else(|| csv_kind(cell).ok().flatten())
}

/// What each column holds: from the headings when there is a line of them, else from the cells.
pub(super) fn guess_roles(t: &Table) -> Vec<Role> {
    let mut roles = vec![Role::Skip; t.columns];
    let heading = |c: &str| match c.trim_end_matches('.').to_lowercase().as_str() {
        "pin no" | "pin #" | "#" | "ball" | "端子番号" | "端子no" => Some(0),
        "symbol" | "signal" | "端子名" | "記号" | "信号名" | "pin symbol" => Some(1),
        "i/o" | "io" | "pin type" | "入出力" | "属性" => Some(3),
        _ => csv_column(c),
    };
    let put = |roles: &mut Vec<Role>, c: usize, r: Role| {
        if !roles.contains(&r) && roles[c] == Role::Skip {
            roles[c] = r;
        }
    };
    if let Some(head) = t.cells.iter().take(3).find(|r| r.iter().filter(|c| heading(c).is_some()).count() >= 2) {
        for (c, cell) in head.iter().enumerate() {
            match heading(cell) {
                Some(0) => put(&mut roles, c, Role::Number),
                Some(1) => put(&mut roles, c, Role::Name),
                Some(2) => put(&mut roles, c, Role::Side),
                Some(3) => put(&mut roles, c, Role::Kind),
                _ => {}
            }
        }
    }
    if !(roles.contains(&Role::Number) && roles.contains(&Role::Name))
        && let Some((num, name)) = datasheet::guess_columns(t)
    {
        roles.iter_mut().filter(|r| matches!(r, Role::Number | Role::Name)).for_each(|r| *r = Role::Skip);
        if num == name {
            roles[num] = Role::Both;
        } else {
            (roles[num], roles[name]) = (Role::Number, Role::Name);
        }
    }
    // the columns left: mostly kinds, mostly sides, in the rows that are pins
    let pin_rows: Vec<&Vec<String>> = t.cells.iter().filter(|r| !pins_of(&Table { cells: vec![(*r).clone()], columns: t.columns }, &roles).0.is_empty()).collect();
    for (role, is) in [(Role::Kind, (|c: &str| kind_of(c).is_some()) as fn(&str) -> bool), (Role::Side, |c: &str| csv_side(c).is_some_and(|s| !s.is_empty()))] {
        if roles.contains(&role) {
            continue;
        }
        let hits = |c: usize| pin_rows.iter().filter(|r| is(&r[c])).count();
        let best = (0..t.columns).filter(|c| roles[*c] == Role::Skip && hits(*c) >= 2 && hits(*c) * 10 >= pin_rows.len() * 6).max_by_key(|c| hits(*c));
        if let Some(c) = best {
            roles[c] = role;
        }
    }
    roles
}

/// The pins of the table, and the rows that gave none (their cells joined).
pub(super) fn pins_of(t: &Table, roles: &[Role]) -> (Vec<PinRow>, Vec<String>) {
    let at = |r: Role| roles.iter().position(|x| *x == r);
    let columns = at(Role::Both).map(|c| (c, c)).or(at(Role::Number).zip(at(Role::Name)));
    let Some((num, name)) = columns else { return (vec![], vec![]) };
    let mut rows: Vec<PinRow> = vec![];
    let mut left = vec![];
    for r in &t.cells {
        let pins = datasheet::pins_from(&Table { cells: vec![r.clone()], columns: t.columns }, num, name);
        if pins.is_empty() {
            left.push(r.iter().filter(|c| !c.is_empty()).cloned().collect::<Vec<_>>().join(" "));
        }
        for (number, name) in pins {
            if rows.iter().any(|p| p.number == number) {
                continue;
            }
            let kind = at(Role::Kind).and_then(|c| kind_of(&r[c])).or_else(|| PinKind::guess_from_name(&name));
            let side = at(Role::Side).and_then(|c| csv_side(&r[c])).unwrap_or("").to_string();
            rows.push(PinRow { number, name, side, kind, ..PinRow::default() });
        }
    }
    // the order of the whole table's reading (1, 2, 3 …, the pad after them)
    let order: Vec<String> = datasheet::pins_from(t, num, name).into_iter().map(|p| p.0).collect();
    rows.sort_by_key(|p| order.iter().position(|n| *n == p.number).unwrap_or(usize::MAX));
    (rows, left)
}

/// The window's state.
pub struct PinPaste {
    text: String,
    /// The text the table was cut from.
    of: Option<String>,
    table: Table,
    how: Cut,
    roles: Vec<Role>,
}

impl PinPaste {
    pub(super) fn new(text: String) -> Self {
        let mut p = PinPaste { text, of: None, table: Table { cells: vec![], columns: 0 }, how: Cut::Spaces, roles: vec![] };
        p.sync();
        p
    }

    fn sync(&mut self) {
        if self.of.as_deref() != Some(self.text.as_str()) {
            (self.table, self.how) = cut(&self.text);
            self.roles = guess_roles(&self.table);
            self.of = Some(self.text.clone());
        }
    }

    /// Gives a column a role; the column that had it gives it up (number and name in one cell stand for both).
    fn set_role(&mut self, c: usize, r: Role) {
        for x in self.roles.iter_mut() {
            let clash = *x == r || (r == Role::Both && matches!(x, Role::Number | Role::Name)) || (*x == Role::Both && matches!(r, Role::Number | Role::Name));
            if clash {
                *x = Role::Skip;
            }
        }
        self.roles[c] = r;
    }

    /// The table with a role over each column (the rows no pin came from are grey).
    fn table_ui(&mut self, ui: &mut egui::Ui) {
        let mut set = None;
        egui::ScrollArea::both().id_salt("pin_paste_table").max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("pin_paste_grid").striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
                for (c, role) in self.roles.iter().enumerate() {
                    let shown = ROLES.iter().find(|r| r.0 == *role).map_or("", |r| r.1);
                    egui::ComboBox::from_id_salt(("pin_paste_role", c)).selected_text(i18n::tr(shown)).width(92.0).show_ui(ui, |ui| {
                        for (r, label, tip) in ROLES {
                            if ui.selectable_label(role == r, i18n::tr(label)).on_hover_text(i18n::tr(tip)).clicked() {
                                set = Some((c, *r));
                            }
                        }
                    }).response.on_hover_text(i18n::tr("この列に何が書いてあるか。違っていたら選び直します"));
                }
                ui.end_row();
                for r in &self.table.cells {
                    let used = !pins_of(&Table { cells: vec![r.clone()], columns: self.table.columns }, &self.roles).0.is_empty();
                    for (c, cell) in r.iter().enumerate() {
                        let short: String = if cell.chars().count() > 34 { cell.chars().take(33).chain(['…']).collect() } else { cell.clone() };
                        let mut t = egui::RichText::new(short).small();
                        if !used || self.roles[c] == Role::Skip {
                            t = t.weak();
                        }
                        let l = ui.label(t);
                        if cell.chars().count() > 34 {
                            l.on_hover_text(cell);
                        }
                    }
                    ui.end_row();
                }
            });
        });
        if let Some((c, r)) = set {
            self.set_role(c, r);
        }
    }
}

impl PartForm {
    /// `--form-paste FILE`: the window with the file's text pasted.
    pub fn paste_pins(&mut self, text: String) {
        self.pin_paste = Some(PinPaste::new(text));
    }

    pub(super) fn pin_paste_window(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.pin_paste.take() else { return };
        let (mut open, mut done) = (true, None);
        egui::Window::new(i18n::tr("写した表をピン表に貼る")).open(&mut open).default_size([620.0, 560.0]).resizable(true).show(ctx, |ui| {
            crate::widgets::window_body(ui, |ui| {
                ui.label(i18n::tr("表計算・Web のページ・PDF で表を選んでコピーし、ここに貼ります。書き直す必要はありません"));
                egui::ScrollArea::vertical().id_salt("pin_paste_text").max_height(130.0).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut p.text).desired_rows(6).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace).hint_text("PIN\tNAME\tI/O\tDESCRIPTION\n1\tOUT\tO\tOutput\n2\tGND\t—\tGround"))
                        .on_hover_text(i18n::tr("Ctrl+V で貼ります。区切りはタブ・コンマ・縦棒・空白のどれでもよく、見出しの行や説明の列があっても構いません"));
                });
                p.sync();
                if p.table.columns == 0 {
                    return;
                }
                ui.label(egui::RichText::new(i18n::tr(p.how.label())).small().weak());
                p.table_ui(ui);
                let (rows, left) = pins_of(&p.table, &p.roles);
                let has = |r: Role| p.roles.contains(&r);
                let why_not = if !(has(Role::Both) || has(Role::Number) && has(Role::Name)) {
                    Some("表の上で、番号の列と名前の列を選んでください")
                } else if rows.is_empty() {
                    Some("番号と名前のそろった行がありません。列の選び方を確かめてください")
                } else {
                    None
                };
                ui.add_space(4.0);
                if let Some(w) = why_not {
                    ui.colored_label(crate::theme::warn(), i18n::tr(w));
                } else {
                    let names: Vec<String> = rows.iter().map(|r| format!("{} {}", r.number, r.name)).collect();
                    ui.label(i18n::trf!("ピン {} 本: {}", rows.len(), names.iter().take(12).cloned().collect::<Vec<_>>().join("・") + if names.len() > 12 { " …" } else { "" })).on_hover_text(names.join("\n"));
                    if !left.is_empty() {
                        ui.label(egui::RichText::new(i18n::trf!("ピンにしなかった行 {} (見出しや、説明の続き)", left.len())).small().weak()).on_hover_text(left.join("\n"));
                    }
                }
                ui.add_space(4.0);
                if crate::widgets::primary_button_wide(ui, why_not, "ピン表に置き換える").on_hover_text(i18n::tr("「③ ピン」のピン表を、この内容に置き換えます。いまの内容は消えます")).clicked() {
                    done = Some((rows.clone(), false));
                }
                if crate::widgets::segment_row(ui, &[("あとに足す", why_not)])[0].clone().on_hover_text(i18n::tr("いまのピン表に、この内容を足します。同じ番号の行は、いまのままにします")).clicked() {
                    done = Some((rows, true));
                }
            });
        });
        match done {
            Some((rows, append)) => {
                self.pins_text = super::pin_import::merged(&self.pins_text, &text_of(&rows), append);
                self.by_hand(Field::Pins);
                self.pin_csv_msg = Some(Ok(i18n::trf!("写した表から {} 本のピンを入れました", rows.len())));
            }
            None if open => self.pin_paste = Some(p),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Role::*;

    fn read(text: &str) -> (Cut, Vec<Role>, String) {
        let (t, how) = cut(text);
        let roles = guess_roles(&t);
        let text = text_of(&pins_of(&t, &roles).0);
        (how, roles, text)
    }

    const LM358: &str = "1 OUT1 kind=out\n2 IN1- kind=in\n3 IN1+ kind=in\n4 GND kind=pwr";

    /// The same four pins as each program copies them.
    #[test]
    fn one_table_however_it_was_copied() {
        for (text, how) in [
            // a spreadsheet, with a line break inside a cell
            ("PIN\tNAME\tI/O\tDESCRIPTION\r\n1\tOUT1\tO\t\"Output,\nunit 1\"\r\n2\tIN1−\tI\tInverting input\r\n3\tIN1+\tI\tNoninverting input\r\n4\tGND\tP\tGround\r\n", Cut::Tabs),
            ("| Pin | Name | Type | Description |\n|---|---|---|---|\n| 1 | OUT1 | O | Output |\n| 2 | IN1- | I | x |\n| 3 | IN1+ | I | x |\n| 4 | GND | P | x |", Cut::Bars),
            ("番号,名前,種類\n1,OUT1,出力\n2,IN1-,入力\n3,IN1+,入力\n4,GND,電源入力", Cut::Commas),
            ("OUT1    1    O    Output of amplifier 1\nIN1-    2    I    Inverting input\nIN1+    3    I    Noninverting input\nGND     4    P    Ground", Cut::WideSpaces),
            // a PDF viewer: words, a description that runs on to the next line
            ("PIN I/O DESCRIPTION\nNAME NO.\nOUT1 1 O Output of the first\namplifier\nIN1– 2 I Inverting input\nIN1+ 3 I Noninverting input\nGND 4 P Ground", Cut::Spaces),
            ("NO.\nNAME\nI/O\n1\nOUT1\nO\n2\nIN1-\nI\n3\nIN1+\nI\n4\nGND\nP", Cut::OneALine),
        ] {
            let (cut_as, roles, pins) = read(text);
            assert_eq!((cut_as, pins.as_str()), (how, LM358), "{roles:?}\n{text}");
        }
    }

    #[test]
    fn two_numbers_in_a_cell_are_two_pins() {
        assert_eq!(read("GND 2, 5 P Ground\nVIN 1 P Supply\nOUT 3 O Output\nEN 4 I Enable").2, "1 VIN kind=pwr\n2 GND kind=pwr\n3 OUT kind=out\n4 EN kind=in\n5 GND kind=pwr");
        // number and name in one cell
        let (_, roles, pins) = read("1 VCC\tx\n2 GND\ty\n3 SW\tz");
        assert_eq!((roles[0], pins.as_str()), (Both, "1 VCC kind=pwr\n2 GND kind=pwr\n3 SW"));
    }

    #[test]
    fn balls_and_sides() {
        let (_, roles, pins) = read("Number\tName\tOrientation\nA1\tVDD\tLeft\nB2\tSDA\tRight\nC1\tGND\tLeft");
        assert_eq!(roles, [Number, Name, Side]);
        assert_eq!(pins, "A1 VDD left kind=pwr\nB2 SDA right\nC1 GND left kind=pwr");
    }

    #[test]
    fn a_column_is_given_another_role() {
        let mut p = PinPaste::new("1\tVCC\tVDD\n2\tGND\tVSS\n3\tOUT\tQ".into());
        assert_eq!(p.roles, [Number, Name, Skip]);
        p.set_role(2, Name);
        assert_eq!(p.roles, [Number, Skip, Name]);
        assert_eq!(pins_of(&p.table, &p.roles).0[2].name, "Q");
        p.set_role(0, Both);
        assert_eq!(p.roles, [Both, Skip, Skip]);
        // text that is no table gives no pins and no panic
        for text in ["", "   \n", "hello", "VCC", "a,b\nc", "\t\t\n\"", "1"] {
            assert_eq!(read(text).2, "", "{text:?}");
        }
    }
}
