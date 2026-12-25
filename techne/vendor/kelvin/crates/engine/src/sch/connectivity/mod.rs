// Port of KiCad 10.0.8 eeschema/connection_graph.cpp and the connection parts of the schematic items.

mod candidates;
pub mod connection;
pub mod dangling;
pub mod design;
mod drivers;
mod erc_checks;
pub mod grid;
pub mod graph;
pub mod items;
pub mod netclass;
mod propagate;
pub mod rule_area;
#[cfg(test)]
mod resolve_drivers_tests;
#[cfg(test)]
mod tests;
mod text_vars;
pub mod xref;
#[cfg(test)]
mod xref_tests;
pub use text_vars::lib_symbol_text;
