//! The bundled isolated DC-DC modules (Murata MEJ2) measured by the simulator at the data sheet's conditions (nominal input,
//! a load drawing 10 % and 100 % of the rated current from each output), next to the selection guide's typ values and
//! the middle of the output's tolerance envelope. The models are made from `crates/part-lib/isodcdc/MEJ2.isodcdc.json` by
//! `ccad fit … pick=bundle write dir=crates/part-lib/examples` (`part_lib::isodcdc`).
//!
//! `isodcdc_models_match_their_data_sheets` fails when the measured output at full load, the load regulation or the
//! efficiency at full load leaves the table by more than 3 %.
//! `cargo test -p cli --test integration -- --ignored write_isodcdc_model_report` writes `docs/models/isodcdc.md` and the tables
//! shown next to the parts (`crates/part-lib/model_checks.json`).

use super::checks;
use super::common::{Flags, ccad, session_after};
use part_lib::isodcdc::{Row, Series};
use serde_json::Value;

fn mej2() -> Series {
    Series::bundled().into_iter().find(|s| s.series == "MEJ2").unwrap()
}

/// The output (V, across +VOUT and −VOUT, or each half of a dual one) and the input current (A) with each output loaded by
/// `share` of its rated current.
fn measure(r: &Row, share: f64) -> (f64, f64) {
    let i = share * r.iout_ma * 1e-3;
    // ccad's current source pulls its current in at its − pin and pushes it out of its + pin
    let load = if r.dual {
        format!("add I {i} as=IP\nadd I {i} as=IN\nnet OUTP U1.+VOUT IP.-\nnet COM U1.0V IP.+ IN.-\nnet OUTN U1.-VOUT IN.+\n")
    } else {
        format!("add I {i} as=IL\nnet OUTP U1.+VOUT IL.-\nnet COM U1.-VOUT IL.+\n")
    };
    let script = format!("new\nadd {} as=U1\nadd V {} as=V1\nnet VIN V1.+ U1.+VIN\nnet GND V1.- U1.-VIN\n{load}dc probe=V(OUTP),V(COM),I(V1)\n", r.part, r.vin);
    let a = ccad(&script, Flags::default()).0;
    let v: &Value = a.iter().find(|v| v["cmd"] == "dc").unwrap_or_else(|| panic!("{}: no dc answer: {a:?}", r.part));
    assert_eq!(v["ok"], true, "{}: dc failed: {v}", r.part);
    let p = |n: &str| v["probes"][n].as_f64().unwrap_or_else(|| panic!("no probe {n}: {v}"));
    (p("V(OUTP)") - p("V(COM)"), p("I(V1)").abs())
}

struct Measured {
    v10: f64,
    v100: f64,
    iin10: f64,
    iin100: f64,
    /// The output's and the input's ripple (p-p) across the data sheet's test circuit, for the report.
    ripple: Option<(f64, f64)>,
}

fn measure_all(rows: &[&Row]) -> Vec<Measured> {
    let points: Vec<(&Row, f64)> = rows.iter().flat_map(|r| [0.1, 1.0].map(|s| (*r, s))).collect();
    let got = checks::par_map(&points, |(r, s)| measure(r, *s));
    got.chunks(2).map(|c| Measured { v10: c[0].0, v100: c[1].0, iin10: c[0].1, iin100: c[1].1, ripple: None }).collect()
}

/// The table's rows next to the measurements: (item, condition, data sheet's typ, model, unit, tested).
fn compare(s: &Series, r: &Row, m: &Measured) -> Vec<(String, String, f64, f64, &'static str, bool)> {
    let model = part_lib::isodcdc::model(s, r).unwrap();
    let outs = if r.dual { 2.0 } else { 1.0 };
    let eff = |v: f64, share: f64, iin: f64| v * share * r.iout_ma * 1e-3 * outs / (r.vin * iin) * 100.0;
    let curve10 = model.eff.iter().find(|e| e.0 == 10.0).map(|e| e.1);
    let mut rows = vec![
        ("出力電圧".to_string(), "定格の負荷 (許容範囲の図の中央)".to_string(), model.v100, m.v100, "V", true),
        ("負荷変動".into(), "10 → 100 % の負荷".into(), r.lr_typ, (m.v10 / m.v100 - 1.0) * 100.0, "%", true),
        ("効率".into(), "定格の負荷".into(), r.eff_typ, eff(m.v100, 1.0, m.iin100), "%", true),
        ("入力電流".into(), "定格の負荷 (表の値。効率の typ とわずかに合わない)".into(), r.iin_ma, m.iin100 * 1e3, "mA", false),
    ];
    if let Some(e10) = curve10 {
        rows.push(("効率".into(), format!("10 % の負荷 ({})", model.curve), e10, eff(m.v10, 0.1, m.iin10), "%", false));
    }
    if let Some((out, inp)) = m.ripple {
        let tested = RIPPLE_TESTED.contains(&r.part.as_str());
        let in_ma = s.inputs.iter().find(|i| i.nominal == r.vin).map_or(0.0, |i| i.reflected_ripple_ma);
        rows.push(("出力のリップル".into(), "定格の負荷、1 µF + 10 µF (0.1 Ω)".into(), r.ripple_typ, out * 1e3, "mVp-p", tested));
        rows.push(("入力に戻るリップル".into(), "定格の負荷".into(), in_ma, inp * 1e3, "mAp-p", tested));
    }
    rows
}

