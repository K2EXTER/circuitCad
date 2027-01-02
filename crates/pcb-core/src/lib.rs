//! PCB data model and manufacturing-file export (Gerber RS-274X / Excellon).
//! All lengths are millimetres.

// `!(x > 0.0)` is deliberate: it is also true for NaN, which `x <= 0.0` is not.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

pub mod advice;
pub mod align;
pub mod assembly;
pub mod assembly_sheet;
pub mod autoplace;
pub mod autoroute;
pub mod body;
pub mod body_clash;
mod connectors;
pub mod bridge;
pub mod changes;
pub mod case;
pub mod case_model;
pub mod case_shape;
pub mod trunk;
pub mod tline;
pub mod copper;
pub mod creepage;
pub mod current;
pub mod diffpair;
pub mod dimension;
pub mod diff;
pub mod drc;
pub mod dxf;
pub mod dxf_in;
pub mod excellon;
pub mod export;
pub mod fab;
pub mod fiducial;
pub mod fieldsolve;
pub mod footprints;
pub mod geom;
pub mod impedance;
pub mod keepout;
pub mod layerstack;
pub mod land;
pub mod irdrop;
pub mod labels;
pub mod panel;
pub mod silkart;
pub mod silkedit;
pub mod meander;
pub mod merge;
pub mod mesh;
pub mod mesh_build;
pub mod gerber;
pub mod groundpour;
pub mod heat_copper;
pub mod thermal;
pub mod thermal_emf;
pub mod case_heat;
pub mod gerber_view;
pub mod model;
pub mod model3d;
pub mod noisemap;
pub mod efield;
pub mod nudge;
pub mod breakout;
pub mod breakage;
pub mod orient;
pub mod renumber;
pub mod snippet;
pub mod netlist;
pub mod nettable;
pub mod outline;
pub mod padentry;
pub mod par;
pub mod paste;
pub mod picture;
pub mod quality;
pub mod pinlabels;
pub mod package;
pub mod polypad;
pub mod parts;
pub mod ratsnest;
pub(crate) mod replicas;
pub mod reroute;
pub mod shape;
pub mod shape_script;
pub mod shops;
pub mod requirements;
pub mod shove;
pub mod slot;
pub mod smooth;
pub mod step;
pub mod step_out;
pub mod step_layers;
pub mod stack;
pub mod mesh_io;
pub mod stitch;
pub mod swap;
pub mod strokefont;
pub mod print_check;
pub mod surfleak;
pub mod svg;
pub mod zonefill;

#[cfg(test)]
mod tests_autoroute;
#[cfg(test)]
mod tests_roundrect;
#[cfg(test)]
mod tests_polypad;
#[cfg(test)]
mod tests_layers;
#[cfg(test)]
mod tests_meander;
#[cfg(test)]
mod tests_merge;
#[cfg(test)]
mod tests_netclass;
#[cfg(test)]
mod tests_via;
#[cfg(test)]
mod tests_padentry;
#[cfg(test)]
mod tests_router;
#[cfg(test)]
mod tests_shove;
#[cfg(test)]
mod tests_smooth;
#[cfg(test)]
mod tests_breakage;
#[cfg(test)]
mod tests_diffpair;
#[cfg(test)]
mod tests_order;
#[cfg(test)]
mod tests_preview;
#[cfg(test)]
mod tests_bottom;
#[cfg(test)]
mod tests_zone;
#[cfg(test)]
mod tests_fab;
#[cfg(test)]
mod tests_label;
#[cfg(test)]
mod tests_holes;
#[cfg(test)]
mod tests_quality;

pub use model::*;
