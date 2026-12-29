use super::*;

#[cfg(test)]
mod charger_tests {
    use super::*;
    use sim_core::{add_subckt_instance, dc_op, Circuit, Element};

    struct Rig {
        c: Circuit,
    }

    /// The generated model with `vin` on VIN, a stiff cell source on BAT and `rprog` ohms on PROG
    /// (None = open); other pins get light loads. Returns the circuit.
    fn rig(t: &ChargerTemplate, vin: f64, vbat: f64, rprog: Option<f64>) -> Rig {
        let g = t.generate("TPL").unwrap();
        let mut c = Circuit::new();
        let ports: Vec<String> = g.pins.iter().map(|p| p.name.to_ascii_lowercase()).collect();
        let nodes: Vec<usize> = ports.iter().map(|p| if p == "gnd" { 0 } else { c.node(p) }).collect();
        add_subckt_instance(&mut c, "U1", &g.sim_name, &g.sim_text, &nodes).unwrap_or_else(|e| panic!("{e}"));
        let node = |c: &mut Circuit, n: &str| c.node(n);
        let (vin_n, bat_n) = (node(&mut c, "vin"), node(&mut c, "bat"));
        c.add(Element::vdc("Vin", vin_n, 0, vin));
        c.add(Element::vdc("Vbat", bat_n, 0, vbat));
        if ports.iter().any(|p| p == "lx") {
            let lx = node(&mut c, "lx");
            c.add(Element::Inductor { name: "L1".into(), a: lx, b: bat_n, l: 2.2e-6 });
        }
        if let (Some(r), true) = (rprog, ports.iter().any(|p| p == "prog")) {
            let prog = node(&mut c, "prog");
            c.add(Element::Resistor { name: "Rp".into(), a: prog, b: 0, r });
        }
        for (n, pull) in [("chrg", true), ("stdby", true), ("ntc", false)] {
            if ports.iter().any(|p| p == n) {
                let id = node(&mut c, n);
                if pull {
                    c.add(Element::Resistor { name: format!("Rpull_{n}"), a: vin_n, b: id, r: 1e3 });
                } else {
                    c.add(Element::Resistor { name: "Rntc_ext".into(), a: id, b: 0, r: 10e3 });
                }
            }
        }
        Rig { c }
    }

    fn charge(t: &ChargerTemplate, vin: f64, vbat: f64, rprog: Option<f64>) -> f64 {
        dc_op(&rig(t, vin, vbat, rprog).c).unwrap_or_else(|e| panic!("{e:?}")).element("Vbat").unwrap().current
    }

    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol * b.abs().max(1e-3)
    }

    #[test]
    fn the_default_template_is_a_working_linear_charger() {
        let t = ChargerTemplate::default();
        // I = 1200 / R
        for (r, want) in [(1.2e3, 1.0), (2.4e3, 0.5), (4.8e3, 0.25)] {
            let i = charge(&t, 5.0, 3.7, Some(r));
            assert!(near(i, want, 0.04), "R {r}: {i}");
        }
        // pre-charge: a tenth below 2.9 V; taper near 4.2 V; nothing when full or without supply
        assert!(near(charge(&t, 5.0, 2.5, Some(2.4e3)), 0.05, 0.1));
        let mid = charge(&t, 5.0, 4.19, Some(2.4e3));
        assert!(mid < 0.45 && mid > 0.05, "{mid}");
        assert!(charge(&t, 5.0, 4.21, Some(2.4e3)).abs() < 0.02);
        assert!(charge(&t, 3.5, 3.0, Some(2.4e3)).abs() < 5e-3);
        // an open PROG pin gives the open-pin current (0 here)
        assert!(charge(&t, 5.0, 3.7, None).abs() < 5e-3);
    }

    #[test]
    fn the_ip2332_style_template_reproduces_the_bundled_part() {
        let t = ChargerTemplate {
            topology: Topology::Buck,
            current: 2.0,
            k: 2750.0,
            offset: 0.35,
            precharge_fraction: 0.2,
            vin_min: 4.3,
            vin_max: 6.0,
            dropout: 0.1,
            ntc: Some((0.3, 2.73)),
            ..Default::default()
        };
        // same table as the datasheet: 4.3k -> 1 A, 2.4k -> 1.5 A, open -> 2 A
        assert!(near(charge(&t, 5.0, 3.7, Some(4.3e3)), 0.99, 0.05));
        assert!(near(charge(&t, 5.0, 3.7, Some(2.4e3)), 1.5, 0.05));
        assert!(near(charge(&t, 5.0, 3.7, None), 2.0, 0.05));
        assert!(charge(&t, 6.5, 3.7, Some(4.3e3)).abs() < 5e-3, "over-voltage");
        assert!(charge(&t, 4.0, 3.7, Some(4.3e3)).abs() < 5e-3, "under-voltage");
    }

    #[test]
    fn two_cells_float_at_8v4_and_pre_charge_at_5v8() {
        let t = ChargerTemplate { cells: 2, vin_min: 9.0, ..Default::default() };
        assert!(near(charge(&t, 12.0, 7.4, Some(2.4e3)), 0.5, 0.05));
        assert!(charge(&t, 12.0, 8.45, Some(2.4e3)).abs() < 0.02);
        assert!(near(charge(&t, 12.0, 5.0, Some(2.4e3)), 0.05, 0.1), "below 5.8 V");
    }

    #[test]
    fn a_fixed_current_part_has_no_prog_pin_and_status_lines_follow() {
        let t = ChargerTemplate { setting: CurrentSetting::Fixed, current: 0.8, ..Default::default() };
        assert!(near(charge(&t, 5.0, 3.7, None), 0.8, 0.04));
        let r = rig(&t, 5.0, 3.7, None);
        let op = dc_op(&r.c).unwrap();
        assert!(op.voltage("chrg").unwrap() < 1.0 && op.voltage("stdby").unwrap() > 4.0, "charging");
        let r = rig(&t, 5.0, 4.2, None);
        let op = dc_op(&r.c).unwrap();
        assert!(op.voltage("stdby").unwrap() < 1.0 && op.voltage("chrg").unwrap() > 4.0, "full");
    }

    #[test]
    fn applying_the_template_fills_the_form_and_the_result_passes_the_checks() {
        let mut f = PartForm { name: "MYCHG".into(), tpl: ChargerTemplate { status: false, ..Default::default() }, ..Default::default() };
        f.apply_template();
        assert!(f.tpl_message.contains("ピン 4 本"), "{}", f.tpl_message);
        assert!(f.pins_text.contains("2 GND bottom") && f.pins_text.contains("4 PROG left"));
        assert!(f.sim == SimChoice::Subckt);
        assert_eq!(f.sim_pins, "1 2 3 4");
        assert_eq!(f.category, "電源管理");
        // with a 4-pin dual package the definition has no errors
        f.pkg = PkgKind::Dual;
        let def = f.to_def().unwrap();
        assert!(!def.has_errors(), "{:?}", def.validate().iter().map(|i| &i.message).collect::<Vec<_>>());
        // the notes about what the model leaves out go into the saved part
        assert!(f.sim_limits.lines().count() >= 4, "{}", f.sim_limits);
        assert_eq!(def.sim.as_ref().unwrap().limits.len(), f.sim_limits.lines().count());
        assert!(def.sim.unwrap().limits.iter().any(|l| l.contains("リニア") || l.contains("LX")));
        // a missing name is explained
        let mut g = PartForm::default();
        g.apply_template();
        assert!(g.tpl_message.contains("部品名"), "{}", g.tpl_message);
    }
}

#[cfg(test)]
mod ratings_tests {
    use super::*;

    fn form() -> PartForm {
        let mut f = PartForm::default();
        f.name = "TEST".into();
        f.pins_text = "1 A\n2 K".into();
        f.pkg = PkgKind::Chip2;
        f
    }

    /// The "land pattern is an estimate" box is saved with the part.
    #[test]
    fn the_land_pattern_estimate_flag_is_saved_with_the_part() {
        let mut f = form();
        assert!(!f.to_def().unwrap().land_unverified);
        f.land_unverified = true;
        assert!(f.to_def().unwrap().land_unverified);
    }

    /// A pin's kind (`kind=out`) and θja are saved with the part and come back when it is edited; an unknown kind is explained.
    #[test]
    fn the_pin_kinds_and_theta_ja_are_saved_and_read_back() {
        let mut f = form();
        f.pins_text = "1 A kind=pas\n2 K".into();
        f.rt_ja = "200".into();
        let def = f.to_def().unwrap();
        assert_eq!((def.pins[0].kind, def.pins[1].kind), (Some(sch_core::PinKind::Passive), None));
        assert_eq!(def.ratings.as_ref().and_then(|r| r.theta_ja), Some(200.0));
        let back = PartForm::from_def(&def);
        assert_eq!((back.pins_text.as_str(), back.rt_ja.as_str()), ("1 A kind=pas\n2 K", "200"));
        f.pins_text = "1 A kind=xx\n2 K".into();
        assert!(f.to_def().unwrap_err().contains("kind=xx"));
        // 「名前から種類を入れる」: the names that say one
        let mut rows = super::pintable::rows_of("1 VCC\n2 FB\n3 OUT kind=od");
        super::pintable::guess_kinds(&mut rows);
        assert_eq!(rows.iter().map(|r| r.kind).collect::<Vec<_>>(), vec![Some(sch_core::PinKind::PowerIn), None, Some(sch_core::PinKind::OpenDrain)]);
    }

