//! `part draw`, `part model` (候補 Q32) and `part import` of a symbol with its footprint (候補 Q31).

use crate::common::{ccad, Flags};
use serde_json::Value;

fn run(script: &str) -> (Vec<Value>, bool) {
    ccad(script, Flags::default())
}

fn find<'a>(a: &'a [Value], key: &str) -> &'a Value {
    a.iter().find(|v| v.get(key).is_some()).unwrap_or_else(|| panic!("no {key} in {a:?}"))
}

/// A regulator drawn by commands for the pins of a library part, kept as a part and used in a circuit.
#[test]
fn a_model_drawn_by_commands_becomes_a_part() {
    let (a, ok) = run("new
add R {RC} as=RC
add MODEL_V min({VO},V(IN,GND)) as=B1
add R 50m as=RO
net IN RC.1
net GND RC.2 B1.-
net N1 B1.+ RO.1
net OUT RO.2
part model AMS1117-3.3 as=MYREG values=RC=10k,VO=2.5
new
add V 5 as=V1
add MYREG as=U1
add R 100 as=RL
net VIN V1.+ U1.IN
net GND V1.- U1.GND RL.2
net VO U1.OUT RL.1
dc");
    assert!(ok, "{a:?}");
    let made = find(&a, "text");
    let text = made["text"].as_str().unwrap();
    assert!(text.contains("V=min({VO},V(in,gnd))") && text.contains("RC=10000"), "{text}");
    assert!(made.get("saved").is_some(), "{made}");
    let v = find(&a, "voltages")["voltages"]["VO"].as_f64().unwrap();
    assert!((v - 2.5).abs() < 0.01, "{v}");
}

#[test]
fn a_bundled_model_is_drawn_changed_and_used() {
    let (a, ok) = run("part draw AMS1117-3.3
part model AMS1117-3.3
part draw LM358
part model LM358 unit=1
new
add MODEL_D IS=1e-12 N=1.5 as=D1");
    assert!(ok, "{a:?}");
    assert!(a[0]["elements"].as_u64().unwrap() > 3, "{}", a[0]);
    assert!(a[1]["text"].as_str().unwrap().starts_with("* AMS1117-3_3"), "{}", a[1]);
    assert_eq!(a[2]["unit"], true);
    assert_eq!(a[3]["units"].as_array().unwrap().len(), 2, "{}", a[3]);
}

#[test]
fn a_file_saved_from_easyeda_becomes_a_part() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../part-lib/testdata").replace('\\', "/");
    let (a, ok) = run(&format!("part import {dir}/easyeda_symbol.json footprint={dir}/easyeda_footprint.json name=AMP-TEST\nadd AMP-TEST as=U1\npart AMP-TEST"));
    assert!(ok, "{a:?}");
    assert_eq!((a[0]["from"].as_str(), a[0]["lcsc"].as_str(), a[0]["footprint"].as_str()), (Some("EasyEDA"), Some("C123456"), Some("SOT-23-5_T")));
    assert_eq!(a[0]["drawing_kept"], true);
}
