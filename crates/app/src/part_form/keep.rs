//! A part half made is kept (候補 Q25): what is in the form goes to a file of its own a few seconds after a change and when the
//! window is closed, and the list under the part buttons opens it again. The files are JSON in `%APPDATA%\circuitCad\part-drafts`
//! (next to the part library), one a part, removed when the part is saved into the library; `recent.json` there holds the names
//! of the parts saved last.
//!
//! The form is written field by field (`keep_fields!`): it also holds what is no use later (an open PDF, messages, results
//! that a button makes again). The test `every_typed_field_is_kept` reads the struct's source, so a new box cannot be forgotten.

use super::origin::{Field, Origin};
use super::{PartForm, padedit};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The values of a struct to a JSON object and back; what a file does not have (or has in another form) stays as it is.
trait Keep {
    fn put(&self) -> Value;
    fn take(&mut self, v: &Value);
}

macro_rules! keep_fields {
    ($t:ty: $($f:ident)*) => {
        impl Keep for $t {
            fn put(&self) -> Value {
                let mut m = Map::new();
                $(m.insert(stringify!($f).into(), serde_json::to_value(&self.$f).unwrap_or(Value::Null));)*
                Value::Object(m)
            }
            fn take(&mut self, v: &Value) {
                $(if let Some(x) = v.get(stringify!($f)).and_then(|x| serde_json::from_value(x.clone()).ok()) {
                    self.$f = x;
                })*
            }
        }
        #[cfg(test)]
        impl Names for $t {
            const NAMES: &'static [&'static str] = &[$(stringify!($f)),*];
        }
    };
}

/// The names of the kept fields, for the test.
#[cfg(test)]
trait Names {
    const NAMES: &'static [&'static str];
}

keep_fields!(PartForm:
    name category prefix value description datasheet pins_text pkg pitch row span len width pad_d drill tht
    quad_side span_y row2_smd row2_along grid_cols grid_rows grid_gap apart_by
    thermal_on thermal_pin thermal_w thermal_h
    body_on body_circle body_w body_h body_x body_y body_mark body_pin body_color_code body_fit height extras fp_preset glyph
    tab ptype pas_polar type_base land_unverified keep_package copy_of orig
    pas_kind pas_value pas_esr pas_z100k pas_esl pas_dcr pas_cp pas_srf pas_q pas_bias pas_table pas_tc1 pas_tc2 pas_tctable
    pas_isat pas_ldrop pas_sattable pas_sat_curve
    companions_vout companions_vin companions_iout companions_fsw companions_text
    dio_points dio_vrrm dio_ir dio_cj dio_cj_vr dio_trr dio_trr_if dio_trr_ir dio_is dio_n dio_rs dio_caps
    thru_lead thru_len thru_dia thru_pitch thru_radial
    sim sim_element sim_name sim_text sim_pins sim_units sim_limits sim_origin tpl
    rt_v rt_i rt_p rt_t rt_derate rt_jc rt_ja rt_load rt_zth_points rt_zth rt_soa rt_rows rt_ripple rt_ripple_f rt_ripple_table
    rt_life_h rt_life_t rt_kind
    model3d step_base step_file step_src_base model3d_src step_rot step_center step_drop
    sym_art silk model_sheet);