    /// The Zth stages and the temperature limits are saved with the part, come back when it is edited, and a bad line is explained.
    #[test]
    fn the_zth_stages_and_the_temperature_limits_are_saved_and_read_back() {
        let mut f = form();
        f.rt_t = "150".into();
        f.rt_derate = "25".into();
        f.rt_jc = "12".into();
        f.rt_zth = "0.2 1m\n0.6, 20m\n".into();
        let def = f.to_def().unwrap();
        let r = def.ratings.clone().unwrap();
        assert_eq!((r.t_max, r.derate_from, r.theta_jc), (Some(150.0), Some(25.0), Some(12.0)));
        assert_eq!(PartForm::from_def(&def).rt_jc, "12");
        assert_eq!(r.zth, vec![[0.2, 1e-3], [0.6, 0.02]]);
        let back = PartForm::from_def(&def);
        assert_eq!(crate::part_form::parse::zth_stages(&back.rt_zth).unwrap(), r.zth);
        // the safe operating area, a line per pulse length
        f.rt_soa = "100u 15 110 100 15\nDC 1 20 100 0.2\n".into();
        let def = f.to_def().unwrap();
        let soa = def.ratings.clone().unwrap().soa.unwrap();
        assert_eq!((soa.curves.len(), soa.curves[0].points[1], soa.curves[1].t, soa.tj), (2, [100.0, 15.0], 0.0, 150.0));
        assert_eq!(PartForm::from_def(&def).to_def().unwrap().ratings.unwrap().soa, Some(soa));
        f.rt_soa = "100u 15".into();
        assert!(f.to_def().unwrap_err().contains("安全動作領域"));
        f.rt_soa.clear();
        f.rt_zth = "0.2".into();
        assert!(f.to_def().unwrap_err().contains("1 行目"));
        // points read off a curve fit back to stages
        f.rt_zth_points = (0..9).map(|k| { let t = 1e-4 * 10f64.powf(k as f64 * 0.5); format!("{t} {}\n", 0.2 * (1.0 - (-t / 1e-3).exp()) + 0.6 * (1.0 - (-t / 0.02).exp())) }).collect();
        let pts = crate::part_form::parse::zth_points(&f.rt_zth_points).unwrap();
        let (st, err) = sim_core::fit_foster(&pts, 4).unwrap();
        assert!(err < 0.01 && (st.iter().map(|s| s[0]).sum::<f64>() - 0.8).abs() < 0.02, "{st:?}");
    }

    /// The checklist adds the items to look up; typing a value turns a line into a data sheet row, and the
    /// note to the learner (※...) is not saved as a condition.
    #[test]
    fn the_checklist_turns_into_rows_as_values_are_filled_in() {
        let mut f = form();
        f.rt_kind = 0; // diode
        f.rt_rows = merge_checklist(&f.rt_rows, 0);
        assert!(f.rt_rows.lines().count() >= 4 && f.rt_rows.contains("順方向電圧 Vf") && f.rt_rows.contains("※"));
        // nothing is looked up yet: the part has no ratings, and saving is still possible
        let d = f.to_def().unwrap();
        assert!(d.ratings.is_none());
        assert_eq!(f.ratings_progress(), (0, 0, f.rt_rows.lines().count()));
        // the learner fills in the forward voltage and the reverse voltage
        f.rt_rows = f.rt_rows.replace("順方向電圧 Vf |  | ※", "順方向電圧 Vf | 0.6V (最大) | IF = 1A ※");
        f.rt_rows = f.rt_rows.replace("順方向電圧 Vf |  | ", "順方向電圧 Vf | 0.6V (最大) | ");
        f.rt_v = "40".into();
        let r = f.to_def().unwrap().ratings.unwrap();
        assert_eq!(r.v_max, Some(40.0));
        let vf = r.rows.iter().find(|x| x.name == "順方向電圧 Vf").expect("the filled row");
        assert_eq!(vf.value, "0.6V (最大)");
        assert_eq!(vf.condition, "IF = 1A", "the note after ※ is dropped");
        let (max_given, filled, open) = f.ratings_progress();
        assert_eq!((max_given, filled), (1, 1));
        assert!(open >= 3);
        // asking for the checklist again does not repeat the items that are already there
        let again = merge_checklist(&f.rt_rows, 0);
        assert_eq!(again.lines().count(), f.rt_rows.lines().count());
        // every kind has a hint and items
        for (name, hint, items) in CHECKLISTS {
            assert!(!name.is_empty() && !hint.is_empty() && !items.is_empty(), "{name}");
        }
    }

    #[test]
    fn a_line_without_a_name_or_a_separator_is_explained() {
        let mut f = form();
        f.rt_rows = "順方向電圧 0.6V".into();
        assert!(f.to_def().unwrap_err().contains("項目 | 値 | 条件"));
        f.rt_rows = " | 0.6V".into();
        assert!(f.to_def().is_err());
        f.rt_rows = String::new();
        f.rt_v = "abc".into();
        assert!(f.to_def().unwrap_err().contains("最大電圧"));
    }
}

#[cfg(test)]
mod spice_paste_tests {
    use super::*;

    #[test]
    fn a_pasted_diode_model_fills_the_form() {
        let mut f = PartForm::default();
        f.sim_text = "* vendor\n.MODEL DX D (IS=1n\n+ RS=1)".into();
        f.autofill_from_spice().unwrap();
        assert_eq!((f.sim, f.sim_name.as_str(), f.sim_element.as_str(), f.sim_pins.as_str()), (SimChoice::Model, "DX", "D", "1 2"));
        assert_eq!(f.name, "DX");
        let d = f.to_def().unwrap();
        assert!(!d.has_errors(), "{:?}", d.validate().iter().map(|i| &i.message).collect::<Vec<_>>());
    }

    #[test]
    fn a_transistor_keeps_its_pin_names_in_node_order() {
        let mut f = PartForm::default();
        f.name = "BC".into();
        f.pins_text = "1 E\n2 B\n3 C".into();
        f.pkg = PkgKind::Row;
        f.sim_text = ".model BC NPN(BF=200)".into();
        f.autofill_from_spice().unwrap();
        assert_eq!(f.sim_pins, "3 2 1", "C B E");
        assert_eq!(f.sim_element, "Q");
        assert!(!f.to_def().unwrap().has_errors());
    }

    #[test]
    fn a_subcircuit_makes_one_pin_per_port() {
        let mut f = PartForm::default();
        f.sim_text = ".subckt AMP IN+ IN- OUT VCC GND\nR1 IN+ OUT 1k\n.ends".into();
        f.autofill_from_spice().unwrap();
        assert_eq!(f.sim, SimChoice::Subckt);
        assert_eq!(f.parse_pins().unwrap().len(), 5);
        assert_eq!(f.sim_pins, "1 2 3 4 5");
        let d = f.to_def().unwrap();
        assert!(!d.has_errors(), "{:?}", d.validate().iter().map(|i| &i.message).collect::<Vec<_>>());
    }

    #[test]
    fn bad_text_and_mismatched_pins_are_explained() {
        let mut f = PartForm::default();
        f.sim_text = "R1 1 2 1k".into();
        assert!(f.autofill_from_spice().unwrap_err().contains(".model"));
        f.sim_text = ".model Z TRIAC(X=1)".into();
        assert!(f.autofill_from_spice().unwrap_err().contains("未対応"));
        f.sim_text = ".model BC NPN()".into();
        f.pins_text = "1 X\n2 Y".into();
        assert!(f.autofill_from_spice().unwrap_err().contains("3 本"));
    }
}

#[cfg(test)]
mod extras_tests {
    use super::*;

    fn usb_form() -> PartForm {
        let mut f = PartForm::default();
        f.name = "USB_TEST".into();
        f.prefix = "J".into();
        f.pins_text = "1 VBUS\n2 D-\n3 D+\n4 GND\nSH SHIELD".into();
        f.pkg = PkgKind::Row;
        f.pitch = 2.5;
        f.extras = "脚 SH -6.5 0 2.0 3.0 1.2\n脚 SH 6.5 0 2.0 3.0 1.2\n# a comment\n穴 0 -3 1.0\n穴 0 3 1.0 2.0".into();
        f
    }

    #[test]
    fn shield_legs_and_pegs_join_the_package() {
        let d = usb_form().to_def().unwrap();
        assert!(!d.has_errors(), "{:?}", d.validate().iter().map(|i| &i.message).collect::<Vec<_>>());
        let fp = d.footprint().unwrap();
        // 4 signal pads from the row, 2 shield legs sharing the pin SH
        assert_eq!(fp.pads.len(), 6);
        assert_eq!(fp.pads.iter().filter(|p| p.pin == "SH").count(), 2);
        assert_eq!(fp.holes.len(), 2);
        assert!(fp.holes[1].slot > fp.holes[1].drill, "the second peg hole is a slot");
    }

