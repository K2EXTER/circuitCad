//! Editing a part that is already in the library: a `PartDef` read back into the form.

use super::*;

/// A number the form's fields read back with `sim_core::parse_value`.
fn num(v: f64) -> String {
    format!("{v}")
}

fn side_word(s: PinSide) -> &'static str {
    match s {
        PinSide::Left => "left",
        PinSide::Right => "right",
        PinSide::Top => "top",
        PinSide::Bottom => "bottom",
    }
}

impl PartForm {
    /// A form holding `def`, to change it and save it again. Saving under the same name replaces the part;
    /// a new name adds a copy. What the form has no field for (shop numbers, pin trading rules, simulation
    /// parameters, a pad list written by hand) is kept from `def` when the form is turned back into a part.
    pub fn from_def(def: &PartDef) -> Self {
        let mut f = PartForm {
            name: def.name.clone(),
            category: def.category.clone(),
            prefix: def.prefix.clone(),
            value: def.value.clone().unwrap_or_default(),
            description: def.description.clone(),
            datasheet: def.datasheet.clone(),
            glyph: def.glyph.clone(),
            height: def.height.unwrap_or(0.0),
            land_unverified: def.land_unverified,
            model3d: def.model3d.clone(),
            model3d_src: def.model3d_src.clone(),
            step_src_base: def.model3d_src.clone(),
            orig: Some(def.clone()),
            ..PartForm::default()
        };
        // the saved 3D shape is the base the buttons turn and place again (without it, turning would clear the shape)
        if def.model3d.is_some() {
            f.step_base = def.model3d.clone();
            f.step_file = "保存済みの3Dの形".into();
        }
        f.pins_text = def
            .pins
            .iter()
            .map(|p| {
                let l = match p.side {
                    Some(s) => format!("{} {} {}", p.number, p.name, side_word(s)),
                    None => format!("{} {}", p.number, p.name),
                };
                let l = if p.gap > 0 { format!("{l} gap={}", p.gap) } else { l };
                let l = if p.sim_only { format!("{l} sim") } else { l };
                let l = if p.unit > 0 { format!("{l} unit={}", sch_core::CustomSymbol::unit_letter(p.unit)) } else { l };
                match p.kind {
                    Some(k) => format!("{l} kind={}", k.word()),
                    None => l,
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        f.companions_text = PartForm::companions_text_of(&def.companions, &def.pins);
        f.sym_art = def.symbol_art.clone().unwrap_or_default();
        f.model_sheet = def.model_sheet.clone();
        f.silk = def.silk.clone();
        match &def.package {
            PackageSpec::Chip2 { pitch, pad_len, pad_width } => {
                (f.pkg, f.pitch, f.len, f.width) = (PkgKind::Chip2, *pitch, *pad_len, *pad_width);
            }
            PackageSpec::Dual { pitch, row_spacing, pad_len, pad_width, drill, .. } => {
                (f.pkg, f.pitch, f.row, f.len, f.width) = (PkgKind::Dual, *pitch, *row_spacing, *pad_len, *pad_width);
                f.tht = drill.is_some();
                f.drill = drill.unwrap_or(f.drill);
            }
            PackageSpec::Quad { pitch, span, pad_len, pad_width, .. } => {
                (f.pkg, f.pitch, f.span, f.len, f.width) = (PkgKind::Quad, *pitch, *span, *pad_len, *pad_width);
            }
            PackageSpec::SingleRow { pitch, pad_d, drill, .. } => {
                (f.pkg, f.pitch, f.pad_d, f.drill) = (PkgKind::Row, *pitch, *pad_d, *drill);
            }
            PackageSpec::DoubleRow { pitch, row_spacing, pad_d, drill, .. } => {
                (f.pkg, f.pitch, f.row, f.pad_d, f.drill) = (PkgKind::Row2, *pitch, *row_spacing, *pad_d, *drill);
            }
            PackageSpec::Explicit { .. } => f.keep_package = true,
        }
        if let Some(b) = &def.body {
            f.body_on = true;
            f.body_circle = b.shape == "circle";
            (f.body_w, f.body_h, f.body_x, f.body_y, f.body_mark, f.body_pin) = (b.w, b.h, b.x, b.y, b.mark, b.mark_pin.clone());
            f.body_color_code = b.color_code.clone();
        }
        if let Some(m) = &def.sim {
            f.sim = if m.kind == SimKind::Model { SimChoice::Model } else { SimChoice::Subckt };
            f.sim_element = m.element.clone();
            f.sim_name = m.name.clone();
            f.sim_text = m.text.clone();
            f.sim_pins = m.pins.join(" ");
            f.sim_units = m.units.clone();
            f.sim_limits = m.limits.join("\n");
            f.sim_origin = m.origin.clone().map(|o| (o, m.text.clone()));
        }
        if let Some(r) = &def.ratings {
            f.rt_v = r.v_max.map(num).unwrap_or_default();
            f.rt_i = r.i_max.map(num).unwrap_or_default();
            f.rt_p = r.p_max.map(num).unwrap_or_default();
            f.rt_t = r.t_max.map(num).unwrap_or_default();
            f.rt_derate = r.derate_from.map(num).unwrap_or_default();
            f.rt_jc = r.theta_jc.map(num).unwrap_or_default();
            f.rt_ja = r.theta_ja.map(num).unwrap_or_default();
            f.rt_load = r.load_pf.map(num).unwrap_or_default();
            f.rt_zth = r.zth.iter().map(|[rr, tau]| format!("{} {}", num(*rr), num(*tau))).collect::<Vec<_>>().join("\n");
            f.rt_soa = r.soa.iter().flat_map(|s| &s.curves).map(|c| format!("{}  {}", if c.t == 0.0 { "DC".into() } else { num(c.t) }, c.points.iter().map(|[v, i]| format!("{} {}", num(*v), num(*i))).collect::<Vec<_>>().join("  "))).collect::<Vec<_>>().join("\n");
            f.rt_rows = r.rows.iter().map(|row| format!("{} | {} | {}", row.name, row.value, row.condition)).collect::<Vec<_>>().join("\n");
            if let Some(rp) = &r.ripple {
                f.rt_ripple = num(rp.i_rms);
                f.rt_ripple_f = num(rp.freq_hz);
                f.rt_ripple_table = rp.coeffs.iter().map(|(hz, m)| format!("{} {}", num(*hz), num(*m))).collect::<Vec<_>>().join("\n");
            }
            if let Some(l) = &r.life {
                f.rt_life_h = num(l.hours);
                f.rt_life_t = num(l.temp_c);
            }
        }
        f.kind_from_part();
        f.all_origins(super::origin::Origin::Opened);
        f
    }

    /// The symbol's shape as the form's choices see it: the one chosen, else (a part opened with the automatic shape)
    /// the one its name and pins give, so that an LM358 is an op-amp here too.
    pub(super) fn glyph_now(&self) -> String {
        match &self.orig {
            Some(o) if self.glyph.is_empty() => o.symbol().inferred_glyph().to_string(),
            _ => self.glyph.clone(),
        }
    }

    /// The kind of an opened part, from its symbol and the letter of its number: the form then offers that kind's
    /// easy-make box and list of ratings (it showed a diode's list for an op-amp). Nothing of the part changes.
    fn kind_from_part(&mut self) {
        let g = self.glyph_now();
        let by_prefix = match self.prefix.trim().to_ascii_uppercase().as_str() {
            "U" | "IC" => Some(PartType::Ic),
            "Q" => Some(PartType::Transistor),
            "D" => Some(PartType::Diode),
            "C" => Some(PartType::Capacitor),
            "R" => Some(PartType::Resistor),
            "L" => Some(PartType::Inductor),
            "J" | "P" | "CN" => Some(PartType::Connector),
            _ => None,
        };
        self.ptype = match g.as_str() {
            "npn" | "pnp" | "nmos" | "pmos" => Some(PartType::Transistor),
            "diode" | "zener" | "schottky" | "led" | "tvs" | "tvs_bi" | "photodiode" => Some(PartType::Diode),
            "capacitor" | "electrolytic" => Some(PartType::Capacitor),
            "resistor" => Some(PartType::Resistor),
            "inductor" => Some(PartType::Inductor),
            _ => by_prefix,
        };
        match self.ptype {
            Some(PartType::Capacitor) => {
                self.pas_kind = PassiveKind::Capacitor;
                self.pas_polar = g == "electrolytic";
            }
            Some(PartType::Resistor) => self.pas_kind = PassiveKind::Resistor,
            Some(PartType::Inductor) => self.pas_kind = PassiveKind::Inductor,
            Some(PartType::Ic) => {
                let head = match g.as_str() {
                    "opamp" | "comparator" => "オペアンプ",
                    "regulator" | "shunt_reg" => "レギュレータ",
                    _ => "そのほか",
                };
                self.rt_kind = CHECKLISTS.iter().position(|c| c.0.starts_with(head)).unwrap_or(0);
            }
            _ => {}
        }
    }

    /// The part this form was opened from (None = a new part).
    pub fn editing(&self) -> Option<&str> {
        self.orig.as_ref().filter(|_| self.copy_of.is_none()).map(|d| d.name.as_str())
    }

    /// The number of pads the opened part's package has, while the pin table still lists the same pins in
    /// the same kind of package (a part may have more pads than listed pins, e.g. the unused pins of a gate IC).
    pub(super) fn orig_pad_count(&self, pins: &[PinDef]) -> Option<usize> {
        let o = self.orig.as_ref()?;
        let same_pins = pins.len() == o.pins.len() && pins.iter().zip(&o.pins).all(|(a, b)| a.number == b.number);
        let (kind, n) = match &o.package {
            PackageSpec::Dual { pins, .. } => (PkgKind::Dual, *pins),
            PackageSpec::Quad { pins, .. } => (PkgKind::Quad, *pins),
            PackageSpec::SingleRow { pins, .. } => (PkgKind::Row, *pins),
            PackageSpec::DoubleRow { pins, .. } => (PkgKind::Row2, *pins),
            _ => return None,
        };
        (same_pins && kind == self.pkg && self.thermal_pin.trim().is_empty() && self.extras.trim().is_empty()).then_some(n)
    }

    /// Carries over what the form cannot show, so that editing a part does not drop it.
    pub(super) fn keep_hidden(&self, def: &mut PartDef) {
        let Some(o) = &self.orig else { return };
        def.shops = o.shops.clone();
        def.swap = o.swap.clone();
        def.programming = o.programming.clone();
        if def.footprint_name.is_none() {
            def.footprint_name = o.footprint_name.clone();
        }
        if let (Some(m), Some(om)) = (def.sim.as_mut(), o.sim.as_ref()) {
            m.params = om.params.clone();
        }
    }
}