keep_fields!(super::mosfet::MosInput: vth vth_id rds ciss crss gfs hot);
keep_fields!(super::bjt::BjtInput: hfe hfe_vce vbe_on on_vce vbe_sat vce_sat cobo cibo ft ft_typ vaf fit_nf);
keep_fields!(super::linear::OpampInput: aol gbw sr vos vos_max vos_drift ib ib_max iq iq_min iq_max rin hu hl isc en noise_lf noise_lf_from ro pm meas_vs meas_vs_hi);
keep_fields!(super::linear::RegulatorInput: adjustable vout vrange vin0 line load vdo0 rdo iq iadj iadj_max min_load ilim temp rr rr_f rr_curve rr_vout noise);
keep_fields!(super::darlington::DarlingtonInput: r1 r2 area hfe hfe_vce vbe_on on_vce vbe_sat vce_sat sat_ratio cib cob ft vaf);
keep_fields!(super::opto::OptoInput: led led_typ led_cap led_vr output ctr_curve ctr_min ctr_max vce_sat sat_if sat_ic fc);
keep_fields!(super::opto::PhotodiodeInput: sensitivity light isc voc voc_tc n rs dark_v dark_i bv ibv cap);
keep_fields!(super::logic::LogicInput: inputs outputs delay_ns);
keep_fields!(super::simple_kinds::NtcInput: r25 b b_range table dissipation);
keep_fields!(super::simple_kinds::RelayInput: coil_v coil_r operate_v release_v contact_r operate_t release_t coil_l make_only);
keep_fields!(super::simple_kinds::CrystalInput: f esr c0 c1 cl);
keep_fields!(super::simple_kinds::TvsInput: vrwm ir vbr it vc ipp cj bidirectional);
keep_fields!(super::simple_kinds::ZenerInput: vz izt zzt zzk izk vf i_f ir vr cj zzt_typ);
keep_fields!(super::simple_kinds::ComparatorInput: vos vos_max ib ib_max avd t_od od t_ttl vpull rpull vth_out vol vol_at isink ioh iq iq_max vicr_head);
keep_fields!(super::emi_form::EmiInput: choke rdc i85 i125 z100 tol curve dm_curve dm_ref sections dm_sections between_lines);
keep_fields!(super::refldo::ReferenceInput: vout vrange vin0 line load iq iq_max dropout isc psrr noise noise_lf noise_lf_from nr temp_pin temp from_figures temp_from);
keep_fields!(super::refldo::SetLdoInput: iset iset_range vos_range vin0 line load dropout vin_min iq ilim en ilim_pin pg psrr noise iset_noise iset_temp iset_temp_from iq_temp iq_temp_from from_figures);
keep_fields!(super::buck_form::BuckInput: vref vref_range iq uvlo en rds ilim ipeak_min iss tss rt open short tmin ovp loop_point internal from_figures);

/// The easy-make boxes by the name of their field.
macro_rules! boxes {
    ($form:ident, $each:ident) => {
        $each!($form: mos bjt opamp reg darl opto pd logic ntc relay xtal tvs zener cmp emi vref setldo buck)
    };
}

/// The sub-kinds of a capacitor, resistor or coil (`PartForm::ptype_sub`).
const SUBS: &[&str] = &["ceramic", "electrolytic", "tantalum", "film", "chip", "leaded"];

impl PartForm {
    /// What is in the form, as JSON.
    pub fn to_kept(&self) -> Value {
        let mut v = self.put();
        macro_rules! put_boxes {
            ($f:ident: $($b:ident)*) => { json!({ $(stringify!($b): $f.$b.put()),* }) };
        }
        let form = self;
        v["boxes"] = boxes!(form, put_boxes);
        v["ptype_sub"] = json!(self.ptype_sub);
        v["row_id"] = json!(self.row_id);
        v["quick"] = json!(self.quick);
        v["rt_added"] = json!(self.rt_added);
        v["rt_removed"] = json!(self.rt_removed);
        v["origins"] = self.origins.iter().map(|(f, value, o)| json!([f.key(), value, o])).collect();
        v["pdf"] = json!(self.sheet.path());
        if let Some(e) = &self.pad_edit {
            v["pad_edit"] = json!({ "pads": e.pads, "holes": e.holes, "silk": e.silk });
        }
        v
    }