    /// The data sheet's body and exposed pad go into the footprint: an 8-pin SOIC with a pin 1 dot, a QFN-like
    /// part with a thermal pad, and the mistakes the form refuses.
    #[test]
    fn the_body_and_the_thermal_pad_come_from_the_form() {
        let mut f = PartForm { name: "SOIC8_TEST".into(), pins_text: "1 A
2 B
3 C
4 D
5 E
6 F
7 G
8 H".into(), ..PartForm::default() };
        f.pkg = PkgKind::Dual;
        f.body_on = true;
        let plain = f.to_def().unwrap().footprint().unwrap();
        assert!(!plain.silk.is_empty(), "the body outline is drawn");
        // the thermal pad is one more pad, in the middle, sharing nothing with the row
        f.pins_text.push_str("
9 EP");
        f.thermal_on = true;
        f.thermal_pin = "9".into();
        f.thermal_w = 2.4;
        f.thermal_h = 3.4;
        let d = f.to_def().unwrap();
        assert!(!d.has_errors(), "{:?}", d.validate().iter().map(|i| &i.message).collect::<Vec<_>>());
        let fp = d.footprint().unwrap();
        assert_eq!(fp.pads.len(), 9);
        let ep = fp.pads.iter().find(|p| p.pin == "9").unwrap();
        assert_eq!((ep.pos.x, ep.pos.y), (0.0, 0.0));
        assert_eq!(ep.shape.size(), (2.4, 3.4));
        // the outline stays clear of every pad
        assert!(fp.silk.iter().all(|l| fp.pads.iter().all(|p| {
            let (w, h) = p.shape.size();
            [l.a, l.b].iter().all(|q| (q.x - p.pos.x).abs() > w / 2.0 || (q.y - p.pos.y).abs() > h / 2.0)
        })));
        // a pin that is not in the pin table, a missing pin and a bad body are refused with a message
        f.thermal_pin = "99".into();
        assert!(f.to_def().unwrap_err().contains("ピン表"));
        f.thermal_pin = "".into();
        assert!(f.to_def().unwrap_err().contains("ピン番号"));
        f.thermal_on = false;
        f.body_w = 0.0;
        assert!(f.to_def().unwrap().validate().iter().any(|i| i.error && i.message.contains("幅")));
        f.body_w = 3.9;
        f.body_pin = "Z".into();
        assert!(f.to_def().unwrap().validate().iter().any(|i| i.error && i.message.contains("向きの印")));
        // the definition survives saving as JSON
        f.body_pin = "1".into();
        let d = f.to_def().unwrap();
        let back: PartDef = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(back.body, d.body);
    }

    /// Every starting point of the "kind of part" bar makes a part with no errors once it has a name, with its
    /// own symbol, and the transistor / diode choices change the symbol.
    #[test]
    fn each_kind_of_part_starts_from_a_valid_definition() {
        for name in ["ic", "transistor", "diode", "capacitor", "resistor", "inductor", "connector"] {
            let mut f = PartForm::for_type(name);
            assert!(f.ptype.is_some(), "{name}");
            f.name = format!("TEST_{name}");
            let d = f.to_def().unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(!d.has_errors(), "{name}: {:?}", d.validate().iter().map(|i| &i.message).collect::<Vec<_>>());
            assert!(d.footprint().is_ok(), "{name}");
            assert!(!crate::schematic::symbol_lines(&d.symbol()).is_empty(), "{name}: a symbol to draw");
        }
        // a transistor of each kind gets its own pin sides and a standard symbol with the small layout
        for (kind, glyph) in [("npn", "npn"), ("pnp", "pnp"), ("nmos", "nmos"), ("pmos", "pmos")] {
            let mut f = PartForm::for_type("transistor");
            f.set_transistor(kind);
            f.name = "Q_TEST".into();
            let d = f.to_def().unwrap();
            assert_eq!(d.glyph, glyph);
            assert!(!d.has_errors(), "{kind}: {:?}", d.validate().iter().map(|i| &i.message).collect::<Vec<_>>());
            let sym = d.symbol();
            assert_eq!((sym.layout().hw, sym.layout().hh), (0, 0), "{kind}: the small transistor layout");
        }
        // each kind of capacitor: the polarity, the footprint and the name prefix, and the template keeps them
        for (kind, polar, head, fp) in [("ceramic", false, "C_", ""), ("electrolytic", true, "CE_", "CP_Radial_D5_P2.0"), ("tantalum", true, "CT_", "CP_Radial_D5_P2.0"), ("film", false, "CF_", "C_Disc_5.08")] {
            let mut f = PartForm::for_type("capacitor");
            f.set_capacitor(kind);
            assert!(f.name.starts_with(head), "{kind}: {}", f.name);
            assert_eq!(f.fp_preset, fp);
            f.name = format!("{head}100u_TEST");
            f.pas_value = "100u".into();
            f.apply_passive().unwrap();
            let d = f.to_def().unwrap();
            assert!(!d.has_errors(), "{kind}: {:?}", d.validate().iter().map(|i| &i.message).collect::<Vec<_>>());
            assert_eq!(d.glyph == "electrolytic", polar, "{kind}");
            assert_eq!(d.pins.iter().any(|p| p.name == "+"), polar, "{kind}");
            assert!(d.footprint().unwrap().pads.iter().all(|p| (p.drill.is_some()) == !fp.is_empty()), "{kind}: leaded parts are through-hole");
            assert_eq!(d.capacitor_family(), Some(match kind { "ceramic" => "積層セラミック", "electrolytic" => "電解", "tantalum" => "タンタル", _ => "フィルム" }), "{kind}");
        }
        // a leaded resistor and a chip coil
        let mut f = PartForm::for_type("resistor");
        f.set_resistor_or_inductor(PartType::Resistor, "leaded");
        f.name = "R_TEST".into();
        assert_eq!(f.to_def().unwrap().footprint().unwrap().pads.len(), 2);
        // a diode keeps its 2 leads small
        let mut f = PartForm::for_type("diode");
        f.name = "D_TEST".into();
        f.glyph = "zener".into();
        let sym = f.to_def().unwrap().symbol();
        assert_eq!((sym.layout().hw, sym.layout().hh), (0, 1));
    }

    /// The electrolytic capacitor's figures: rated ripple current with its frequency table, and the endurance.
    #[test]
    fn ripple_current_and_life_are_read_from_the_ratings_tab() {
        let mut f = PartForm::for_type("electrolytic");
        f.name = "CE_TEST".into();
        let name_of = |f: &PartForm| CHECKLISTS[f.checklist_for_type().unwrap()].0;
        assert!(name_of(&f).starts_with("電解コンデンサ"), "the checklist follows the kind");
        // the kind at the top settles the checklist; an IC leaves the question open
        let mut t = PartForm::for_type("transistor");
        assert!(name_of(&t).starts_with("トランジスタ"));
        t.set_transistor("nmos");
        assert_eq!(name_of(&t), "MOSFET");
        let mut d = PartForm::for_type("diode");
        assert_eq!(name_of(&d), "ダイオード");
        d.glyph = "zener".into();
        assert!(name_of(&d).starts_with("ツェナー"));
        assert!(PartForm::for_type("ic").checklist_for_type().is_none() && PartForm::default().checklist_for_type().is_none());
        assert_eq!(name_of(&PartForm::for_type("ceramic")), "そのほか");
        f.rt_v = "16".into();
        f.rt_ripple = "540m".into();
        f.rt_ripple_f = "100k".into();
        f.rt_ripple_table = "120 0.55
1k 0.77
10k 0.94
100k 1.0".into();
        f.rt_life_h = "6000".into();
        f.rt_life_t = "105".into();
        let r = f.to_def().unwrap().ratings.unwrap();
        let rip = r.ripple.clone().unwrap();
        assert!((rip.i_rms - 0.54).abs() < 1e-9 && rip.freq_hz == 100e3 && rip.coeffs.len() == 4);
        assert!((rip.allowed_at(120.0) - 0.54 * 0.55).abs() < 1e-9);
        assert_eq!(r.life, Some(sch_core::LifeRating { hours: 6000.0, temp_c: 105.0 }));
        assert!(r.summary().contains("定格リップル電流") && r.summary().contains("寿命"));
        // mistakes are told in words
        f.rt_ripple_table = "120 abc".into();
        assert!(f.to_def().unwrap_err().contains("1行目"));
        f.rt_ripple_table.clear();
        f.rt_ripple_f = "x".into();
        assert!(f.to_def().unwrap_err().contains("周波数"));
        f.rt_ripple_f = "100k".into();
        f.rt_life_t = "hot".into();
        assert!(f.to_def().unwrap_err().contains("温度"));
        // with nothing typed there are no such figures
        let mut g = PartForm::for_type("electrolytic");
        g.name = "CE_X".into();
        assert!(g.to_def().unwrap().ratings.is_none());
    }

    #[test]
    fn a_vertical_plated_slot_and_smd_pad_are_read() {
        let mut f = usb_form();
        f.extras = "脚 SH 6.5 0 1.6 3.6 0.8 2.4 v\nパッド SH -4 -2 1.5 2.0".into();
        let fp = f.to_def().unwrap().footprint().unwrap();
        let slot = fp.pads.iter().find(|p| p.slot > 0.0).unwrap();
        assert!(slot.slot_v && slot.drill == Some(0.8));
        assert!(fp.pads.iter().any(|p| p.drill.is_none() && p.pin == "SH"));
    }

    #[test]
    fn mistakes_name_the_line() {
        let mut f = usb_form();
        f.extras = "脚 SH -6.5 0 2.0 3.0".into();
        assert!(f.to_def().unwrap_err().contains("1行目"));
        f.extras = "ねじ 1 2 3".into();
        assert!(f.to_def().unwrap_err().contains("脚 / 穴 / パッド"));
        f.extras = "脚 SH 0 0 2.0 3.0 1.2 0.5".into();
        let d = f.to_def().unwrap();
        assert!(d.validate().iter().any(|i| i.error && i.message.contains("slot")), "a slot shorter than its width is refused by the package");
    }
}

#[cfg(test)]
mod passive_form_tests {
    use super::*;

    #[test]
    fn a_chip_capacitor_from_data_sheet_numbers() {
        let mut f = PartForm::default();
        f.fp_preset = "C_0603".into();
        f.pas_value = "100n".into();
        f.pas_esr = "20m".into();
        f.pas_srf = "30M".into();
        f.pas_bias = "30%".into();
        let msg = f.apply_passive().unwrap();
        assert!(msg.contains("ESL は自己共振周波数から"), "{msg}");
        assert_eq!((f.name.as_str(), f.prefix.as_str(), f.glyph.as_str(), f.value.as_str()), ("C_100n_0603", "C", "capacitor", "100n"));
        let d = f.to_def().unwrap();
        assert!(!d.has_errors(), "{:?}", d.validate().iter().map(|i| &i.message).collect::<Vec<_>>());
        assert_eq!(d.footprint_name(), "C_0603");
        assert_eq!(d.footprint().unwrap().pads.len(), 2);
        let sim = d.sim.clone().unwrap();
        assert!(sim.text.contains("Resr") && sim.text.contains("Lesl") && sim.text.contains("C1 n_esl 2 70n"), "{}", sim.text);
        assert!(d.symbol().glyph == "capacitor");
    }

    #[test]
    fn the_impedance_table_gives_esr_and_esl() {
        let mut f = PartForm::default();
        f.pas_value = "100n".into();
        f.pas_table = "100k abc".into();
        assert!(f.fit_from_table().unwrap_err().contains("1行目"));
        // |Z| of 100 nF with ESR 30 mΩ and ESL 0.9 nH
        let z = |hz: f64| passive::cap_impedance(100e-9, 0.03, 0.9e-9, hz);
        f.pas_table = [1e5, 1e6, 5e6, 2.4e7, 1e8, 3e8].iter().map(|&hz| format!("{} {:.5}", hz, z(hz))).collect::<Vec<_>>().join("\n");
        let m = f.fit_from_table().unwrap();
        assert!(m.contains("求めました"), "{m}");
        let esr = sim_core::parse_value(&f.pas_esr).unwrap();
        let esl = sim_core::parse_value(&f.pas_esl).unwrap();
        assert!((esr / 0.03 - 1.0).abs() < 0.05 && (esl / 0.9e-9 - 1.0).abs() < 0.05, "{esr} {esl}");
    }

    #[test]
    fn frequencies_read_m_as_mega_and_resistances_as_milli() {
        assert_eq!(parse_freq("30M"), Some(30e6));
        assert_eq!(parse_freq("100kHz"), Some(100e3));
        assert_eq!(parse_freq("1.5MHz"), Some(1.5e6));
        assert_eq!(parse_ohm("20m"), Some(0.02));
        assert_eq!(parse_ohm("0.05Ω"), Some(0.05));
    }

    #[test]
    fn mistakes_in_the_chip_section_are_explained() {
        let mut f = PartForm::default();
        assert!(f.apply_passive().unwrap_err().contains("値を入力"));
        f.pas_value = "100n".into();
        f.pas_esr = "abc".into();
        assert!(f.apply_passive().unwrap_err().contains("ESR"));
        f.pas_esr.clear();
        f.pas_bias = "200".into();
        assert!(f.apply_passive().unwrap_err().contains("0〜95"));
    }

    /// The diode section: example points -> IS/N/RS -> a `.model` in the simulation tab that the simulator
    /// reads and that gives about the typed voltage at the typed current.
    #[test]
    fn the_diode_section_makes_a_model_that_matches_the_points() {
        use sim_core::{dc_op, Circuit, Element};
        let mut f = PartForm::for_type("diode");
        f.name = "1N4007".into();
        f.dio_points = "10m 0.70
100m 0.79
1 0.92".into();
        f.dio_vrrm = "1000".into();
        f.dio_ir = "5u".into();
        f.dio_fit().unwrap();
        let msg = f.dio_apply().unwrap();
        assert!(msg.contains("最大電圧"), "{msg}");
        assert_eq!((f.sim, f.sim_element.as_str(), f.sim_name.as_str()), (SimChoice::Model, "D", "1N4007"));
        assert_eq!(f.rt_v, "1k");
        // pins "1 K / 2 A": the model's order is A then K
        assert_eq!(f.sim_pins, "2 1");
        assert!(f.sim_text.contains("BV=") && f.sim_text.contains("IBV="), "{}", f.sim_text);
        // 1 A through the model reads about 0.92 V
        let mut c = Circuit::new();
        let (a, k) = (c.node("a"), c.node("k"));
        c.add(Element::ISource { name: "I1".into(), from: k, to: a, wave: sim_core::Waveform::Dc(1.0), ac: None });
        c.add(Element::Resistor { name: "Rk".into(), a: k, b: 0, r: 1e-3 });
        sim_core::add_model_instance(&mut c, "D1", "D", &f.sim_name, &f.sim_text, &[a, k]).unwrap();
        let v = dc_op(&c).unwrap().voltage("a").unwrap();
        assert!((v - 0.92).abs() < 0.03, "{v}");
        assert!(f.to_def().is_ok());
    }

    #[test]
    fn mistakes_in_the_diode_section_are_explained() {
        let mut f = PartForm::for_type("diode");
        f.dio_points = "10m".into();
        assert!(f.dio_fit().unwrap_err().contains("電流 電圧"));
        f.dio_points = "10m 0.7".into();
        assert!(f.dio_fit().unwrap_err().contains("点が足りません"));
        assert!(f.dio_apply().unwrap_err().contains("部品名"));
        f.name = "D1".into();
        f.pins_text = "1 X
2 Y".into();
        assert!(f.dio_apply().unwrap_err().contains("A と K"));
    }

    /// Each kind fits its pair from a typed impedance table, and a typed temperature coefficient reaches the
    /// simulator: the part's value moves in a temperature sweep.
    #[test]
    fn the_chip_section_fits_every_kind_and_the_temperature_reaches_the_simulator() {
        use sim_core::{dc_op, Circuit, Element};
        // inductor: DCR and parallel capacitance from a table made by the model itself
        let mut f = PartForm::for_type("inductor");
        f.pas_value = "10u".into();
        f.pas_table = [1e4, 1e5, 1e6, 3e6, 1e7, 3e7, 6e7, 1e8, 2e8]
            .iter()
            .map(|&hz| format!("{hz} {}", passive::impedance(PassiveKind::Inductor, 10e-6, 0.12, 2e-12, hz)))
            .collect::<Vec<_>>()
            .join("
");
        let msg = f.fit_from_table().unwrap();
        assert!(msg.contains("DCR") && msg.contains("並列容量"), "{msg}");
        assert!(sim_core::parse_value(&f.pas_dcr).is_some_and(|d| (d / 0.12 - 1.0).abs() < 0.15), "{}", f.pas_dcr);
        // resistor: the same door
        let mut r = PartForm::for_type("resistor");
        r.pas_value = "1k".into();
        r.pas_table = "1M 1000
100M 1010
500M 1150
1G 1700".into();
        assert!(r.fit_from_table().unwrap().contains("寄生インダクタンス"));
        // temperature: TCR 1000 ppm on a 1k resistor in a divider
        let mut r = PartForm::for_type("resistor");
        r.name = "R_TC".into();
        r.pas_value = "1k".into();
        r.pas_tc1 = "1000".into();
        r.apply_passive().unwrap();
        assert!(r.sim_text.contains("TC1=1.0000e-3"), "{}", r.sim_text);
        let mut c = Circuit::new();
        let (a, o) = (c.node("a"), c.node("o"));
        sim_core::add_subckt_instance(&mut c, "U1", &r.sim_name, &r.sim_text, &[a, o]).unwrap();
        c.add(Element::Resistor { name: "R2".into(), a: o, b: 0, r: 1000.0 });
        c.add(Element::vdc("Vin", a, 0, 1.0));
        let at = |t: f64| dc_op(&c.at_temperature(t)).unwrap().voltage("o").unwrap();
        assert!((at(27.0) - 0.5).abs() < 1e-9);
        assert!((at(127.0) - 1.0 / 2.1).abs() < 1e-9, "{}", at(127.0));
        // a temperature table becomes TC1 / TC2
        let mut cap = PartForm::for_type("ceramic");
        cap.pas_tctable = "125 -9
85 -3".into();
        let m = cap.fit_tc_from_table().unwrap();
        assert!(m.contains("TC1"), "{m}");
        assert!(!cap.pas_tc1.is_empty());
        cap.pas_tc1 = "x".into();
        cap.pas_value = "100n".into();
        assert!(cap.apply_passive().unwrap_err().contains("TC1"));
    }

    /// The symbol editor: a pin dropped beyond a side goes to that side at the place it was dropped, the automatic sides
    /// are written out first so the other pins stay where they were drawn, and a gap survives the text and the saved part.
    #[test]
    fn pins_are_moved_and_spaced_on_the_symbol() {
        use crate::part_form::pintable::rows_of;
        use crate::part_form::symedit::{drop_at, move_pin};
        let mut f = PartForm::for_type("ic");
        f.name = "U_TEST".into();
        // 1 IN, 2 GND (left, automatic), 3 OUT, 4 VCC (right)
        let lay = f.to_def().unwrap().symbol().layout();
        // VCC dropped above the box: the top side
        let (side, before) = drop_at(&lay, "4", (0.0, -(lay.hh as f32) - 1.5));
        assert_eq!((side, before), (PinSide::Top, 0));
        let mut rows = rows_of(&f.pins_text);
        move_pin(&mut rows, &lay, "4", side, before);
        f.pins_text = crate::part_form::pintable::text_of(&rows);
        assert_eq!(f.pins_text, "1 IN left\n2 GND left\n3 OUT right\n4 VCC top");
        // GND dropped on the left side above IN: first on that side, and first in the list
        let lay = f.to_def().unwrap().symbol().layout();
        let (side, before) = drop_at(&lay, "2", (-(lay.hw as f32) - 1.0, -1.5));
        assert_eq!((side, before), (PinSide::Left, 0));
        let mut rows = rows_of(&f.pins_text);
        move_pin(&mut rows, &lay, "2", side, before);
        assert_eq!(rows.iter().map(|r| r.number.as_str()).collect::<Vec<_>>(), ["2", "1", "3", "4"]);
        // a gap before IN: written as gap=1, read back, kept in the part and when it is opened again
        rows[1].gap = 1;
        f.pins_text = crate::part_form::pintable::text_of(&rows);
        assert!(f.pins_text.contains("1 IN left gap=1"), "{}", f.pins_text);
        let def = f.to_def().unwrap();
        assert_eq!(def.pins.iter().find(|p| p.number == "1").unwrap().gap, 1);
        assert_eq!(PartForm::from_def(&def).pins_text, f.pins_text);
        // a gap that is not a small number is explained
        f.pins_text = "1 IN left gap=x".into();
        assert!(f.to_def().unwrap_err().contains("gap=x"));
    }

    /// A 2-row header: the connector's second shape gives a 2x5 numbered across (1 2 / 3 4 ...), the symbol has the odd
    /// pins left and the even pins right, the body covers both rows, and the part opens again as a 2-row header.
    #[test]
    fn a_connector_can_be_a_two_row_header() {
        use crate::part_form::kind::{header_2xn_pins, CONNECTOR_PINS};
        let mut f = PartForm::for_type("connector");
        f.name = "HDR_2x5".into();
        f.set_connector_rows(PkgKind::Row2);
        f.follow_body();
        assert_eq!(f.pins_text, header_2xn_pins(5));
        assert_eq!(f.row, 2.54);
        let def = f.to_def().unwrap();
        assert!(matches!(def.package, PackageSpec::DoubleRow { pins: 10, .. }));
        let fp = def.footprint().unwrap();
        let at = |pin: &str| fp.pads.iter().find(|p| p.pin == pin).map(|p| (p.pos.x, p.pos.y)).unwrap();
        assert_eq!((at("1"), at("2"), at("3")), ((0.0, 0.0), (2.54, 0.0), (0.0, -2.54)));
        // the outline is over both rows
        assert!((f.body_w - 5.04).abs() < 1e-9 && (f.body_h - 5.0 * 2.54).abs() < 1e-9 && f.body_x == 1.27 && f.body_y == -2.0 * 2.54);
        let sides: Vec<_> = def.pins.iter().map(|p| p.side).collect();
        assert_eq!(sides[0], Some(PinSide::Left));
        assert_eq!(sides[1], Some(PinSide::Right));
        // opened again: the same kind of package
        let g = PartForm::from_def(&def);
        assert!(g.pkg == PkgKind::Row2 && g.row == 2.54);
        // back to one row: the untouched 2x5 pins become the 4 in a row again, on one side
        f.set_connector_rows(PkgKind::Row);
        assert_eq!(f.pins_text, CONNECTOR_PINS);
        // a typed table keeps its pins but its one-sided pins go across
        let mut c = PartForm::for_type("connector");
        c.pins_text = "1 A left\n2 B left".into();
        c.set_pkg(PkgKind::Row2);
        assert_eq!(c.pins_text, "1 A left\n2 B right");
        // an odd number of pins cannot be two rows
        c.pins_text.push_str("\n3 C left");
        assert!(c.to_def().map_or(true, |d| d.footprint().is_err()));
    }

    /// A fitted body follows the pads when pins or the pitch change; a body whose numbers were typed stays as typed.
    #[test]
    fn the_fitted_body_follows_the_pins_until_it_is_typed() {
        // a 4-pin header made 6-pin: the outline covers all six, centred on the row
        let mut c = PartForm::for_type("connector");
        assert!(c.pins_text.lines().all(|l| l.ends_with(" left")), "a header's pins are on one side");
        c.pins_text.push_str("\n5 5 left\n6 6 left");
        c.follow_body();
        assert_eq!((c.body_w, c.body_h, c.body_y), (2.5, 6.0 * 2.54, -2.5 * 2.54));
        // a 4-pin IC made 8-pin: the outline grows with the rows
        let mut ic = PartForm::for_type("ic");
        let h4 = ic.body_h;
        ic.pins_text = (1..=8).map(|i| format!("{i} P{i}")).collect::<Vec<_>>().join("\n");
        ic.follow_body();
        assert!((ic.body_h - (h4 + 2.0 * ic.pitch)).abs() < 1e-9, "{}", ic.body_h);
        // a diode keeps its size and stays between the holes when the pitch changes
        let mut d = PartForm::for_type("diode");
        d.pitch = 10.16;
        d.follow_body();
        assert_eq!((d.body_w, d.body_h, d.body_y), (1.8, 3.8, -5.08));
        // a typed width stops the following
        d.body_w = 2.0;
        d.pitch = 7.62;
        d.follow_body();
        assert_eq!((d.body_w, d.body_y), (2.0, -5.08));
        assert!(d.body_fit.is_none());
    }

    /// The ratings checklist and the example of the free rows follow the kind (a connector got a diode's example).
    #[test]
    fn a_connector_gets_its_own_checklist_and_example() {
        let c = PartForm::for_type("connector");
        let k = c.checklist_for_type().unwrap();
        assert_eq!(CHECKLISTS[k].0, "コネクタ");
        assert_eq!(CHECKLISTS[k].2[0].0, "定格電流 (1ピンあたり)");
        // a new IC tells its list by the row of "作る部品"
        let list = |id: &str| PartForm::for_type(id).checklist_for_type().map(|k| CHECKLISTS[k].0);
        assert_eq!(list("opamp"), Some("オペアンプ"));
        assert!(list("reg").unwrap().starts_with("レギュレータ"));
        assert_eq!(list("ic"), None);
    }

    /// The ratings table starts with the rows the kind of part needs, a row with a value always shows, and rows can
    /// be added and removed (a removed row loses its value).
    #[test]
    fn the_ratings_table_starts_with_the_rows_of_the_kind() {
        let shown = |f: &PartForm| ratings::ITEMS.iter().filter(|it| f.rt_shows(it.id)).map(|it| it.id).collect::<Vec<_>>();
        assert_eq!(shown(&PartForm::for_type("nmos")), ["max_v", "max_i", "max_p", "max_t", "theta_ja"]);
        assert_eq!(shown(&PartForm::for_type("r_chip")), ["max_v", "max_p", "max_t", "derate"]);
        assert_eq!(shown(&PartForm::for_type("conn1")), ["max_v", "max_i"]);
        assert_eq!(shown(&PartForm::for_type("electrolytic")), ["max_v", "max_t", "ripple", "life"]);
        assert_eq!(shown(&PartForm::for_type("crystal")), ["load"]);
        assert_eq!(shown(&PartForm::for_type("opamp")), ["max_v", "max_t"]);
        // the names follow the part's data sheet
        let m = PartForm::for_type("nmos");
        assert_eq!(m.rt_label(&ratings::ITEMS[0]), "最大電圧 VDS [V]");
        assert_eq!(PartForm::for_type("r_chip").rt_label(&ratings::ITEMS[2]), "定格電力 [W]");
        assert_eq!(PartForm::default().rt_label(&ratings::ITEMS[0]), "最大電圧 [V]");
        // add, remove, and a value keeps its row
        let mut c = PartForm::for_type("conn1");
        c.rt_add("theta_ja");
        assert_eq!(shown(&c), ["max_v", "max_i", "theta_ja"]);
        c.rt_i = "3".into();
        c.rt_remove("max_i");
        assert!(c.rt_i.is_empty());
        assert_eq!(shown(&c), ["max_v", "theta_ja"]);
        c.rt_add("max_i");
        assert_eq!(shown(&c), ["max_v", "max_i", "theta_ja"]);
        c.rt_p = "1".into();
        assert!(c.rt_shows("max_p"));
        // every row of every item has a place and says what reads it
        for it in ratings::ITEMS {
            assert!(!it.tip.is_empty() && !it.used.is_empty() && !it.example.is_empty(), "{}", it.id);
        }
    }

    /// The free rows go to cells and back unchanged, a space at the end of a cell stays while typing, and a row with
    /// nothing typed is no row when the part is made.
    #[test]
    fn the_free_rows_of_the_ratings_round_trip() {
        let text = "順方向電圧 Vf | 0.9V | IF = 1A
漏れ電流 |  | ※電気的特性";
        let rows = ratings::split_rows(text);
        assert_eq!(rows[0], ["順方向電圧 Vf", "0.9V", "IF = 1A"]);
        assert_eq!(rows[1], ["漏れ電流", "", "※電気的特性"]);
        assert_eq!(ratings::join_rows(&rows), text);
        assert_eq!(ratings::split_rows("名前 | 1 | IF ")[0][2], "IF ");
        assert_eq!(ratings::split_rows("名前だけ")[0], ["名前だけ", "", ""]);
        let mut f = PartForm::for_type("diode");
        f.name = "TEST".into();
        f.rt_rows = ratings::join_rows(&[["順方向電圧".into(), "0.9V".into(), String::new()], [String::new(), String::new(), String::new()]]);
        let d = f.to_def().unwrap();
        assert_eq!(d.ratings.as_ref().unwrap().rows.len(), 1);
    }

    /// The leaded-part helper turns the 1N4007's drawing into a hole, pad, pitch and body, and the result is a valid part.
    #[test]
    fn the_leaded_part_helper_fills_the_package_from_the_mechanical_drawing() {
        let mut f = PartForm::for_type("diode");
        f.name = "1N4007".into();
        (f.thru_lead, f.thru_len, f.thru_dia) = ("0.864".into(), "5.21".into(), "2.72".into());
        let t = f.thru_suggest().unwrap();
        f.thru_apply(&t);
        assert_eq!((f.drill, f.pad_d, f.pitch), (1.2, 2.0, 10.16));
        // the body lies along the row of pads (y), centred between the two holes
        assert_eq!((f.body_w, f.body_h, f.height), (2.72, 5.21, 2.72));
        assert_eq!((f.body_x, f.body_y), (0.0, -5.08));
        assert!(f.to_def().is_ok());
        f.thru_lead = "abc".into();
        assert!(f.thru_suggest().unwrap_err().contains("リード径"));
    }

    /// A saturation table becomes Isat in the model, and the simulator's coil really loses inductance at that current.
    #[test]
    fn the_inductor_saturation_reaches_the_simulator() {
        use sim_core::{parse_source, transient, Circuit, Element, TranSettings};
        let mut f = PartForm::for_type("inductor");
        f.name = "L_SAT".into();
        f.pas_value = "10u".into();
        f.pas_sattable = "1 -5
3 -30
6 -60".into();
        let m = f.fit_sat_from_table().unwrap();
        assert!(m.contains("Isat"), "{m}");
        assert_eq!(f.pas_ldrop, "30");
        f.apply_passive().unwrap();
        assert!(f.sim_text.contains("ISAT="), "{}", f.sim_text);
        // 1 V across the coil for 40 us: unsaturated it would reach 4 A; saturating, it reaches much more
        let mut c = Circuit::new();
        let (a, o) = (c.node("a"), c.node("o"));
        sim_core::add_subckt_instance(&mut c, "U1", &f.sim_name, &f.sim_text, &[o, 0]).unwrap();
        c.add(Element::Resistor { name: "R1".into(), a, b: o, r: 1e-3 });
        c.add(Element::VSource { name: "V1".into(), p: a, n: 0, wave: parse_source("PULSE(0 1 0 1n 1n 1 2)").unwrap(), ac: None });
        let r = transient(&c, &TranSettings { tstop: 40e-6, tstep: 0.1e-6, uic: true }).unwrap();
        let i = r.signal("I(U1.L1)").unwrap().values.last().copied().unwrap();
        assert!(i > 5.0, "{i}");
        // bad input is explained
        f.pas_isat = "abc".into();
        assert!(f.apply_passive().is_err());
        f.pas_isat = "3".into();
        f.pas_ldrop = "95".into();
        assert!(f.apply_passive().unwrap_err().contains("1〜90%"));
        f.pas_ldrop = "0".into();
        assert!(f.apply_passive().is_err());
    }

    /// Developer check: read every SPICE file in the folder named by `SPICE_MODEL_DIR` the way the form does and print
    /// what the "trial read" says. `SPICE_MODEL_DIR=<dir> cargo test -p app vendor_models -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn vendor_models_in_a_folder_are_trial_read() {
        let Ok(dir) = std::env::var("SPICE_MODEL_DIR") else { return };
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_file()).collect();
        files.sort();
        for p in files {
            let text = String::from_utf8_lossy(&std::fs::read(&p).unwrap()).to_string();
            let mut f = PartForm { sim_text: text, ..PartForm::default() };
            let fill = f.autofill_from_spice();
            let line = match &fill {
                Ok(_) => match f.trial_read() {
                    super::trial::Trial::Ok(m) => format!("OK    {m}"),
                    super::trial::Trial::Warn(m) => format!("WARN  {m}"),
                    super::trial::Trial::Err(m) => format!("ERR   {m}"),
                },
                Err(e) => format!("FILL-ERR {e}"),
            };
            println!("{:<18} top={:<14} pins={:<22} {}", p.file_name().unwrap().to_string_lossy(), f.sim_name, f.sim_pins, line.replace("
", " | "));
        }
    }

    /// Cj and trr typed in the diode section become CJO and TT in the model, and the simulator sees the capacitance.
    #[test]
    fn the_diode_section_turns_cj_and_trr_into_the_models_charge() {
        let mut f = PartForm::for_type("diode");
        f.name = "1N4007".into();
        f.dio_points = "10m 0.70
100m 0.79
1 0.92".into();
        f.dio_fit().unwrap();
        f.dio_cj = "15p".into();
        f.dio_cj_vr = "4".into();
        f.dio_trr = "2u".into();
        f.dio_trr_if = "0.5".into();
        f.dio_trr_ir = "1".into();
        let m = f.dio_apply().unwrap();
        assert!(m.contains("CJO") && m.contains("TT"), "{m}");
        assert!(f.sim_text.contains("CJO=") && f.sim_text.contains("TT="), "{}", f.sim_text);
        // the simulator reads it
        let mut c = sim_core::Circuit::new();
        let a = c.node("a");
        sim_core::add_model_instance(&mut c, "D1", "D", &f.sim_name, &f.sim_text, &[a, 0]).unwrap();
        let (cj0, tt) = c.elements.iter().find_map(|e| match e { sim_core::Element::Diode { model, .. } => Some((model.cj0, model.tt)), _ => None }).unwrap();
        assert!((cj0 / 38.87e-12 - 1.0).abs() < 0.01 && tt > 1e-6, "{cj0} {tt}");
        // trr without its test currents is explained
        f.dio_trr_if.clear();
        assert!(f.dio_apply().unwrap_err().contains("IF"));
        f.dio_trr_if = "0.5".into();
        f.dio_cj = "x".into();
        assert!(f.dio_apply().unwrap_err().contains("Cj"));
    }
}

#[test]
fn chip_in_the_new_part_argument_opens_the_ceramic_capacitor() {
    let f = PartForm::for_type("chip");
    assert_eq!(f.ptype, Some(PartType::Capacitor));
    assert!(!f.pas_polar && f.glyph == "capacitor");
    assert_eq!(PartForm::for_type("electrolytic").ptype, Some(PartType::Capacitor));
    assert_eq!(PartForm::for_type("resistor").ptype, Some(PartType::Resistor));
}

#[test]
fn a_step_shape_is_stood_on_the_board_over_the_pads_and_saved_with_the_part() {
    use pcb_core::mesh::Mesh3d;
    // a part lying on its side in the file: 10 long along x, 2 across, 4 up from z = 3
    let v = |x: f32, y: f32, z: f32| [x, y, z];
    let base = Mesh3d {
        vertices: vec![v(5.0, 1.0, 3.0), v(15.0, 1.0, 3.0), v(15.0, 3.0, 7.0), v(5.0, 3.0, 7.0)],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        palette: vec![[9, 9, 9]],
        tri_color: vec![0, 0],
    };
    let mut f = PartForm { name: "X1".into(), ..Default::default() };
    f.step_base = Some(base);
    f.step_apply();
    let m = f.model3d.clone().unwrap();
    let (lo, hi) = m.bounds().unwrap();
    assert!((lo[2]).abs() < 1e-6 && (hi[2] - 4.0).abs() < 1e-6, "stands on the board: {lo:?} {hi:?}");
    // the pads of the default package are symmetric about the origin, so the body is centred there
    assert!(((lo[0] + hi[0]) / 2.0).abs() < 1e-6 && ((lo[1] + hi[1]) / 2.0).abs() < 1e-6, "{lo:?} {hi:?}");
    // turned a quarter about y, the 10 mm length stands up
    f.step_rot = [0, 1, 0];
    f.step_apply();
    let (lo, hi) = f.model3d.as_ref().unwrap().bounds().unwrap();
    assert!((hi[2] - lo[2] - 10.0).abs() < 1e-6, "{lo:?} {hi:?}");
    // the part carries it, and it survives the library file
    let def = f.to_def().unwrap();
    assert!(def.model3d.is_some());
    let back: part_lib::PartDef = serde_json::from_str(&serde_json::to_string(&def).unwrap()).unwrap();
    assert_eq!(back.model3d, def.model3d);
    // a big mesh is thinned out and stays a closed-looking solid
    let mut big = Mesh3d { palette: vec![[1, 1, 1]], ..Default::default() };
    for k in 0..30_000 {
        let x = (k % 200) as f32 * 0.05;
        let y = (k / 200) as f32 * 0.05;
        let n = big.vertices.len() as u32;
        big.vertices.extend([[x, y, 0.0], [x + 0.04, y, 0.0], [x, y + 0.04, 0.0]]);
        big.triangles.push([n, n + 1, n + 2]);
        big.tri_color.push(0);
    }
    let thin = super::step3d::thin_out(big, 12_000);
    assert!(thin.triangles.len() <= 12_000 && !thin.triangles.is_empty(), "{}", thin.triangles.len());
}

/// Makes a board with the part of the STEP in CCAD_STEP at CCAD_OUT, for looking at the 3D view by hand.
#[test]
#[ignore]
fn write_board_with_step_part() {
    let (Ok(p), Ok(out)) = (std::env::var("CCAD_STEP"), std::env::var("CCAD_OUT")) else { return };
    let mut f = PartForm { name: "CAP1".into(), prefix: "C".into(), pkg: PkgKind::Row, ..Default::default() };
    f.load_step(std::path::Path::new(&p));
    let def = f.to_def().unwrap();
    let mut b = pcb_core::Board::new("step", 60.0, 30.0);
    b.add_footprint(def.footprint().unwrap());
    b.models3d.insert(def.footprint_name(), def.model3d.clone().unwrap());
    for (k, (x, rot, side)) in [(20.0, 0u8, pcb_core::Side::Top), (45.0, 1, pcb_core::Side::Top)].into_iter().enumerate() {
        b.set_part(pcb_core::Part { refdes: format!("C{}", k + 1), value: "1u".into(), footprint: def.footprint_name(), pos: pcb_core::Point::new(x, 15.0), rot, side }).unwrap();
    }
    std::fs::write(out, serde_json::to_string(&b).unwrap()).unwrap();
}

/// Puts the 3D shape of a STEP file on a part of the library (`CCAD_PART` = the `.part.json`, `CCAD_STEP` = the STEP, `CCAD_ROT` =
/// quarter turns about x,y,z such as "1,0,0", `CCAD_DZ` = how far to lower it so that the body stands on the board and the leads go below it): turned, stood on the board and centred over the pads as the form does, thinned out,
/// and written back into the part file. Prints the size of the shape for a check against the data sheet.
#[test]
#[ignore]
fn attach_step_to_library_part() {
    let (Ok(part), Ok(step)) = (std::env::var("CCAD_PART"), std::env::var("CCAD_STEP")) else { return };
    let rot: Vec<u8> = std::env::var("CCAD_ROT").unwrap_or_default().split(',').filter_map(|s| s.trim().parse().ok()).collect();
    let mut def: part_lib::PartDef = serde_json::from_str(&std::fs::read_to_string(&part).unwrap()).unwrap();
    let mesh = pcb_core::step::read_step(&std::fs::read(&step).unwrap()).unwrap();
    let mut m = super::step3d::thin_out(mesh, 12_000);
    for (axis, q) in rot.iter().enumerate() {
        m = m.turned(axis, *q);
    }
    let fp = def.footprint().unwrap();
    let xs: Vec<f64> = fp.pads.iter().map(|p| p.pos.x).collect();
    let ys: Vec<f64> = fp.pads.iter().map(|p| p.pos.y).collect();
    let mid = |v: &[f64]| (v.iter().cloned().fold(f64::MAX, f64::min) + v.iter().cloned().fold(f64::MIN, f64::max)) / 2.0;
    let (lo, hi) = m.bounds().unwrap();
    m = m.shifted([mid(&xs) - (lo[0] + hi[0]) / 2.0, mid(&ys) - (lo[1] + hi[1]) / 2.0, -lo[2] - std::env::var("CCAD_DZ").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0)]);
    let (lo, hi) = m.bounds().unwrap();
    println!("SIZE x={:.2} y={:.2} z={:.2} triangles={}", hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2], m.triangles.len());
    // how wide the shape is in the lowest and the highest fifth of its height (tells which way up it stands)
    let slice = |from: f64, to: f64| {
        let v: Vec<&[f32; 3]> = m.vertices.iter().filter(|v| f64::from(v[2]) >= lo[2] + (hi[2] - lo[2]) * from && f64::from(v[2]) <= lo[2] + (hi[2] - lo[2]) * to).collect();
        let w = |k: usize| v.iter().map(|p| p[k]).fold(f32::MIN, f32::max) - v.iter().map(|p| p[k]).fold(f32::MAX, f32::min);
        format!("{:.1} x {:.1}", w(0), w(1))
    };
    println!("BOTTOM {} TOP {}", slice(0.0, 0.2), slice(0.8, 1.0));
    def.model3d = Some(m);
    std::fs::write(&part, serde_json::to_string_pretty(&def).unwrap()).unwrap();
}

/// Builds a simple 3D shape from boxes and writes it into a part of the library (`CCAD_PART` = the `.part.json`, `CCAD_BOXES` = a
/// JSON list of `[x0, y0, z0, x1, y1, z1, r, g, b]` in mm, in the part's frame: x right, y up on the board, z up from the board).
/// For a part whose data sheet has the outline drawing but no STEP file; the sizes are read from the drawing by hand.
#[test]
#[ignore]
fn attach_boxes_to_library_part() {
    let (Ok(part), Ok(boxes)) = (std::env::var("CCAD_PART"), std::env::var("CCAD_BOXES")) else { return };
    let boxes: Vec<[f64; 9]> = serde_json::from_str(&boxes).unwrap();
    let mut def: part_lib::PartDef = serde_json::from_str(&std::fs::read_to_string(&part).unwrap()).unwrap();
    let mut m = pcb_core::mesh::Mesh3d::default();
    for b in &boxes {
        let colour = [b[6] as u8, b[7] as u8, b[8] as u8];
        let ci = m.palette.iter().position(|c| *c == colour).unwrap_or_else(|| {
            m.palette.push(colour);
            m.palette.len() - 1
        }) as u8;
        let n = m.vertices.len() as u32;
        for k in 0..8 {
            m.vertices.push([(if k & 1 == 0 { b[0] } else { b[3] }) as f32, (if k & 2 == 0 { b[1] } else { b[4] }) as f32, (if k & 4 == 0 { b[2] } else { b[5] }) as f32]);
        }
        // faces as quads (corner bits: 1 = x, 2 = y, 4 = z), counter-clockwise seen from outside
        for q in [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]] {
            m.triangles.push([n + q[0], n + q[1], n + q[2]]);
            m.triangles.push([n + q[0], n + q[2], n + q[3]]);
            m.tri_color.extend([ci, ci]);
        }
    }
    let (lo, hi) = m.bounds().unwrap();
    println!("SIZE x={:.2} y={:.2} z={:.2} triangles={}", hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2], m.triangles.len());
    def.model3d = Some(m);
    std::fs::write(&part, serde_json::to_string_pretty(&def).unwrap()).unwrap();
}

