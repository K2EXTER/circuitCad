//! Circuit simulation core (GUI independent): DC operating point so far.

// `!(x > 0.0)` is deliberate: it is also true for NaN, which `x <= 0.0` is not.
#![allow(clippy::neg_cmp_op_on_partial_ord)]
// Structs with many fields (calculation results, test fixtures) are filled by assigning after `Default::default()`; that reads better than one long initializer.
#![allow(clippy::field_reassign_with_default)]

mod ac;
pub mod misuse;
pub mod system;
pub mod model_meas;
use sch_core::zth;
mod chain;
mod circuit;
mod coverage;
mod dc;
mod dcsweep;
mod designcalc;
mod filterdesign;
mod diagnose;
mod expr;
mod fault;
mod impedance;
mod polezero;
mod rootlocus;
mod from_schematic;
mod par;
mod netcurrent;
mod loopgain;
mod measure;
mod montecarlo;
mod mcyield;
mod noise;
mod options;
mod paramsweep;
mod power;
mod ratings;
mod ripple;
mod heat_tran;
mod selfheat;
mod ambient;
pub mod adcread;
pub mod adcmeasure;
pub mod timelog;
pub mod battery;
pub mod budget;
pub mod supplynoise;
pub mod filterres;
pub mod antires;
pub mod asbuilt;
pub mod valuefit;
pub mod fra;
pub mod settle;
pub mod supplyplan;
pub mod soa;
pub mod inrush;
pub mod leakage;
pub mod tran_thermal;
pub mod tran_ratings;
pub mod tran_power;
pub mod meter;
pub mod audio;
pub mod sketch;
pub mod logic_level;
pub mod live_logic;
pub use ambient::{ambient_sweep, AmbientPoint, AmbientSweep, NetDrift, PartWorst};
mod spec;
mod spectrum;
mod spice_in;
mod spice_flat;
mod stepmetrics;
mod temperature;
#[cfg(test)]
pub(crate) mod tran;
mod worstcase;
mod poweron;
mod sensitivity;
mod psrr;
mod cmrr;
mod troubleshoot;
#[cfg(not(test))]
mod tran;
mod waveform;

