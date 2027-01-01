//! `file.pcbjson` and the options that act on the board (`--drc`, `--finish`, `--3d`, `--order` ...). They are read after a
//! `.pcbjson` is opened, and after a `.ccproj` (a project with the board in it) when one of them is given.

use super::*;

/// `file.pcbjson`, with `--post-layout [--dc] [--schematic]`.
pub(super) fn apply_file(app: &mut App, a: &Args) {
    let Some(p) = a.file(".pcbjson") else { return };
    app.mode = Mode::Board;
    app.board_ed.load_path(p.into());
    apply(app, a);
    if a.has("--post-layout") {
        // the board's copper resistance goes into the schematic's analyses; show the schematic (with --dc, solved again)
        app.apply_post_layout(true);
        if a.has("--dc") {
            app.sch.analyze_dc();
        }
        if a.has("--schematic") {
            app.mode = Mode::Schematic;
        }
    }
}

/// `--part NAME`: one library part alone on a board just big enough for it (its pads with their numbers, the silk, the outline),
/// to look at a footprint; with `--3d` its body too. The schematic holds that part only.
pub(super) fn part_alone(app: &mut App, a: &Args) {
    let Some(name) = a.val("--part") else { return };
    let Some(def) = app.sch.library.iter().find(|d| d.name.eq_ignore_ascii_case(name)).cloned() else {
        app.board_ed.status = format!("--part {name}: その名前の部品がライブラリにありません");
        return;
    };
    let mut sch = sch_core::Schematic::default();
    sch.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (0, 0), 0);
    app.sch.sch = sch;
    app.board_ed.show_alone(&app.sch);
    app.mode = Mode::Board;
    apply(app, a);
}

pub(super) fn apply(app: &mut App, a: &Args) {
    if a.has("--drc") {
        app.board_ed.run_drc();
    }
    // --drc-accept: after --drc, the window that accepts the first finding
    if a.has("--drc-accept") {
        app.board_ed.ask_accept_first();
    }
    // --net-window NET [TAB]: the net's settings window, on the tab 0 (width), 1 (impedance), 2 (rules) or 3 (finish)
    if let Some(i) = a.pos("--net-window")
        && let Some(net) = a.get(i + 1)
    {
        app.board_ed.open_net_window(net);
        if let Some(t) = a.get(i + 2).and_then(|t| t.parse::<u8>().ok()) {
            app.board_ed.set_net_tab(t);
        }
    }
    if let Some(n) = a.num::<usize>("--select-track") {
        app.board_ed.select_track(n);
    }
    // --board-tool track | via | zone ...: the "手で描く" tab with that tool picked (its settings open)
    if let Some(name) = a.val("--board-tool")
        && !app.board_ed.pick_tool_named(name)
    {
        eprintln!("--board-tool {name}: no such tool (select, track, via, measure, zone, keepout, padth, padsmd, hole, rect, poly, silk, text)");
    }
    // --board-step place | route | check | order: that step of the "手順" tab open
    if let Some(name) = a.val("--board-step")
        && !app.board_ed.open_step_named(name)
    {
        eprintln!("--board-step {name}: no such step (place, route, check, order)");
    }
    // --board-view-open: the "表示とロック" box over the board unfolded
    if a.has("--board-view-open") {
        app.board_ed.open_view_box = true;
    }
    // --stackup: the panel's "層構成 (層数・材料)" unfolded (the layer table when the board has one)
    if a.has("--stackup") {
        app.board_ed.open_stackup_section();
    }
    // --select-board text:N | label:R1 | silk:N | zone:N[/corner] | R1 | R1,R2,R3: something on the board picked (its settings in the panel), or several
    // parts (the align buttons)
    if let Some(w) = a.val("--select-board") {
        app.board_ed.select_named(w);
    }
    // --view <x mm> <y mm> <pixels per mm>: where to look (for a screenshot of a spot)
    if let Some([x, y, z]) = a.vals::<3>("--view")
        && let (Ok(x), Ok(y), Ok(z)) = (x.parse::<f32>(), y.parse::<f32>(), z.parse::<f32>())
    {
        app.board_ed.set_view(x, y, z);
    }
    if a.has("--finish") {
        app.board_ed.set_finish(true);
    }
    if a.has("--autoplace") {
        app.board_ed.autoplace();
    }
    if let Some(r) = a.num::<f64>("--round") {
        app.board_ed.round_outline(r);
    }
    // --ir <net> <amps>  (repeatable): declare the net's current and show the voltage drop of its copper
    for i in a.all("--ir") {
        if let Some([net, amps]) = a.words(i + 1)
            && let Ok(amps) = amps.parse::<f64>()
        {
            app.board_ed.show_ir_drop(net, amps);
        }
    }
    thermal_map(app, a);
    noise_map(app, a);
    leak_map(app, a);
    creepage(app, a);
    if a.has("--3d") {
        view3d(app, a);
    }
    if a.has("--order") {
        // `--order N`: its tab, from 1 (the check, the picture, the files, the shopping list)
        let tab = a.num::<usize>("--order").and_then(|n| crate::board_editor::OrderTab::ALL.get(n.wrapping_sub(1)).copied()).unwrap_or_default();
        // `--order-paste`: the picture with the solder paste on it
        app.board_ed.show_order_paste(a.has("--order-paste"));
        app.board_ed.open_order_at(tab);
    }
    // --nets: the window with the table of the nets
    if a.has("--nets") {
        app.board_ed.net_table.open = true;
    }
    // `--field [pair|inner|cpw]`: the cross-section window (a 0.2 mm pair, an inner layer, ground copper beside the track)
    if a.has("--field") {
        let f = &mut app.board_ed.field_view;
        f.open = true;
        match a.val("--field") {
            Some("pair") => {
                f.pair = true;
                f.width = 0.2;
            }
            Some("inner") => {
                f.inner = true;
                f.pair = true;
                f.width = 0.1;
                f.space = 0.15;
            }
            Some("cpw") => {
                f.coplanar = true;
                f.width = 1.0;
                f.gap = 0.2;
            }
            // a copper layer by name (top, inner2 ...): the layer asked about when the board has a layer table
            Some(k) if pcb_core::Side::from_key(k).is_some() => {
                let side = pcb_core::Side::from_key(k).unwrap();
                f.layer = side;
                f.inner = side.is_inner();
            }
            _ => {}
        }
    }
    if let Some(dir) = a.val("--export") {
        app.board_ed.status = match app.board_ed.write_fab_files(std::path::Path::new(dir)) {
            Ok(n) => format!("書き出し完了: {dir} ({n} ファイル + zip)"),
            Err(e) => format!("書き出し失敗: {e}"),
        };
    }
}