#[test]
fn every_bundled_part_survives_opening_for_edit() {
    let mut bad = vec![];
    for (name, text) in part_lib::EXAMPLES {
        let def: PartDef = serde_json::from_str(text).unwrap();
        match PartForm::from_def(&def).to_def() {
            Ok(back) if back == def => {}
            Ok(_) => bad.push(format!("{name}: changed")),
            Err(e) => bad.push(format!("{name}: {e}")),
        }
    }
    assert!(bad.is_empty(), "{} parts change when opened and saved:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn turning_the_saved_3d_shape_of_an_opened_part_keeps_it() {
    let mut def: PartDef = serde_json::from_str(part_lib::EXAMPLES.iter().find(|(n, _)| n.starts_with("LM358")).unwrap().1).unwrap();
    // a flat plate 4 x 2 x 1 stood on the board
    let v = |x: f32, y: f32, z: f32| [x, y, z];
    def.model3d = Some(pcb_core::mesh::Mesh3d {
        vertices: vec![v(0.0, 0.0, 0.0), v(4.0, 0.0, 0.0), v(4.0, 2.0, 0.0), v(0.0, 2.0, 1.0)],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        tri_color: vec![0, 0],
        palette: vec![[140, 140, 140]],
    });
    let mut f = PartForm::from_def(&def);
    assert!(f.step_base.is_some());
    f.step_rot[2] = 1;
    f.step_apply();
    let m = f.model3d.as_ref().expect("turning must not drop the saved shape");
    let (lo, hi) = m.bounds().unwrap();
    // turned a quarter about z: the 4 mm side now runs along y
    assert!((hi[1] - lo[1] - 4.0).abs() < 1e-3 && (hi[0] - lo[0] - 2.0).abs() < 1e-3);
    assert!(f.to_def().unwrap().model3d.is_some());
}

#[test]
fn the_pin_table_lists_every_pin_and_leaves_the_sim_pins_alone_until_picked() {
    // a 3-terminal model on an 8-pin part
    let mut f = PartForm {
        sim: SimChoice::Subckt,
        sim_text: ".subckt LM317 in adj out\nR1 in out 1k\n.ends LM317".into(),
        sim_name: "LM317".into(),
        sim_pins: "3 1 2".into(),
        pins_text: "1 ADJ\n2 OUT\n3 IN\n4 NC\n5 NC2\n6 NC3\n7 NC4\n8 OUT2".into(),
        ..PartForm::default()
    };
    let ctx = egui::Context::default();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| f.pin_table_ui(ui));
    out.textures_delta.clear();
    assert_eq!(f.sim_pins, "3 1 2");
    let def = f.to_def().unwrap();
    assert!(!def.has_errors() || def.validate().iter().all(|i| !i.message.contains("sim.pins")));
}