    /// The form as it was kept. The PDF is opened again when it is still where it was (its window stays shut).
    pub fn from_kept(v: &Value) -> PartForm {
        let mut f = PartForm::default();
        f.take(v);
        macro_rules! take_boxes {
            ($f:ident: $($b:ident)*) => { $(if let Some(b) = v["boxes"].get(stringify!($b)) { $f.$b.take(b); })* };
        }
        boxes!(f, take_boxes);
        let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
        f.ptype_sub = SUBS.iter().find(|s| **s == text("ptype_sub")).copied().unwrap_or("");
        f.row_id = super::kind::ROWS.iter().map(|r| r.id).find(|id| *id == text("row_id"));
        f.quick = v["quick"].as_str().map(|q| super::tabs::template_id(q).unwrap_or(""));
        let items = |k: &str| -> Vec<&'static str> {
            let names: Vec<&str> = v[k].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
            super::ratings::ITEMS.iter().map(|i| i.id).filter(|id| names.contains(id)).collect()
        };
        (f.rt_added, f.rt_removed) = (items("rt_added"), items("rt_removed"));
        for o in v["origins"].as_array().into_iter().flatten() {
            if let (Some(field), Some(value), Ok(origin)) = (o[0].as_str().and_then(Field::from_key), o[1].as_str(), serde_json::from_value::<Origin>(o[2].clone())) {
                f.origins.push((field, value.to_string(), origin));
            }
        }
        if let Some(e) = v.get("pad_edit") {
            let list = |k: &str| e[k].clone();
            if let (Ok(pads), Ok(holes), Ok(silk)) = (serde_json::from_value(list("pads")), serde_json::from_value(list("holes")), serde_json::from_value(list("silk"))) {
                f.pad_edit = padedit::PadEdit::from_package(&pcb_core::package::PackageSpec::Explicit { pads, holes }, "").ok().map(|mut p| {
                    p.silk = silk;
                    p
                });
            }
        }
        if let Some(p) = v["pdf"].as_str().map(PathBuf::from).filter(|p| p.is_file()) {
            f.sheet.load(&p);
            f.sheet.shut();
        }
        f
    }
}

/// A part half made, in the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub id: String,
    pub name: String,
    /// Seconds since 1970.
    pub saved_at: u64,
}

/// How long the form rests before a change is written.
const EVERY: Duration = Duration::from_secs(3);
/// The frames a form takes to settle (its first ones fill in what follows from its kind): only after them is a change a person's.
const SETTLE: u8 = 3;
const RECENT_FILE: &str = "recent.json";
const RECENT_MAX: usize = 8;

/// The drafts' folder and the draft of the form that is open.
#[derive(Default)]
pub struct Keeper {
    /// None: nothing is written (tests, a launch that only takes a picture).
    dir: Option<PathBuf>,
    pub drafts: Vec<Draft>,
    /// The parts saved from the form, the last one first.
    pub recent: Vec<String>,
    current: Option<String>,
    /// The form as it was opened, and as it was written last (without what only says where the person is in it).
    start: Value,
    written: Value,
    frames: u8,
    at: Option<Instant>,
    /// The draft whose × was pressed once: the next press removes it.
    pub asked: Option<String>,
    pub error: Option<String>,
}

/// The kept form without what changes by looking round in it.
fn essence(mut v: Value) -> Value {
    if let Some(m) = v.as_object_mut() {
        for k in ["tab", "type_base", "rt_kind", "saved_at"] {
            m.remove(k);
        }
    }
    v
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    // written beside and renamed, so a crash in the middle cannot leave half a file in place of a good one
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path)).map_err(|e| e.to_string())
}

