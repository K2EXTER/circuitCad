//! The hands-on tabs: `--bench ID` (a learning item's checklist), `--proto [R1]` (the prototype tab), `--bench-tab [step]` and
//! `--power-on [mA]`, and the real bench over a cable: `--serial-monitor [PORT]`, `--meter [ADDR]`, `--meter-read NET` and `--meter-log SECONDS`.

use super::*;
use crate::breadboard::{BoardKind, MeterRange, StripTool, Tool};
use sch_core::breadboard::{Hole, Rail};

pub(super) fn apply(app: &mut App, a: &Args) {
    // `--bench ID`: the hands-on checklist of a learning-path item (`bench_guide.rs`: solder, bootload, solder_tqfp100)
    if let Some(id) = a.val("--bench") {
        app.bench.show_guide(id);
    }
    if a.has("--proto") {
        proto_tab(app, a);
    }
    // `--bench-tab [assemble|power_on|measure|judge|repair]`: the bench tab ("実機"), at that step
    if a.has("--bench-tab") {
        app.mode = Mode::Bench;
        if let Some(s) = a.val("--bench-tab").and_then(crate::bench_tab::Step::from_key) {
            app.bench_tab.step = s;
        }
    }
    // `--serial-monitor [PORT]`: the real serial monitor, connected to PORT ("COM5", "tcp:127.0.0.1:5025"); `--baud N` its speed
    if a.has("--serial-monitor") {
        if let Some(b) = a.val("--baud").and_then(|b| b.parse().ok()) {
            app.bench_io.baud = b;
        }
        app.bench_io.show(a.after("--serial-monitor"));
    }
    // `--meter [ADDR]`: the meter's setup, with that address; `--meter-query Q` its question
    if a.has("--meter") {
        app.bench_io.meter_open = true;
        if let Some(addr) = a.after("--meter") {
            app.bench_io.meter_addr = addr.to_string();
        }
    }
    if let Some(q) = a.val("--meter-query") {
        app.bench_io.meter_query = q.to_string();
    }
    // `--meter-log SECONDS`: starts reading the meter into a new log of "時間の記録" every SECONDS (as "記録を始める")
    if let Some(sec) = a.val("--meter-log").and_then(|v| v.parse::<f64>().ok()) {
        app.bench_io.log_every = sec.clamp(0.2, 86400.0);
        app.bench_io.log_start_asked = true;
    }
    // `--meter-read NET`: reads the meter into NET's "実測" of the bench tab (as the row's 読む button)
    if let Some(net) = a.val("--meter-read") {
        app.bench_action(crate::bench_tab::BenchAction::ReadMeter(net.to_string()));
        // wait here for the answer (the screen is not drawn yet)
        let end = std::time::Instant::now() + std::time::Duration::from_secs(6);
        while app.bench_io.reading().is_some() && std::time::Instant::now() < end {
            app.bench_io.poll();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.take_meter_readings();
    }
    // `--power-on [mA]`: the first power-on guide for the opened schematic, with a reading typed in
    if a.has("--power-on") {
        app.power_on.open_for(&app.sch);
        if let Some(ma) = a.val("--power-on").filter(|v| v.parse::<f64>().is_ok()) {
            app.power_on.set_measured_main(ma);
        }
    }
}

/// `--proto [R1]`: the prototype tab ("試作", the breadboard), with that part picked.
fn proto_tab(app: &mut App, a: &Args) {
    app.mode = Mode::Proto;
    let bb = &mut app.breadboard;
    bb.picked = a.after("--proto").map(String::from);
    // `--proto-power`: the supply switched on
    bb.powered = a.has("--proto-power");
    // `--proto-sketch U1`: that board's sketch open in its own window
    bb.sketch_window = a.val("--proto-sketch").map(String::from);
    // `--proto-kind strip|perf`: the stripboard or perfboard view (B5)
    match a.val("--proto-kind") {
        Some("strip") => bb.kind = BoardKind::Stripboard,
        Some("perf") => bb.kind = BoardKind::Perfboard,
        _ => {}
    }
    // `--proto-plan`: the sections proposed ("区画の案を出す") shown in the panel
    if a.has("--proto-plan") {
        app.breadboard.strip_propose(&app.sch);
    }
    let bb = &mut app.breadboard;
    // `--proto-build 2`: "組む順と通電" open with step 2 (from 1) picked
    if let Some(k) = a.num::<usize>("--proto-build") {
        bb.build.open = true;
        bb.build.step = k.checked_sub(1);
    }
    // `--proto-chips-back`: a perfboard's 0805 / 1206 chips on the copper side
    app.sch.strip_chips_back = a.has("--proto-chips-back");
    // `--proto-sel A1:Z30`: a box picked on the stripboard or perfboard, by the holes at two corners (what the box offers: "揃える")
    if let Some((from, to)) = a.val("--proto-sel").and_then(|s| s.split_once(':')) {
        bb.strip_pick_box(from, to);
    }
    // `--proto-pick R1`: that part picked (the rings on its leads)
    if let Some(r) = a.val("--proto-pick") {
        bb.picked = Some(r.to_string());
    }
    // `--proto-back`: the stripboard or perfboard seen from below (the copper side)
    bb.strip.back = a.has("--proto-back");
    // `--proto-hide parts,top,tinned,bare,under`: those layers of the stripboard or perfboard hidden (the "表示" row)
    if let Some(list) = a.val("--proto-hide") {
        bb.strip.open_layers = true;
        let h = &mut bb.strip.hidden;
        for w in list.split(',') {
            match w.trim() {
                "parts" => h.parts = true,
                "top" => h.top = true,
                "tinned" => h.tinned = true,
                "bare" => h.bare = true,
                "under" => h.under = true,
                _ => {}
            }
        }
    }
    // `--proto-tool bare|erase|link|cut`: the stripboard or perfboard's tool
    if let Some(t) = a.val("--proto-tool") {
        use crate::breadboard::StripTool as T;
        bb.strip.tool = match t {
            "bare" => T::Bare,
            "erase" => T::Erase,
            "link" => T::Link,
            "cut" => T::Cut,
            "swap" => T::Swap,
            _ => T::Move,
        };
    }
    // `--proto-schematic`: the schematic in its small window beside the board
    bb.show_schematic = a.has("--proto-schematic");
    // `--proto-size 100x75`: the stripboard's size in mm (the chips wrap to its width)
    if let Some((w, h)) = a.val("--proto-size").and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))) {
        app.sch.strip_size = Some((w, h));
    }
    // `--proto-board akizuki-c`: a perfboard sold as it is
    if let Some(s) = a.val("--proto-board").and_then(sch_core::stripboard::Stock::from_key) {
        app.sch.strip_size = Some(s.mm());
        app.sch.strip_stock = Some(s);
        bb.strip.open_size = true;
    }
    // `--proto-3d [yaw,pitch[,zoom]]`: the stripboard or perfboard in 3D, seen from there (degrees); `--3d-cpu` the software picture
    if a.has("--proto-3d") {
        let n: Vec<f32> = a.val("--proto-3d").unwrap_or_default().split(',').filter_map(|v| v.parse().ok()).collect();
        let v = bb.open_board3d();
        if n.len() >= 2 {
            v.view3d_camera(n[0], n[1], n.get(2).copied().unwrap_or(1.0));
        }
        if a.has("--3d-cpu") {
            v.view3d_use_gpu(false);
        }
    }
    // `--proto-mate`: the connectors checked against the boards plugged into this one (a project of several boards)
    bb.mate_on_start = a.has("--proto-mate");
    // `--proto-mount-holes`: mounting holes in the board's corners, kept free by the layout
    app.sch.strip_mount_holes = a.has("--proto-mount-holes");
    // `--proto-flip SW1,SW2`: those switches moved (push buttons held) once the circuit runs
    if let Some(f) = a.val("--proto-flip") {
        bb.flip_on_start = f.split(',').filter(|r| !r.is_empty()).map(String::from).collect();
    }
    // `--proto-meter`: the meter's probes on the top rails (on a stripboard or perfboard: on the supply's two wires once the board
    // is laid out); `--proto-meter-range amps|ohms`: the meter's range (B6 ③)
    if a.has("--proto-meter") {
        bb.strip.tool = StripTool::Meter;
        bb.strip.probe_supply = true;
        bb.tool = Tool::Meter;
        bb.red = Some(Hole::Rail { rail: Rail::TopPlus, col: 12 });
        bb.black = Some(Hole::Rail { rail: Rail::TopMinus, col: 12 });
        match a.val("--proto-meter-range") {
            Some("amps") => bb.meter_range = MeterRange::Amps,
            Some("ohms") => bb.meter_range = MeterRange::Ohms,
            _ => {}
        }
    }
}