/// `--noise-map [LIMIT_DB] [--noise-field e]`: the "ノイズの地図" window worked out from the schematic's transient run (run first when
/// there is none), its colours over the board; with a level, the reach is measured to it; `--noise-field e` for the electric field.
fn noise_map(app: &mut App, a: &Args) {
    if !a.has("--noise-map") {
        return;
    }
    if let Some(l) = a.val("--noise-map").and_then(|v| v.parse::<f64>().ok()) {
        app.board_ed.noise.fixed_limit = true;
        app.board_ed.noise.limit = l;
    }
    // --noise-field e: the electric field (the level above is then in dBµV/m)
    if a.val("--noise-field") == Some("e") {
        app.board_ed.noise.electric = true;
        if let Some(l) = a.val("--noise-map").and_then(|v| v.parse::<f64>().ok()) {
            (app.board_ed.noise.limit_e, app.board_ed.noise.limit) = (l, 120.0);
        }
    }
    app.board_ed.open_noise_view();
    let input = app.sch.noise_inputs();
    app.board_ed.run_noise_map(input);
}

/// `--leak-net NET AMPS` instead: the map for that net and current. `--leak-map [TSTOP]`: the schematic's leak check (`TSTOP`, 100m when not given) and its "汚れの漏れ" map on the board, as the leak
/// panel's "基板で確かめる" does.
fn leak_map(app: &mut App, a: &Args) {
    // --leak-net NET AMPS: the leak map for a net and a current given by hand, with the schematic's transient run
    if let Some(j) = a.pos("--leak-net") {
        app.board_ed.open_leak_map();
        let _ = app.board_ed.take_leak_request();
        app.board_ed.noise.leak_custom = true;
        app.board_ed.noise.leak_net = a.get(j + 1).unwrap_or_default().to_string();
        if let Some(amps) = a.get(j + 2).filter(|v| !v.starts_with("--")) {
            app.board_ed.noise.leak_amps = amps.to_string();
        }
        let input = app.sch.creep_input().and_then(|w| app.board_ed.custom_leak_input(&w));
        app.board_ed.run_leak_map(input);
        return;
    }
    if !a.has("--leak-map") {
        return;
    }
    if let Some(t) = a.val("--leak-map").filter(|v| !v.starts_with("--")) {
        app.sch.leak.tstop = t.to_string();
    }
    app.sch.run_leak_now();
    app.board_ed.open_leak_map();
    let _ = app.board_ed.take_leak_request();
    let input = app.sch.leak_board_input();
    app.board_ed.run_leak_map(input);
}