/// A SOIC-like shape: a body, a densely tessellated bump on it (a logo, a rounded edge) and thin leads at both sides.
fn soic_like(dense: usize) -> pcb_core::mesh::Mesh3d {
    let mut m = pcb_core::mesh::Mesh3d { palette: vec![[40, 40, 40], [200, 200, 200]], ..Default::default() };
    let quad = |m: &mut pcb_core::mesh::Mesh3d, a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3], col: u8| {
        let n = m.vertices.len() as u32;
        m.vertices.extend([a, b, c, d]);
        m.triangles.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]);
        m.tri_color.extend([col, col]);
    };
    // the body: 4.9 x 3.9 x 1.5 mm (only its top, for the test)
    quad(&mut m, [-2.45, -1.95, 1.5], [2.45, -1.95, 1.5], [2.45, 1.95, 1.5], [-2.45, 1.95, 1.5], 0);
    // the dense part: small triangles on the top
    let side = (dense as f32 / 2.0).sqrt().ceil() as usize;
    for k in 0..dense {
        let (x, y) = ((k % side) as f32 / side as f32 * 3.0 - 1.5, (k / side) as f32 / side as f32 * 3.0 - 1.5);
        let n = m.vertices.len() as u32;
        m.vertices.extend([[x, y, 1.5], [x + 0.002, y, 1.5], [x, y + 0.002, 1.5]]);
        m.triangles.push([n, n + 1, n + 2]);
        m.tri_color.push(0);
    }
    // 2 x 4 leads, 0.2 mm thick and 0.4 wide, reaching from the body out to y = +-3.0
    for side in [-1.0f32, 1.0] {
        for i in 0..4 {
            let x = -1.905 + 1.27 * i as f32;
            let (y0, y1) = (side * 1.95, side * 3.0);
            quad(&mut m, [x - 0.2, y0, 0.0], [x + 0.2, y0, 0.0], [x + 0.2, y1, 0.0], [x - 0.2, y1, 0.0], 1);
            quad(&mut m, [x - 0.2, y0, 0.2], [x + 0.2, y0, 0.2], [x + 0.2, y1, 0.2], [x - 0.2, y1, 0.2], 1);
        }
    }
    m
}