pub use coverage::{model_coverage, ModelCoverage, PartNote};
pub use filterdesign::{design_filter, prototype_sections, FilterDesign, FilterFamily, FilterShape, FilterSpec, FilterTopology, OpampNets, Stage as FilterStage, StageKind, StagePart};
pub use ac::{ac_analysis, AcResult, AcSettings, AcSignal, AcSweep, C64};
pub use expr::Expr;
pub use loopgain::{loop_gain, nyquist_squeeze, stability_marks, BreakDirection, LoopGain, StabilityMarks};
pub use rootlocus::{root_locus, Branch, LocusSettings, LocusStep, RootLocus};
pub use troubleshoot::{diagnose as troubleshoot, hypotheses as fault_hypotheses, spread as reading_spread, Diagnosis, Hypothesis, NextPoint, Reading, Suspect};
pub use psrr::{psrr_summary, supply_sources, with_supply_ripple, PsrrSummary};
pub use cmrr::{cmrr, cmrr_input_sources, cmrr_spread, Cmrr, CmrrSettings, CmrrSpread, CMRR_CAP_DB};
pub use sensitivity::{sensitivity, SensPart, SensSettings, Sensitivity};
pub use worstcase::{worst_case, WcPart, WcSettings, WorstCase};
pub use poweron::{nice_up, power_on, runs_away_from_dc, steady_stats, PowerOn, Running as PowerOnRunning, PowerOnSettings, Reading as PowerOnReading, SupplyCurrent, LIMIT_FLOOR};
pub use impedance::{character as z_character, impedance_analysis, z_extrema, ImpedanceResult, ZExtremum};
pub use polezero::{pole_zero, transfer_function, PoleZero, Root, TransferFunction};
pub use circuit::{BjtModel, CellKind, CellSupply, Circuit, DiodeModel, Element, MosModel, SatCurve, SeqKind, SeqLevels, Spread, SwitchModel};
pub use dcsweep::{dc_sweep, inverter_metrics, DcSweepResult, DcSweepSettings, DcSweepSignal, InverterMetrics};
pub use options::{options, set_options, SimOptions};
pub use paramsweep::{param_sweep, sweep_values, with_number, ParamAnalysis, ParamCurve, ParamResult, ParamSettings, MAX_RUNS};
pub use designcalc::{boost_design, cooling_design, filter_design, filter_spec, mosfet_switch, opamp_gain, buck_design, battery_life, zener_regulator, divider, e24, fuse_design, heat_design, lc_filter, led_resistor, rc_filter, regulator, smoothing_cap, transistor_switch, CalcOut};
pub use chain::{chain_failure, failure_of as burn_failure, ChainEnd, ChainReport, ChainStep};
pub use par::{par_map, par_map_progress};
pub use fault::{faults_of, motor_inside, likelihood, Likelihood, TURN_SHORTS, assess_safety, Danger, FaultSafety, describe_fault, break_pin, break_part, simulate_broken, simulate_broken_with, simulate_broken_ac, simulate_broken_tran, Broken, applicable as fault_applicable, breakable, simulate_fault, simulate_fault_ac, simulate_fault_tran, with_fault, AcFaultReport, Fault, FaultReport, PartChange, TranFaultReport};
pub use diagnose::diagnose;
pub use ratings::{check_peak_temperatures, check_ratings, check_temperatures, meets, package_power_limit, requirement, stress, temperature_limit, LimitSource, RatingIssue, RatingLevel, Requirement, Stress, TempCheck, TempLimit};
pub use ripple::{ripple_reports, RippleReport, MAX_LIFE_HOURS, RIPPLE_HEATING_AT_RATED_C};
pub use netcurrent::{net_currents, net_currents_tran, part_currents, part_net_currents_tran, net_voltages_tran, NetStat, HEAT_WINDOW};
pub use dc::{dc_op, dc_op_from, last_convergence_trouble, DcResult, ElementResult, SimError};
pub use measure::{loop_margins, margins_of, stability_margins, LOOP_SIGNAL, wave_measure, Margins, WaveMeasure};
pub use montecarlo::{minus_3db, monte_carlo, McMeasure, McResult, McSettings, McStats, TranMetric};
pub use mcyield::{Culprit, YieldReport};
pub use noise::{band_rms, describe_source, integrate_psd, noise_analysis, PP_PER_RMS, source_element, NoiseContribution, NoiseKind, NoiseResult, NoiseSettings, SourceInfo};
pub use from_schematic::{from_schematic, from_schematic_with_nets, from_schematic_with_pin_fault, from_schematic_with_wiring, from_schematic_with_layout, ConvertError, PinFaultSpec, PinHow, WiringK, WiringR};
pub use spice_in::{add_model_instance, add_subckt_instance, decode_spice_text, ignored_model_params, parse_models};
pub use heat_tran::{heat_tran, network_from_matrix, nodes_with_matrix, thermal_nodes_from_schematic, HeatTran, HeatTranPart, ThermalLink, ThermalNode};
pub use zth::{fit_foster, zth_at};
pub use selfheat::{part_power, default_theta, heaters_from_schematic, own_theta, part_theta, self_heat, self_heat_coupled, is_board_wiring, heaters_with_matrix, board_heaters, BoardHeater, BOARD_HEATERS_MAX, split_theta, theta_jc, JC_GUESS_SHARE, HeatedPart, Heater, SelfHeat};
pub use temperature::{temp_sweep, T_NOM_C};
pub use tran::{auto_tstep, format_time, transient, transient_with, Signal, TranRun, TimingKind, TimingReport, TimingViolation, TranResult, TranSettings, TranWatch, STOPPED as TRAN_STOPPED};
pub use stepmetrics::{load_step, settling_times, step_metrics, LoadStep, Settling, StepMetrics};
pub use power::{efficiency, mean_power};
pub use spec::{compare_measured, compare_measured_in, compare_readings, split_readings, ReadingsCompare, evaluate as evaluate_spec, evaluate_worst as evaluate_worst_spec, in_range, measure as measure_spec, Agreement, Inputs as SpecInputs, MeasuredCompare, Spec, SpecEval, SpecKind};
pub use spectrum::{estimate_frequency, spectrum, stats, thd, Harmonic, Spectrum, Stats, Thd};
use sch_core::value;
pub use sch_core::value::{format_value, parse_part_value, parse_value};
pub use waveform::{parse_source, parse_source_full, Source, Waveform};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_555;
#[cfg(test)]
mod tests_ac;
#[cfg(test)]
mod tests_blinker;
#[cfg(test)]
mod tests_charger;
#[cfg(test)]
mod tests_tp5100;
#[cfg(test)]
mod tests_ip2332;
#[cfg(test)]
mod tests_bsource;
#[cfg(test)]
mod tests_flat;
#[cfg(test)]
mod tests_vendor_bulk;
#[cfg(test)]
mod tests_tempco;
#[cfg(test)]
mod tests_saturation;
#[cfg(test)]
mod tests_bjt;
#[cfg(test)]
mod tests_diode_cap;
#[cfg(test)]
mod tests_params;
#[cfg(test)]
mod tests_dcsweep;
#[cfg(test)]
mod tests_cells;
#[cfg(test)]
mod tests_tranrun;
#[cfg(test)]
mod tests_logic;
#[cfg(test)]
mod tests_logic_ics;
#[cfg(test)]
mod test_kit;
#[cfg(test)]
mod tests_logic_more;
#[cfg(test)]
mod tests_logic_batch;
#[cfg(test)]
mod tests_bench_batch;
#[cfg(test)]
mod tests_bench_ics;
#[cfg(test)]
mod tests_bench_more;
#[cfg(test)]
mod tests_classic_ics;
#[cfg(test)]
mod tests_converters;
#[cfg(test)]
mod tests_more_ics;
#[cfg(test)]
mod tests_mos;
#[cfg(test)]
mod tests_parts;
#[cfg(test)]
mod tests_parts_more;
#[cfg(test)]
mod tests_parts_power;
#[cfg(test)]
mod tests_fitfam;
#[cfg(test)]
mod tests_ics;
#[cfg(test)]
mod tests_switch;
#[cfg(test)]
mod tests_thermal;
#[cfg(test)]
mod tests_noise;
#[cfg(test)]
mod tests_stepmetrics;
#[cfg(test)]
mod tests_tran;
#[cfg(test)]
mod tests_isource;
#[cfg(test)]
mod tests_pot;
#[cfg(test)]
mod tests_jacobian;
#[cfg(test)]
mod tests_variation;
#[cfg(test)]
mod tests_bench;
#[cfg(test)]
mod tests_perf;
#[cfg(test)]
mod tests_worstcase;
#[cfg(test)]
mod tests_poweron;
#[cfg(test)]
mod tests_accuracy_ac;
#[cfg(test)]
mod tests_loopgain_parts;
