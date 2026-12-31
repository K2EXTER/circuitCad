//! Lessons, challenges and the windows opened from the command line (mostly for screenshots).

use super::*;

/// `--lesson` (a schematic or a prototype lesson), `--board-lesson`, `--repair`, `--challenge`, `--settings`, `--new-part`.
pub(super) fn lessons(app: &mut App, a: &Args) {
    if let Some(id) = a.val("--lesson")
        && let Some(n) = schematic::lesson_ids().iter().position(|l| *l == id)
    {
        app.sch.start_lesson(n);
        // `--lesson repair_zener --probe VOUT,VIN`: readings of the virtual meter (the repair lessons)
        if let Some(nets) = a.val("--probe") {
            app.sch.probe_nets(nets);
        }
        // `--lesson <id> --dc`: the first analysis is done already (to see the second step of a lesson)
        if a.has("--dc") {
            app.sch.analyze_dc();
        }
    }
    // `--lesson proto_meter`: a prototype lesson (the prototype tab with its steps window); `--proto-power` switches it on
    if let Some(id) = a.val("--lesson")
        && let Some(n) = crate::proto_lessons::find(id)
    {
        app.start_proto_lesson(n);
    }
    // --board-lesson [0..7]: 0 = schematic to order files, 1 = copper width and voltage drop ...
    if a.has("--board-lesson") {
        app.start_board_lesson(a.num("--board-lesson").unwrap_or(0));
    }
    // --board-lesson 7 --repair [seed]: put a fault into the board of the repair lesson (the seed picks the kind: 0..4 are the five kinds)
    if a.has("--repair") {
        app.board_ed.repair_inject(a.num("--repair").unwrap_or(1));
    }
    // --challenge <id> [level] [--judge]
    if let Some(i) = a.pos("--challenge")
        && let Some(id) = a.get(i + 1)
    {
        app.sch.start_challenge(id, a.get(i + 2).and_then(|l| l.parse().ok()).unwrap_or(0));
        if a.has("--judge") {
            app.sch.run_judge();
        }
    }
    // --settings [look | input | files | board | colors]: the settings window open at that tab
    if a.has("--settings") {
        app.settings_tab = match a.val("--settings") {
            Some("input") => settings_window::SettingsTab::Input,
            Some("files") => settings_window::SettingsTab::Files,
            Some("board") => settings_window::SettingsTab::Board,
            Some("colors") => settings_window::SettingsTab::Colors,
            _ => settings_window::SettingsTab::Look,
        };
        app.open_settings();
    }
    // --new-part [ic|transistor|nmos|pmos|npn|pnp|diode|chip (= ceramic)|ceramic|electrolytic|tantalum|film|resistor|inductor|connector|connector2 (2-row header)]
    if a.has("--new-part") {
        app.sch.open_part_form_for(a.after("--new-part").unwrap_or(""));
    }
}