#[test]
fn thinning_keeps_the_thin_leads_of_a_soic() {
    let m = soic_like(40_000);
    let leads = |m: &pcb_core::mesh::Mesh3d| m.triangles.iter().filter(|t| t.iter().all(|&i| m.vertices[i as usize][1].abs() > 1.9 && m.vertices[i as usize][2] < 0.3)).count();
    assert_eq!(leads(&m), 32);
    let thin = super::step3d::thin_out(m, 12_000);
    assert!(thin.triangles.len() <= 12_000, "{}", thin.triangles.len());
    let (lo, hi) = thin.bounds().unwrap();
    assert!(hi[1] > 2.9 && lo[1] < -2.9, "the leads are gone: y runs {}..{}", lo[1], hi[1]);
    assert!(leads(&thin) >= 16, "only {} lead triangles are left", leads(&thin));
}

#[test]
fn typing_in_the_form_is_noticed_before_a_kind_overwrites_it() {
    let mut f = PartForm::for_type("ic");
    let base = f.fingerprint();
    assert_eq!(base, f.fingerprint(), "nothing typed: the same");
    f.pins_text.push_str("\n5 NC");
    assert_ne!(base, f.fingerprint(), "a typed pin is a change");
    let fresh = PartForm::default().fingerprint();
    f.apply_type(PartType::Diode);
    assert_ne!(fresh, f.fingerprint(), "a kind fills in values");
}