impl Keeper {
    /// Keeps the drafts in `dir` from now on, and lists the ones there.
    pub fn use_dir(&mut self, dir: PathBuf) {
        self.drafts = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let id = e.file_name().to_str()?.strip_suffix(".draft.json")?.to_string();
                let v: Value = serde_json::from_str(&std::fs::read_to_string(e.path()).ok()?).ok()?;
                Some(Draft { id, name: v["name"].as_str().unwrap_or("").to_string(), saved_at: v["saved_at"].as_u64().unwrap_or(0) })
            })
            .collect();
        self.sort();
        self.recent = std::fs::read_to_string(dir.join(RECENT_FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        self.dir = Some(dir);
    }

    fn sort(&mut self) {
        self.drafts.sort_by(|a, b| b.saved_at.cmp(&a.saved_at).then(b.id.cmp(&a.id)));
    }

    fn file(&self, id: &str) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(format!("{id}.draft.json")))
    }

    /// Looks at the open form: writes it when it changed and has rested (`now`: at once, before it goes away).
    pub fn tick(&mut self, form: &PartForm, now: bool) {
        if self.dir.is_none() {
            return;
        }
        if self.frames < SETTLE {
            self.frames += 1;
            self.start = essence(form.to_kept());
            self.at = Some(Instant::now());
            return;
        }
        if !now && self.at.is_some_and(|t| t.elapsed() < EVERY) {
            return;
        }
        self.at = Some(Instant::now());
        let mut v = form.to_kept();
        let what = essence(v.clone());
        if what == self.written || (self.current.is_none() && what == self.start) {
            return;
        }
        let saved_at = crate::autosave::now_secs();
        v["saved_at"] = json!(saved_at);
        let id = self.current.clone().unwrap_or_else(|| {
            let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
            format!("{ms}-{}", std::process::id())
        });
        let Some(path) = self.file(&id) else { return };
        let done = path.parent().map_or(Ok(()), |d| std::fs::create_dir_all(d).map_err(|e| e.to_string())).and_then(|()| write(&path, &v.to_string()));
        self.error = done.err();
        if self.error.is_some() {
            return;
        }
        self.written = what;
        self.drafts.retain(|d| d.id != id);
        self.drafts.push(Draft { id: id.clone(), name: form.name.trim().to_string(), saved_at });
        self.sort();
        self.current = Some(id);
    }

    /// The form goes away unsaved: what is in it is written, and the name to tell the person comes back when there is a draft.
    pub fn put_away(&mut self, form: &PartForm) -> Option<String> {
        self.tick(form, true);
        let kept = self.current.is_some().then(|| form.name.trim().to_string());
        self.forget();
        kept
    }

    fn forget(&mut self) {
        (self.current, self.start, self.written, self.frames, self.at) = (None, Value::Null, Value::Null, 0, None);
    }

    /// The form's part went into the library: its draft is no longer needed.
    pub fn saved(&mut self, name: &str) {
        if let Some(id) = self.current.take() {
            self.remove(&id);
        }
        self.forget();
        self.recent.retain(|n| n != name);
        self.recent.insert(0, name.to_string());
        self.recent.truncate(RECENT_MAX);
        if let Some(d) = &self.dir {
            let _ = std::fs::create_dir_all(d);
            self.error = write(&d.join(RECENT_FILE), &json!(self.recent).to_string()).err();
        }
    }

    pub fn remove(&mut self, id: &str) {
        if let Some(f) = self.file(id) {
            let _ = std::fs::remove_file(f);
        }
        self.drafts.retain(|d| d.id != id);
        self.asked = None;
    }

    /// Opens a draft again; from now on the form is written back to it.
    pub fn resume(&mut self, id: &str) -> Result<PartForm, String> {
        let path = self.file(id).ok_or("作りかけの置き場所がありません")?;
        let v: Value = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))?;
        let form = PartForm::from_kept(&v);
        self.forget();
        self.current = Some(id.to_string());
        self.written = essence(form.to_kept());
        self.frames = SETTLE;
        Ok(form)
    }
}

#[cfg(test)]
mod tests {
    use super::super::datasheet_view::Target;
    use super::super::{PartType, PkgKind, SimChoice};
    use super::*;
    use eframe::egui;

    /// The names of the String, f64, bool and usize fields of `struct name` in its source.
    fn typed_fields(source: &str, name: &str) -> Vec<String> {
        let source = source.replace("\r\n", "\n");
        let from = source.find(&format!("pub struct {name} {{")).unwrap();
        let body = &source[from..from + source[from..].find("\n}").unwrap()];
        body.lines()
            .filter_map(|l| l.trim().strip_prefix("pub ")?.strip_suffix(',')?.split_once(": "))
            .filter(|(_, t)| ["String", "f64", "bool", "usize"].contains(t))
            .map(|(n, _)| n.to_string())
            .collect()
    }

    fn check<T: Names>(source: &str, name: &str, not_kept: &[&str]) {
        let missing: Vec<String> = typed_fields(source, name).into_iter().filter(|f| !T::NAMES.contains(&f.as_str()) && !not_kept.contains(&f.as_str())).collect();
        assert!(missing.is_empty(), "{name}: not in keep_fields!: {missing:?}");
    }