/// `--creepage [1|2|3]`: the "沿面距離" window with the schematic's transient run (the pollution degree when given), its findings
/// marked on the board.
fn creepage(app: &mut App, a: &Args) {
    // --advice [crack]: the "ノイズと割れの点検" window (on the cracks)
    if a.has("--advice") {
        app.board_ed.open_advice();
        app.board_ed.advice.crack = a.val("--advice") == Some("crack");
    }
    // --import-ask: 「回路図から取り込む前の確認」, when the schematic differs from the board
    if a.has("--import-ask") {
        app.board_ed.open_import_ask(&app.sch);
    }
    if !a.has("--creepage") {
        return;
    }
    if let Some(pd) = a.val("--creepage").and_then(|v| v.parse::<u8>().ok()).filter(|p| (1..=3).contains(p)) {
        app.board_ed.creep.settings.pollution = pd;
    }
    app.board_ed.open_creepage();
    let input = app.sch.creep_input();
    app.board_ed.run_creepage(input);
}

/// `--thermal-map [standing]`: the "熱の地図" window worked out from the schematic's self-heating, its colours over the board.
fn thermal_map(app: &mut App, a: &Args) {
    if !a.has("--thermal-map") {
        return;
    }
    if a.val("--thermal-map") == Some("standing") {
        app.board_ed.thermal.spec.orientation = pcb_core::thermal::Orientation::Standing;
    }
    app.board_ed.open_thermal_view();
    // --thermal-case W D TOP BOTTOM: the board in a closed case of that inside (mm)
    if let Some(j) = a.pos("--thermal-case") {
        let n: Vec<f64> = (j + 1..j + 5).filter_map(|k| a.get(k)?.parse().ok()).collect();
        if let [w, d, top, bottom] = n.as_slice() {
            let c = &mut app.board_ed.thermal.case;
            (c.inner_w, c.inner_d, c.top_mm, c.bottom_mm) = (*w, *d, *top, *bottom);
            app.board_ed.thermal.in_case = true;
        }
    }
    let run = app.sch.run_self_heat();
    let sources = run.as_ref().map(|v| app.sch.thermal_sources(v)).map_err(|e| e.clone());
    if let Ok(v) = &run {
        app.board_ed.thermal.traces = v.traces.clone();
    }
    app.sch.heat.view = Some(run);
    app.board_ed.run_thermal_map(sources);
    // --emf NET_A NET_B: the window's "熱起電力" with those two sense nets
    if let Some(j) = a.pos("--emf") {
        app.board_ed.thermal.emf_a = a.get(j + 1).unwrap_or_default().to_string();
        app.board_ed.thermal.emf_b = a.get(j + 2).unwrap_or_default().to_string();
    }
    // --thermal-tran SECONDS [FRAME]: the board warming up, that frame (0..7) on the board
    if let Some(j) = a.pos("--thermal-tran")
        && let Some(t) = a.get(j + 1).and_then(|t| t.parse::<f64>().ok())
    {
        app.board_ed.thermal.tran_end = t;
        app.board_ed.run_thermal_transient(None);
        if let Some(f) = a.get(j + 2).and_then(|f| f.parse::<usize>().ok()) {
            app.board_ed.thermal.show_frame = Some(f);
        }
    }
}

/// `--3d` and how the 3D view looks (`--3d-cpu`, `--3d-look`, `--3d-ao`, `--3d-case`, `--3d-cam`, `--3d-heat`, `--3d-net`).
fn view3d(app: &mut App, a: &Args) {
    app.board_ed.open_view3d();
    // --3d-cpu: the software picture even when the GPU is there (to compare the two)
    if a.has("--3d-cpu") {
        app.board_ed.view3d_use_gpu(false);
    }
    // --3d-look clay|color and --3d-ao 0|1: how the GPU picture looks
    if a.val("--3d-look").is_some() || a.val("--3d-ao").is_some() {
        app.board_ed.view3d_look(a.val("--3d-look") == Some("clay"), a.val("--3d-ao") != Some("0"));
    }
    // --3d-case w,d,top,bottom: the case check with the case's inside (screw posts and wall openings in the picture)
    if let Some(c) = a.val("--3d-case") {
        let n: Vec<f64> = c.split(',').filter_map(|s| s.trim().parse().ok()).collect();
        if n.len() == 4 {
            app.board_ed.view3d_case(n[0], n[1], n[2], n[3]);
        }
    }
    // --3d-cam yaw,pitch[,zoom]: the angle of the 3D view in degrees (for screenshots from another side)
    if let Some(c) = a.val("--3d-cam") {
        let n: Vec<f32> = c.split(',').filter_map(|s| s.trim().parse().ok()).collect();
        if n.len() >= 2 {
            app.board_ed.view3d_camera(n[0], n[1], n.get(2).copied().unwrap_or(1.0));
        }
    }
    // --3d-heat: paint the parts by the schematic's self-heating temperatures (with `--selfheat`)
    if a.has("--3d-heat") {
        app.board_ed.view3d_heat(true);
    }
    // --3d-net <net>: light that net's copper in the 3D view
    if let Some(n) = a.val("--3d-net") {
        app.board_ed.set_view3d_net(n);
    }
}
