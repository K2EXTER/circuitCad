//! The integration tests of `ccad`, in one test binary (one link, and the files run side by side instead of one binary after another):
//! `script` (scripts and their JSON answers), `mcp` (the MCP server), and the bundled models measured against their data sheets
//! (`*_models`, sharing `checks`), and parts the part form made from data sheets (`form_models`), models drawn as circuits and parts from other programs (`drawn_models`). They run the commands of `ccad` inside the test (`common`); `mcp` and one test of `script` start the binary.

mod checks;
mod common;
mod comparator_models;
mod diode_models;
mod drawn_models;
mod emi_models;
mod form_models;
mod isodcdc_models;
mod isolator_models;
mod mcp;
mod motor_models;
mod opamp_models;
mod opto_models;
mod regulator_models;
mod script;
mod transistor_models;
mod triac_models;