    #[test]
    fn every_typed_field_is_kept() {
        check::<PartForm>(include_str!("mod.rs"), "PartForm", &["step_msg", "tpl_message", "sc_starter"]);
        check::<super::super::mosfet::MosInput>(include_str!("mosfet.rs"), "MosInput", &[]);
        check::<super::super::bjt::BjtInput>(include_str!("bjt.rs"), "BjtInput", &[]);
        check::<super::super::linear::OpampInput>(include_str!("linear.rs"), "OpampInput", &[]);
        check::<super::super::linear::RegulatorInput>(include_str!("linear.rs"), "RegulatorInput", &[]);
        check::<super::super::darlington::DarlingtonInput>(include_str!("darlington.rs"), "DarlingtonInput", &[]);
        check::<super::super::opto::OptoInput>(include_str!("opto.rs"), "OptoInput", &[]);
        check::<super::super::opto::PhotodiodeInput>(include_str!("opto.rs"), "PhotodiodeInput", &[]);
        check::<super::super::logic::LogicInput>(include_str!("logic.rs"), "LogicInput", &["message"]);
        let simple = include_str!("simple_kinds.rs");
        check::<super::super::simple_kinds::NtcInput>(simple, "NtcInput", &[]);
        check::<super::super::simple_kinds::RelayInput>(simple, "RelayInput", &[]);
        check::<super::super::simple_kinds::CrystalInput>(simple, "CrystalInput", &[]);
        check::<super::super::simple_kinds::TvsInput>(simple, "TvsInput", &[]);
        check::<super::super::simple_kinds::ZenerInput>(simple, "ZenerInput", &[]);
        check::<super::super::simple_kinds::ComparatorInput>(simple, "ComparatorInput", &[]);
        check::<super::super::emi_form::EmiInput>(include_str!("emi_form.rs"), "EmiInput", &[]);
        check::<super::super::refldo::ReferenceInput>(include_str!("refldo.rs"), "ReferenceInput", &[]);
        check::<super::super::refldo::SetLdoInput>(include_str!("refldo.rs"), "SetLdoInput", &[]);
        check::<super::super::buck_form::BuckInput>(include_str!("buck_form.rs"), "BuckInput", &[]);
    }

    fn half_made() -> PartForm {
        let mut f = PartForm::for_type("zener");
        f.name = "HALF1".into();
        f.set_pkg(PkgKind::Grid);
        f.example_package("bga");
        f.rt_v = "40".into();
        f.set_origin(Field::Of(Target::MaxV), Origin::Pdf(4, "VRRM".into()));
        f.by_hand(Field::Rating("max_t"));
        f.zener.vz = "5.1".into();
        f.opamp.gbw = "1e6".into();
        f.sim = SimChoice::Subckt;
        f.sim_text = ".subckt HALF1 a b\nR1 a b 1k\n.ends".into();
        f.rt_add("load");
        f
    }

    #[test]
    fn a_form_comes_back_as_it_was() {
        let f = half_made();
        let g = PartForm::from_kept(&f.to_kept());
        assert_eq!(g.to_kept(), f.to_kept());
        assert!(g.name == "HALF1" && g.pkg == PkgKind::Grid && g.ptype == Some(PartType::Diode) && g.zener.vz == "5.1" && g.opamp.gbw == "1e6");
        assert_eq!(g.origin_of(Field::Of(Target::MaxV)), Some(&Origin::Pdf(4, "VRRM".into())));
        assert_eq!(serde_json::to_value(g.to_def().unwrap()).unwrap(), serde_json::to_value(f.to_def().unwrap()).unwrap());
        // the pads being edited on the picture too
        let mut p = f;
        p.start_pad_edit();
        p.pad_edit.as_mut().unwrap().pads[0].x += 0.25;
        let q = PartForm::from_kept(&p.to_kept());
        assert_eq!(q.pad_edit.as_ref().unwrap().pads, p.pad_edit.as_ref().unwrap().pads);
    }