#[test]
fn pin_rows_read_from_the_text_and_write_back_the_same_lines() {
    let text = "1 IN left\n2 GND\n3 OUT right";
    let rows = pintable::rows_of(text);
    assert_eq!(rows.len(), 3);
    assert_eq!((rows[0].number.as_str(), rows[0].name.as_str(), rows[0].side.as_str()), ("1", "IN", "left"));
    assert_eq!(rows[1].side, "", "no side: automatic");
    assert_eq!(pintable::text_of(&rows), text);
    let mut more = rows;
    more.push(pintable::PinRow::default());
    assert_eq!(pintable::text_of(&more), text, "an empty row is not written");
    // a short name written with a one-letter side
    assert_eq!(pintable::rows_of("1 A l")[0].side, "left");
}

#[test]
fn the_pin_table_follows_a_text_changed_from_outside() {
    let mut f = PartForm { pins_text: "1 A\n2 B".into(), ..PartForm::default() };
    let ctx = egui::Context::default();
    let input = || egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() };
    let mut out = ctx.run_ui(input(), |ui| f.pin_table_ui(ui));
    out.textures_delta.clear();
    assert_eq!(f.pin_rows.len(), 2);
    f.pins_text = "1 A\n2 B\n3 C".into();
    let mut out = ctx.run_ui(input(), |ui| f.pin_table_ui(ui));
    out.textures_delta.clear();
    assert_eq!(f.pin_rows.len(), 3, "a template or an import changed the text");
    assert_eq!(f.pins_text, "1 A\n2 B\n3 C", "the text is not rewritten when nobody edited a row");
}

#[test]
fn extra_pad_rows_write_back_the_lines_they_were_read_from() {
    for (_, line, _) in EXTRAS_EXAMPLES {
        let rows = padtable::rows_of(line);
        assert_eq!(rows.len(), 1, "{line}");
        assert_ne!(rows[0].kind, padtable::ExtraKind::Raw, "{line}");
        assert_eq!(padtable::text_of(&rows), *line);
    }
    // what the table writes is what the form reads
    let mut f = PartForm::default();
    f.extras = EXTRAS_EXAMPLES.iter().map(|(_, l, _)| *l).collect::<Vec<_>>().join("\n");
    let (pads, holes) = f.parse_extras().unwrap();
    assert_eq!((pads.len(), holes.len()), (3, 2));
    // a comment is kept as a row of its own
    let rows = padtable::rows_of("# note\n穴 0 -3 1.0");
    assert_eq!(rows[0].kind, padtable::ExtraKind::Raw);
    assert_eq!(padtable::text_of(&rows), "# note\n穴 0 -3 1.0");
}

#[test]
fn the_extra_pad_table_follows_a_text_changed_from_outside() {
    let mut f = PartForm { extras: "穴 0 -3 1.0".into(), ..PartForm::default() };
    let ctx = egui::Context::default();
    let input = || egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() };
    let mut out = ctx.run_ui(input(), |ui| f.extras_table_ui(ui));
    out.textures_delta.clear();
    assert_eq!(f.extra_rows.len(), 1);
    f.extras.push_str("\nパッド SH -4 -2 1.5 2.0");
    let mut out = ctx.run_ui(input(), |ui| f.extras_table_ui(ui));
    out.textures_delta.clear();
    assert_eq!(f.extra_rows.len(), 2, "an example button changed the text");
}

