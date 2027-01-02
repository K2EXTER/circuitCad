//! The part form from the command line (`--edit-part`, `--form-*`): screenshots of each section, and `--form-save DIR` to make a
//! library part without the screen (`ccad --lib DIR`). The order matters: the PDF is loaded before it is read, and the save quits.

use super::*;

pub(super) fn apply(app: &mut App, a: &Args) {
    // --edit-part <name>: a library part in the part form; --form-shape builds its 3D shape from the template (SolidCraft)
    if let Some(n) = a.val("--edit-part") {
        app.sch.edit_part_in_form(n);
    }
    // --base-part <name>: a new part made from a library part
    if let Some(n) = a.val("--base-part") {
        app.sch.base_part_in_form(n);
    }
    // --form-art <file>: a drawn symbol and hand-drawn silk (`{"symbol_art": …, "silk": […]}`, as in a part file) into the open form
    if let Some(f) = a.val("--form-art") {
        app.sch.form_art_from_file(f);
    }
    if a.has("--form-shape") {
        app.sch.form_shape_from_template();
    }
    if let Some(t) = a.val("--form-tab") {
        app.sch.set_form_tab(t);
    }
    // --form-drafts DIR: the parts half made are kept in DIR (a picture's launch keeps none); --form-resume ID: that one is opened
    if let Some(d) = a.val("--form-drafts") {
        app.sch.part_drafts.use_dir(d.into());
        if let Some(id) = a.val("--form-resume") {
            app.sch.resume_form(id);
        }
    }
    // --form-draw [N [done]]: 「等価回路を描く」 with example N on it; done: made into the model; --form-draw model [done]: the form's own
    // model as a drawing
    if let Some(i) = a.all("--form-draw").next() {
        let w = |k: usize| a.words::<1>(i + k).map(|w| w[0].to_string());
        if w(1).as_deref() == Some("model") {
            app.sch.draw_model_text_from_args(w(2).as_deref() == Some("done"));
        } else {
            app.sch.draw_model_from_args(w(1).and_then(|n| n.parse().ok()), w(2).as_deref() == Some("done"));
        }
    }
    // --form-arrange: 「役割で並べる」 on the form's pins; --form-try [open]: 「試す回路」 (and the circuit opened)
    if a.has("--form-arrange") {
        app.sch.arrange_form_pins();
    }
    if a.has("--form-try") {
        app.sch.try_form_part(a.after("--form-try") == Some("open"));
    }
    // --form-paste FILE: 「写した表を貼る」 with the file's text in it
    if let Some(t) = a.val("--form-paste").and_then(|f| std::fs::read_to_string(f).ok()) {
        app.sch.paste_pins_in_form(t);
    }
    // --form-pkg bga|quad|rect|dual|row2|smd2|chip: the package kind of the package tab (made from its numbers)
    if let Some(t) = a.val("--form-pkg") {
        app.sch.set_form_pkg(t);
    }
    if let Some(t) = a.val("--form-template") {
        app.sch.set_form_template(t);
    }
    if a.has("--form-pad-edit") {
        app.sch.form_pad_edit(a.after("--form-pad-edit"));
    }
    if let Some(f) = a.val("--form-step") {
        app.sch.load_step_into_form(std::path::Path::new(f));
    }
    if let Some(f) = a.val("--form-pdf") {
        app.sch.load_pdf_into_form(std::path::Path::new(f));
    }
    // --form-name <part number>: the form's name (the row or the table a data sheet is read for)
    if let Some(n) = a.val("--form-name") {
        app.sch.name_form(n);
    }
    if a.has("--form-save-ask") {
        app.sch.form_save_ask();
    }
    if let Some(t) = a.val("--form-find") {
        app.sch.find_in_form_pdf(t);
    }
    // --form-guide N: the data sheet window's reading guide at step N (from 1)
    if let Some(k) = a.val("--form-guide").and_then(|k| k.parse::<usize>().ok()) {
        app.sch.guide_in_form_pdf(k);
    }
    // --kicad-lib <file>[|part]: the "KiCadから取り込み" window on that library, that part chosen
    if let Some(f) = a.val("--kicad-lib") {
        let (f, part) = f.split_once('|').unwrap_or((f, ""));
        // a footprint's file after the part: LIB|PART|FOOTPRINT (EasyEDA keeps the two apart)
        let (part, fp) = part.split_once('|').unwrap_or((part, ""));
        app.sch.open_kicad_import_file(std::path::Path::new(f));
        app.sch.choose_kicad_part(part);
        app.sch.choose_import_footprint(fp);
    }
    // --series-form <series>: the window that makes a series of one's own, from that series
    if let Some(n) = a.val("--series-form") {
        app.sch.open_series_form(n);
    }
    // --lib-sync: the "ライブラリの部品の更新" window (the placed parts older than the library)
    if a.has("--lib-sync") {
        app.sch.open_lib_sync();
    }
    // --sim-settings: the "シミュレーション設定" window
    if a.has("--sim-settings") {
        app.sch.open_sim_settings();
    }
    // --form-drawing top|side "page,x0,y0,x1,y1": an outline drawing of the form's PDF cut out for SolidCraft (repeat for the other view)
    for i in a.all("--form-drawing") {
        if let Some([view, spec]) = a.words(i + 1) {
            app.sch.drawing_in_form_pdf(view, spec);
        }
    }
    // --form-holes "page,x0,y0,x1,y1": "穴の図から読む" on that rectangle of the form's PDF (the pads open in the pad editor)
    if let Some(spec) = a.val("--form-holes") {
        app.sch.holes_in_form_pdf(spec);
    }
    // --form-draft: "データシートから下書き" with everything found put in (after --form-pdf); --form-draft-package FAMILY picks the
    // package of that family ("wson", "qfn") instead of the one written most
    if a.has("--form-draft") {
        app.sch.draft_in_form(a.val("--form-draft-package"));
    }
    // --drawing-big: the big window of the cut-out drawing, with two points and a length in inches
    if a.has("--drawing-big") {
        app.sch.drawing_big_in_form();
    }
    if let Some(t) = a.val("--form-table") {
        app.sch.table_in_form_pdf(t);
    }
    // --form-graph "page|x=0.2,0.8|y=1.0E-04,1.0E+00|pts=0.55:1e-3": reading points off a graph of the form's PDF
    if let Some(t) = a.val("--form-graph") {
        app.sch.graph_in_form_pdf(t);
    }
    // --form-graph-for DarlHfe: a field's "グラフから読む", the PDF taken to that field's graph by its caption
    if let Some(t) = a.val("--form-graph-for") {
        app.sch.graph_for_in_form_pdf(t);
    }
    // --form-graph-all bjt: a section's 「表とグラフから全部読む」 (bjt, darl, diode, opto, pd, reg, coil)
    let graph_all = a.val("--form-graph-all");
    if let Some(t) = graph_all {
        app.sch.graph_all_in_form_pdf(t);
        // --form-save DIR: then the model put to use and the part saved into DIR, and quit
        if let Some(dir) = a.val("--form-save") {
            save_and_quit(app, t, dir);
        }
    }
    // --form-companions: 「推奨の周辺部品」 read from the form's PDF
    if a.has("--form-companions") {
        app.sch.companions_in_form();
    }
    // --form-mos-pdf: the MOSFET section read from the form's PDF and fitted
    if a.has("--form-mos-pdf") {
        app.sch.mos_from_form_pdf();
    }
    // --form-bjt-pdf: the transistor section (--new-part npn) read from the PDF's table, fitted
    if a.has("--form-bjt-pdf") {
        app.sch.bjt_in_form(true);
    }
    // --form-opamp-example / --form-opamp-pdf / --form-regulator-example [adj]: the op-amp or regulator box (--new-part ic) made
    if a.has("--form-opamp-example") {
        app.sch.linear_in_form("opamp");
    }
    if a.has("--form-opamp-pdf") {
        app.sch.linear_in_form("opamp-pdf");
    }
    if a.has("--form-regulator-example") {
        app.sch.linear_in_form(if a.val("--form-regulator-example") == Some("adj") { "adj" } else { "fixed" });
    }
    // --form-variants [DIR]: the regulator's voltage versions found in the form's PDF and made at once (after the regulator's
    // values are in: --form-regulator-example or --form-graph-all reg); with DIR the parts are saved there and the app quits
    if a.has("--form-variants")
        && let Some(ok) = app.sch.variants_in_form(a.after("--form-variants").map(std::path::Path::new))
    {
        std::process::exit(if ok { 0 } else { 1 });
    }
    // --form-lineup [PN,PN]: the electrolytic capacitor's lineup table of the form's PDF read (--new-part electrolytic), these rows checked
    if a.has("--form-lineup") {
        app.sch.lineup_in_form(a.after("--form-lineup").unwrap_or(""));
    }
    // --form-opto-example (--new-part ic) / --form-photodiode-example (--new-part diode) / --form-darlington-example (--new-part npn) /
    // --form-ntc-example (--new-part resistor) / --form-crystal-example / --form-tvs-example (--new-part diode) / --form-zener-example (--new-part zener) / --form-comparator-example (--new-part comparator) / --form-ntc-pdf, --form-tvs-pdf, --form-zener-pdf, --form-comparator-pdf (their tables) / --form-relay-example (--new-part ic) /
    // --form-bead-example / --form-choke-example (--new-part l_chip: BLM18PG221SN1 or DLW21SN900SQ2 from their curves, put into ②) /
    // --form-reference-example / --form-setldo-example / --form-buck-example (--new-part ic: the REF5025, LT3045 or TPS62933 example with its pins)
    for (flag, what) in [("--form-opto-example", "opto"), ("--form-photodiode-example", "photodiode"), ("--form-darlington-example", "darlington"), ("--form-ntc-example", "ntc"), ("--form-ntc-pdf", "ntc-pdf"), ("--form-crystal-example", "crystal"), ("--form-tvs-example", "tvs"), ("--form-zener-example", "zener"), ("--form-comparator-example", "comparator"), ("--form-tvs-pdf", "tvs-pdf"), ("--form-zener-pdf", "zener-pdf"), ("--form-comparator-pdf", "comparator-pdf"), ("--form-relay-example", "relay"), ("--form-reference-example", "reference"), ("--form-setldo-example", "setldo"), ("--form-buck-example", "buck"), ("--form-bead-example", "bead"), ("--form-choke-example", "choke")] {
        if a.has(flag) {
            app.sch.linear_in_form(what);
        }
    }
    // --form-bjt-example: the transistor section with the 2N3904 example, fitted
    if a.has("--form-bjt-example") {
        app.sch.bjt_in_form(false);
    }
    // --form-logic-example [counter]: the logic IC box (--new-part ic) with the half adder (or a counter), made into pins and a model
    if a.has("--form-logic-example") {
        app.sch.logic_in_form(a.val("--form-logic-example") == Some("counter"));
    }
    // --form-measure: the models made in the form measured against their boxes, the report card open (after an example)
    if a.has("--form-measure") {
        app.sch.measure_in_form();
    }
    // --form-save DIR without --form-graph-all: the part as the form has it (after the examples above) saved, and quit
    if !a.has("--form-graph-all")
        && let Some(dir) = a.val("--form-save")
    {
        save_and_quit(app, "", dir);
    }
    if let Some(t) = a.val("--form-pick") {
        app.sch.pick_in_form_pdf(t);
    }
}

fn save_and_quit(app: &mut App, section: &str, dir: &str) -> ! {
    let ok = app.sch.save_form_part(section, std::path::Path::new(dir));
    std::process::exit(if ok { 0 } else { 1 });
}