    #[test]
    fn a_library_part_is_still_that_part() {
        let d = crate::schematic::SchEditor::default().library.iter().cloned().find(|d| d.name.starts_with("NE555")).unwrap();
        let f = PartForm::from_def(&d);
        let g = PartForm::from_kept(&f.to_kept());
        assert_eq!(g.editing(), Some(d.name.as_str()));
        assert_eq!(serde_json::to_value(g.to_def().unwrap()).unwrap(), serde_json::to_value(f.to_def().unwrap()).unwrap());
    }

    fn settle(k: &mut Keeper, f: &PartForm) {
        for _ in 0..SETTLE {
            k.tick(f, true);
        }
    }

    #[test]
    fn a_draft_from_the_first_change_to_the_library() {
        let dir = std::env::temp_dir().join(format!("ccad-drafts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut k = Keeper::default();
        k.use_dir(dir.clone());
        // a form opened and closed again leaves nothing, whatever tab was looked at
        let mut f = PartForm::default();
        settle(&mut k, &f);
        f.show_tab("package");
        assert_eq!(k.put_away(&f), None);
        assert!(k.drafts.is_empty() && !dir.exists());
        // a change is written once it has rested, or when the form goes away
        settle(&mut k, &f);
        f.name = "HALF1".into();
        k.tick(&f, false);
        assert!(k.drafts.is_empty(), "not at once");
        assert_eq!(k.put_away(&f), Some("HALF1".into()));
        // another run finds it, goes on with it in the same file
        let mut k = Keeper::default();
        k.use_dir(dir.clone());
        assert_eq!(k.drafts.len(), 1);
        let id = k.drafts[0].id.clone();
        let mut g = k.resume(&id).unwrap();
        assert_eq!(g.name, "HALF1");
        g.pitch = 0.65;
        k.tick(&g, true);
        assert_eq!((k.drafts.len(), k.drafts[0].id == id), (1, true));
        // saved into the library: the draft goes, the name stays in the list of the last ones
        k.saved("HALF1");
        assert!(k.drafts.is_empty() && k.recent == ["HALF1"]);
        let mut k = Keeper::default();
        k.use_dir(dir.clone());
        assert!(k.drafts.is_empty() && k.recent == ["HALF1"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Looking round in a form (every tab, for each kind of part and for an opened one) changes nothing of it: no draft.
    #[test]
    fn looking_round_leaves_no_draft() {
        let dir = std::env::temp_dir().join(format!("ccad-drafts-look-{}", std::process::id()));
        let library = crate::schematic::SchEditor::default().library.clone();
        let mut forms: Vec<(String, PartForm)> = ["", "ic", "npn", "zener", "electrolytic", "r_chip", "l_lead", "conn2", "opamp", "ntc"].iter().map(|k| (k.to_string(), PartForm::for_type(k))).collect();
        for n in ["NE555", "2N3904", "AMS1117"] {
            let d = library.iter().find(|d| d.name.starts_with(n)).unwrap();
            forms.push((format!("{n} opened"), PartForm::from_def(d)));
            forms.push((format!("{n} as a base"), PartForm::based_on(d)));
        }
        let ctx = egui::Context::default();
        for (what, mut f) in forms {
            let mut k = Keeper::default();
            k.use_dir(dir.clone());
            for tab in ["basic", "basic", "basic", "sim", "pins", "package", "basic"] {
                f.show_tab(tab);
                let mut out = ctx.run_ui(Default::default(), |ui| {
                    f.ui(ui, &library);
                });
                out.textures_delta.clear();
                k.tick(&f, true);
            }
            if k.put_away(&f).is_some() {
                let (a, b) = (essence(PartForm::for_type(&what).to_kept()), essence(f.to_kept()));
                let changed: Vec<String> = a.as_object().unwrap().iter().filter(|(n, v)| b[n.as_str()] != **v).map(|(n, v)| format!("{n}: {v} -> {}", b[n.as_str()])).collect();
                panic!("{what}: {changed:?}");
            }
        }
    }

    #[test]
    fn nothing_is_written_without_a_folder() {
        let mut k = Keeper::default();
        let f = half_made();
        settle(&mut k, &PartForm::default());
        assert_eq!(k.put_away(&f), None);
        assert!(k.drafts.is_empty());
    }
}