/// A data sheet of the folder microohm-meter/ (not in the repository), when it is there. The tests of "データシートから下書き" on real
/// data sheets take one data sheet each, so they read side by side (one after another they took 3.3 s).
fn real_sheet(name: &str) -> Option<std::path::PathBuf> {
    Some(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter").join(name)).filter(|p| p.exists())
}

/// "データシートから下書き" on a real data sheet (skipped without it): TI's SN74HC14 gives its name, an IC, 14 pins from the pin
/// table and a dual-row package.
#[test]
fn a_draft_from_real_data_sheets() {
    if let Some(hc14) = real_sheet("sn74hc14.pdf") {
        let mut f = PartForm::default();
        f.sheet.load(&hc14);
        let d = f.make_draft().unwrap();
        assert_eq!(d.kind.map(|k| k.1), Some("ロジックIC"));
        let done = f.apply_draft(&d);
        assert_eq!(f.name, "SNx4HC14", "{done:?}");
        assert_eq!(f.ptype, Some(PartType::Ic));
        assert_eq!(f.pins_text.lines().count(), 14, "{}", f.pins_text);
        assert!(f.pins_text.starts_with("1 1A") && f.pins_text.contains("8 4Y") && f.pins_text.contains("14 VCC"), "{}", f.pins_text);
        // the kinds from the table's I/O column (I, O; the supply's dash leaves VCC to its name)
        assert!(f.pins_text.starts_with("1 1A kind=in\n2 1Y kind=out") && f.pins_text.ends_with("14 VCC kind=pwr"), "{}", f.pins_text);
        assert!(f.pkg == PkgKind::Dual, "{done:?}");
        // the pads of TI's land pattern for the package chosen (TSSOP-14 is written most: 0.65 pitch, 5.8 between the rows)
        let l = d.land().unwrap();
        assert_eq!(l.family, Some("tssop"));
        assert_eq!((f.pitch, f.row, f.len, f.width), (0.65, 5.8, 1.5, 0.45), "{done:?}");
        assert!(done.iter().any(|x| x.contains("推奨ランドパターン (p.36)")), "{done:?}");
        // each of the four has the drawing's page beside it, the pins their table's
        use super::{datasheet_view::Target, origin::{Field, Origin}};
        for t in [Target::Pitch, Target::Row, Target::PadLen, Target::PadWidth] {
            assert_eq!(f.origin_of(Field::Of(t)), Some(&Origin::Pdf(35, String::new())), "{t:?}");
        }
        assert!(matches!(f.origin_of(Field::Pins), Some(Origin::Pdf(..))));
    }
}

/// AO3400A gives a MOSFET with the values of its table (skipped without the file).
#[test]
fn a_draft_from_a_real_mosfet_data_sheet() {
    if let Some(ao) = real_sheet("AO3400A_ds.pdf") {
        let mut f = PartForm::default();
        f.sheet.load(&ao);
        let d = f.make_draft().unwrap();
        let done = f.apply_draft(&d);
        assert_eq!((f.name.as_str(), f.glyph.as_str()), ("AO3400A", "nmos"), "{done:?}");
        assert!(done.iter().any(|l| l.contains("MOSFET の値")), "{done:?}");
        // "SOT23" written without its dash: the built-in footprint, with a pad for each pin's number
        assert!(f.fp_preset.starts_with("SOT-23"), "{done:?}");
        let fp = pcb_core::footprints::get(&f.fp_preset).unwrap();
        for n in f.pins_text.lines().filter_map(|l| l.split_whitespace().next()) {
            assert!(fp.pads.iter().any(|p| p.pin == n), "pin {n} on {}: {done:?}", f.fp_preset);
        }
        // the ratings from the absolute maximum ratings table: VDS, ID (at 25 °C, printed over its symbol), PD, TJ
        assert_eq!((f.rt_v.as_str(), f.rt_i.as_str(), f.rt_p.as_str(), f.rt_t.as_str()), ("30", "5.7", "1.4", "150"), "{done:?}");
        // no lead is numbered (G, D, S only in the drawings): read from the letters around the SOT-23 seen from the top (drawn at a
        // slant, the pin-1 dot by G): the lone D is 3, then G, S counter-clockwise (候補 Q13); ticked like a pinout's row
        assert!(d.pins_usual.is_none() && d.use_[3], "{:?}", d.pin_sources);
        assert_eq!(datasheet::pin_lines(&d.pin_sources[0].pins), "1 G\n2 S\n3 D");
        let done = f.apply_draft(&d);
        assert!(f.pins_text.starts_with("1 G\n2 S\n3 D") && done.iter().any(|l| l.contains("上から見た図の文字")), "{}: {done:?}", f.pins_text);
    }
}

#[test]
fn a_draft_reads_the_leads_of_a_pinout_diagram() {
    // onsemi's NDT3055L: "PINOUT DIAGRAM" with the leads' letters G D S in a row under the tab's D: read and ticked
    if let Some(ndt) = real_sheet("NDT3055L-D.pdf") {
        let mut f = PartForm::default();
        f.sheet.load(&ndt);
        let d = f.make_draft().unwrap();
        assert!(d.pins_usual.is_none() && d.use_[3], "{:?}", d.pin_sources);
        let done = f.apply_draft(&d);
        assert!(f.pins_text.starts_with("1 G\n2 D\n3 S"), "{}: {done:?}", f.pins_text);
        assert!(done.iter().any(|l| l.contains("図の文字の並び")), "{done:?}");
    }
}

#[test]
fn a_draft_reads_a_transistors_leads_under_its_picture() {
    // PN2222A (onsemi's notice on page 1, the sheet from page 2): its name from page 2, and "E B C" under the TO-92's picture
    if let Some(pn) = real_sheet("pn2222a-d.pdf") {
        let mut f = PartForm::default();
        f.sheet.load(&pn);
        let d = f.make_draft().unwrap();
        assert_eq!(d.name.as_deref(), Some("PN2222A"));
        assert!(d.pins_usual.is_none() && d.use_[3], "{:?}", d.pin_sources);
        let done = f.apply_draft(&d);
        assert!(f.pins_text.starts_with("1 E\n2 B\n3 C"), "{}: {done:?}", f.pins_text);
    }
}

/// LM393B with its WSON-8 chosen: two rows of TI's land pattern (0.5 × 0.25, 1.9 apart) and the exposed pad 0.9 × 1.6 as pin 9
/// (skipped without the file).
#[test]
fn a_draft_of_a_wson_has_its_exposed_pad() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/lm393.pdf");
    if !path.exists() {
        return;
    }
    let mut f = PartForm::default();
    f.sheet.load(&path);
    let mut d = f.make_draft().unwrap();
    let Some(k) = d.packages.iter().position(|p| p.family == "wson") else { panic!("{:?}", d.packages) };
    d.package = k;
    let done = f.apply_draft(&d);
    assert!(f.pkg == PkgKind::Dual && (f.pitch, f.row, f.len, f.width) == (0.5, 1.9, 0.5, 0.25), "{done:?}");
    assert!(f.thermal_on && (f.thermal_pin.as_str(), f.thermal_w, f.thermal_h) == ("9", 0.9, 1.6), "{done:?}");
    assert!(f.to_def().is_ok(), "{done:?}");
}

/// LM317L: its pin table reads wrong ("2, 3, 6, 7" rows) and its pin drawing right; the draft offers both, the drawing first, and the
/// drawing's pins go in without a table to compare with later (skipped without the file).
#[test]
fn a_draft_takes_the_pin_drawing_when_the_table_differs() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/lm317l.pdf");
    if !path.exists() {
        return;
    }
    let mut f = PartForm::default();
    f.sheet.load(&path);
    let d = f.make_draft().unwrap();
    assert_eq!(d.pin_sources.len(), 2);
    assert!(d.pin_sources[0].from_drawing && !d.pins_agree);
    let done = f.apply_draft(&d);
    assert_eq!(f.pins_text, "1 INPUT\n2 OUTPUT\n3 OUTPUT\n4 ADJUSTMENT\n5 NC kind=nc\n6 OUTPUT\n7 OUTPUT\n8 NC kind=nc", "{done:?}");
    assert!(f.pin_ref.is_none());
    assert!(done.iter().any(|l| l.contains("ピン配置の図")), "{done:?}");
}

/// An opened part knows its kind, so the form offers that kind's ratings list and easy-make box (an LM358 showed a
/// diode's list): from the symbol the part is drawn with, else from the letter of its number.
#[test]
fn an_opened_part_knows_its_kind() {
    let open = |want: &str| {
        let (_, text) = part_lib::EXAMPLES.iter().find(|(_, t)| serde_json::from_str::<PartDef>(t).is_ok_and(|d| d.name == want)).unwrap_or_else(|| panic!("no {want}"));
        PartForm::from_def(&serde_json::from_str(text).unwrap())
    };
    let f = open("LM358");
    assert_eq!(f.ptype, Some(PartType::Ic));
    assert_eq!(f.glyph_now(), "opamp");
    assert!(CHECKLISTS[f.rt_kind].0.starts_with("オペアンプ"));
    let f = open("CE_100u_16V");
    assert_eq!(f.ptype, Some(PartType::Capacitor));
    assert!(f.pas_polar);
    assert_eq!(open("1N4148").ptype, Some(PartType::Diode));
    assert_eq!(open("2N7000").ptype, Some(PartType::Transistor));
}

/// Every preset gives a part with no errors once it has a name, and the form names that preset back.
#[test]
fn every_preset_starts_from_a_valid_part_and_is_named_back() {
    for p in kind::PRESETS {
        let mut f = PartForm::default();
        f.apply_preset(p.id);
        assert_eq!(f.preset_now(), Some(p.id));
        f.name = format!("{}X", f.name);
        let d = f.to_def().unwrap_or_else(|e| panic!("{}: {e}", p.id));
        assert!(!d.has_errors(), "{}: {:?}", p.id, d.validate().iter().map(|i| &i.message).collect::<Vec<_>>());
    }
}

/// Each row of "作る部品" names a preset and a template that exist, starts a part without errors and is the row the
/// form then stands on, with its template open.
#[test]
fn every_row_of_the_part_list_starts_a_valid_part() {
    let mut ids = std::collections::HashSet::new();
    for r in kind::ROWS {
        assert!(ids.insert(r.id), "{}: twice", r.id);
        assert!(kind::PRESETS.iter().any(|p| p.id == r.preset), "{}: no preset {}", r.id, r.preset);
        assert!(r.template.is_empty() || !tabs::template_tip(r.template).is_empty(), "{}: no template {}", r.id, r.template);
        let mut f = PartForm::default();
        f.start_row(r.id);
        assert_eq!(f.row_now().map(|n| n.id), Some(r.id));
        assert_eq!(f.preset_now(), Some(r.preset));
        assert_eq!(f.quick, Some(r.template));
        f.name = format!("{}X", f.name);
        let d = f.to_def().unwrap_or_else(|e| panic!("{}: {e}", r.id));
        assert!(!d.has_errors(), "{}: {:?}", r.id, d.validate().iter().map(|i| &i.message).collect::<Vec<_>>());
    }
    // every preset can be reached from the list
    for p in kind::PRESETS {
        assert!(kind::ROWS.iter().any(|r| r.preset == p.id), "{}: in no row", p.id);
    }
}
