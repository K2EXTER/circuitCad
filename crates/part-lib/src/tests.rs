use super::*;

fn example(name: &str) -> PartDef {
    let text = EXAMPLES.iter().find(|(n, _)| *n == name).unwrap().1;
    serde_json::from_str(text).unwrap()
}

#[test]
fn bundled_examples_are_valid() {
    for (n, text) in EXAMPLES {
        let p: PartDef = serde_json::from_str(text).unwrap_or_else(|e| panic!("{n}: {e}"));
        let errors: Vec<_> = p.validate().into_iter().filter(|i| i.error).collect();
        assert!(errors.is_empty(), "{n}: {errors:?}");
    }
}

/// The USB-C receptacles (HRO and GCT): no note at all but USB4085's narrow lead pitch, the two CC resistors to put by them, and
/// the pads of one role on one pin (GND on four lands of a 16-pin part, or two where A1 and B12 share one).
#[test]
fn the_usb_c_receptacles_are_clean_and_ask_for_their_cc_resistors() {
    let parts = ["TYPE-C-31-M-12", "USB4085-GF-A", "USB4105-GF-A", "USB4110-GF-A", "USB4115-03-C", "USB4125-GF-A", "USB4135-GF-A"];
    for n in parts {
        let p = example(n);
        let issues = p.validate();
        let fp = p.footprint().unwrap();
        let tight = fp.tight_pads();
        if n == "USB4085-GF-A" {
            // 0.65 mm lands 0.85 mm apart: 0.2 mm of copper between holes, as GCT draws it
            assert!(tight.iter().all(|t| t.thru && (t.gap - 0.2).abs() < 1e-6), "{tight:?}");
            assert!(issues.iter().all(|i| !i.error && i.message.contains("銅の間")), "{n}: {issues:?}");
        } else {
            assert!(issues.is_empty() && tight.is_empty(), "{n}: {issues:?} {tight:?}");
        }
        assert_eq!(p.companions.iter().map(|c| (c.pin.as_str(), c.value.as_str())).collect::<Vec<_>>(), [("A5", "5.1k"), ("B5", "5.1k")], "{n}");
        let lands = |pin: &str| fp.pads.iter().filter(|q| q.pin == pin).count();
        let gnd = p.pins.iter().find(|x| x.name == "GND").unwrap();
        assert_eq!(lands(&gnd.number), if matches!(n, "USB4115-03-C" | "USB4085-GF-A") { 4 } else { 2 }, "{n}");
        assert!(p.footprint_name.as_deref().unwrap_or("").contains("USB_C"), "{n}: the 3D template finds USB-C by it");
    }
}

#[test]
fn lm358_example_warns_about_unused_pads_only() {
    let issues = example("LM358_SOIC-8").validate();
    assert!(issues.iter().all(|i| !i.error));
    // pads 5, 6, 7 are the second channel's, unit B (Q6): none left over
    assert_eq!(issues.iter().filter(|i| !i.error).count(), 0, "{issues:?}");
}

#[test]
fn symbol_and_footprint_follow_definition() {
    let p = example("NE555_DIP-8");
    let sym = p.symbol();
    assert_eq!(sym.pins.len(), 8);
    assert_eq!(sym.pins[0].side, PinSide::Left);
    let fp = p.footprint().unwrap();
    assert_eq!(fp.name, "DIP-8_W7.62");
    assert_eq!(fp.pads.len(), 8);
}

#[test]
fn default_sides_split_in_half() {
    let mut p = example("NE555_DIP-8");
    for pin in &mut p.pins {
        pin.side = None;
    }
    let sym = p.symbol();
    assert_eq!(sym.pins.iter().filter(|s| s.side == PinSide::Left).count(), 4);
    assert_eq!(sym.pins.iter().filter(|s| s.side == PinSide::Right).count(), 4);
}

#[test]
fn validation_catches_datasheet_transcription_errors() {
    let mut p = example("NE555_DIP-8");
    p.pins[0].number = "9".into(); // no pad 9
    p.pins[1].number = "9".into(); // and a duplicate
    let msgs: Vec<_> = p.validate().into_iter().filter(|i| i.error).map(|i| i.message).collect();
    assert!(msgs.iter().any(|m| m.contains("重複")));
    assert!(msgs.iter().any(|m| m.contains("対応するパッドがありません") || m.contains("パッケージにありません")));

    let mut q = example("LM358_SOIC-8");
    q.sim.as_mut().unwrap().pins.pop();
    assert!(q.validate().iter().any(|i| i.error && i.message.contains("ポート数")));
    q.sim.as_mut().unwrap().pins.push("9".into()); // pin 9 is not on the symbol
    assert!(q.validate().iter().any(|i| i.error && i.message.contains("記号のピンにありません")));
    // a unit's model pins: as many as the model's, each on the symbol (Q6)
    let mut u = example("LM358_SOIC-8");
    u.sim.as_mut().unwrap().units[1][2] = "9".into();
    assert!(u.validate().iter().any(|i| i.error && i.message.contains("ユニット B の 9")));
    u.sim.as_mut().unwrap().units[1].pop();
    assert!(u.validate().iter().any(|i| i.error && i.message.contains("ピンの数")));

    let mut d = example("1N4148");
    d.sim.as_mut().unwrap().name = "OTHER".into();
    assert!(d.validate().iter().any(|i| i.error && i.message.contains(".model")));
}

#[test]
fn bad_package_is_an_error() {
    let mut p = example("NE555_DIP-8");
    p.package = PackageSpec::Dual { pins: 7, pitch: 2.54, row_spacing: 7.62, pad_len: 1.6, pad_width: 1.6, drill: Some(0.8) };
    assert!(p.validate().iter().any(|i| i.error && i.message.starts_with("package")));
}