/// The windows and looks that are not tied to a file: `--welcome`, `--glossary`, `--learn`, `--palette`, `--paper`, `--screenshot` ...
pub(super) fn windows(app: &mut App, a: &Args) {
    // --catalog [name]: the screen catalog for development (catalog.rs, docs/ui-catalog.tsv), with that screen opened
    if a.has("--catalog") {
        app.catalog.open = true;
        app.catalog.reload();
        app.catalog.pending = a.after("--catalog").map(str::to_string);
    }
    // --welcome: the first-launch card (it is up only on a first launch with no arguments)
    if a.has("--welcome") {
        app.welcome = true;
    }
    // --recovery-demo: the question about an unsaved copy, with a made-up copy (the real autosave folder is not read or touched)
    if a.has("--recovery-demo") {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        app.recovery = Some(crate::autosave::Found { sch: true, board: true, sch_path: Some("led_board.schjson".into()), board_path: None, project: None, saved_at: now.saturating_sub(300) });
    }
    // --title-block: the "図枠" window
    if a.has("--title-block") {
        app.sch.open_title_block();
    }
    if a.has("--measure-guide") {
        app.measure.open = true;
    }
    // --color-practice: the practice at reading colour bands, on a fixed question
    if a.has("--color-practice") {
        app.color_practice.open_at(Some(7));
    }
    // --glossary [term]: the glossary window, on a term
    if a.has("--glossary") {
        app.glossary.open_at(a.after("--glossary").unwrap_or(""));
    }
    if a.has("--icons-only") {
        crate::icons::set_icon_only(true);
    }
    // `--learn [arduino_board]`: the learning paths, on that path
    if a.has("--learn") {
        app.learn.open = true;
        if let Some(id) = a.after("--learn") {
            app.learn.select(id);
        }
    }
    // --quick [word]: the quick-add box (key A) with a word already typed
    if a.has("--quick") {
        app.sch.open_quick_add_with(a.after("--quick").unwrap_or(""));
    }
    // --lib-part SERIES VALUE: the library list on a part (a series' name with a value: "ERJ-3EKF 4.8k")
    if let Some(i) = a.pos("--lib-part") {
        app.sch.open_library_part(a.word(i + 1).unwrap_or(""), a.word(i + 2).unwrap_or(""));
    }
    // --lib-search [words]: the library list's search box
    if a.has("--lib-search") {
        app.sch.set_library_search(a.after("--lib-search").unwrap_or(""));
    }
    // --choose [coil|cap|fuse|mosfet|...]: "条件から部品を選ぶ" at a kind of part
    if a.has("--choose") {
        app.sch.open_choose(a.after("--choose"));
    }
    if let Some(w) = a.val("--guide-search") {
        app.help.search(w);
    }
    // --guide [schematic|waveform|board|3d]
    if a.has("--guide") {
        app.help.show(match a.val("--guide") {
            Some("waveform") => help::HelpTab::Waveform,
            Some("board") => help::HelpTab::Board,
            Some("3d") => help::HelpTab::View3d,
            _ => help::HelpTab::Schematic,
        });
    }
    // `--style FILE`: the style sheet read live (style/mod.rs); `--inspect [SELECTOR]`: the inspector open, the first scope whose
    // chain ends with SELECTOR picked (screenshots of it)
    if let Some(p) = a.val("--style") {
        crate::style::set_live_file(p.into());
    }
    if a.has("--inspect") {
        app.inspector.open = true;
        app.inspector.pick_when_drawn = a.after("--inspect").map(str::to_string);
    }
    // `--inspect-pick X Y`: the inspector open with what is at that point (in points) picked
    if let Some([x, y]) = a.vals::<2>("--inspect-pick")
        && let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>())
    {
        app.inspector.open = true;
        app.inspector.pick_at = Some(egui::pos2(x, y));
    }
    if a.has("--inspect-gaps") {
        app.inspector.show_gaps = true;
    }
    // `--ui-svg FILE`: the window as an SVG of shapes for Figma (ui_svg.rs), written with the screenshot (next to it when none is asked)
    if let Some(p) = a.val("--ui-svg") {
        app.ui_svg_at_shot = Some(p.into());
        if !a.has("--screenshot") {
            app.auto_shot = Some((std::path::Path::new(p).with_extension("png"), a.num::<u32>("--shot-frames").unwrap_or(40)));
        }
    }
    if let Some(p) = a.val("--screenshot") {
        // `--shot-frames N`: wait longer (a running circuit's serial monitor filling up)
        app.auto_shot = Some((p.into(), a.num::<u32>("--shot-frames").unwrap_or(40)));
    }
    // `--palette [words]`: the command palette open (with the words typed)
    if a.has("--palette") {
        app.palette.open = true;
        app.palette.query = a.after("--palette").unwrap_or("").to_string();
    }
    // the pictures for the README are on paper, whatever theme the user has (`--paper`)
    // `--light-panel`: the panels and windows on a light ground for this launch (screenshots), whatever the setting
    if a.has("--light-panel") {
        crate::theme::set_light(true);
    }
    // `--cvd`: the colour-vision theme on the canvases for this launch (screenshots)
    if a.has("--cvd") {
        crate::canvas_theme::set_palette(crate::canvas_theme::CVD);
    }
    // `--notes`: the review notes' window open, the first note chosen
    if a.has("--notes") {
        app.sch.notes_ui.open = true;
        app.sch.notes_ui.sel = Some(0);
    }
    if a.has("--paper") {
        crate::canvas_theme::set_palette(crate::canvas_theme::PAPER);
    }
}