#[test]
fn isodcdc_models_match_their_data_sheets() {
    let s = mej2();
    let rows = s.bundle_rows();
    let measured = measure_all(&rows);
    let mut bad = vec![];
    for (r, m) in rows.iter().zip(&measured) {
        for (item, at, ds, model, unit, tested) in compare(&s, r, m) {
            if tested && ((model / ds - 1.0) * 100.0).abs() > 3.0 {
                bad.push(format!("{} {item} {at}: model {model:.3} {unit}, data sheet {ds}", r.part));
            }
        }
    }
    assert!(bad.is_empty(), "models left their data sheets (docs/models/isodcdc.md):\n{}", bad.join("\n"));
}

/// MEJ2S0509SC: with no load the output climbs towards twice its value (the data sheet's minimum-load note); the input's
/// voltage carries the output with it (line regulation typ 1.0, max 1.2 %/%; the model gives 1.1 at full load).
#[test]
fn an_unloaded_mej2_rises_and_its_output_follows_the_input() {
    let s = mej2();
    let r = s.rows.iter().find(|r| r.part == "MEJ2S0509SC").unwrap();
    let a = ccad("new\nadd MEJ2S0509SC as=U1\nadd V 5 as=V1\nnet VIN V1.+ U1.+VIN\nnet GND V1.- U1.-VIN\nnet OUTP U1.+VOUT\nnet COM U1.-VOUT\ndc probe=V(OUTP),V(COM)\n", Flags::default()).0;
    let v = a.iter().find(|v| v["cmd"] == "dc").unwrap();
    let out = v["probes"]["V(OUTP)"].as_f64().unwrap_or_else(|| panic!("{v}")) - v["probes"]["V(COM)"].as_f64().unwrap();
    assert!(out > 1.8 * 9.0 && out < 2.0 * 9.0, "no load: {out}");
    let low = measure(&Row { vin: 4.5, ..r.clone() }, 1.0).0;
    let high = measure(&Row { vin: 5.5, ..r.clone() }, 1.0).0;
    let per = ((high / low) - 1.0) / ((5.5 / 4.5) - 1.0);
    // typ 1.0, max 1.2 %/%: the EMF follows the input, the drop across the output's resistance does not
    assert!((0.95..=1.2).contains(&per), "line regulation {per} %/%");
}

/// The output's ripple (V p-p, across +VOUT and its return, or the positive half of a dual one) and the input current's
/// (A p-p) across the data sheet's ripple test circuit (1 uF ceramic and 10 uF with 0.1 ohm on each output) at full load,
/// over the last third of 600 us (the start's offset gone).
fn ripple(r: &Row) -> (f64, f64) {
    let i = r.iout_ma * 1e-3;
    let caps = |tag: &str, p: &str, n: &str| {
        format!("add C 1u as=C1{tag}\nadd C 10u as=C2{tag}\nadd R 0.1 as=RE{tag}\nnet T{tag} C2{tag}.2 RE{tag}.1\nnet {p} C1{tag}.1 C2{tag}.1\nnet {n} C1{tag}.2 RE{tag}.2\n")
    };
    let load = if r.dual {
        format!("add I {i} as=IP\nadd I {i} as=IN\nnet OUTP U1.+VOUT IP.-\nnet COM U1.0V IP.+ IN.-\nnet OUTN U1.-VOUT IN.+\n{}{}", caps("P", "OUTP", "COM"), caps("N", "COM", "OUTN"))
    } else {
        format!("add I {i} as=IL\nnet OUTP U1.+VOUT IL.-\nnet COM U1.-VOUT IL.+\n{}", caps("", "OUTP", "COM"))
    };
    let script = format!("new\nadd {} as=U1\nadd V {} as=V1\nnet VIN V1.+ U1.+VIN\nnet GND V1.- U1.-VIN\n{load}tran 600u 0.1u\n", r.part, r.vin);
    let session = session_after(&script);
    let tr = session.last_tran.as_ref().expect("the transient");
    let wave = |n: &str| &tr.signals.iter().find(|s| s.name.eq_ignore_ascii_case(n)).unwrap_or_else(|| panic!("no {n} in {:?}", tr.signals.iter().map(|s| &s.name).collect::<Vec<_>>())).values;
    let pp = |v: Vec<f64>| {
        let late: Vec<f64> = tr.time.iter().zip(&v).filter(|(t, _)| **t > 400e-6).map(|(_, v)| *v).collect();
        late.iter().cloned().fold(f64::MIN, f64::max) - late.iter().cloned().fold(f64::MAX, f64::min)
    };
    let out: Vec<f64> = wave("V(OUTP)").iter().zip(wave("V(COM)")).map(|(a, b)| a - b).collect();
    (pp(out), pp(wave("I(V1)").clone()))
}