#[test]
fn save_load_round_trip_and_error_reporting() {
    let dir = std::env::temp_dir().join(format!("circuitcad_lib_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    install_examples(&dir).unwrap();
    let (parts, errors) = load_dir(&dir);
    assert_eq!(parts.len(), EXAMPLES.len());
    assert!(errors.is_empty());

    let mut p = example("1N4148");
    p.name = "My/Diode".into();
    let path = save(&dir, &p).unwrap();
    assert!(path.file_name().unwrap().to_string_lossy().starts_with("My_Diode"));

    std::fs::write(dir.join(format!("broken{FILE_SUFFIX}")), "{ not json").unwrap();
    let (parts, errors) = load_dir(&dir);
    assert_eq!(parts.len(), EXAMPLES.len() + 1);
    assert_eq!(errors.len(), 1);
    assert!(errors[0].starts_with("broken"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deleted_and_edited_parts_are_left_alone_but_new_ones_arrive() {
    let dir = std::env::temp_dir().join(format!("circuitcad_lib_inst_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    install_examples(&dir).unwrap();

    // the user deletes one part and edits another
    std::fs::remove_file(dir.join(format!("NE555_DIP-8{FILE_SUFFIX}"))).unwrap();
    let mine = dir.join(format!("TL072_SOIC-8{FILE_SUFFIX}"));
    let mut d: PartDef = serde_json::from_str(&std::fs::read_to_string(&mine).unwrap()).unwrap();
    d.description = "mein Bauteil".into();
    std::fs::write(&mine, serde_json::to_string_pretty(&d).unwrap()).unwrap();

    // a later program version ships another part: simulate by forgetting one marker line
    let marker = dir.join(".bundled");
    let kept: Vec<String> = std::fs::read_to_string(&marker).unwrap().lines().filter(|l| *l != "2N7000_TO-92").map(String::from).collect();
    std::fs::write(&marker, kept.join("\n")).unwrap();
    std::fs::remove_file(dir.join(format!("2N7000_TO-92{FILE_SUFFIX}"))).unwrap();

    install_examples(&dir).unwrap();
    assert!(!dir.join(format!("NE555_DIP-8{FILE_SUFFIX}")).exists(), "a deleted part stays deleted");
    assert!(dir.join(format!("2N7000_TO-92{FILE_SUFFIX}")).exists(), "a part that is new to this library is installed");
    let again: PartDef = serde_json::from_str(&std::fs::read_to_string(&mine).unwrap()).unwrap();
    assert_eq!(again.description, "mein Bauteil", "edits survive");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_changed_bundled_part_replaces_only_unedited_copies() {
    let dir = std::env::temp_dir().join(format!("circuitcad_lib_as_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    install_examples(&dir).unwrap();
    let marker = dir.join(".bundled");
    let current = |n: &str| EXAMPLES.iter().find(|(m, _)| *m == n).unwrap().1;
    // an earlier program installed both parts with a different text (a model before its refit); the user then edited one
    let older = |n: &str| current(n).replace("\"description\"", "\"description_old\": 1, \"description\"");
    let (plain, edited) = ("XC6206P332MR_SOT-23", "MCP1700-3302_SOT-23");
    let mut lines: Vec<String> = std::fs::read_to_string(&marker).unwrap().lines()
        .filter(|l| !l.starts_with(&format!("{plain}+as-")) && !l.starts_with(&format!("{edited}+as-"))).map(String::from).collect();
    for n in [plain, edited] {
        std::fs::write(dir.join(format!("{n}{FILE_SUFFIX}")), older(n)).unwrap();
        lines.push(crate::offered_key(n, &older(n)));
    }
    std::fs::write(dir.join(format!("{edited}{FILE_SUFFIX}")), older(edited).replace("\"description_old\": 1", "\"description_old\": 2")).unwrap();
    std::fs::write(&marker, lines.join("\n")).unwrap();

    install_examples(&dir).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(format!("{plain}{FILE_SUFFIX}"))).unwrap(), current(plain), "an unedited copy gets the current text");
    assert!(std::fs::read_to_string(dir.join(format!("{edited}{FILE_SUFFIX}"))).unwrap().contains("\"description_old\": 2"), "an edited copy is kept");
    // the current version is now recorded as offered: putting the older text back is not undone again
    std::fs::write(dir.join(format!("{plain}{FILE_SUFFIX}")), older(plain)).unwrap();
    install_examples(&dir).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(format!("{plain}{FILE_SUFFIX}"))).unwrap(), older(plain), "each version is offered once");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_existing_library_gets_the_new_parts_and_the_old_lm358_is_upgraded() {
    let dir = std::env::temp_dir().join(format!("circuitcad_lib_upg_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // a library from the first release: three parts, no marker file, the old LM358 model
    let mut lm: PartDef = example("LM358_SOIC-8");
    lm.category = String::new();
    lm.sim.as_mut().unwrap().text = LEGACY[0].1.to_string();
    std::fs::write(dir.join(format!("LM358_SOIC-8{FILE_SUFFIX}")), serde_json::to_string_pretty(&lm).unwrap()).unwrap();
    let mut ne = example("NE555_DIP-8");
    ne.description = "my own description".into();
    ne.category = String::new(); // as written by the first release
    std::fs::write(dir.join(format!("NE555_DIP-8{FILE_SUFFIX}")), serde_json::to_string_pretty(&ne).unwrap()).unwrap();
    // an unmodified copy of the first release (no category) is brought up to date
    let mut diode = example("1N4148");
    diode.category = String::new();
    std::fs::write(dir.join(format!("1N4148{FILE_SUFFIX}")), serde_json::to_string_pretty(&diode).unwrap()).unwrap();

    install_examples(&dir).unwrap();
    let (parts, errors) = load_dir(&dir);
    assert!(errors.is_empty());
    assert_eq!(parts.len(), EXAMPLES.len());
    let lm_new = parts.iter().find(|p| p.name == "LM358").unwrap();
    assert!(lm_new.sim.as_ref().unwrap().text.contains("DLIM"), "unmodified old model replaced by the new one");
    assert_eq!(parts.iter().find(|p| p.name == "NE555").unwrap().description, "my own description");
    assert!(!parts.iter().find(|p| p.name == "1N4148").unwrap().category.is_empty(), "unmodified old copy gains its category");
    assert!(parts.iter().find(|p| p.name == "NE555").unwrap().category.is_empty(), "an edited part keeps the user's version");

    // a modified LM358 is never replaced
    let mut custom = lm.clone();
    custom.sim.as_mut().unwrap().text = format!("{}\n* tuned by me", LEGACY[0].1);
    let dir2 = dir.join("second");
    std::fs::create_dir_all(&dir2).unwrap();
    std::fs::write(dir2.join(format!("LM358_SOIC-8{FILE_SUFFIX}")), serde_json::to_string_pretty(&custom).unwrap()).unwrap();
    install_examples(&dir2).unwrap();
    let kept: PartDef = serde_json::from_str(&std::fs::read_to_string(dir2.join(format!("LM358_SOIC-8{FILE_SUFFIX}"))).unwrap()).unwrap();
    assert!(kept.sim.unwrap().text.contains("tuned by me"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_bench_reference_and_ldo_made_without_a_model_get_the_bundled_model() {
    // ADR4525 and LP5907-4.5 were first made in a user's library (no model, their own description); bundled with a model later
    let dir = std::env::temp_dir().join(format!("circuitcad_lib_bench_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["ADR4525_SOIC-8", "LP5907-4.5_SOT-23-5", "ADS124S08_TQFP-32", "BAV199_SOT-23", "TQ2-L2-5V"] {
        let mut mine: PartDef = example(name);
        mine.sim = None;
        mine.description = "made for the bench, no model yet".into();
        std::fs::write(dir.join(format!("{name}{FILE_SUFFIX}")), serde_json::to_string_pretty(&mine).unwrap()).unwrap();
    }
    // the same part with an edited package is left alone
    let mut edited: PartDef = example("ADR4525_SOIC-8");
    edited.sim = None;
    edited.prefix = "IC".into();
    let other = dir.join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join(format!("ADR4525_SOIC-8{FILE_SUFFIX}")), serde_json::to_string_pretty(&edited).unwrap()).unwrap();
    install_examples(&dir).unwrap();
    install_examples(&other).unwrap();
    for name in ["ADR4525_SOIC-8", "LP5907-4.5_SOT-23-5", "ADS124S08_TQFP-32", "BAV199_SOT-23", "TQ2-L2-5V"] {
        let now: PartDef = serde_json::from_str(&std::fs::read_to_string(dir.join(format!("{name}{FILE_SUFFIX}"))).unwrap()).unwrap();
        assert!(now.sim.is_some(), "{name} got its model");
    }
    let kept: PartDef = serde_json::from_str(&std::fs::read_to_string(other.join(format!("ADR4525_SOIC-8{FILE_SUFFIX}"))).unwrap()).unwrap();
    assert!(kept.sim.is_none() && kept.prefix == "IC", "an edited copy is not replaced");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn op_amps_with_an_earlier_bundled_model_get_the_data_sheet_model() {
    let dir = std::env::temp_dir().join(format!("circuitcad_lib_opamps_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    install_examples(&dir).unwrap();
    // the library of a user who installed before the rebuild: the parts are recorded, the rebuild was never offered
    let forget_rebuild = || {
        let marker = dir.join(".bundled");
        let kept: Vec<String> = std::fs::read_to_string(&marker).unwrap().lines().filter(|l| !l.contains("+model-")).map(str::to_string).collect();
        std::fs::write(&marker, kept.join("
")).unwrap();
    };
    let old = legacy_models();
    assert_eq!(old.len(), 90, "the MC7905 that gained its output's temperature coefficient (2026-12-30), the nine RS-485, CAN and CD405x chips made again by the fit's templates (2026-12-23), the leakage of 1N4730A, 1N4731A, FR107 and UF4004 held to their tables (UF4007 too) and the ESD diode PESD5V0V1BL-Q whose leakage counts the other diode (2026-12-23), the ten Bourns SRN6045 that gained the core's loss from their Q, the comparators LM139, LM339 and LM393 that gained their offset drift and the LT3045 its SET and supply currents' change with the temperature (2026-11-24), the Würth 74437324033 that follows its data sheet's inductance curve (2026-11-24), the six TDK CGA NP0 capacitors whose ESR and ESL were fitted to the whole curve (2026-11-24), ADA4522-1 (its output and offset set by the measured table, 2026-11-23), the six op amps, eight regulators and the TL431 rebuilt in 2026-11, ADR4525 and LP5907-4.5 that gained their data sheet spread, the diodes 1N4148, 1N4001, 1N4007 and the transistors 2N3904, 2N7000, AO3400A, AO3401A, 2N3906, BSS138, BC547, PN2222A, BD139, BD140, IRF540N, IRFZ44N, IRLZ44N, IRF9540N, S8050, S8550 and the Darlingtons TIP120, TIP125, the Schottkys 1N5819, 1N5817, SS14, 1N5822, BAT54, the rectifiers 1N5408, UF4007, the zeners 1N4728A, 1N4733A, 1N4742A, the photodiode BPW34 and the optocoupler PC817 (M9), the TQ2-L2-5V that gained its latching contacts and the two ADS124S08 marked as ADCs (adc_bits) (2026-11-21)");
    // every part at once, round by round (each part's file is handled on its own; one part at a time installed the whole library
    // more than 150 times and took 10 s): round k gives each part with a k-th earlier model that one
    let mut names: Vec<&String> = old.keys().collect();
    names.sort();
    let file = |name: &str| dir.join(format!("{name}{FILE_SUFFIX}"));
    let rounds = old.values().map(|s| s.texts.len()).max().unwrap_or(0);
    for k in 0..rounds {
        let round: Vec<(&String, &String, PartDef, PartDef)> = names
            .iter()
            .filter_map(|name| {
                let shipped = &old[*name];
                assert!(!shipped.texts.is_empty(), "{name}");
                let text = shipped.texts.get(k)?;
                let current: PartDef = example(name);
                // a copy with an earlier model (any earlier one) gets the current model; the user's shop number stays
                let mut was = current.clone();
                was.sim.as_mut().unwrap().text = text.clone();
                // (a part whose description never changed has no earlier one)
                was.description = shipped.descriptions.first().cloned().unwrap_or_else(|| current.description.clone());
                was.shops.insert("akizuki".into(), "I-mine".into());
                Some((*name, text, current, was))
            })
            .collect();
        for (name, _, _, was) in &round {
            std::fs::write(file(name), serde_json::to_string_pretty(was).unwrap()).unwrap();
        }
        forget_rebuild();
        install_examples(&dir).unwrap();
        for (name, _, current, _) in &round {
            let now: PartDef = serde_json::from_str(&std::fs::read_to_string(file(name)).unwrap()).unwrap();
            assert_eq!(now.sim, current.sim, "{name}: an earlier model was left in place");
            assert_eq!(now.description, current.description, "{name}: the earlier description was left in place");
            assert_eq!(now.shops.get("akizuki").map(String::as_str), Some("I-mine"), "{name}: the user's shop number was lost");
        }
        // offered once: a later run leaves the file alone
        for (name, _, _, was) in &round {
            std::fs::write(file(name), serde_json::to_string_pretty(was).unwrap()).unwrap();
        }
        install_examples(&dir).unwrap();
        for (name, text, _, _) in &round {
            let again: PartDef = serde_json::from_str(&std::fs::read_to_string(file(name)).unwrap()).unwrap();
            assert_eq!(again.sim.unwrap().text, **text, "{name}: replaced twice");
        }
    }
    // an edited model and the user's own description are kept
    for name in &names {
        let mut edited: PartDef = example(name);
        edited.sim.as_mut().unwrap().text = format!("{}
* mine", old[*name].texts[0]);
        edited.description = "my op amp".into();
        std::fs::write(file(name), serde_json::to_string_pretty(&edited).unwrap()).unwrap();
    }
    forget_rebuild();
    install_examples(&dir).unwrap();
    for name in &names {
        let now: PartDef = serde_json::from_str(&std::fs::read_to_string(file(name)).unwrap()).unwrap();
        assert!(now.sim.unwrap().text.ends_with("* mine"), "{name}: the user's edit was overwritten");
        assert_eq!(now.description, "my op amp");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A copy of a dual op amp from before its units (Q6): the current model, only unit A's pins. The pins of the further units
/// arrive once; a copy whose pins the user changed keeps them.
/// Q6: the gate ICs' gates are units (a 74HC00's four NAND gates A to D, VCC and GND on A, from `swap.gates`); a library copy from
/// before, unmodified, gets them once; one the user edited is left as it is.
#[test]
fn a_gate_ic_from_before_its_units_gets_them_once() {
    let dir = std::env::temp_dir().join(format!("circuitcad_lib_gates_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    install_examples(&dir).unwrap();
    let name = "74HC00_DIP-14";
    let current = example(name);
    assert_eq!(current.symbol().units(), 4);
    let unit_of = |n: &str| current.pins.iter().find(|p| p.number == n).unwrap().unit;
    assert_eq!(["1", "3", "4", "6", "8", "13", "7", "14"].map(unit_of), [0, 0, 1, 1, 2, 3, 0, 0]);
    let file = dir.join(format!("{name}{FILE_SUFFIX}"));
    let forget = || {
        let marker = dir.join(".bundled");
        let kept: Vec<String> = std::fs::read_to_string(&marker).unwrap().lines().filter(|l| !l.contains("+gate-units")).map(str::to_string).collect();
        std::fs::write(&marker, kept.join("
")).unwrap();
    };
    let mut was = current.clone();
    was.pins.iter_mut().for_each(|p| p.unit = 0);
    std::fs::write(&file, serde_json::to_string_pretty(&was).unwrap()).unwrap();
    forget();
    install_examples(&dir).unwrap();
    let now: PartDef = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(now.pins, current.pins, "the gates arrived as units");
    let mut mine = was.clone();
    mine.description = "my own".into();
    std::fs::write(&file, serde_json::to_string_pretty(&mine).unwrap()).unwrap();
    forget();
    install_examples(&dir).unwrap();
    let now: PartDef = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert!(now.pins.iter().all(|p| p.unit == 0), "an edited copy is left alone");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_dual_op_amp_from_before_its_units_gets_its_second_channel() {
    let dir = std::env::temp_dir().join(format!("circuitcad_lib_units_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    install_examples(&dir).unwrap();
    let name = "LM358_SOIC-8";
    let current = example(name);
    assert_eq!(current.symbol().units(), 2);
    let file = dir.join(format!("{name}{FILE_SUFFIX}"));
    let forget = || {
        let marker = dir.join(".bundled");
        let kept: Vec<String> = std::fs::read_to_string(&marker).unwrap().lines().filter(|l| !l.contains("+model-")).map(str::to_string).collect();
        std::fs::write(&marker, kept.join("
")).unwrap();
    };
    let mut was = current.clone();
    was.pins.retain(|p| p.unit == 0);
    was.sim.as_mut().unwrap().units.clear();
    std::fs::write(&file, serde_json::to_string_pretty(&was).unwrap()).unwrap();
    forget();
    install_examples(&dir).unwrap();
    let now: PartDef = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(now.pins, current.pins, "the second channel's pins arrived");
    assert_eq!(now.sim, current.sim);
    // pins the user renamed stay as they are
    let mut mine = was.clone();
    mine.pins[0].name = "PLUS".into();
    std::fs::write(&file, serde_json::to_string_pretty(&mine).unwrap()).unwrap();
    forget();
    install_examples(&dir).unwrap();
    let now: PartDef = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(now.pins, mine.pins, "the user's pins were kept");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bundled_parts_are_well_formed() {
    let mut names = std::collections::HashSet::new();
    for (n, text) in EXAMPLES {
        let p: PartDef = serde_json::from_str(text).unwrap();
        assert!(names.insert(p.name.clone()), "duplicate part {}", p.name);
        assert!(!p.category.is_empty(), "{n} has no category");
        assert!(!p.description.is_empty(), "{n} has no description");
        // every part either has a simulation model or says so
        if p.sim.is_none() {
            assert!(p.description.contains("モデルなし"), "{n}: say that there is no model");
        }
        // sensible footprint: round-trips through the board footprint builder
        let fp = p.footprint().unwrap();
        assert!(fp.pads.iter().all(|pad| pad.shape.size().0 > 0.0));
    }
    assert!(EXAMPLES.len() >= 19);
    for c in ["MOSFET", "オペアンプ", "レギュレータ", "ツェナー", "トランジスタ", "マイコン"] {
        assert!(EXAMPLES.iter().any(|(_, t)| serde_json::from_str::<PartDef>(t).unwrap().category == c), "no part in {c}");
    }
}

#[test]
fn the_tab_of_the_sot223_regulator_shares_pin_2() {
    let p = example("AMS1117-3.3_SOT-223");
    let fp = p.footprint().unwrap();
    assert_eq!(fp.pads.iter().filter(|pad| pad.pin == "2").count(), 2);
    assert!(p.validate().iter().all(|i| !i.error), "{:?}", p.validate());
}

#[test]
fn placed_part_exports_spice_with_its_model() {
    let mut s = sch_core::Schematic::default();
    let d = example("1N4148");
    s.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), (0, 0), 0);
    let deck = sch_core::to_spice(&s, "t");
    assert!(deck.contains(".model 1N4148 D("), "{deck}");
    assert!(deck.lines().any(|l| l.starts_with("D1 ") && l.ends_with(" 1N4148")), "{deck}");
}

#[test]
fn model_less_original_is_upgraded_once() {
    let dir = std::env::temp_dir().join(format!("circuitcad_upgrade_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // an installed library from before the 555 had a model: the part, marked as installed
    let mut old = example("NE555_DIP-8");
    old.sim = None;
    old.description = "old text".into();
    std::fs::write(dir.join(format!("NE555_DIP-8{FILE_SUFFIX}")), serde_json::to_string_pretty(&old).unwrap()).unwrap();
    std::fs::write(dir.join(".bundled"), "NE555_DIP-8
").unwrap();
    install_examples(&dir).unwrap();
    let (parts, _) = load_dir(&dir);
    assert!(parts.iter().find(|p| p.name == "NE555").unwrap().sim.is_some(), "the model-less original gains its model");
    // the user then deletes the model on purpose: it is not put back
    let mut again = example("NE555_DIP-8");
    again.sim = None;
    std::fs::write(dir.join(format!("NE555_DIP-8{FILE_SUFFIX}")), serde_json::to_string_pretty(&again).unwrap()).unwrap();
    install_examples(&dir).unwrap();
    assert!(load_dir(&dir).0.iter().find(|p| p.name == "NE555").unwrap().sim.is_none());
    // a modified copy (different pins) is never overwritten
    let dir2 = std::env::temp_dir().join(format!("circuitcad_upgrade2_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir2);
    std::fs::create_dir_all(&dir2).unwrap();
    let mut mine = example("NE555_DIP-8");
    mine.sim = None;
    mine.pins.pop();
    std::fs::write(dir2.join(format!("NE555_DIP-8{FILE_SUFFIX}")), serde_json::to_string_pretty(&mine).unwrap()).unwrap();
    std::fs::write(dir2.join(".bundled"), "NE555_DIP-8
").unwrap();
    install_examples(&dir2).unwrap();
    assert!(load_dir(&dir2).0.iter().find(|p| p.name == "NE555").unwrap().sim.is_none());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}

#[test]
fn every_bundled_model_carries_notes_about_what_it_leaves_out() {
    for (name, text) in EXAMPLES {
        let d: PartDef = serde_json::from_str(text).unwrap();
        if let Some(sim) = &d.sim {
            assert!(sim.limits.len() >= 2, "{name}: only {} notes", sim.limits.len());
            for l in &sim.limits {
                assert!(l.chars().count() > 15 && l.ends_with('。'), "{name}: {l}");
            }
        }
    }
}

#[test]
fn an_installed_copy_from_before_the_notes_gets_them_once() {
    let dir = std::env::temp_dir().join(format!("circuitcad_limits_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    install_examples(&dir).unwrap();
    let path = |n: &str| dir.join(format!("{n}{FILE_SUFFIX}"));
    let read = |n: &str| -> PartDef { serde_json::from_str(&std::fs::read_to_string(path(n)).unwrap()).unwrap() };
    assert!(!read("TP4056_ESOP-8").sim.unwrap().limits.is_empty(), "a fresh install has the notes");

    // an old library: the notes are missing from two parts, and the user edited one of them
    for n in ["TP4056_ESOP-8", "LM358_SOIC-8"] {
        let mut d = read(n);
        d.sim.as_mut().unwrap().limits.clear();
        if n == "LM358_SOIC-8" {
            d.description = "mein LM358".into();
        }
        std::fs::write(path(n), serde_json::to_string_pretty(&d).unwrap()).unwrap();
    }
    let kept: Vec<String> = std::fs::read_to_string(dir.join(".bundled")).unwrap().lines().filter(|l| !l.ends_with("+limits")).map(String::from).collect();
    std::fs::write(dir.join(".bundled"), kept.join("
")).unwrap();
    install_examples(&dir).unwrap();
    assert!(!read("TP4056_ESOP-8").sim.unwrap().limits.is_empty(), "the unmodified copy gains the notes");
    let mine = read("LM358_SOIC-8");
    assert!(mine.sim.unwrap().limits.is_empty() && mine.description == "mein LM358", "an edited copy is left alone");

    // once offered, a user who removes the notes is not given them again
    let mut d = read("TP4056_ESOP-8");
    d.sim.as_mut().unwrap().limits.clear();
    std::fs::write(path("TP4056_ESOP-8"), serde_json::to_string_pretty(&d).unwrap()).unwrap();
    install_examples(&dir).unwrap();
    assert!(read("TP4056_ESOP-8").sim.unwrap().limits.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_installed_copy_from_before_the_ratings_gets_them_once() {
    let dir = std::env::temp_dir().join(format!("circuitcad_ratings_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    install_examples(&dir).unwrap();
    let path = |n: &str| dir.join(format!("{n}{FILE_SUFFIX}"));
    let read = |n: &str| -> PartDef { serde_json::from_str(&std::fs::read_to_string(path(n)).unwrap()).unwrap() };
    assert_eq!(read("1N5819_DO-41").ratings.unwrap().v_max, Some(40.0), "a fresh install has the ratings");

    // an old library: no ratings; the user edited one of the parts
    for n in ["1N5819_DO-41", "2N3904_TO-92"] {
        let mut d = read(n);
        d.ratings = None;
        if n == "2N3904_TO-92" {
            d.description = "mein 2N3904".into();
        }
        std::fs::write(path(n), serde_json::to_string_pretty(&d).unwrap()).unwrap();
    }
    let kept: Vec<String> = std::fs::read_to_string(dir.join(".bundled")).unwrap().lines().filter(|l| !l.ends_with("+ratings")).map(String::from).collect();
    std::fs::write(dir.join(".bundled"), kept.join("
")).unwrap();
    install_examples(&dir).unwrap();
    assert!(read("1N5819_DO-41").ratings.is_some(), "the unmodified copy gains the ratings");
    assert!(read("2N3904_TO-92").ratings.is_none(), "an edited copy is left alone");

    // once offered, a user who removes them is not given them again
    let mut d = read("1N5819_DO-41");
    d.ratings = None;
    std::fs::write(path("1N5819_DO-41"), serde_json::to_string_pretty(&d).unwrap()).unwrap();
    install_examples(&dir).unwrap();
    assert!(read("1N5819_DO-41").ratings.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bundled_ratings_are_sane_and_summarise_in_japanese() {
    let mut n = 0;
    for (name, text) in EXAMPLES {
        let d: PartDef = serde_json::from_str(text).unwrap();
        let Some(r) = &d.ratings else { continue };
        n += 1;
        for v in [r.v_max, r.i_max, r.p_max].into_iter().flatten() {
            assert!(v > 0.0 && v.is_finite(), "{name}");
        }
        assert!(!r.summary().is_empty(), "{name}");
        // the ratings travel with the placed symbol
        assert_eq!(d.symbol().ratings.as_ref(), Some(r), "{name}");
    }
    assert!(n >= 20, "{n} parts carry ratings");
    let d: PartDef = serde_json::from_str(EXAMPLES.iter().find(|(n, _)| n.starts_with("1N5819")).unwrap().1).unwrap();
    let s = d.ratings.unwrap().summary();
    assert!(s.contains("電圧 40V") && s.contains("電流 1A") && s.contains("順方向電圧"), "{s}");
}

/// The shop part numbers of the part file that is about to be replaced. They were checked against the shop by hand, so a
/// generator that rewrites the file must keep them.
fn existing_shops(path: impl AsRef<std::path::Path>) -> std::collections::BTreeMap<String, String> {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<PartDef>(&t).ok()).map(|d| d.shops).unwrap_or_default()
}

#[test]
fn a_rewritten_part_file_keeps_its_shop_numbers() {
    let dir = std::env::temp_dir().join(format!("cc_shops_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("C_100n_0603.part.json");
    let bundled = format!("{}/examples/C_100n_0603.part.json", env!("CARGO_MANIFEST_DIR"));
    // a bundled part with a number is read back as it is; a missing or unreadable file gives none
    assert_eq!(existing_shops(&bundled).get("lcsc").map(String::as_str), Some("C14663"));
    assert!(existing_shops(&file).is_empty());
    std::fs::write(&file, "not json").unwrap();
    assert!(existing_shops(&file).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Regenerates the bundled chip part samples: `cargo test -p part-lib write_chip_examples -- --ignored`.
#[test]
#[ignore]
fn write_chip_examples() {
    use crate::passive::{PassiveKind, PassiveTemplate};
    use pcb_core::package::{PackageSpec, PadSpec};
    use sch_core::PartRatings;
    let note = " 【見本】数値は代表的な例で、実際の部品のデータシートの値ではありません。「＋ 部品を作る」のチップ部品の欄から、手元の部品の数値でつくり直してください";
    let mut cases: Vec<(String, PassiveTemplate, &str, PartRatings)> = vec![];
    let mut c1 = PassiveTemplate::new(PassiveKind::Capacitor, 100e-9);
    c1.esr = Some(0.03);
    c1.esl = Some(0.6e-9);
    cases.push(("C_100n_0603".into(), c1, "C_0603", PartRatings { v_max: Some(16.0), ..Default::default() }));
    let mut c2 = PassiveTemplate::new(PassiveKind::Capacitor, 10e-6);
    c2.esr = Some(5e-3);
    c2.esl = Some(1e-9);
    c2.bias_loss = 0.4;
    cases.push(("C_10u_0805".into(), c2, "C_0805", PartRatings { v_max: Some(10.0), ..Default::default() }));
    let mut l1 = PassiveTemplate::new(PassiveKind::Inductor, 10e-6);
    l1.dcr = Some(0.15);
    l1.cp = Some(crate::passive::cp_from_srf(10e-6, 40e6).unwrap());
    cases.push(("L_10u_0805".into(), l1, "L_0805", PartRatings { i_max: Some(0.8), ..Default::default() }));
    let mut r1 = PassiveTemplate::new(PassiveKind::Resistor, 10e3);
    r1.esl = Some(1e-9);
    r1.cp = Some(100e-15);
    cases.push(("R_10k_0603".into(), r1, "R_0603", PartRatings { p_max: Some(0.1), ..Default::default() }));
    // an aluminium electrolytic: large ESR/ESL, polarised symbol, radial footprint
    let mut e1 = PassiveTemplate::new(PassiveKind::Capacitor, 100e-6);
    e1.esr = Some(0.3);
    e1.esl = Some(15e-9);
    // ripple current and endurance as an aluminium electrolytic data sheet gives them (representative figures,
    // not those of a real series: a 5 x 11 mm 100 uF part carries about 0.3 A rms at 100 kHz, 105 degrees)
    let ripple = sch_core::RippleRating { i_rms: 0.3, freq_hz: 100e3, coeffs: vec![(120.0, 0.55), (1e3, 0.77), (10e3, 0.94), (100e3, 1.0)] };
    let life = sch_core::LifeRating { hours: 6000.0, temp_c: 105.0 };
    cases.push(("CE_100u_16V".into(), e1, "CP_Radial_D5_P2.0", PartRatings { v_max: Some(16.0), ripple: Some(ripple), life: Some(life), ..Default::default() }));
    // a tantalum (polarised, ESR of about an ohm) and a metallised film capacitor (non-polar, tiny ESR/ESL, leaded)
    let mut t1 = PassiveTemplate::new(PassiveKind::Capacitor, 10e-6);
    t1.esr = Some(1.5);
    t1.esl = Some(2e-9);
    cases.push(("CT_10u_16V".into(), t1, "CP_Radial_D5_P2.0", PartRatings { v_max: Some(16.0), ..Default::default() }));
    let mut f1 = PassiveTemplate::new(PassiveKind::Capacitor, 100e-9);
    f1.esr = Some(0.02);
    f1.esl = Some(8e-9);
    cases.push(("CF_100n_63V".into(), f1, "C_Disc_5.08", PartRatings { v_max: Some(63.0), ..Default::default() }));
    for (name, t, fp, ratings) in cases {
        let g = t.generate(&name).unwrap();
        let built = pcb_core::footprints::get(fp).unwrap();
        // keep the footprint's pad shape and hole (a leaded part must stay through-hole)
        let shape = |p: &pcb_core::footprints::FpPad| {
            let (kind, w, h, r) = pcb_core::package::shape_words(p.shape);
            PadSpec { pin: p.pin.clone(), x: p.pos.x, y: p.pos.y, shape: kind.into(), w, h, r, drill: p.drill, slot: p.slot, slot_v: p.slot_v, poly: vec![] }
        };
        let def = PartDef {
            silk: vec![],
            symbol_art: None,
            model_sheet: None,
            name: name.clone(),
            category: t.kind.label().into(),
            description: format!("{}{}{note}", g.description, if name.starts_with("CE_") { " 電解コンデンサ: 極性があります (四角いパッド・記号の + が プラス側)。耐圧の 2 倍ほどの余裕を見て選び、逆向きにつなぐと壊れます。" } else if name.starts_with("CT_") { " タンタルコンデンサ: 極性があります (記号の + が プラス側)。ESR は電解より小さめですが、耐圧の 2 倍以上の余裕を見ないと、ショートして燃えることがあります。" } else if name.starts_with("CF_") { " フィルムコンデンサ: 極性はありません。ESR・ESL が小さく、容量の温度変化や電圧による変化も小さいので、フィルタやタイミング回路に向きます。" } else { "" }),
            datasheet: String::new(),
            prefix: t.kind.prefix().into(),
            value: Some(g.value_text.clone()),
            pins: g.pins.clone(),
            package: PackageSpec::Explicit { pads: built.pads.iter().map(shape).collect(), holes: vec![] },
            footprint_name: Some(fp.into()),
            height: match name.as_str() {
                "CE_100u_16V" => Some(11.0),
                "CT_10u_16V" => Some(7.0),
                "CF_100n_63V" => Some(9.0),
                _ => None,
            },
            sim: Some(sch_core::SimModel {
                units: vec![],
                kind: sch_core::SimKind::Subckt,
                element: String::new(),
                name: g.sim_name.clone(),
                text: g.sim_text.clone(),
                pins: g.sim_pins.clone(),
                params: Default::default(),
                limits: g.limits.clone(),
                origin: None,
            }),
            ratings: Some(ratings),
            glyph: if name.starts_with("CE_") || name.starts_with("CT_") { "electrolytic".into() } else { t.kind.glyph().into() },
            body: None,
            model3d: None,
            model3d_src: None,
            swap: None,
            programming: vec![],
            companions: vec![],
            sheet: None,
            shops: existing_shops(format!("{}/examples/{name}.part.json", env!("CARGO_MANIFEST_DIR"))),
            land_unverified: false,
        };
        assert!(!def.has_errors(), "{name}: {:?}", def.validate().iter().map(|i| &i.message).collect::<Vec<_>>());
        let path = format!("{}/examples/{name}.part.json", env!("CARGO_MANIFEST_DIR"));
        std::fs::write(path, serde_json::to_string_pretty(&def).unwrap()).unwrap();
    }
}

const KICAD_SYM: &str = r##"(kicad_symbol_lib (version 20231120) (generator "kicad_symbol_editor")
  (symbol "LM358" (pin_names (offset 1.016)) (in_bom yes) (on_board yes)
    (property "Reference" "U" (at 0 0 0))
    (property "Value" "LM358" (at 0 0 0))
    (property "Footprint" "Package_SO:SOIC-8" (at 0 0 0))
    (property "Datasheet" "http://www.ti.com/lit/ds/symlink/lm358.pdf" (at 0 0 0))
    (property "Description" "Dual op amp" (at 0 0 0))
    (symbol "LM358_1_1"
      (pin output line (at 7.62 0 180) (length 2.54) (name "~" (effects)) (number "1" (effects)))
      (pin input line (at -7.62 2.54 0) (length 2.54) (name "-" (effects)) (number "2" (effects)))
      (pin input line (at -7.62 -2.54 0) (length 2.54) (name "+" (effects)) (number "3" (effects))))
    (symbol "LM358_3_1"
      (pin power_in line (at -2.54 -7.62 90) (length 3.81) (name "V-" (effects)) (number "4" (effects)))
      (pin power_in line (at -2.54 7.62 270) (length 3.81) (name "V+" (effects)) (number "8" (effects)))))
  (symbol "R" (property "Reference" "R") (property "Value" "R") (property "Footprint" "")
    (symbol "R_1_1"
      (pin passive line (at 0 3.81 270) (length 1.27) (name "~") (number "1"))
      (pin passive line (at 0 -3.81 90) (length 1.27) (name "~") (number "2"))))
  (symbol "R_Small" (extends "R") (property "Reference" "R") (property "Value" "R_Small"))
  (symbol "PWR_FLAG" (property "Reference" "#FLG") (symbol "PWR_FLAG_1_1" (pin power_out line (at 0 0 90) (length 0) (name "pwr") (number "1")))))"##;

/// KiCad's dual op-amp: units 1 and 2 (the amplifiers) and 3 (the power pins), as its `LM358` is drawn (候補 Q6).
#[test]
fn kicad_units_become_ours() {
    let text = r##"(kicad_symbol_lib (version 20231120)
  (symbol "LM358" (property "Reference" "U") (property "Value" "LM358")
    (symbol "LM358_1_1"
      (pin output line (at 7.62 0 180) (length 2.54) (name "~") (number "1"))
      (pin input line (at -7.62 2.54 0) (length 2.54) (name "-") (number "2"))
      (pin input line (at -7.62 -2.54 0) (length 2.54) (name "+") (number "3")))
    (symbol "LM358_2_1"
      (pin input line (at -7.62 -2.54 0) (length 2.54) (name "+") (number "5"))
      (pin input line (at -7.62 2.54 0) (length 2.54) (name "-") (number "6"))
      (pin output line (at 7.62 0 180) (length 2.54) (name "~") (number "7")))
    (symbol "LM358_3_1"
      (pin power_in line (at -2.54 -7.62 90) (length 3.81) (name "V-") (number "4"))
      (pin power_in line (at -2.54 7.62 270) (length 3.81) (name "V+") (number "8")))))"##;
    let lm = &kicad::parse_symbols(text).unwrap()[0];
    let unit = |n: &str| lm.pins.iter().find(|p| p.number == n).unwrap().unit;
    assert_eq!([unit("1"), unit("2"), unit("3"), unit("4"), unit("5"), unit("6"), unit("7"), unit("8")], [0, 0, 0, 0, 1, 1, 1, 0], "the power unit goes to A");
    let def = kicad::to_part(lm, None).unwrap();
    assert!(def.description.contains("ユニット A〜B"), "{}", def.description);
}

const KICAD_MOD: &str = r#"(footprint "SOIC-8_3.9x4.9mm_P1.27mm" (version 20221018) (descr "SOIC, 8 Pin")
  (pad "1" smd roundrect (at -2.475 -1.905) (size 1.95 0.6) (layers "F.Cu" "F.Paste" "F.Mask"))
  (pad "2" smd roundrect (at -2.475 -0.635) (size 1.95 0.6) (layers "F.Cu") (roundrect_rratio 0.1))
  (pad "3" smd roundrect (at -2.475 0.635) (size 1.95 0.6) (layers "F.Cu"))
  (pad "4" smd roundrect (at -2.475 1.905) (size 1.95 0.6) (layers "F.Cu"))
  (pad "8" smd roundrect (at 2.475 -1.905) (size 1.95 0.6) (layers "F.Cu"))
  (pad "" np_thru_hole circle (at 0 0) (size 1 1) (drill 1) (layers "*.Cu"))
  (pad "9" thru_hole oval (at 5 0 90) (size 1.5 3) (drill oval 1 2) (layers "*.Cu")))"#;

#[test]
fn kicad_symbol_pins_and_sides() {
    let syms = kicad::parse_symbols(KICAD_SYM).unwrap();
    let names: Vec<_> = syms.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["LM358", "R", "R_Small"], "power flag is skipped");
    let lm = &syms[0];
    assert_eq!(lm.prefix, "U");
    assert_eq!(lm.units, 2);
    let side = |n: &str| lm.pins.iter().find(|p| p.number == n).unwrap().side.unwrap();
    assert_eq!(side("1"), PinSide::Right);
    assert_eq!(side("2"), PinSide::Left);
    assert_eq!(side("4"), PinSide::Bottom);
    assert_eq!(side("8"), PinSide::Top);
    // left side is listed top to bottom
    let left: Vec<_> = lm.pins.iter().filter(|p| p.side == Some(PinSide::Left)).map(|p| p.number.as_str()).collect();
    assert_eq!(left, ["2", "3"]);
    assert_eq!(syms[2].pins.len(), 2, "extends takes the parent's pins");
    // the pins' electrical types come along
    let kind = |n: &str| lm.pins.iter().find(|p| p.number == n).unwrap().kind;
    assert_eq!((kind("1"), kind("2"), kind("8")), (Some(sch_core::PinKind::Output), Some(sch_core::PinKind::Input), Some(sch_core::PinKind::PowerIn)));
    assert_eq!(syms[1].pins[0].kind, Some(sch_core::PinKind::Passive));
}

#[test]
fn kicad_footprint_pads_and_holes() {
    let fp = kicad::parse_footprint(KICAD_MOD).unwrap();
    assert_eq!(fp.pads.len(), 6);
    assert_eq!(fp.holes.len(), 1);
    assert_eq!(fp.pads[0].y, 1.905, "y is flipped (up is positive)");
    let slot = fp.pads.iter().find(|p| p.pin == "9").unwrap();
    assert_eq!((slot.w, slot.h), (3.0, 1.5), "rotated 90 degrees swaps the size");
    assert_eq!((slot.drill, slot.slot, slot.slot_v), (Some(1.0), 2.0, false), "slot turned with the pad");
    // rounded rectangles keep their corners: KiCad's ratio, or its default 0.25 when the file gives none
    let p = |n: &str| fp.pads.iter().find(|p| p.pin == n).unwrap();
    assert_eq!((p("1").shape.as_str(), p("1").r), ("roundrect", 0.25));
    assert_eq!((p("2").shape.as_str(), p("2").r), ("roundrect", 0.1));
}

#[test]
fn kicad_part_is_valid_and_keeps_the_footprint() {
    let syms = kicad::parse_symbols(KICAD_SYM).unwrap();
    let fp = kicad::parse_footprint(KICAD_MOD).unwrap();
    let with_fp = kicad::to_part(&syms[0], Some(&fp)).unwrap();
    assert!(!with_fp.has_errors(), "{:?}", with_fp.validate());
    assert_eq!(with_fp.footprint_name(), "SOIC-8_3.9x4.9mm_P1.27mm");
    let tiny = kicad::parse_footprint("(footprint \"X\" (pad \"1\" smd rect (at 0 0) (size 1 1)))").unwrap();
    assert!(kicad::to_part(&syms[0], Some(&tiny)).is_err(), "pins without pads are refused");
    let p = kicad::to_part(&syms[0], None).unwrap();
    assert!(!p.has_errors(), "{:?}", p.validate());
    assert_eq!(p.category, "KiCad");
    let r = kicad::to_part(&syms[1], None).unwrap();
    assert_eq!(r.glyph, "resistor");
    assert!(!r.has_errors(), "{:?}", r.validate());
}

/// A `.kicad_mod` alone (no symbol) becomes a part: one pin per pad number, stacked pads under two numbers one pin, the body from the
/// fab layer. Like KiCad's USB-C footprints, where A1 and B12 share a land and A6 is on two lands.
#[test]
fn a_kicad_footprint_alone_becomes_a_part() {
    let text = r#"(footprint "USB_C_Test" (descr "test receptacle")
        (fp_line (start -4.47 -3.65) (end 4.47 -3.65) (layer "F.Fab"))
        (fp_line (start 4.47 -3.65) (end 4.47 3.65) (layer "F.Fab"))
        (fp_line (start -4.47 3.65) (end 4.47 3.65) (layer "F.Fab"))
        (fp_line (start -6 -5) (end 6 5) (layer "F.CrtYd"))
        (pad "A1" smd rect (at -3.25 -4.045) (size 0.6 1.45) (layers "F.Cu"))
        (pad "B12" smd rect (at -3.25 -4.045) (size 0.6 1.45) (layers "F.Cu"))
        (pad "A6" smd rect (at -0.25 -4.045) (size 0.3 1.45) (layers "F.Cu"))
        (pad "A6" smd rect (at 0.75 -4.045) (size 0.3 1.45) (layers "F.Cu"))
        (pad "A10" smd rect (at 2 -4.045) (size 0.3 1.45) (layers "F.Cu"))
        (pad "A9" smd rect (at 3 -4.045) (size 0.3 1.45) (layers "F.Cu"))
        (pad "B12" smd rect (at 3.25 -4.045) (size 0.6 1.45) (layers "F.Cu"))
        (pad "A1" smd rect (at 3.25 -4.045) (size 0.6 1.45) (layers "F.Cu"))
        (pad "S1" thru_hole oval (at 4.32 -3.13) (size 1 2.1) (drill oval 0.6 1.7) (layers "*.Cu"))
        (pad "S1" thru_hole oval (at 4.32 -3.13) (size 1 2.1) (drill oval 0.6 1.7) (layers "*.Cu")))"#;
    let fp = kicad::parse_footprint(text).unwrap();
    assert_eq!(fp.body, Some((0.0, 0.0, 8.94, 7.3)), "the fab outline, not the courtyard");
    let (sym, fp) = kicad::symbol_from_footprint(fp);
    let numbers: Vec<_> = sym.pins.iter().map(|p| (p.number.as_str(), p.name.as_str())).collect();
    assert_eq!(numbers, [("A1", "A1/B12"), ("A6", "A6"), ("A9", "A9"), ("A10", "A10"), ("S1", "S1")], "natural order, stacked numbers one pin");
    assert_eq!(sym.prefix, "J");
    assert_eq!(fp.pads.len(), 7, "the stacked pads and the doubled S1 are one land each");
    assert_eq!(fp.pads.iter().filter(|p| p.pin == "A1").count(), 2);
    let part = kicad::to_part(&sym, Some(&fp)).unwrap();
    assert!(!part.has_errors(), "{:?}", part.validate());
    let b = part.body.as_ref().unwrap();
    assert_eq!((b.w, b.h, b.x, b.y), (8.94, 7.3, 0.0, 0.0));
    assert!(part.description.contains("A1/B12") || part.description.contains("B12→A1"), "{}", part.description);
}

#[test]
fn kicad_rejects_other_files() {
    assert!(kicad::parse_symbols("(footprint \"x\")").is_err());
    assert!(kicad::parse_footprint("(kicad_symbol_lib)").is_err());
    assert!(kicad::parse_sexpr("(a (b").is_err());
}

/// The leaded capacitors are through-hole: their pads carry a hole (they were once generated as surface-mount pads).
#[test]
fn leaded_capacitors_are_through_hole() {
    for name in ["CE_100u_16V", "CT_10u_16V", "CF_100n_63V"] {
        let (_, text) = EXAMPLES.iter().find(|(n, _)| *n == name).unwrap();
        let d: PartDef = serde_json::from_str(text).unwrap();
        let fp = d.footprint().unwrap();
        assert!(fp.pads.iter().all(|p| p.drill.is_some()), "{name}: pads without a hole");
    }
}

/// The bundled electrolytic carries ripple current and endurance, and an installed copy that is still the
/// original gets them once; a copy the user edited is left alone.
#[test]
fn the_bundled_electrolytic_has_ripple_and_life_and_old_copies_get_them_once() {
    let bundled = example("CE_100u_16V");
    let r = bundled.ratings.clone().unwrap();
    assert!(r.ripple.is_some() && r.life.is_some() && r.v_max == Some(16.0));
    let text = serde_json::to_string_pretty(&bundled).unwrap();
    let dir = std::env::temp_dir().join(format!("cc_ripple_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // an installed copy from before: the same part with only the voltage
    let mut old = bundled.clone();
    old.ratings = Some(sch_core::PartRatings { v_max: Some(16.0), ..Default::default() });
    let file = dir.join(format!("CE_100u_16V{}", crate::FILE_SUFFIX));
    std::fs::write(&file, serde_json::to_string_pretty(&old).unwrap()).unwrap();
    std::fs::write(dir.join(".bundled"), "CE_100u_16V").unwrap();
    install_examples(&dir).unwrap();
    let after: PartDef = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(after.ratings.unwrap().ripple, r.ripple, "{text}");
    // an edited copy (another description) stays as the user left it
    let mut edited = old.clone();
    edited.description = "my own words".into();
    std::fs::write(&file, serde_json::to_string_pretty(&edited).unwrap()).unwrap();
    std::fs::write(dir.join(".bundled"), "CE_100u_16V").unwrap();
    install_examples(&dir).unwrap();
    let kept: PartDef = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(kept.description, "my own words");
    assert!(kept.ratings.unwrap().ripple.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The bundled 18650 cells have two pads 2.54 mm apart (wire or connector), and an installed copy that is still the
/// original with the 77 mm battery holder's pads gets them once; an edited copy is left alone.
#[test]
fn the_bundled_18650_has_wire_pads_and_old_holder_copies_get_them_once() {
    let bundled = example("LIION_18650");
    assert_eq!(bundled.footprint_name(), "Battery_Wire_1x2_P2.54");
    let fp = bundled.footprint().unwrap();
    assert_eq!(fp.pads.len(), 2);
    assert!((fp.pads[0].pos.dist(fp.pads[1].pos) - 2.54).abs() < 1e-9);
    let dir = std::env::temp_dir().join(format!("cc_wire_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // an installed copy from before: the same part on the battery holder's pads
    let mut old = bundled.clone();
    old.footprint_name = Some("BatteryHolder_18650".into());
    if let PackageSpec::Explicit { pads, .. } = &mut old.package {
        pads[1].x = 77.0;
    }
    let file = dir.join(format!("LIION_18650{}", crate::FILE_SUFFIX));
    std::fs::write(&file, serde_json::to_string_pretty(&old).unwrap()).unwrap();
    std::fs::write(dir.join(".bundled"), "LIION_18650").unwrap();
    install_examples(&dir).unwrap();
    let after: PartDef = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(after.footprint_name(), "Battery_Wire_1x2_P2.54");
    // an edited copy stays as the user left it
    let mut edited = old.clone();
    edited.description = "my own words".into();
    std::fs::write(&file, serde_json::to_string_pretty(&edited).unwrap()).unwrap();
    std::fs::write(dir.join(".bundled"), "LIION_18650").unwrap();
    install_examples(&dir).unwrap();
    let kept: PartDef = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(kept.footprint_name(), "BatteryHolder_18650");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Reads the KiCad files named by the environment variable CCAD_KICAD_DIR (downloaded from the official KiCad libraries, see
/// docs/library.md) and prints what the importer makes of them. Not part of the normal run:
/// `CCAD_KICAD_DIR=<dir> cargo test -p part-lib import_downloaded_kicad_parts -- --ignored --nocapture`
#[test]
#[ignore]
fn import_downloaded_kicad_parts() {
    let dir = std::path::PathBuf::from(std::env::var("CCAD_KICAD_DIR").expect("CCAD_KICAD_DIR"));
    let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap_or_else(|e| panic!("{n}: {e}"));
    let mega = kicad::parse_symbols(&read("ATmega_merged.kicad_sym")).unwrap();
    let s = mega.iter().find(|s| s.name == "ATmega2560-16A").expect("ATmega2560-16A");
    let fp = kicad::parse_footprint(&read("TQFP-100_14x14mm_P0.5mm.kicad_mod")).unwrap();
    println!("ATmega2560: {} pins, footprint {} with {} pads, warnings {:?}", s.pins.len(), fp.name, fp.pads.len(), fp.warnings);
    {
        // the land pattern's measures (what a `quad` spec needs): the pitch, the distance between opposite pad centres, the pad size
        let pad = |n: &str| fp.pads.iter().find(|p| p.pin == n).unwrap();
        let (p1, p2, p26, p76) = (pad("1"), pad("2"), pad("26"), pad("76"));
        println!("  pad 1 ({:.3},{:.3}) {}x{}; pad 2 ({:.3},{:.3}); pad 26 ({:.3},{:.3}) {}x{}; pad 76 ({:.3},{:.3}); shape {}", p1.x, p1.y, p1.w, p1.h, p2.x, p2.y, p26.x, p26.y, p26.w, p26.h, p76.x, p76.y, p1.shape);
    }
    let part = kicad::to_part(s, Some(&fp)).unwrap();
    println!("  first pins: {:?}", part.pins.iter().take(6).map(|p| (p.number.clone(), p.name.clone(), p.side)).collect::<Vec<_>>());
    let ch = kicad::parse_symbols(&read("CH340G.kicad_sym")).unwrap();
    let c = ch.iter().find(|s| s.name == "CH340G").expect("CH340G");
    let fp2 = kicad::parse_footprint(&read("SOIC-16_3.9x9.9mm_P1.27mm.kicad_mod")).unwrap();
    let part2 = kicad::to_part(c, Some(&fp2)).unwrap();
    println!("CH340G: {} pins, footprint {} with {} pads", c.pins.len(), fp2.name, fp2.pads.len());
    {
        let pad = |n: &str| fp2.pads.iter().find(|p| p.pin == n).unwrap();
        let (a, b, c9) = (pad("1"), pad("2"), pad("9"));
        println!("  pad 1 ({:.3},{:.3}) {}x{}; pad 2 ({:.3},{:.3}); pad 9 ({:.3},{:.3}); shape {}", a.x, a.y, a.w, a.h, b.x, b.y, c9.x, c9.y, a.shape);
    }
    println!("  pins: {:?}", part2.pins.iter().map(|p| (p.number.clone(), p.name.clone(), p.side)).collect::<Vec<_>>());
}

/// Writes the two parts of the Arduino Mega board from the same downloaded KiCad files: the pin tables (numbers, names, the side the
/// KiCad symbol puts them on) are used as they are, the packages are written as our own `quad` / `dual` specs from the measures of
/// the land patterns (not the KiCad pads). `CCAD_KICAD_DIR=<dir> cargo test -p part-lib write_kicad_mega_parts -- --ignored`
#[test]
#[ignore]
fn write_kicad_mega_parts() {
    let dir = std::path::PathBuf::from(std::env::var("CCAD_KICAD_DIR").expect("CCAD_KICAD_DIR"));
    let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap_or_else(|e| panic!("{n}: {e}"));
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let plain = |n: &str| n.replace("~{", "").replace('}', "");
    let make = |sym: &kicad::KicadSymbol, package_is_quad: bool, name: &str, description: &str, footprint_name: &str, package: serde_json::Value, body: serde_json::Value, height: f64, file: &str| {
        let part = kicad::to_part(sym, None).unwrap();
        let mut v = serde_json::to_value(&part).unwrap();
        v["name"] = name.into();
        v["category"] = "マイコン".into();
        v["description"] = description.into();
        v["footprint_name"] = footprint_name.into();
        v["package"] = package;
        v["body"] = body;
        v["height"] = height.into();
        v["value"] = name.into();
        let pins = v["pins"].as_array_mut().unwrap();
        for p in pins.iter_mut() {
            let n = plain(p["name"].as_str().unwrap());
            p["name"] = n.into();
        }
        // a quad part is drawn like its package: the pins 1.. down the left, then along the bottom, up the right and along the top
        // (the order of the list is the order along a side: top to bottom, left to right)
        if package_is_quad {
            let n = pins.len();
            let q = n / 4;
            let num = |p: &serde_json::Value| p["number"].as_str().unwrap().parse::<usize>().unwrap();
            pins.sort_by_key(|p| {
                let k = num(p) - 1;
                let (side, along) = (k / q, k % q);
                // left: 1..q as they are; bottom: left to right; right: top to bottom is q*3..q*2; top: left to right is n..q*3+1
                (side, if side >= 2 { q - 1 - along } else { along })
            });
            // the order above sorts the right side and the top side backwards: top-to-bottom / left-to-right
            for p in pins.iter_mut() {
                let side = (num(p) - 1) / q;
                p["side"] = ["left", "bottom", "right", "top"][side].into();
            }
        }
        let shops = existing_shops(out.join(file));
        if !shops.is_empty() {
            v["shops"] = serde_json::to_value(shops).unwrap();
        }
        let def: PartDef = serde_json::from_value(v).unwrap();
        // the file is checked by the same validation the app uses when a part is added
        let issues = def.validate();
        assert!(issues.iter().all(|i| !i.error), "{name}: {issues:?}");
        std::fs::write(out.join(file), serde_json::to_string_pretty(&def).unwrap() + "
").unwrap();
        println!("{name}: {} pins written to {file}", def.pins.len());
    };
    let mega = kicad::parse_symbols(&read("ATmega_merged.kicad_sym")).unwrap();
    let s = mega.iter().find(|s| s.name == "ATmega2560-16A").unwrap();
    make(
        s,
        true,
        "ATmega2560-16AU",
        "8ビットAVRマイコン (256KB フラッシュ、8KB SRAM、4KB EEPROM、TQFP-100、0.5mm ピッチ)。Arduino Mega 2560 のマイコン。ピン表は KiCad 公式ライブラリのシンボルから、ランドパターンの寸法 (ピッチ 0.5mm、向かい合うパッドの中心間 15.325mm、パッド 1.475x0.3mm) は同じくフットプリントから確かめて、自分の形式で書いたものです。必ずデータシートで確認してください。シミュレーションモデルなし",
        "TQFP-100_14x14_P0.5",
        serde_json::json!({"type": "quad", "pins": 100, "pitch": 0.5, "span": 15.325, "pad_len": 1.475, "pad_width": 0.3}),
        serde_json::json!({"shape": "rect", "w": 14.0, "h": 14.0, "mark": "dot", "mark_pin": "1"}),
        1.2,
        "ATmega2560-16AU_TQFP-100.part.json",
    );
    let usb = kicad::parse_symbols(&read("CH340G.kicad_sym")).unwrap();
    let c = usb.iter().find(|s| s.name == "CH340G").unwrap();
    make(
        c,
        false,
        "CH340G",
        "USB-シリアル変換 IC (WCH、SOP-16、1.27mm ピッチ)。UD+ / UD- が USB の D+ / D-、TXD / RXD がシリアル、XI / XO に 12MHz の水晶 (両端に 22pF 前後)、V3 は電源が 5V のとき 0.1µF を GND へ、DTR は Arduino の自動リセットに使う。CTS / DSR / RI / DCD / DTR / RTS は、名前の上線 (アクティブ Low) を省いて書いてある。ピン表は KiCad 公式ライブラリのシンボルから、ランドパターンの寸法は同じくフットプリントから確かめて、自分の形式で書いたものです。必ずデータシートで確認してください。シミュレーションモデルなし",
        "SOIC-16_3.9x9.9_P1.27",
        serde_json::json!({"type": "dual", "pins": 16, "pitch": 1.27, "row_spacing": 4.95, "pad_len": 1.95, "pad_width": 0.6}),
        serde_json::json!({"shape": "rect", "w": 3.9, "h": 9.9, "mark": "dot", "mark_pin": "1"}),
        1.75,
        "CH340G_SOIC-16.part.json",
    );
}

#[test]
fn the_74hc_gates_have_swap_rules_even_from_a_library_copy_without_them() {
    for name in ["74HC32", "74HC32D", "74HC14", "74HC14D", "74HC00", "74HC02", "74HC04", "74HC08", "74HC86"] {
        let spec = swap_for(name, &[]).unwrap_or_else(|| panic!("{name}"));
        assert!(spec.gates.len() >= 4, "{name}");
    }
    assert!(swap_for("74HC4017", &[]).is_none(), "a counter has no alike gates");
    assert!(swap_for("NE555", &[]).is_none());
}

const LEGACY_LIB: &str = "EESchema-LIBRARY Version 2.3  Date: 21-02-2013 11:13:20
#encoding utf-8
#
# 1N4148TR
#
DEF 1N4148TR U 0 10 Y Y 1 F N
F0 \"U\" 900 400 60 H V C CNN
F1 \"1N4148TR\" 900 300 60 H V C CNN
F2 \"SOD27_FAS\" 900 240 60 H I C CNN
F3 \"~\" 0 0 60 H V C CNN
$FPLIST
 SOD27_FAS
$ENDFPLIST
DRAW
X 1 1 0 0 300 R 59 59 1 1 U
X 2 2 1800 0 300 L 59 59 1 1 U
P 2 1 1 5 300 200 300 -200 N
ENDDRAW
ENDDEF
#
#End Library
";

#[test]
fn kicad_legacy_lib_pins_and_fields() {
    let s = kicad::parse_symbol_file(LEGACY_LIB).unwrap();
    assert_eq!(s.len(), 1);
    assert_eq!((s[0].name.as_str(), s[0].prefix.as_str(), s[0].footprint.as_str(), s[0].datasheet.as_str()), ("1N4148TR", "U", "SOD27_FAS", ""));
    // the pin that points right from its connection point is on the left of the body
    assert_eq!(s[0].pins.iter().map(|p| (p.number.as_str(), p.side)).collect::<Vec<_>>(), [("1", Some(sch_core::PinSide::Left)), ("2", Some(sch_core::PinSide::Right))]);
    assert!(kicad::parse_legacy_lib("(kicad_symbol_lib)").is_err());
    let p = kicad::to_part(&s[0], None).unwrap();
    assert!(p.validate().iter().all(|i| !i.error));
}

#[test]
fn kicad_package_zip_is_read() {
    use std::io::Write;
    let dir = std::env::temp_dir().join(format!("ccad_kicad_zip_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("pkg.zip");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    z.start_file("KiCAD/x.lib", o).unwrap();
    z.write_all(LEGACY_LIB.as_bytes()).unwrap();
    z.start_file("KiCAD/footprints.pretty/FP.kicad_mod", o).unwrap();
    z.write_all(b"(module FP (pad 1 thru_hole rect (at 0 0) (size 1 1) (drill 0.6)) (pad 2 thru_hole circle (at 5 0) (size 1 1) (drill 0.6)))").unwrap();
    z.start_file("KiCAD/notes.txt", o).unwrap();
    z.write_all(b"x").unwrap();
    z.finish().unwrap();
    let pkg = kicad::read_package(&path).unwrap();
    assert_eq!((pkg.symbols.len(), pkg.footprints.len(), pkg.step.is_none()), (1, 1, true));
    assert_eq!(kicad::pick_footprint(&pkg.symbols[0], &pkg.footprints), Some(0));
    let part = kicad::to_part(&pkg.symbols[0], pkg.footprints.first()).unwrap();
    assert!(part.validate().iter().all(|i| !i.error));
    std::fs::remove_dir_all(&dir).ok();
    assert!(kicad::read_package(&dir.join("none.zip")).is_err());
}

/// Reads the maker's zip named by CCAD_KICAD_ZIP (Ultra Librarian / SnapEDA, "KiCad" chosen):
/// `CCAD_KICAD_ZIP=<file.zip> cargo test -p part-lib import_downloaded_kicad_zip -- --ignored --nocapture`
#[test]
#[ignore]
fn import_downloaded_kicad_zip() {
    let pkg = kicad::read_package(std::path::Path::new(&std::env::var("CCAD_KICAD_ZIP").expect("CCAD_KICAD_ZIP"))).unwrap();
    for s in &pkg.symbols {
        let fp = kicad::pick_footprint(s, &pkg.footprints).map(|i| &pkg.footprints[i]);
        let part = kicad::to_part(s, fp).unwrap();
        println!("{} pins {:?} footprint {:?} step {:?} warnings {:?}", s.name, s.pins.iter().map(|p| (&p.number, &p.name, p.side)).collect::<Vec<_>>(), part.footprint_name, pkg.step.as_ref().map(|s| &s.0), pkg.warnings);
        assert!(part.validate().iter().all(|i| !i.error), "{:?}", part.validate());
    }
}

#[test]
fn a_removed_part_is_gone_from_the_folder_and_stays_gone() {
    let dir = std::env::temp_dir().join(format!("circuitcad_lib_remove_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    install_examples(&dir).unwrap();
    // the file of a bundled part is not named like the part ("LM358_SOIC-8.part.json" holds "LM358")
    assert!(!dir.join(file_name("LM358")).exists());
    assert_eq!(remove(&dir, "LM358").unwrap(), 1);
    assert!(load_dir(&dir).0.iter().all(|p| p.name != "LM358"));
    assert_eq!(load_dir(&dir).0.len(), EXAMPLES.len() - 1, "the others are untouched");
    assert_eq!(remove(&dir, "LM358").unwrap(), 0, "nothing left to remove");
    // starting the program again does not bring it back
    install_examples(&dir).unwrap();
    assert!(load_dir(&dir).0.iter().all(|p| p.name != "LM358"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn saving_an_edited_bundled_part_replaces_its_file_instead_of_adding_a_second_one() {
    let dir = std::env::temp_dir().join(format!("circuitcad_lib_replace_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    install_examples(&dir).unwrap();
    let mut p = load_dir(&dir).0.into_iter().find(|p| p.name == "LM358").unwrap();
    p.description = "edited".into();
    save(&dir, &p).unwrap();
    let (parts, errors) = load_dir(&dir);
    assert!(errors.is_empty());
    assert_eq!(parts.len(), EXAMPLES.len(), "the count is unchanged: the bundled file was replaced");
    let same: Vec<_> = parts.iter().filter(|p| p.name == "LM358").collect();
    assert_eq!((same.len(), same[0].description.as_str()), (1, "edited"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A user's copy from before the model's `origin` existed is still the unmodified original for the one-off upgrades.
#[test]
fn a_copy_from_before_the_model_origin_is_still_the_original() {
    let text = EXAMPLES.iter().find(|(n, _)| *n == "LM358_SOIC-8").unwrap().1;
    let mut old = example("LM358_SOIC-8");
    assert!(old.sim.as_ref().unwrap().origin.is_some(), "the bundled LM358 records where its model comes from");
    let sim = old.sim.as_mut().unwrap();
    sim.origin = None;
    sim.limits.clear();
    let dir = std::env::temp_dir().join(format!("ccad_origin_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("LM358.part.json");
    std::fs::write(&file, serde_json::to_string(&old).unwrap()).unwrap();
    assert!(is_original_without_limits(&file, text));
    std::fs::remove_dir_all(&dir).ok();
}

/// The key that records a rebuilt model as offered names the bundled model, so the next rebuild is offered once again,
/// also to a library that recorded the 2026-11 rebuild under its old key.
#[test]
fn every_rebuild_of_a_model_is_offered_once() {
    let text = EXAMPLES.iter().find(|(n, _)| *n == "LM358_SOIC-8").unwrap().1;
    let mut next = example("LM358_SOIC-8");
    next.sim.as_mut().unwrap().text.push_str("\n* rebuilt again\n");
    let next = serde_json::to_string(&next).unwrap();
    assert_ne!(rebuilt_key("LM358_SOIC-8", text), rebuilt_key("LM358_SOIC-8", &next));
    assert_ne!(rebuilt_key("LM358_SOIC-8", text), "LM358_SOIC-8+model2026-11");
    assert_eq!(rebuilt_key("LM358_SOIC-8", text), rebuilt_key("LM358_SOIC-8", text));
}

/// The bundled DC jack and the three-phase source's terminal block carry a 3D body (from a SolidCraft template, a few hundred
/// triangles standing on the board with the legs below it); an installed copy without it gets it once, an edited one does not.
#[test]
fn bundled_template_bodies_and_old_copies_get_them_once() {
    for name in ["DC_JACK_DEMO_TH", "AC3P_10V_50Hz"] {
        let m = example(name).model3d.unwrap_or_else(|| panic!("{name} has a 3D body"));
        assert!((100..2_000).contains(&m.triangles.len()), "{name}: {} triangles", m.triangles.len());
        let (lo, hi) = m.bounds().unwrap();
        assert!(lo[2] < -3.0 && hi[2] > 9.0, "{name}: legs below the board, body above: {lo:?} {hi:?}");
    }
    let bundled = example("AC3P_10V_50Hz");
    let dir = std::env::temp_dir().join(format!("cc_body3d_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut old = bundled.clone();
    old.model3d = None;
    let file = dir.join(format!("AC3P_10V_50Hz{}", crate::FILE_SUFFIX));
    std::fs::write(&file, serde_json::to_string_pretty(&old).unwrap()).unwrap();
    std::fs::write(dir.join(".bundled"), "AC3P_10V_50Hz").unwrap();
    install_examples(&dir).unwrap();
    let after: PartDef = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert!(after.model3d.is_some(), "the unmodified copy gets the body");
    let mut edited = old.clone();
    edited.description = "my own words".into();
    std::fs::write(&file, serde_json::to_string_pretty(&edited).unwrap()).unwrap();
    std::fs::write(dir.join(".bundled"), "AC3P_10V_50Hz").unwrap();
    install_examples(&dir).unwrap();
    let kept: PartDef = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert!(kept.model3d.is_none() && kept.description == "my own words", "an edited copy stays as it is");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `ccad --lib crates/part-lib/examples` reads the bundled parts where they are written; it must not install into them
/// (that rewrote 75 parts with older upgrade paths and left a `.bundled` file).
#[test]
fn the_source_folder_is_not_installed_into() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    install_examples(&dir).unwrap();
    assert!(!dir.join(".bundled").exists(), "nothing was installed into the source folder");
}

/// The ADI USB isolators: every pad of the package is there once, repeated names (GND1, GND2) are one symbol pin whose
/// pads all point at it, side 1 is drawn left and side 2 right, and each bypass capacitor goes to the ground of its own
/// side (the two grounds are what the part keeps apart).
#[test]
fn usb_isolators_keep_the_two_sides_apart() {
    let parts = [
        ("ADuM3160BRWZ_SOIC-16W", 16, "SPU"),
        ("ADuM4160BRWZ_SOIC-16W", 16, "SPU"),
        ("ADuM3165BRSZ_SSOP-20", 20, "XI1"),
        ("ADuM3166BRSZ_SSOP-20", 20, "XI2"),
        ("ADuM4165BRIZ_SOIC-20W", 20, "XI1"),
        ("ADuM4166BRIZ_SOIC-20W", 20, "XI2"),
    ];
    for (key, n, special) in parts {
        let d = example(key);
        assert!(d.sim.as_ref().is_some_and(|s| s.pins.len() == d.pins.len()), "{key}: a model on every symbol pin");
        let v: serde_json::Value = serde_json::from_str(EXAMPLES.iter().find(|e| e.0 == key).unwrap().1).unwrap();
        let pads = v["package"]["pads"].as_array().unwrap();
        assert_eq!(pads.len(), n, "{key}: one pad per lead");
        let mut at: Vec<(i64, i64)> = pads.iter().map(|p| ((p["x"].as_f64().unwrap() * 1000.0) as i64, (p["y"].as_f64().unwrap() * 1000.0) as i64)).collect();
        at.sort();
        at.dedup();
        assert_eq!(at.len(), n, "{key}: no two pads in one place");
        let pad_pins: std::collections::HashSet<&str> = pads.iter().map(|p| p["pin"].as_str().unwrap()).collect();
        let numbers: std::collections::HashSet<&str> = d.pins.iter().map(|p| p.number.as_str()).collect();
        assert_eq!(pad_pins, numbers, "{key}: every symbol pin has pads and every pad a pin");
        let names: Vec<&str> = d.pins.iter().map(|p| p.name.as_str()).collect();
        let mut uniq = names.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(uniq.len(), names.len(), "{key}: one symbol pin per name");
        assert!(names.contains(&special), "{key}: has {special}");
        for p in &d.pins {
            let side = if p.name.ends_with('1') || p.name.starts_with('U') || p.name == "SPU" || p.name == "PDEN" { "left" } else { "right" };
            assert_eq!(format!("{:?}", p.side.unwrap()).to_lowercase(), side, "{key}: {} on the {side}", p.name);
        }
        // The board finds the land pattern by its name: a part that shares the name must share the pads too
        // (ADuM3165 and ADuM3166 differ in pins 5, 6, 15 and 16).
        for (other, text) in EXAMPLES {
            let o: serde_json::Value = serde_json::from_str(text).unwrap();
            if o["footprint_name"] == v["footprint_name"] {
                assert_eq!(o["package"], v["package"], "{key} and {other} share a footprint name but not the pads");
            }
        }
        let name_of = |num: &str| d.pins.iter().find(|p| p.number == num).map(|p| p.name.clone()).unwrap();
        assert_eq!(d.companions.len(), 4, "{key}: a bypass on each supply pin");
        for c in &d.companions {
            let (pin, gnd) = (name_of(&c.pin), name_of(&c.to));
            assert!(gnd.starts_with("GND") && pin.ends_with(&gnd[3..]), "{key}: {} goes from {pin} to the ground of its side, not {gnd}", c.name);
        }
    }
}

/// The safe operating areas read off the data sheets' graphs: in order, and no longer pulse above a shorter one.
#[test]
fn the_safe_operating_areas_are_in_order() {
    let mut n = 0;
    for (file, text) in EXAMPLES {
        let p: PartDef = serde_json::from_str(text).unwrap();
        if let Some(s) = p.ratings.and_then(|r| r.soa) {
            assert_eq!(s.problem(), None, "{file}");
            n += 1;
        }
    }
    assert!(n >= 25, "{n}");
}

/// A part alone on an empty board must not break the standard rules: whoever places it cannot mend its pads.
#[test]
fn the_pads_of_every_bundled_part_keep_the_standard_rules() {
    use pcb_core::model::{Board, Part, Point, Side};
    let written = EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<PartDef>(t).unwrap());
    let mut seen = std::collections::HashSet::new();
    let mut bad = vec![];
    for p in written.chain(crate::sources::SOURCES.iter().flat_map(|s| (s.parts)().iter().cloned())) {
        let fp = p.footprint().unwrap();
        if !seen.insert(format!("{:?}{:?}", fp.pads, fp.holes)) {
            continue;
        }
        let mut b = Board::new("t", 300.0, 300.0);
        let footprint = fp.name.clone();
        b.add_footprint(fp);
        b.set_part(Part { refdes: "U1".into(), value: p.name.clone(), footprint, pos: Point::new(150.0, 150.0), rot: 0, side: Side::Top }).unwrap();
        // (every pad a net of its own, as far as the pins tell them apart)
        for q in &mut b.pads {
            q.net = q.pin.clone();
        }
        // (GCT's own land for the USB-C receptacle of two rows of holes: 0.125 mm of ring, the pitch leaves no more)
        if let Some(v) = pcb_core::drc::check(&b).first().filter(|_| p.name != "USB4085-GF-A") {
            bad.push(format!("{}: {}", p.name, v.message));
        }
    }
    assert!(seen.len() > 200, "{}", seen.len());
    assert!(bad.is_empty(), "{bad:#?}");
}