/// The parts whose ripple a test checks: each input voltage's family and a dual one.
const RIPPLE_TESTED: [&str; 4] = ["MEJ2S0509SC", "MEJ2S0303SC", "MEJ2S1215SC", "MEJ2D0512SC"];

/// The switching ripple across the data sheet's test circuit at full load: the table's typ on the output (mV p-p) and the
/// series' reflected ripple on the input (mA p-p), for each input voltage's family and a dual one.
#[test]
fn mej2_ripple_is_the_data_sheets_across_its_test_circuit() {
    let s = mej2();
    for part in RIPPLE_TESTED {
        let r = s.rows.iter().find(|r| r.part == part).unwrap();
        let in_ma = s.inputs.iter().find(|i| i.nominal == r.vin).unwrap().reflected_ripple_ma;
        let (out, inp) = ripple(r);
        assert!((out * 1e3 / r.ripple_typ - 1.0).abs() < 0.05, "{part}: output ripple {out} V p-p, the table's {} mV", r.ripple_typ);
        assert!((inp * 1e3 / in_ma - 1.0).abs() < 0.05, "{part}: input ripple {inp} A p-p, the data sheet's {in_ma} mA");
    }
}

fn show(v: f64) -> String {
    if v.abs() >= 100.0 { format!("{v:.0}") } else if v.abs() >= 10.0 { format!("{v:.1}") } else { format!("{v:.3}") }
}

#[test]
#[ignore]
fn write_isodcdc_model_report() {
    let s = mej2();
    let rows = s.bundle_rows();
    let mut measured = measure_all(&rows);
    let ripples = checks::par_map(&rows, |r| ripple(r));
    for (m, rp) in measured.iter_mut().zip(ripples) {
        m.ripple = Some(rp);
    }
    let mut body = String::new();
    let mut tables = vec![];
    for (r, m) in rows.iter().zip(&measured) {
        let source = format!("{} {} ({})", s.maker, r.part, s.source);
        body += &format!("\n## {}\n\nデータシート: {source}\n\n| 項目 | データシート (typ) | 条件 | モデル | 差 |\n|---|---|---|---|---|\n", r.part);
        let mut t = vec![];
        for (item, at, ds, model, unit, tested) in compare(&s, r, m) {
            let diff = if model >= ds { format!("+{}", show(model - ds)) } else { show(model - ds) };
            body += &format!("| {item} | {} {unit} | {at} | {} {unit} | {diff} |\n", show(ds), show(model));
            t.push(part_lib::model_checks::CheckRow {
                item,
                datasheet: format!("— / {} / — {unit}", show(ds)),
                target: format!("{} {unit}", show(ds)),
                condition: at,
                model: format!("{} {unit}", show(model)),
                diff: format!("{diff} {unit}"),
                tested,
            });
        }
        tables.push((r.part.clone(), source, t));
    }
    checks::write(tables, "2026-12-13");
    let text = format!(
        "# 同梱の絶縁型 DC-DC のモデルとデータシートの比べ\n\n\
         `crates/cli/tests/integration/isodcdc_models.rs` が作る表(`cargo test -p cli --test integration -- --ignored write_isodcdc_model_report`)。\
         方針は `docs/model-policy.md`、モデルを作るのは `ccad fit crates/part-lib/isodcdc/MEJ2.isodcdc.json pick=bundle write dir=crates/part-lib/examples`(`part_lib::isodcdc`)。\n\n\
         - モデルの値は、公称の入力電圧で、各出力から定格の 10・100 % の電流を引いたときに circuitCad のシミュレータが測ったもの。\n\
         - 出力電圧の「データシート」は、許容範囲の図の中央 (全負荷)。表の入力電流は、表の効率の typ とわずかに合わないので比べるだけ。\n\
         - 合格の幅は ±3 % (出力電圧・負荷変動・全負荷の効率)。リップルはデータシートの測り方 (出力に 1 µF のセラミックと 10 µF・ESR 0.1 Ω) で過渡解析の 400〜600 µs の p-p を測り、4 品番を ±5 % で試す。\n{body}"
    );
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/models/isodcdc.md");
    std::fs::write(&path, text).unwrap();
}
